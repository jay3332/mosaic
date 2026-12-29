//! HTTP on Linux and BSD, with libcurl, which is loaded with the first request.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};
use std::sync::OnceLock;

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};
use crate::services::dl::Library;

type Easy = *mut c_void;
type List = *mut c_void;

#[derive(Clone, Copy)]
struct Curl {
    init: unsafe extern "C" fn() -> Easy,
    setopt: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    getinfo: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    perform: unsafe extern "C" fn(Easy) -> c_int,
    cleanup: unsafe extern "C" fn(Easy),
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
    append: unsafe extern "C" fn(List, *const c_char) -> List,
    free_all: unsafe extern "C" fn(List),
}

// From curl.h, where these numbers never change.
const WRITEDATA: c_int = 10001;
const URL: c_int = 10002;
const POSTFIELDS: c_int = 10015;
const HTTPHEADER: c_int = 10023;
const HEADERDATA: c_int = 10029;
const CUSTOMREQUEST: c_int = 10036;
const XFERINFODATA: c_int = 10057;
const ACCEPT_ENCODING: c_int = 10102;
const WRITEFUNCTION: c_int = 20011;
const HEADERFUNCTION: c_int = 20079;
const XFERINFOFUNCTION: c_int = 20219;
const POSTFIELDSIZE_LARGE: c_int = 30120;
const NOPROGRESS: c_int = 43;
const NOBODY: c_int = 44;
const POST: c_int = 47;
const FOLLOWLOCATION: c_int = 52;
const MAXREDIRS: c_int = 68;
const NOSIGNAL: c_int = 99;
const TIMEOUT_MS: c_int = 155;
const PROTOCOLS: c_int = 181;
const REDIR_PROTOCOLS: c_int = 182;
const EFFECTIVE_URL: c_int = 0x10_0001;
const RESPONSE_CODE: c_int = 0x20_0002;
/// `CURLPROTO_HTTP | CURLPROTO_HTTPS`
const WEB: c_long = 3;

fn curl() -> Option<Curl> {
    static CURL: OnceLock<Option<Curl>> = OnceLock::new();
    *CURL.get_or_init(|| {
        let names = [c"libcurl.so.4", c"libcurl-gnutls.so.4", c"libcurl.so"];
        let library = Library::open(&names)?;
        // SAFETY: these are the types of curl.h.
        unsafe {
            let global_init: unsafe extern "C" fn(c_long) -> c_int =
                library.get(c"curl_global_init")?;
            const ALL: c_long = 3;
            if global_init(ALL) != 0 {
                return None;
            }
            Some(Curl {
                init: library.get(c"curl_easy_init")?,
                setopt: library.get(c"curl_easy_setopt")?,
                getinfo: library.get(c"curl_easy_getinfo")?,
                perform: library.get(c"curl_easy_perform")?,
                cleanup: library.get(c"curl_easy_cleanup")?,
                strerror: library.get(c"curl_easy_strerror")?,
                append: library.get(c"curl_slist_append")?,
                free_all: library.get(c"curl_slist_free_all")?,
            })
        }
    })
}

/// What has come so far.
struct Taken {
    reply: Reply,
    /// Whether the headers are complete. What a server adds behind the body counts nowhere.
    has_head: bool,
    most: usize,
}

/// Ends the transfer when it is told that not all bytes were taken.
unsafe extern "C" fn take_body(
    bytes: *const u8,
    size: usize,
    count: usize,
    taken: *mut Taken,
) -> usize {
    // SAFETY: libcurl calls this with as many bytes, and what was given with WRITEDATA.
    let (taken, bytes) = unsafe { (&mut *taken, std::slice::from_raw_parts(bytes, size * count)) };
    let body = &mut taken.reply.body;
    let count = bytes.len().min(taken.most - body.len());
    body.extend_from_slice(&bytes[..count]);
    count
}

unsafe extern "C" fn take_header(
    bytes: *const u8,
    size: usize,
    count: usize,
    taken: *mut Taken,
) -> usize {
    // SAFETY: as above, with HEADERDATA.
    let (taken, line) = unsafe { (&mut *taken, std::slice::from_raw_parts(bytes, size * count)) };
    let headers = &mut taken.reply.headers;
    let text = String::from_utf8_lossy(line);
    if text.starts_with("HTTP/") {
        // Of several answers, as with a redirect, the last one counts.
        taken.has_head = false;
        headers.clear();
    } else if taken.has_head || text.trim().is_empty() {
        taken.has_head = true;
    } else if let Some((name, value)) = text.split_once(':') {
        let value = value.trim().to_owned();
        headers.push((name.trim().to_owned(), value));
    }
    line.len()
}

unsafe extern "C" fn goes_on(dropped: *const Dropped, _: i64, _: i64, _: i64, _: i64) -> c_int {
    // SAFETY: what was given with XFERINFODATA.
    unsafe { (*dropped).is().into() }
}

fn c_string(text: &str) -> CString {
    // `Call::problem` has found no 0 in them.
    CString::new(text).unwrap_or_default()
}

pub(super) fn send(call: &Call, dropped: &Dropped) -> Result<Reply, HttpProblem> {
    let missing = || HttpProblem::Failed("This system has no libcurl".to_owned());
    let curl = curl().ok_or_else(missing)?;
    let mut taken = Taken {
        reply: Reply::default(),
        has_head: false,
        most: call.most,
    };
    let url = c_string(&call.url);
    let method = c_string(call.method);
    // SAFETY: everything that is passed stays there until the end of this function, and has the type that curl.h wants for the option.
    unsafe {
        let easy = (curl.init)();
        if easy.is_null() {
            return Err(missing());
        }
        let set = curl.setopt;
        let on: c_long = 1;
        set(easy, URL, url.as_ptr());
        set(easy, NOSIGNAL, on);
        set(easy, FOLLOWLOCATION, c_long::from(call.redirects));
        set(easy, MAXREDIRS, 20 as c_long);
        set(easy, PROTOCOLS, WEB);
        set(easy, REDIR_PROTOCOLS, WEB);
        // All that it knows.
        set(easy, ACCEPT_ENCODING, c"".as_ptr());
        if call.timeout.is_finite() {
            // 0 would be no limit.
            set(easy, TIMEOUT_MS, call.timeout.clamp(1.0, 1e9) as c_long);
        }
        match call.method {
            "HEAD" => {
                set(easy, NOBODY, on);
            }
            "GET" if call.body.is_empty() => {}
            _ => {
                set(easy, POST, on);
                set(easy, POSTFIELDSIZE_LARGE, call.body.len() as i64);
                set(easy, POSTFIELDS, call.body.as_ptr());
                if call.method != "POST" {
                    set(easy, CUSTOMREQUEST, method.as_ptr());
                }
            }
        }
        let mut headers: List = std::ptr::null_mut();
        let has = |name: &str| call.headers.iter().any(|h| h.0.eq_ignore_ascii_case(name));
        // What libcurl adds by itself is about forms.
        let without = ["Content-Type", "Expect"].iter().filter(|name| !has(name));
        let lines = call.headers.iter().map(|(name, value)| {
            // A header without a value ends with `;` there.
            if value.is_empty() {
                format!("{name};")
            } else {
                format!("{name}: {value}")
            }
        });
        for line in without.map(|name| format!("{name}:")).chain(lines) {
            let added = (curl.append)(headers, c_string(&line).as_ptr());
            if !added.is_null() {
                headers = added;
            }
        }
        set(easy, HTTPHEADER, headers);
        let body: unsafe extern "C" fn(*const u8, usize, usize, *mut Taken) -> usize = take_body;
        let head: unsafe extern "C" fn(*const u8, usize, usize, *mut Taken) -> usize = take_header;
        let progress: unsafe extern "C" fn(*const Dropped, i64, i64, i64, i64) -> c_int = goes_on;
        let to = &raw mut taken;
        set(easy, WRITEFUNCTION, body);
        set(easy, WRITEDATA, to);
        set(easy, HEADERFUNCTION, head);
        set(easy, HEADERDATA, to);
        set(easy, XFERINFOFUNCTION, progress);
        set(easy, XFERINFODATA, std::ptr::from_ref(dropped));
        set(easy, NOPROGRESS, 0 as c_long);
        let code = (curl.perform)(easy);
        let is_full = taken.reply.body.len() == call.most;
        let mut reply = taken.reply;
        let mut status: c_long = 0;
        (curl.getinfo)(easy, RESPONSE_CODE, &raw mut status);
        let mut url: *const c_char = std::ptr::null();
        (curl.getinfo)(easy, EFFECTIVE_URL, &raw mut url);
        if !url.is_null() {
            reply.url = CStr::from_ptr(url).to_string_lossy().into_owned();
        }
        (curl.cleanup)(easy);
        (curl.free_all)(headers);
        reply.status = status as i32;
        match code {
            0 => Ok(reply),
            // It was stopped, because nobody wants the rest.
            23 if is_full => Ok(reply),
            // No address for the proxy or the server, or nobody there.
            5..=7 => Err(HttpProblem::Offline),
            28 => Err(HttpProblem::Timeout),
            _ => {
                let why = CStr::from_ptr((curl.strerror)(code)).to_string_lossy();
                Err(HttpProblem::Failed(why.into_owned()))
            }
        }
    }
}
