//! Windows: the WebSockets of WinHTTP. Its functions hold up their thread, so one thread sends and another one receives. It asks a silent server by
//! itself whether it is there, every 30 s.

use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

use crate::protocol::{Address, BROKEN, LARGEST};
use crate::shared::{Leaving, Shared};
use crate::{Call, Data, News, Tell};

/// Windows doesn't say what is wrong with it.
const WRONG: &str =
    "The connection was closed because of the server: it sent something that isn't allowed";

/// A handle that is closed when nothing needs it any more.
struct Handle(*mut c_void);

// SAFETY: handles of WinHTTP can be used on every thread.
unsafe impl Send for Handle {}
// SAFETY: one thread may send while another one receives.
unsafe impl Sync for Handle {}

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, News> {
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

pub(crate) fn note(what: std::fmt::Arguments) {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    let at = START.elapsed().as_millis();
    eprintln!("NOTE {at} {:?} {what}", std::thread::current().id());
}

fn problem() -> News {
    // SAFETY: always possible.
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_TIMEOUT
        | ERROR_WINHTTP_NAME_NOT_RESOLVED
        | ERROR_WINHTTP_CANNOT_CONNECT
        | ERROR_WINHTTP_CONNECTION_ERROR => News::Offline,
        ERROR_WINHTTP_SECURE_FAILURE => {
            News::Failed("The certificate of the server isn't valid".to_owned())
        }
        code => News::Failed(format!("Windows error {code}")),
    }
}

fn check(ok: i32) -> Result<(), News> {
    if ok == 0 { Err(problem()) } else { Ok(()) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A connection. Its threads end some time after this is dropped.
pub(crate) struct Line(Arc<Shared>);

impl Line {
    pub fn open(call: Call, key: u64, tell: Tell) -> Self {
        let shared = Shared::new(tell);
        let there = shared.clone();
        let thread = std::thread::Builder::new().name("socket".to_owned());
        let started = thread.spawn(move || match connect(&call) {
            Ok(socket) => {
                // Before the program knows of it, so that it can't close it and end meanwhile.
                let leaving = Leaving::new();
                there.answer(key, News::Open);
                talk(Arc::new(socket), &there, leaving);
            }
            Err(news) => there.answer(key, news),
        });
        if let Err(error) = started {
            shared.answer(key, News::Failed(error.to_string()));
        }
        Self(shared)
    }

    pub fn receive(&self, key: u64) {
        self.0.ask(key);
        self.0.changed.notify_all();
    }

    pub fn send(&self, key: u64, data: Data) {
        self.0.state().out.push_back((key, data));
        self.0.changed.notify_all();
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.0.state().is_closing = true;
        self.0.changed.notify_all();
    }
}

/// What has to stay open as long as the socket: the handles behind it are closed after it.
struct Socket {
    socket: Handle,
    _server: Handle,
    _session: Arc<Handle>,
}

/// The session of all connections with the same name of the program, which is usually one.
static SESSION: Mutex<Option<(String, Arc<Handle>)>> = Mutex::new(None);

/// A session looks for a proxy in the network when it is used first, which can take seconds, and remembers what it has found. So one that connects
/// again should have the same session.
fn session(agent: &str) -> Result<Arc<Handle>, News> {
    let mut last = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, session)) = last.as_ref().filter(|(name, _)| name == agent) {
        return Ok(session.clone());
    }
    let name = wide(agent);
    let name = if agent.is_empty() {
        ptr::null()
    } else {
        name.as_ptr()
    };
    let automatic = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
    // SAFETY: the name ends with 0, and the handle is open.
    let new = unsafe {
        let new = Handle::new(WinHttpOpen(name, automatic, ptr::null(), ptr::null(), 0))?;
        let ms = 30_000;
        // Messages may take any time. What counts is that the server answers when it is asked whether it is there.
        check(WinHttpSetTimeouts(new.0, ms, ms, ms, 0))?;
        Arc::new(new)
    };
    *last = Some((agent.to_owned(), new.clone()));
    Ok(new)
}

fn connect(call: &Call) -> Result<Socket, News> {
    let address = Address::read(&call.url).map_err(|why| News::Impossible(why.to_owned()))?;
    let usual = if address.is_secure { 443 } else { 80 };
    // In `[::1]:80`, the port is behind the last colon, and in `[::1]` there is none.
    let (host, port) = match address.host.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => {
            let wrong = || News::Impossible("The port of the address isn't one".to_owned());
            let port = if port.is_empty() {
                usual
            } else {
                port.parse().map_err(|_| wrong())?
            };
            (host, port)
        }
        _ => (address.host.as_str(), usual),
    };
    let (host, path) = (wide(host), wide(&address.path));
    let session = session(&call.agent)?;
    // SAFETY: handles are open until the end of the function, and texts end with 0 or have the length that is given.
    unsafe {
        let server = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            wide("GET").as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            if address.is_secure {
                WINHTTP_FLAG_SECURE
            } else {
                0
            },
        ))?;
        let without = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const without).cast(),
            size_of::<u32>() as u32,
        );
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET,
            ptr::null(),
            0,
        ))?;
        if !call.protocols.is_empty() {
            let line = wide(&format!(
                "Sec-WebSocket-Protocol: {}",
                call.protocols.join(", ")
            ));
            // The length is up to the 0.
            let added = WinHttpAddRequestHeaders(
                request.0,
                line.as_ptr(),
                u32::MAX,
                WINHTTP_ADDREQ_FLAG_ADD,
            );
            check(added)?;
        }
        note(format_args!("before the request"));
        check(WinHttpSendRequest(
            request.0,
            ptr::null(),
            0,
            ptr::null(),
            0,
            0,
            0,
        ))?;
        note(format_args!("sent the request"));
        check(WinHttpReceiveResponse(request.0, ptr::null_mut()))?;
        note(format_args!("has the answer"));
        let (mut status, mut size) = (0_u32, size_of::<u32>() as u32);
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut status).cast(),
            &raw mut size,
            ptr::null_mut(),
        ))?;
        if status != 101 {
            return Err(News::Refused(status as u16));
        }
        Ok(Socket {
            socket: Handle::new(WinHttpWebSocketCompleteUpgrade(request.0, 0))?,
            _server: server,
            _session: session,
        })
    }
}

/// Sends until one side closes.
fn talk(socket: Arc<Socket>, shared: &Arc<Shared>, leaving: Leaving) {
    let (there, from) = (shared.clone(), socket.clone());
    let thread = std::thread::Builder::new().name("socket".to_owned());
    let Ok(listening) = thread.spawn(move || {
        if let Some(end) = listen(&from, &there) {
            there.arrived(end);
        }
        // The server has said its last word.
        there.changed.notify_all();
    }) else {
        return shared.arrived(News::Closed(BROKEN, String::new()));
    };
    loop {
        let mut state = shared.state();
        let next = loop {
            if state.is_closing || listening.is_finished() {
                break None;
            }
            if let Some(next) = state.out.pop_front() {
                break Some(next);
            }
            // The other thread ends right after it has notified.
            let waited = (shared.changed).wait_timeout(state, Duration::from_millis(500));
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        drop(state);
        let Some((key, data)) = next else { break };
        let (kind, bytes) = match &data {
            Data::Text(text) => (WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, text.as_bytes()),
            Data::Bytes(bytes) => (WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE, &bytes[..]),
        };
        // No message in the program is as long as the largest number of this kind.
        let length = bytes.len() as u32;
        // An empty message may have no place.
        let at = if bytes.is_empty() {
            ptr::null()
        } else {
            bytes.as_ptr()
        };
        // SAFETY: the handle is open, and there are so many bytes.
        let sent = unsafe { WinHttpWebSocketSend(socket.socket.0, kind, at.cast(), length) };
        note(format_args!("sent {length}: {sent}"));
        if sent == 0 {
            shared.answer(key, News::Done);
        }
    }
    note(format_args!("closes"));
    // SAFETY: the handle is open. A reason is optional. If the connection is broken, this only fails.
    unsafe { WinHttpWebSocketShutdown(socket.socket.0, 1000, ptr::null(), 0) };
    note(format_args!("closed"));
    drop(leaving);
    // Until the server has closed too. Then its thread lets go of the socket.
    let end = Instant::now() + Duration::from_secs(1);
    while !listening.is_finished() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    if !listening.is_finished() {
        // SAFETY: the handle is open, and this ends what the other thread waits for.
        unsafe { WinHttpWebSocketClose(socket.socket.0, 1000, ptr::null(), 0) };
    }
}

/// Receives until the end, which it gives. Nothing if the program has closed.
fn listen(socket: &Socket, shared: &Shared) -> Option<News> {
    let mut buffer = vec![0_u8; 64 << 10];
    let mut message = Vec::new();
    loop {
        let mut state = shared.state();
        while !state.has_room() && !state.is_closing {
            let waited = shared.changed.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
        drop(state);
        let (mut count, mut kind) = (0, 0);
        // SAFETY: the handle is open, and there is room for so many bytes.
        let result = unsafe {
            WinHttpWebSocketReceive(
                socket.socket.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &raw mut count,
                &raw mut kind,
            )
        };
        if count != 1 && count > 5 || count == 0 || result != 0 { note(format_args!("received {count} kind {kind}: {result}")); }
        let is_closing = shared.state().is_closing;
        if result != 0 {
            return (!is_closing).then(|| match result {
                ERROR_WINHTTP_INVALID_SERVER_RESPONSE => News::Failed(WRONG.to_owned()),
                _ => News::Closed(BROKEN, String::new()),
            });
        }
        if kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
            return (!is_closing).then(|| reason(socket));
        }
        message.extend_from_slice(&buffer[..count as usize]);
        if message.len() > LARGEST {
            let why =
                "The connection was closed because of the server: a message has more than 64 MB";
            return Some(News::Failed(why.to_owned()));
        }
        if is_closing {
            message.clear();
            continue;
        }
        match kind {
            WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE => {
                let bytes = std::mem::take(&mut message);
                let text = String::from_utf8(bytes)
                    .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
                shared.arrived(News::Text(text));
            }
            WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE => {
                shared.arrived(News::Bytes(std::mem::take(&mut message)));
            }
            // The rest of the message follows.
            _ => {}
        }
    }
}

/// Why the server has closed.
fn reason(socket: &Socket) -> News {
    let (mut code, mut length, mut why) = (0_u16, 0, [0_u8; 123]);
    // SAFETY: the handle is open, and no reason is longer.
    let result = unsafe {
        WinHttpWebSocketQueryCloseStatus(
            socket.socket.0,
            &raw mut code,
            why.as_mut_ptr().cast(),
            why.len() as u32,
            &raw mut length,
        )
    };
    if result != 0 {
        return News::Closed(BROKEN, String::new());
    }
    let why = why.get(..length as usize).unwrap_or_default();
    News::Closed(code, String::from_utf8_lossy(why).into_owned())
}
