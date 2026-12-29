//! HTTP on Windows, with WinHTTP. It tells on a thread of its own what has happened, so a request can be given up at any moment.

use std::ffi::c_void;
use std::ptr;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

use super::{Call, Reply, Taker};
use crate::ops::HttpProblem;

/// A handle that is closed when nothing needs it any more.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, HttpProblem> {
        if handle.is_null() {
            Err(problem())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by a function of WinHTTP, and closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn problem() -> HttpProblem {
    // SAFETY: always possible.
    problem_of(unsafe { GetLastError() })
}

fn problem_of(code: u32) -> HttpProblem {
    match code {
        ERROR_WINHTTP_TIMEOUT => HttpProblem::Timeout,
        ERROR_WINHTTP_NAME_NOT_RESOLVED
        | ERROR_WINHTTP_CANNOT_CONNECT
        | ERROR_WINHTTP_CONNECTION_ERROR => HttpProblem::Offline,
        ERROR_WINHTTP_SECURE_FAILURE => {
            HttpProblem::Failed("The certificate of the server isn't valid".to_owned())
        }
        code => HttpProblem::Failed(format!("Windows error {code}")),
    }
}

fn check(ok: i32) -> Result<(), HttpProblem> {
    if ok == 0 { Err(problem()) } else { Ok(()) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn set_option(handle: &Handle, option: u32, value: u32) {
    // SAFETY: the option has the type of a number. One that this Windows doesn't know has no effect.
    unsafe {
        WinHttpSetOption(
            handle.0,
            option,
            (&raw const value).cast(),
            size_of::<u32>() as u32,
        );
    }
}

/// What the calls of [`told`] get for this handle.
fn set_context(handle: &Handle, context: usize) {
    // SAFETY: the option has the type of a pointer.
    unsafe {
        WinHttpSetOption(
            handle.0,
            WINHTTP_OPTION_CONTEXT_VALUE,
            (&raw const context).cast(),
            size_of::<usize>() as u32,
        );
    }
}

/// What WinHTTP tells.
enum News {
    Sent,
    Head,
    /// So many bytes are where they were wanted.
    Read(usize),
    Failed(u32),
    /// The request is closed, and nothing is told any more.
    Closed,
}

/// Calls this on some thread. `to` is what `WinHttpSendRequest` got.
unsafe extern "system" fn told(
    _: *mut c_void,
    to: usize,
    what: u32,
    about: *mut c_void,
    length: u32,
) {
    let to = to as *mut Sender<News>;
    if to.is_null() {
        return;
    }
    let news = match what {
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => News::Sent,
        WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => News::Head,
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => News::Read(length as usize),
        // SAFETY: that is what comes with this.
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
            News::Failed(unsafe { (*about.cast::<WINHTTP_ASYNC_RESULT>()).dwError })
        }
        WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING => {
            // SAFETY: this is the last call, and the only one that frees it.
            let _ = unsafe { Box::from_raw(to) }.send(News::Closed);
            return;
        }
        _ => return,
    };
    // SAFETY: it is there until the last call.
    let _ = unsafe { &*to }.send(news);
}

/// A request that is under way. Once it is dropped, nothing of it is used any more.
struct Request {
    handle: Option<Handle>,
    /// Where bytes are written while something is read.
    room: Vec<u8>,
    news: Receiver<News>,
    /// What [`told`] gets, and frees at the end. Nobody has got it yet when this is something.
    to: Option<Box<Sender<News>>>,
    until: Option<Instant>,
}

impl Request {
    fn handle(&self) -> &Handle {
        self.handle
            .as_ref()
            .expect("it is only taken when this is dropped")
    }

    /// Waits for what the last call has begun. Nothing if nobody waits for the answer any more.
    fn wait(&self, taker: &mut dyn Taker) -> Result<Option<News>, HttpProblem> {
        loop {
            if taker.is_over() {
                return Ok(None);
            }
            if self.until.is_some_and(|until| Instant::now() >= until) {
                return Err(HttpProblem::Timeout);
            }
            match self.news.recv_timeout(Duration::from_millis(50)) {
                Ok(News::Failed(code)) => return Err(problem_of(code)),
                Ok(news) => return Ok(Some(news)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        drop(self.handle.take());
        // What is under way still writes into `room`, and tells of it.
        while self.to.is_none() && !matches!(self.news.recv(), Ok(News::Closed) | Err(_)) {}
    }
}

/// The name of the server, its port, and what comes after.
fn parts(url: &str) -> Result<(Vec<u16>, u16, Vec<u16>, bool), HttpProblem> {
    let url = wide(url);
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        // SAFETY: zeros are empty pointers and numbers.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: the text ends with 0. The results point into it.
    unsafe {
        check(WinHttpCrackUrl(url.as_ptr(), 0, 0, &raw mut parts))?;
        let copy = |at: *mut u16, length: u32| {
            if at.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(at, length as usize).to_vec()
            }
        };
        let mut host = copy(parts.lpszHostName, parts.dwHostNameLength);
        host.push(0);
        let mut path = copy(parts.lpszUrlPath, parts.dwUrlPathLength);
        path.extend(copy(parts.lpszExtraInfo, parts.dwExtraInfoLength));
        // What comes after `#` is only for a browser.
        if let Some(end) = path.iter().position(|c| *c == u16::from(b'#')) {
            path.truncate(end);
        }
        if path.first() != Some(&u16::from(b'/')) {
            path.insert(0, b'/'.into());
        }
        path.push(0);
        let is_secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        Ok((host, parts.nPort, path, is_secure))
    }
}

pub(super) fn send(call: &Call, taker: &mut dyn Taker) -> Result<(), HttpProblem> {
    let (host, port, path, is_secure) = parts(&call.url)?;
    let method = wide(call.method);
    let time = Duration::try_from_secs_f64(call.timeout.max(0.0) / 1000.0).ok();
    let until = time.filter(|_| !call.in_parts);
    // SAFETY: handles are open until the end of the function, and texts end with 0 or have the length that is given.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            ptr::null(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_ASYNC,
        ))?;
        // Time is only counted here.
        check(WinHttpSetTimeouts(session.0, 0, 0, 0, 0))?;
        let most = u32::MAX;
        set_option(&session, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, most);
        let all = WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE;
        set_option(&session, WINHTTP_OPTION_DECOMPRESSION, all);
        set_option(
            &session,
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            WINHTTP_PROTOCOL_FLAG_HTTP2,
        );
        let server = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let handle = Handle::new(WinHttpOpenRequest(
            server.0,
            method.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            if is_secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        // Cookies would be shared by all requests of the program, which others don't do either.
        let mut without = WINHTTP_DISABLE_COOKIES;
        if !call.redirects {
            without |= WINHTTP_DISABLE_REDIRECTS;
        }
        set_option(&handle, WINHTTP_OPTION_DISABLE_FEATURE, without);
        // As many as the other systems follow, and not 10.
        set_option(&handle, WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 20);
        for (name, value) in &call.headers {
            let line = wide(&format!("{name}: {value}"));
            let how = WINHTTP_ADDREQ_FLAG_ADD;
            check(WinHttpAddRequestHeaders(
                handle.0,
                line.as_ptr(),
                u32::MAX,
                how,
            ))?;
        }
        let length = u32::try_from(call.body.len())
            .map_err(|_| HttpProblem::Failed("The body is too large".to_owned()))?;
        let (to, news) = mpsc::channel();
        let mut request = Request {
            handle: Some(handle),
            room: vec![0; 64 << 10],
            news,
            to: Some(Box::new(to)),
            until: until.and_then(|time| Instant::now().checked_add(time)),
        };
        // From here on, closing the handle is told, too.
        let context = request.to.take().map_or(ptr::null_mut(), Box::into_raw) as usize;
        set_context(request.handle(), context);
        WinHttpSetStatusCallback(
            request.handle().0,
            Some(told),
            WINHTTP_CALLBACK_FLAG_SENDREQUEST_COMPLETE
                | WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE
                | WINHTTP_CALLBACK_FLAG_READ_COMPLETE
                | WINHTTP_CALLBACK_FLAG_REQUEST_ERROR
                // The bits are the same, and this one has no other name here.
                | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
            0,
        );
        check(WinHttpSendRequest(
            request.handle().0,
            ptr::null(),
            0,
            call.body.as_ptr().cast(),
            length,
            length,
            context,
        ))?;
        if request.wait(taker)?.is_none() {
            return Ok(());
        }
        check(WinHttpReceiveResponse(request.handle().0, ptr::null_mut()))?;
        if request.wait(taker)?.is_none() {
            return Ok(());
        }
        taker.head(Reply {
            status: status(request.handle())?,
            headers: headers(request.handle())?,
            body: Vec::new(),
            url: address(request.handle())?,
        });
        loop {
            let (room, most) = (request.room.as_mut_ptr(), request.room.len() as u32);
            check(WinHttpReadData(
                request.handle().0,
                room.cast(),
                most,
                ptr::null_mut(),
            ))?;
            let Some(News::Read(count)) = request.wait(taker)? else {
                return Ok(());
            };
            if count == 0 || !taker.part(&request.room[..count]) {
                return Ok(());
            }
        }
    }
}

fn status(request: &Handle) -> Result<i32, HttpProblem> {
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the answer has come, and is asked for as a number.
    check(unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut status).cast(),
            &raw mut size,
            ptr::null_mut(),
        )
    })?;
    Ok(status as i32)
}

/// The address that has answered.
fn address(request: &Handle) -> Result<String, HttpProblem> {
    let mut size = 0u32;
    let ask = |to: *mut c_void, size: &mut u32| {
        // SAFETY: `to` has room for as many bytes as `size` says, or is null to ask how many are needed.
        unsafe { WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, to, size) }
    };
    ask(ptr::null_mut(), &mut size);
    let mut text = vec![0u16; size as usize / 2 + 1];
    check(ask(text.as_mut_ptr().cast(), &mut size))?;
    // It ends with 0, which only some versions count.
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Ok(String::from_utf16_lossy(&text[..end]))
}

fn headers(request: &Handle) -> Result<Vec<(String, String)>, HttpProblem> {
    let mut size = 0u32;
    let ask = |to: *mut c_void, size: &mut u32| {
        // SAFETY: `to` has room for as many bytes as `size` says, or is null to ask how many are needed.
        unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_RAW_HEADERS_CRLF,
                ptr::null(),
                to,
                size,
                ptr::null_mut(),
            )
        }
    };
    ask(ptr::null_mut(), &mut size);
    let mut text = vec![0u16; size as usize / 2 + 1];
    check(ask(text.as_mut_ptr().cast(), &mut size))?;
    text.truncate(size as usize / 2);
    let text = String::from_utf16_lossy(&text);
    let lines = text.split("\r\n").filter_map(|line| line.split_once(':'));
    Ok(lines
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .collect())
}
