//! Linux and BSD: a connection of libcurl, which is loaded with the first one. It finds the server, goes through a proxy, and encrypts. Everything
//! after that is ours.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};
use std::io;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::protocol::Address;
use crate::session::{self, Stream, Times};
use crate::shared::Shared;
use crate::{Call, Data, News, Tell};

type Easy = *mut c_void;

#[derive(Clone, Copy)]
struct Curl {
    init: unsafe extern "C" fn() -> Easy,
    setopt: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    getinfo: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    perform: unsafe extern "C" fn(Easy) -> c_int,
    send: unsafe extern "C" fn(Easy, *const c_void, usize, *mut usize) -> c_int,
    recv: unsafe extern "C" fn(Easy, *mut c_void, usize, *mut usize) -> c_int,
    cleanup: unsafe extern "C" fn(Easy),
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
}

// From curl.h, where these numbers never change.
const URL: c_int = 10002;
const XFERINFODATA: c_int = 10057;
const XFERINFOFUNCTION: c_int = 20219;
const NOPROGRESS: c_int = 43;
const HTTPPROXYTUNNEL: c_int = 61;
const HTTP_VERSION: c_int = 84;
const NOSIGNAL: c_int = 99;
const CONNECT_ONLY: c_int = 141;
const CONNECTTIMEOUT_MS: c_int = 156;
const PROTOCOLS: c_int = 181;
const ACTIVESOCKET: c_int = 0x50_002c;
/// `CURLPROTO_HTTP | CURLPROTO_HTTPS`
const WEB: c_long = 3;
/// `CURL_HTTP_VERSION_1_1`. With HTTP/2, a server would expect something else.
const VERSION_1_1: c_long = 2;
/// `CURLE_AGAIN`
const AGAIN: c_int = 81;

fn curl() -> Option<Curl> {
    static CURL: OnceLock<Option<Curl>> = OnceLock::new();
    *CURL.get_or_init(|| {
        let mut names = [c"libcurl.so.4", c"libcurl-gnutls.so.4", c"libcurl.so"].into_iter();
        // SAFETY: running the constructors of a library of the system is what every program does that is linked with it.
        let library = names.find_map(|name| unsafe {
            let library = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            (!library.is_null()).then_some(library)
        })?;
        /// # Safety
        /// `F` is the type of the function with this name in the open library.
        unsafe fn get<F: Copy>(library: *mut c_void, name: &CStr) -> Option<F> {
            const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
            // SAFETY: the library is open, and function pointers are as large as this one.
            unsafe {
                let symbol = libc::dlsym(library, name.as_ptr());
                (!symbol.is_null()).then(|| std::mem::transmute_copy(&symbol))
            }
        }
        // SAFETY: these are the types of curl.h.
        unsafe {
            let global_init: unsafe extern "C" fn(c_long) -> c_int =
                get(library, c"curl_global_init")?;
            const ALL: c_long = 3;
            if global_init(ALL) != 0 {
                return None;
            }
            Some(Curl {
                init: get(library, c"curl_easy_init")?,
                setopt: get(library, c"curl_easy_setopt")?,
                getinfo: get(library, c"curl_easy_getinfo")?,
                perform: get(library, c"curl_easy_perform")?,
                send: get(library, c"curl_easy_send")?,
                recv: get(library, c"curl_easy_recv")?,
                cleanup: get(library, c"curl_easy_cleanup")?,
                strerror: get(library, c"curl_easy_strerror")?,
            })
        }
    })
}

/// Two ends of a pipe: a byte in one of them wakes who waits at the other.
struct Pipe {
    from: c_int,
    to: c_int,
}

impl Pipe {
    fn new() -> io::Result<Self> {
        let mut ends = [0; 2];
        // SAFETY: there is room for two numbers.
        if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let [from, to] = ends;
        Ok(Self { from, to })
    }

    fn wake(&self) {
        // SAFETY: the pipe is open. If it is full, there is a byte in it already.
        unsafe { libc::write(self.to, [0_u8].as_ptr().cast(), 1) };
    }

    fn empty(&self) {
        let mut bytes = [0_u8; 64];
        // SAFETY: there is room for as many bytes.
        while unsafe { libc::read(self.from, bytes.as_mut_ptr().cast(), bytes.len()) } > 0 {}
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: both are open, and closed once.
        unsafe {
            libc::close(self.from);
            libc::close(self.to);
        }
    }
}

/// A connection. Its thread ends some time after this is dropped.
pub(crate) struct Line {
    shared: Arc<Shared>,
    /// None if the system has nothing left for a pipe or a thread.
    pipe: Option<Arc<Pipe>>,
}

impl Line {
    pub fn open(call: Call, key: u64, tell: Tell) -> Self {
        let shared = Shared::new(tell);
        let pipe = Pipe::new().map(Arc::new);
        let line = Self {
            shared: shared.clone(),
            pipe: pipe.as_ref().ok().cloned(),
        };
        let started = pipe.and_then(|pipe| {
            let shared = shared.clone();
            let thread = std::thread::Builder::new()
                .name("socket".to_owned())
                // Enough for everything that libcurl does.
                .stack_size(1 << 20);
            thread.spawn(move || match Connection::new(&call, &shared, pipe) {
                Ok(stream) => session::run(stream, &call, key, &shared, Times::USUAL),
                Err(news) => shared.answer(key, news),
            })
        });
        if let Err(error) = started {
            shared.answer(key, News::Failed(error.to_string()));
        }
        line
    }

    fn wake(&self) {
        if let Some(pipe) = &self.pipe {
            pipe.wake();
        }
    }

    pub fn receive(&self, key: u64) {
        let had_room = self.shared.state().has_room();
        self.shared.ask(key);
        if !had_room {
            self.wake();
        }
    }

    pub fn send(&self, key: u64, data: Data) {
        let mut state = self.shared.state();
        state.out.push_back((key, data));
        let is_first = state.out.len() == 1;
        drop(state);
        if is_first {
            self.wake();
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.shared.state().is_closing = true;
        self.wake();
    }
}

/// The connection of libcurl, on its thread.
struct Connection {
    curl: Curl,
    easy: Easy,
    socket: c_int,
    pipe: Arc<Pipe>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: it was made by libcurl, and nobody else has it.
        unsafe { (self.curl.cleanup)(self.easy) };
    }
}

unsafe extern "C" fn is_over(shared: *const Shared, _: i64, _: i64, _: i64, _: i64) -> c_int {
    // SAFETY: what was given with XFERINFODATA.
    unsafe { (*shared).state().is_closing.into() }
}

impl Connection {
    fn new(call: &Call, shared: &Shared, pipe: Arc<Pipe>) -> Result<Self, News> {
        let missing = || News::Impossible("This system has no libcurl".to_owned());
        let curl = curl().ok_or_else(missing)?;
        let Address {
            is_secure, host, ..
        } = Address::read(&call.url).map_err(|why| News::Impossible(why.to_owned()))?;
        let scheme = if is_secure { "https" } else { "http" };
        // There is no 0 in the host.
        let url = CString::new(format!("{scheme}://{host}/")).unwrap_or_default();
        // SAFETY: everything that is passed stays there until `perform` is over, and has the type that curl.h wants for the option.
        unsafe {
            let easy = (curl.init)();
            if easy.is_null() {
                return Err(missing());
            }
            let mut made = Self {
                curl,
                easy,
                socket: -1,
                pipe,
            };
            let set = curl.setopt;
            let on: c_long = 1;
            set(easy, URL, url.as_ptr());
            set(easy, NOSIGNAL, on);
            set(easy, PROTOCOLS, WEB);
            set(easy, HTTP_VERSION, VERSION_1_1);
            set(easy, HTTPPROXYTUNNEL, on);
            set(easy, CONNECT_ONLY, on);
            let limit = Times::USUAL.question.as_millis();
            set(easy, CONNECTTIMEOUT_MS, limit as c_long);
            let progress: unsafe extern "C" fn(*const Shared, i64, i64, i64, i64) -> c_int =
                is_over;
            set(easy, XFERINFOFUNCTION, progress);
            set(easy, XFERINFODATA, std::ptr::from_ref(shared));
            set(easy, NOPROGRESS, 0 as c_long);
            let code = (curl.perform)(easy);
            // `shared` is only lent.
            set(easy, NOPROGRESS, on);
            match code {
                0 => {}
                // No address for the proxy or the server, nobody there, too late.
                5..=7 | 28 => return Err(News::Offline),
                _ => {
                    let why = CStr::from_ptr((curl.strerror)(code)).to_string_lossy();
                    return Err(News::Failed(why.into_owned()));
                }
            }
            (curl.getinfo)(easy, ACTIVESOCKET, &raw mut made.socket);
            if made.socket < 0 {
                return Err(News::Offline);
            }
            Ok(made)
        }
    }

    fn done(code: c_int, count: usize) -> io::Result<usize> {
        match code {
            0 => Ok(count),
            AGAIN => Err(io::ErrorKind::WouldBlock.into()),
            _ => Err(io::ErrorKind::ConnectionReset.into()),
        }
    }
}

impl Stream for Connection {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let mut count = 0;
        let (at, size) = (into.as_mut_ptr().cast(), into.len());
        // SAFETY: there is room for so many bytes.
        let code = unsafe { (self.curl.recv)(self.easy, at, size, &raw mut count) };
        Self::done(code, count)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut count = 0;
        let (at, size) = (bytes.as_ptr().cast(), bytes.len());
        // SAFETY: there are so many bytes.
        let code = unsafe { (self.curl.send)(self.easy, at, size, &raw mut count) };
        Self::done(code, count)
    }

    fn wait(&mut self, reads: bool, writes: bool, limit: Duration) -> io::Result<()> {
        let mut events = 0;
        if reads {
            events |= libc::POLLIN;
        }
        if writes {
            events |= libc::POLLOUT;
        }
        let look = |fd, events| libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        // While nothing is wanted from the connection, its end isn't seen either: `poll` would say it again and again.
        let socket = if events == 0 { -1 } else { self.socket };
        let mut all = [look(self.pipe.from, libc::POLLIN), look(socket, events)];
        // Rounded up, so that it is over afterwards.
        let limit = limit.as_millis().min(1 << 30) as c_int + 1;
        // SAFETY: there are two of them.
        if unsafe { libc::poll(all.as_mut_ptr(), 2, limit) } < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        self.pipe.empty();
        Ok(())
    }
}
