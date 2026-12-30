//! Answers that come in parts, as `curl` writes them. When nobody takes them, it waits, and so does the server.

use std::fs;
use std::io::Read;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_interp::platform::HttpFailure;

use super::http::{Call, Private, Reply, failure, not_started, read, start};

/// So much waits for the program at most.
const ROOM: usize = 256 << 10;

/// One answer that is under way.
pub(super) struct Flow {
    state: Mutex<State>,
    changed: Condvar,
    /// Where `curl` writes the heads.
    head: Private,
}

#[derive(Default)]
struct State {
    /// What has come, and nobody has taken yet.
    part: Vec<u8>,
    /// Nothing more comes, and why.
    end: Option<Result<(), HttpFailure>>,
    child: Option<std::process::Child>,
    is_closed: bool,
}

impl Flow {
    /// Sends something.
    pub fn open(call: Call) -> Result<Arc<Self>, HttpFailure> {
        let flow = Arc::new(Self {
            state: Mutex::default(),
            changed: Condvar::new(),
            head: Private::new(&[]).map_err(|why| not_started(&why))?,
        });
        let loading = flow.clone();
        thread::spawn(move || {
            let end = loading.load(&call);
            loading.state().end = Some(end);
            loading.changed.notify_all();
        });
        Ok(flow)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn load(&self, call: &Call) -> Result<(), HttpFailure> {
        let keep = |child| {
            let mut state = self.state();
            state.child = Some(child);
            if state.is_closed {
                state.stop();
            }
        };
        // The body of the request is needed until the end.
        let (output, told, _body) = start(call, &self.head, keep)?;
        if let Some(mut output) = output {
            let mut some = vec![0; 64 << 10];
            // An error is told by the code, too.
            while let Ok(count @ 1..) = output.read(&mut some) {
                if !self.take(&some[..count]) {
                    break;
                }
            }
        }
        let mut words = Vec::new();
        if let Some(mut told) = told {
            let _ = told.read_to_end(&mut words);
        }
        let child = self.state().child.take();
        let code = child.and_then(|mut child| child.wait().ok()?.code());
        match code {
            Some(0) => Ok(()),
            // The connection broke in the middle.
            Some(18 | 55 | 56 | 92) if self.reply().is_some() => Err(HttpFailure::Offline),
            code => Err(failure(code, &String::from_utf8_lossy(&words))),
        }
    }

    /// Waits for room. False when nobody wants anything any more.
    fn take(&self, some: &[u8]) -> bool {
        let mut state = self.state();
        while !state.is_closed && state.part.len() + some.len() > ROOM {
            let waited = self.changed.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
        if state.is_closed {
            return false;
        }
        state.part.extend_from_slice(some);
        self.changed.notify_all();
        true
    }

    /// What comes in front of the body, when all of that is there.
    fn reply(&self) -> Option<Reply> {
        let heads = fs::read(&self.head.0).ok()?;
        let heads = String::from_utf8_lossy(&heads).replace("\r\n", "\n");
        let reply = read(&heads[..heads.rfind("\n\n")? + 1]);
        // Before that, a server only says that it goes on.
        (reply.status >= 200).then_some(reply)
    }

    /// Looks again and again until something is there, for at most `timeout` ms. `nap` is for what tells nobody that it has changed.
    fn until<T>(
        &self,
        timeout: f64,
        nap: Duration,
        mut look: impl FnMut(&mut State) -> Option<Result<T, HttpFailure>>,
    ) -> Result<T, HttpFailure> {
        let timeout = Duration::try_from_secs_f64(timeout.max(0.0) / 1000.0).ok();
        let end = timeout.and_then(|time| Instant::now().checked_add(time));
        let mut state = self.state();
        loop {
            if state.is_closed {
                // Nobody waits for this.
                return Err(HttpFailure::Offline);
            }
            if let Some(found) = look(&mut state) {
                return found;
            }
            let left = end.map(|end| end.saturating_duration_since(Instant::now()));
            if left == Some(Duration::ZERO) {
                drop(state);
                self.close();
                return Err(HttpFailure::Timeout);
            }
            let waited = self
                .changed
                .wait_timeout(state, left.unwrap_or(nap).min(nap));
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Waits for what comes in front of the body.
    pub fn head(&self, timeout: f64) -> Result<Reply, HttpFailure> {
        self.until(timeout, Duration::from_millis(10), |state| {
            // Whether it has ended is asked first, because then all of the head is there.
            let end = state.end.clone();
            match (self.reply(), end) {
                (Some(reply), _) => Some(Ok(reply)),
                (None, Some(Err(why))) => Some(Err(why)),
                (None, Some(Ok(()))) => {
                    let why = "there was no answer".to_owned();
                    Some(Err(HttpFailure::Other(why)))
                }
                (None, None) => None,
            }
        })
    }

    /// Waits for the next bytes. There are none at the end.
    pub fn next(&self, timeout: f64) -> Result<Vec<u8>, HttpFailure> {
        self.until(timeout, Duration::from_secs(60), |state| {
            if !state.part.is_empty() {
                let part = std::mem::take(&mut state.part);
                self.changed.notify_all();
                return Some(Ok(part));
            }
            let end = state.end.clone()?;
            Some(end.map(|()| Vec::new()))
        })
    }

    /// Closes the connection. Whoever waits for something of it gets an error.
    pub fn close(&self) {
        let mut state = self.state();
        state.is_closed = true;
        state.stop();
        drop(state);
        self.changed.notify_all();
    }
}

impl State {
    fn stop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::channel;

    use super::*;

    const HEAD: &str = "HTTP/1.1 200 OK\r\nX-A: 1\r\nConnection: close\r\n\r\n";

    /// Asks a server that answers one request.
    fn ask(answer: impl FnOnce(TcpStream) + Send + 'static) -> (Arc<Flow>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut asked, mut byte) = (Vec::new(), [0]);
            while !asked.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                asked.push(byte[0]);
            }
            answer(stream);
        });
        (Flow::open(call(url)).unwrap(), thread)
    }

    fn call(url: String) -> Call {
        Call {
            method: "GET",
            url,
            headers: Vec::new(),
            body: Vec::new(),
            timeout: f64::INFINITY,
            redirects: false,
            most: 0,
        }
    }

    fn write(stream: &mut TcpStream, text: &str) {
        stream.write_all(text.as_bytes()).unwrap();
    }

    /// As a text, up to so many bytes.
    fn text(flow: &Flow, count: usize) -> String {
        let mut all = Vec::new();
        while all.len() < count {
            let part = flow.next(20_000.0).unwrap();
            assert!(!part.is_empty(), "only {} bytes", all.len());
            all.extend(part);
        }
        String::from_utf8(all).unwrap()
    }

    /// Waits until the other side has closed the connection.
    fn until_closed(mut stream: TcpStream) {
        let time = Some(Duration::from_secs(20));
        stream.set_read_timeout(time).unwrap();
        match stream.read(&mut [0]) {
            Ok(0) => {}
            Err(why)
                if matches!(
                    why.kind(),
                    ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                ) => {}
            other => panic!("it is still open: {other:?}"),
        }
    }

    #[test]
    fn parts_come_before_the_end() {
        let (go, wait) = channel();
        let (flow, server) = ask(move |mut stream| {
            write(&mut stream, "HTTP/1.1 103 Early Hints\r\nX-B: 1\r\n\r\n");
            write(&mut stream, HEAD);
            for part in ["one", "two"] {
                wait.recv().unwrap();
                write(&mut stream, part);
            }
            wait.recv().unwrap();
        });
        let head = flow.head(20_000.0).unwrap();
        assert_eq!(head.status, 200);
        assert!(head.headers.contains(&("x-a".to_owned(), "1".to_owned())));
        for part in ["one", "two"] {
            go.send(()).unwrap();
            assert_eq!(text(&flow, 3), part);
        }
        go.send(()).unwrap();
        assert_eq!(flow.next(20_000.0), Ok(Vec::new()));
        assert_eq!(flow.next(20_000.0), Ok(Vec::new()));
        server.join().unwrap();
    }

    #[test]
    fn a_connection_that_breaks() {
        let (flow, server) = ask(|mut stream| {
            write(
                &mut stream,
                "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhello",
            );
        });
        assert!(flow.head(20_000.0).is_ok());
        assert_eq!(text(&flow, 5), "hello");
        assert_eq!(flow.next(20_000.0), Err(HttpFailure::Offline));
        server.join().unwrap();
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let flow = Flow::open(call(format!("http://{}", nobody.unwrap()))).unwrap();
        assert_eq!(flow.head(20_000.0), Err(HttpFailure::Offline));
    }

    #[test]
    fn silence_has_an_end() {
        let (flow, server) = ask(until_closed);
        assert_eq!(flow.head(200.0), Err(HttpFailure::Timeout));
        server.join().unwrap();
        let (flow, server) = ask(|mut stream| {
            write(&mut stream, HEAD);
            until_closed(stream);
        });
        assert!(flow.head(20_000.0).is_ok());
        assert_eq!(flow.next(200.0), Err(HttpFailure::Timeout));
        server.join().unwrap();
    }

    #[test]
    fn a_connection_is_closed_when_nobody_wants_it() {
        let (flow, server) = ask(|mut stream| {
            write(&mut stream, HEAD);
            write(&mut stream, "a");
            until_closed(stream);
        });
        assert!(flow.head(20_000.0).is_ok());
        assert_eq!(text(&flow, 1), "a");
        let waits = flow.clone();
        let waits = thread::spawn(move || waits.next(20_000.0));
        flow.close();
        server.join().unwrap();
        assert!(waits.join().unwrap().is_err());
    }

    #[test]
    fn a_server_waits_for_a_slow_program() {
        const ALL: usize = 200 << 20;
        let (flow, server) = ask(|mut stream| {
            write(&mut stream, HEAD);
            let some = vec![b'x'; 64 << 10];
            let mut sent = 0;
            // It is closed before the end.
            while stream.write_all(&some).is_ok() {
                sent += some.len();
                assert!(sent < ALL, "all of it was taken");
            }
        });
        assert!(flow.head(20_000.0).is_ok());
        thread::sleep(Duration::from_millis(1000));
        for _ in 0..10 {
            let part = flow.next(20_000.0).unwrap();
            assert!(!part.is_empty() && part.len() <= ROOM, "{}", part.len());
        }
        flow.close();
        server.join().unwrap();
    }
}
