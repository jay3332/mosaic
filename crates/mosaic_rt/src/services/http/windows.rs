//! HTTP on Windows, with WinHTTP. It tells on a thread of its own what has happened, so a request can be given up at any moment.

use std::ffi::c_void;
use std::ptr;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

use super::{Call, Reply, Taker};
use crate::ops::HttpProblem;

/// How much of a large body is sent at once.
const PIECE: usize = 64 << 10;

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

/// What WinHTTP tells: one of `WINHTTP_CALLBACK_STATUS_*`, and the number that comes with it.
type News = (u32, usize);

/// Calls this on some thread, also while a function of this file calls WinHTTP. `to` is what [`Request::listen`] gave.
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
    if what == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // SAFETY: this is the last call, never at the same time as another one, and the only one that frees it.
        let _ = unsafe { Box::from_raw(to) }.send((what, 0));
        return;
    }
    let number = match what {
        // SAFETY: `about` is a number then.
        WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE | WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => unsafe {
            *about.cast::<u32>()
        },
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => length,
        // SAFETY: `about` is a result then.
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => unsafe {
            (*about.cast::<WINHTTP_ASYNC_RESULT>()).dwError
        },
        _ => 0,
    };
    // SAFETY: it is there until the last call.
    let _ = unsafe { &*to }.send((what, number as usize));
}

/// A request that is under way. Once it is dropped, nothing of it is used any more.
struct Request {
    handle: Option<Handle>,
    /// Where bytes are written while something is read.
    room: Vec<u8>,
    news: Receiver<News>,
    /// Whether [`told`] is called, and so also when the handle is closed.
    is_told: bool,
    until: Option<Instant>,
}

impl Request {
    fn handle(&self) -> *mut c_void {
        self.handle
            .as_ref()
            .expect("it is only taken when this is dropped")
            .0
    }

    /// From here on, [`told`] is called with what this gives, and frees it at the end.
    fn listen(&mut self, to: Sender<News>) -> Result<usize, HttpProblem> {
        let to = Box::into_raw(Box::new(to));
        let context = to as usize;
        // SAFETY: the option has the type of a pointer.
        let mut is_set = unsafe {
            WinHttpSetOption(
                self.handle(),
                WINHTTP_OPTION_CONTEXT_VALUE,
                (&raw const context).cast(),
                size_of::<usize>() as u32,
            )
        } != 0;
        if is_set {
            // SAFETY: the function can be called on any thread.
            let before = unsafe {
                WinHttpSetStatusCallback(
                    self.handle(),
                    Some(told),
                    WINHTTP_CALLBACK_FLAG_SENDREQUEST_COMPLETE
                        | WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE
                        | WINHTTP_CALLBACK_FLAG_DATA_AVAILABLE
                        | WINHTTP_CALLBACK_FLAG_READ_COMPLETE
                        | WINHTTP_CALLBACK_FLAG_WRITE_COMPLETE
                        | WINHTTP_CALLBACK_FLAG_REQUEST_ERROR
                        // The bits are the same, and this one has no other name here.
                        | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
                    0,
                )
            };
            // That is `WINHTTP_INVALID_STATUS_CALLBACK`.
            is_set = before.is_none_or(|before| before as usize != usize::MAX);
        }
        if !is_set {
            let problem = problem();
            // SAFETY: nobody else has got it.
            drop(unsafe { Box::from_raw(to) });
            return Err(problem);
        }
        self.is_told = true;
        Ok(context)
    }

    /// Waits until this is told, and gives its number. Nothing if nobody waits for the answer any more.
    fn wait(&self, wanted: u32, taker: &mut dyn Taker) -> Result<Option<usize>, HttpProblem> {
        loop {
            if taker.is_over() {
                return Ok(None);
            }
            if self.until.is_some_and(|until| Instant::now() >= until) {
                return Err(HttpProblem::Timeout);
            }
            match self.news.recv_timeout(Duration::from_millis(50)) {
                Ok((WINHTTP_CALLBACK_STATUS_REQUEST_ERROR, code)) => {
                    return Err(problem_of(code as u32));
                }
                Ok((what, number)) if what == wanted => return Ok(Some(number)),
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                // Only a closed handle does this.
                Err(RecvTimeoutError::Disconnected) => return Err(HttpProblem::Offline),
            }
        }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        drop(self.handle.take());
        // Until the last call, WinHTTP may read the body and write into `room`.
        if self.is_told {
            while self
                .news
                .recv()
                .is_ok_and(|(what, _)| what != WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING)
            {}
        }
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
            is_told: false,
            until: until.and_then(|time| Instant::now().checked_add(time)),
        };
        let context = request.listen(to)?;
        let handle = request.handle();
        // What goes with the request itself can be sent again by WinHTTP, for a proxy that asks who this is. But nobody is told how much of it has left.
        let with_it = if call.in_parts && call.body.len() > PIECE {
            0
        } else {
            length
        };
        check(WinHttpSendRequest(
            handle,
            ptr::null(),
            0,
            call.body.as_ptr().cast(),
            with_it,
            length,
            context,
        ))?;
        let sent = WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE;
        if request.wait(sent, taker)?.is_none() {
            return Ok(());
        }
        let mut sent = with_it as usize;
        taker.sent(sent as u64);
        while sent < call.body.len() {
            let piece = &call.body[sent..call.body.len().min(sent + PIECE)];
            check(WinHttpWriteData(
                handle,
                piece.as_ptr().cast(),
                piece.len() as u32,
                ptr::null_mut(),
            ))?;
            let written = WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE;
            match request.wait(written, taker)? {
                Some(0) => return Err(HttpProblem::Offline),
                Some(count) => sent += count,
                None => return Ok(()),
            }
            taker.sent(sent as u64);
        }
        check(WinHttpReceiveResponse(handle, ptr::null_mut()))?;
        let has_head = WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE;
        if request.wait(has_head, taker)?.is_none() {
            return Ok(());
        }
        let reply = Reply {
            status: status(handle)?,
            headers: headers(handle)?,
            body: Vec::new(),
            url: address(handle)?,
        };
        let mut missing = length_of(call, &reply);
        taker.head(reply);
        loop {
            // `WinHttpReadData` alone would wait until `room` is full.
            check(WinHttpQueryDataAvailable(handle, ptr::null_mut()))?;
            let there = WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE;
            let Some(there) = request.wait(there, taker)? else {
                return Ok(());
            };
            let mut count = there.min(request.room.len());
            if count > 0 {
                let room = request.room.as_mut_ptr().cast();
                check(WinHttpReadData(handle, room, count as u32, ptr::null_mut()))?;
                let read = WINHTTP_CALLBACK_STATUS_READ_COMPLETE;
                match request.wait(read, taker)? {
                    Some(read) => count = read,
                    None => return Ok(()),
                }
            }
            if count == 0 {
                // It is no error for WinHTTP when the connection ends too early.
                return if missing > 0 {
                    Err(HttpProblem::Offline)
                } else {
                    Ok(())
                };
            }
            missing = missing.saturating_sub(count as u64);
            if !taker.part(&request.room[..count]) {
                return Ok(());
            }
        }
    }
}

/// How many bytes have to come, as far as the server says it. WinHTTP takes the header away when it unpacks the body.
fn length_of(call: &Call, reply: &Reply) -> u64 {
    if call.method == "HEAD" || reply.status == 304 {
        return 0;
    }
    let mut headers = reply.headers.iter();
    headers
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0)
}

fn status(request: *mut c_void) -> Result<i32, HttpProblem> {
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the answer has come, and is asked for as a number.
    check(unsafe {
        WinHttpQueryHeaders(
            request,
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
fn address(request: *mut c_void) -> Result<String, HttpProblem> {
    let mut size = 0u32;
    let ask = |to: *mut c_void, size: &mut u32| {
        // SAFETY: `to` has room for as many bytes as `size` says, or is null to ask how many are needed.
        unsafe { WinHttpQueryOption(request, WINHTTP_OPTION_URL, to, size) }
    };
    ask(ptr::null_mut(), &mut size);
    let mut text = vec![0u16; size as usize / 2 + 1];
    check(ask(text.as_mut_ptr().cast(), &mut size))?;
    // It ends with 0, which only some versions count.
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Ok(String::from_utf16_lossy(&text[..end]))
}

fn headers(request: *mut c_void) -> Result<Vec<(String, String)>, HttpProblem> {
    let mut size = 0u32;
    let ask = |to: *mut c_void, size: &mut u32| {
        // SAFETY: `to` has room for as many bytes as `size` says, or is null to ask how many are needed.
        unsafe {
            WinHttpQueryHeaders(
                request,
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
