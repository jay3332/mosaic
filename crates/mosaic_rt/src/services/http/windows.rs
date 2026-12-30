//! HTTP on Windows, with WinHTTP.

use std::ffi::c_void;
use std::ptr;
use std::time::Instant;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};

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
    match unsafe { GetLastError() } {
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

/// How long each step may take from now on.
fn limit(handle: &Handle, start: Instant, timeout: f64) -> Result<(), HttpProblem> {
    let left = timeout - start.elapsed().as_secs_f64() * 1000.0;
    if left <= 0.0 {
        return Err(HttpProblem::Timeout);
    }
    // 0 is no limit.
    let ms = left.clamp(1.0, f64::from(i32::MAX)) as i32;
    // The time until the answer begins has a limit of its own, which is usually 90 s.
    set_option(handle, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, ms as u32);
    // SAFETY: the handle is open.
    check(unsafe { WinHttpSetTimeouts(handle.0, ms, ms, ms, ms) })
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

pub(super) fn send(call: &Call, dropped: &Dropped) -> Result<Reply, HttpProblem> {
    let start = Instant::now();
    let (host, port, path, is_secure) = parts(&call.url)?;
    let method = wide(call.method);
    // SAFETY: handles are open until the end of the function, and texts end with 0 or have the length that is given.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            ptr::null(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        ))?;
        limit(&session, start, call.timeout)?;
        let all = WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE;
        set_option(&session, WINHTTP_OPTION_DECOMPRESSION, all);
        set_option(
            &session,
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            WINHTTP_PROTOCOL_FLAG_HTTP2,
        );
        let server = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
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
        set_option(&request, WINHTTP_OPTION_DISABLE_FEATURE, without);
        // As many as the other systems follow, and not 10.
        set_option(&request, WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 20);
        for (name, value) in &call.headers {
            let line = wide(&format!("{name}: {value}"));
            let how = WINHTTP_ADDREQ_FLAG_ADD;
            check(WinHttpAddRequestHeaders(
                request.0,
                line.as_ptr(),
                u32::MAX,
                how,
            ))?;
        }
        let length = u32::try_from(call.body.len())
            .map_err(|_| HttpProblem::Failed("The body is too large".to_owned()))?;
        check(WinHttpSendRequest(
            request.0,
            ptr::null(),
            0,
            call.body.as_ptr().cast(),
            length,
            length,
            0,
        ))?;
        limit(&request, start, call.timeout)?;
        check(WinHttpReceiveResponse(request.0, ptr::null_mut()))?;
        let mut reply = Reply {
            status: status(&request)?,
            headers: headers(&request)?,
            body: Vec::new(),
            url: address(&request)?,
        };
        loop {
            limit(&request, start, call.timeout)?;
            if dropped.is() {
                return Err(HttpProblem::Failed("not needed any more".to_owned()));
            }
            const MOST: usize = 64 << 10;
            let before = reply.body.len();
            reply.body.reserve(MOST);
            let mut count = 0;
            let to = reply.body.as_mut_ptr().add(before).cast();
            check(WinHttpReadData(request.0, to, MOST as u32, &raw mut count))?;
            reply.body.set_len(before + count as usize);
            if count == 0 || reply.body.len() >= call.most {
                reply.body.truncate(call.most);
                return Ok(reply);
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
