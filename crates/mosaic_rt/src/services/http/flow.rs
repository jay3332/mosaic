//! Answers that come in parts. Each one is loaded on a thread of its own, which waits when the program is slower than the server.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{Call, Reply, Taker, system};
use crate::abi::Op;
use crate::ops::{self, Answer, Answered, Arrival, HttpProblem, Ticket};
use crate::runtime::with;

/// So much waits for the program. Nothing more is read then, and the server has to wait, too.
const ROOM: usize = 256 << 10;

/// By their numbers.
static FLOWS: Mutex<Option<HashMap<i32, Arc<Flow>>>> = Mutex::new(None);

fn flows<R>(f: impl FnOnce(&mut HashMap<i32, Arc<Flow>>) -> R) -> R {
    let mut flows = FLOWS.lock().unwrap_or_else(PoisonError::into_inner);
    f(flows.get_or_insert_with(HashMap::new))
}

/// One answer.
#[derive(Default)]
struct Flow {
    state: Mutex<State>,
    /// The program has taken something, or wants nothing more.
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// What has come, and the program hasn't asked for yet.
    part: Vec<u8>,
    /// Nothing more comes, and why.
    end: Option<Result<(), HttpProblem>>,
    waiting: Option<Waiting>,
    is_closed: bool,
    /// How many bytes of the body of the request have left.
    sent: u64,
    #[cfg(target_os = "android")]
    count: Option<Arc<dyn Fn() -> u64 + Send + Sync>>,
    /// Ends the loading at once.
    #[cfg(target_os = "android")]
    stop: Option<Box<dyn FnOnce() + Send>>,
}

/// The program waits for the head or for a part.
struct Waiting {
    ticket: Ticket,
    for_head: bool,
    limit: Option<Duration>,
    /// When the silence is too long.
    until: Option<Instant>,
}

impl Waiting {
    /// It isn't silent now.
    fn begin(&mut self) {
        self.until = self.limit.and_then(|time| Instant::now().checked_add(time));
    }
}

impl State {
    fn wait(&mut self, ticket: Ticket, for_head: bool, timeout: f64) {
        let mut waiting = Waiting {
            ticket,
            for_head,
            limit: Duration::try_from_secs_f64(timeout.max(0.0) / 1000.0).ok(),
            until: None,
        };
        waiting.begin();
        self.waiting = Some(waiting);
    }

    /// Gives the program what it waits for, if that is there.
    fn tell(&mut self) {
        let Some(waiting) = &self.waiting else {
            return;
        };
        // Until there is a head, nothing else can have come.
        let answer = if waiting.for_head {
            match self.end.take() {
                Some(Err(problem)) => Answer::Http(Err(problem)),
                Some(Ok(())) => {
                    let why = "There was no answer".to_owned();
                    Answer::Http(Err(HttpProblem::Failed(why)))
                }
                None => return,
            }
        } else if !self.part.is_empty() {
            Answer::HttpPart(Ok(std::mem::take(&mut self.part)))
        } else {
            match self.end.take() {
                Some(Ok(())) => {
                    self.end = Some(Ok(()));
                    Answer::HttpPart(Ok(Vec::new()))
                }
                Some(Err(problem)) => Answer::HttpPart(Err(problem)),
                None => return,
            }
        };
        self.give(answer);
    }

    fn give(&mut self, answer: Answer) {
        if let Some(waiting) = self.waiting.take() {
            ops::arrive(Arrival::Answer(waiting.ticket, answer));
        }
    }
}

impl Flow {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        let mut state = self.state();
        state.is_closed = true;
        state.waiting = None;
        state.part = Vec::new();
        #[cfg(target_os = "android")]
        if let Some(stop) = state.stop.take() {
            ops::work("http", stop);
        }
        drop(state);
        self.changed.notify_all();
    }

    fn load(&self, call: &Call) {
        let end = system::send(call, &mut &*self);
        let mut state = self.state();
        state.end = Some(end);
        state.tell();
    }
}

impl Taker for &Flow {
    fn head(&mut self, reply: Reply) {
        let mut state = self.state();
        if state.waiting.as_ref().is_some_and(|w| w.for_head) {
            state.give(Answer::Http(Ok(Answered::from(reply))));
        }
    }

    fn part(&mut self, bytes: &[u8]) -> bool {
        // Apple's systems give more at once than there is room for.
        for some in bytes.chunks(ROOM) {
            let mut state = self.state();
            while !state.part.is_empty() && state.part.len() + some.len() > ROOM && !state.is_closed
            {
                let waited = self.changed.wait(state);
                state = waited.unwrap_or_else(PoisonError::into_inner);
            }
            if state.is_closed {
                return false;
            }
            state.part.extend_from_slice(some);
            state.tell();
        }
        true
    }

    fn is_over(&mut self) -> bool {
        let mut state = self.state();
        let waiting = state.waiting.as_ref();
        let is_late = waiting
            .and_then(|waiting| Some((waiting.for_head, waiting.until?)))
            .filter(|(_, until)| Instant::now() >= *until);
        if let Some((for_head, _)) = is_late {
            let late = HttpProblem::Timeout;
            state.give(match for_head {
                true => Answer::Http(Err(late)),
                false => Answer::HttpPart(Err(late)),
            });
            state.is_closed = true;
        }
        state.is_closed
    }

    fn sent(&mut self, count: u64) {
        let mut state = self.state();
        if count > state.sent {
            state.sent = count;
            if let Some(waiting) = &mut state.waiting {
                waiting.begin();
            }
        }
    }

    #[cfg(target_os = "android")]
    fn on_count(&mut self, count: Arc<dyn Fn() -> u64 + Send + Sync>) {
        self.state().count = Some(count);
    }

    #[cfg(target_os = "android")]
    fn on_close(&mut self, stop: Box<dyn FnOnce() + Send>) {
        self.state().stop = Some(stop);
    }
}

fn start(line: i32, ticket: Ticket, call: Call) {
    let flow = Arc::new(Flow::default());
    flow.state().wait(ticket, true, call.timeout);
    if let Some(before) = flows(|flows| flows.insert(line, flow.clone())) {
        before.close();
    }
    ops::work("http", move || flow.load(&call));
}

fn ask(line: i32, ticket: Ticket, timeout: f64) {
    // Without the connection, nobody waits for the answer.
    let Some(flow) = flows(|flows| flows.get(&line).cloned()) else {
        return;
    };
    let mut state = flow.state();
    state.wait(ticket, false, timeout);
    state.tell();
    drop(state);
    flow.changed.notify_all();
}

pub(super) fn open(op: *mut Op, line: i32, call: Call) {
    start(line, with(|rt| rt.ops.add(op)), call);
}

pub(super) fn is_there(line: i32) -> bool {
    flows(|flows| flows.contains_key(&line))
}

pub(super) fn hear(op: *mut Op, line: i32, timeout: f64) {
    ask(line, with(|rt| rt.ops.add(op)), timeout);
}

pub(super) fn left(line: i32) -> i32 {
    let Some(flow) = flows(|flows| flows.get(&line).cloned()) else {
        return 0;
    };
    let state = flow.state();
    let sent = state.sent;
    #[cfg(target_os = "android")]
    let sent = {
        let count = state.count.clone();
        drop(state);
        count.map_or(0, |count| count()).max(sent)
    };
    i32::try_from(sent).unwrap_or(i32::MAX)
}

pub(super) fn close(line: i32) {
    if let Some(flow) = flows(|flows| flows.remove(&line)) {
        flow.close();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::*;

    /// With a type, because Apple's systems would wait for 512 bytes otherwise.
    const HEAD: &str = "HTTP/1.1 200 OK\r\nX-A: 1\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n";

    /// Reads the head of a request.
    fn asked(stream: &mut TcpStream) -> String {
        let (mut all, mut byte) = (Vec::new(), [0]);
        while !all.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            all.push(byte[0]);
        }
        String::from_utf8(all).unwrap()
    }

    struct Server(thread::JoinHandle<()>);

    impl Server {
        /// Waits until it is done, but not for ever: a request that never comes would keep all tests waiting.
        fn join(self) -> thread::Result<()> {
            let start = Instant::now();
            while !self.0.is_finished() {
                assert!(
                    start.elapsed().as_secs() < 20,
                    "the server still waits for a request, or for the end of the connection"
                );
                thread::sleep(Duration::from_millis(2));
            }
            self.0.join()
        }
    }

    /// Answers one request. Gives the address.
    fn server(answer: impl FnOnce(TcpStream) + Send + 'static) -> (String, Server) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/a", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let head = asked(&mut stream);
            assert!(head.contains(" /a HTTP/1.1\r\n"), "{head}");
            answer(stream);
        });
        (address, Server(thread))
    }

    fn write(stream: &mut TcpStream, text: &str) {
        stream.write_all(text.as_bytes()).unwrap();
        stream.flush().unwrap();
    }

    /// A program that asks for one answer. The tests of one file run at the same time, but these share what arrives.
    struct Asks {
        line: i32,
        ticket: Ticket,
        _alone: MutexGuard<'static, ()>,
    }

    impl Asks {
        fn new(address: &str, timeout: f64) -> Self {
            Self::with_body(address, timeout, Vec::new())
        }

        fn with_body(address: &str, timeout: f64, body: Vec<u8>) -> Self {
            let alone = ops::ALONE.lock().unwrap_or_else(PoisonError::into_inner);
            let line = super::super::mos_http_line();
            let call = Call {
                url: address.to_owned(),
                method: if body.is_empty() { "GET" } else { "POST" },
                headers: Vec::new(),
                body,
                timeout,
                redirects: false,
                most: 0,
                in_parts: true,
            };
            let ticket = 1_000_000 + 1000 * Ticket::from(line.unsigned_abs());
            start(line, ticket, call);
            Self {
                line,
                ticket,
                _alone: alone,
            }
        }

        fn answer(&self) -> Answer {
            let start = Instant::now();
            loop {
                for arrival in ops::arrivals() {
                    if let Arrival::Answer(ticket, answer) = arrival
                        && ticket == self.ticket
                    {
                        return answer;
                    }
                }
                assert!(start.elapsed().as_secs() < 20, "nothing arrives");
                thread::sleep(Duration::from_millis(2));
            }
        }

        fn head(&self) -> Result<Answered, HttpProblem> {
            match self.answer() {
                Answer::Http(answer) => answer,
                other => panic!("{other:?}"),
            }
        }

        fn next(&mut self, timeout: f64) -> Result<Vec<u8>, HttpProblem> {
            self.ticket += 1;
            ask(self.line, self.ticket, timeout);
            match self.answer() {
                Answer::HttpPart(part) => part,
                other => panic!("{other:?}"),
            }
        }

        /// As a text, up to so many bytes.
        fn text(&mut self, count: usize) -> String {
            let mut all = Vec::new();
            while all.len() < count {
                let part = self.next(10_000.0).unwrap();
                assert!(!part.is_empty(), "only {} bytes", all.len());
                all.extend(part);
            }
            String::from_utf8(all).unwrap()
        }
    }

    impl Drop for Asks {
        fn drop(&mut self) {
            close(self.line);
        }
    }

    /// The program gets the first part while the server waits before the second one.
    fn parts_come(head: String) {
        let (go, wait) = std::sync::mpsc::channel();
        let (address, server) = server(move |mut stream| {
            write(&mut stream, &head);
            write(&mut stream, "one");
            wait.recv().unwrap();
            write(&mut stream, "two");
            wait.recv().unwrap();
        });
        let mut asks = Asks::new(&address, 10_000.0);
        let head = asks.head().unwrap();
        assert_eq!((head.status, &*head.url), (200, &*address));
        assert!(head.headers.contains(&("x-a".to_owned(), "1".to_owned())));
        assert_eq!(asks.text(3), "one");
        go.send(()).unwrap();
        assert_eq!(asks.text(3), "two");
        go.send(()).unwrap();
        assert_eq!(asks.next(10_000.0), Ok(Vec::new()));
        assert_eq!(asks.next(10_000.0), Ok(Vec::new()));
        server.join().unwrap();
    }

    #[test]
    fn parts_come_before_the_end() {
        parts_come(HEAD.to_owned());
        // What the documentation of `http.parts` tells servers to send.
        for kind in [
            "text/event-stream",
            "application/json",
            "application/x-ndjson",
            "text/plain\r\nX-Content-Type-Options: nosniff",
        ] {
            parts_come(HEAD.replace("application/octet-stream", kind));
        }
    }

    /// Some systems keep the begin of such an answer until there is more, or its end. Nothing of it is lost.
    #[test]
    fn a_short_answer_without_a_type() {
        for kind in ["", "Content-Type: text/plain\r\n"] {
            let head = format!("HTTP/1.1 200 OK\r\n{kind}Connection: close\r\n\r\n");
            let (address, server) = server(move |mut stream| {
                write(&mut stream, &head);
                write(&mut stream, "one");
                thread::sleep(Duration::from_millis(100));
                write(&mut stream, "two");
            });
            let mut asks = Asks::new(&address, 10_000.0);
            assert_eq!(asks.head().unwrap().status, 200);
            assert_eq!(asks.text(6), "onetwo");
            assert_eq!(asks.next(10_000.0), Ok(Vec::new()));
            server.join().unwrap();
        }
    }

    /// Without this, the program would never know that something is missing.
    #[test]
    fn a_connection_that_breaks() {
        // macOS forgets what comes in the moment in which the connection breaks, so it breaks later.
        let (go, wait) = std::sync::mpsc::channel();
        let (address, server) = server(move |mut stream| {
            write(&mut stream, &HEAD.replace("X-A: 1", "Content-Length: 10"));
            write(&mut stream, "hello");
            wait.recv().unwrap();
        });
        let mut asks = Asks::new(&address, 10_000.0);
        assert!(asks.head().is_ok());
        assert_eq!(asks.text(5), "hello");
        go.send(()).unwrap();
        assert_eq!(asks.next(10_000.0), Err(HttpProblem::Offline));
        server.join().unwrap();
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        drop(asks);
        let asks = Asks::new(&format!("http://{}/", nobody.unwrap()), 10_000.0);
        assert_eq!(asks.head().unwrap_err(), HttpProblem::Offline);
    }

    /// Its length is the one of the body that the program has already.
    #[test]
    fn an_answer_without_a_body() {
        let (address, server) = server(|mut stream| {
            write(
                &mut stream,
                "HTTP/1.1 304 Not Modified\r\nContent-Length: 10\r\nConnection: close\r\n\r\n",
            );
        });
        let mut asks = Asks::new(&address, 10_000.0);
        assert_eq!(asks.head().unwrap().status, 304);
        assert_eq!(asks.next(10_000.0), Ok(Vec::new()));
        server.join().unwrap();
    }

    /// Waits until the other side has closed the connection.
    fn until_closed(mut stream: TcpStream) {
        let time = Some(Duration::from_secs(10));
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
    fn silence_has_an_end() {
        let (address, silent) = server(until_closed);
        let asks = Asks::new(&address, 200.0);
        assert_eq!(asks.head().unwrap_err(), HttpProblem::Timeout);
        silent.join().unwrap();
        drop(asks);
        // Each part may take that long.
        let (address, slow) = server(|mut stream| {
            write(&mut stream, HEAD);
            for _ in 0..4 {
                thread::sleep(Duration::from_millis(700));
                write(&mut stream, "a");
            }
            until_closed(stream);
        });
        let mut asks = Asks::new(&address, 2000.0);
        assert!(asks.head().is_ok());
        for _ in 0..4 {
            assert_eq!(asks.next(2000.0), Ok(b"a".to_vec()));
        }
        assert_eq!(asks.next(200.0), Err(HttpProblem::Timeout));
        slow.join().unwrap();
    }

    #[test]
    fn a_connection_is_closed_when_nobody_wants_it() {
        // Before the head, and while the program waits for a part. What is closed at once may never connect at all.
        let (came, comes) = std::sync::mpsc::channel();
        let (address, silent) = server(move |stream| {
            came.send(()).unwrap();
            until_closed(stream);
        });
        let asks = Asks::new(&address, 60_000.0);
        comes.recv_timeout(Duration::from_secs(20)).unwrap();
        drop(asks);
        silent.join().unwrap();
        let (address, server) = server(|mut stream| {
            write(&mut stream, HEAD);
            write(&mut stream, "a");
            until_closed(stream);
        });
        let mut asks = Asks::new(&address, 60_000.0);
        assert!(asks.head().is_ok());
        assert_eq!(asks.text(1), "a");
        asks.ticket += 1;
        ask(asks.line, asks.ticket, 60_000.0);
        assert!(is_there(asks.line));
        close(asks.line);
        assert!(!is_there(asks.line));
        server.join().unwrap();
        for arrival in ops::arrivals() {
            assert!(!matches!(arrival, Arrival::Answer(ticket, _) if ticket == asks.ticket));
        }
    }

    #[test]
    fn a_server_waits_for_a_slow_program() {
        const ALL: usize = 200 << 20;
        let (sent, count) = (Arc::new(Mutex::new(0)), 64 << 10);
        let by_server = sent.clone();
        let (address, server) = server(move |mut stream| {
            write(&mut stream, HEAD);
            let some = vec![b'x'; count];
            while *by_server.lock().unwrap() < ALL {
                // It is closed before the end.
                if stream.write_all(&some).is_err() {
                    return;
                }
                *by_server.lock().unwrap() += count;
            }
            panic!("all of it was taken");
        });
        let mut asks = Asks::new(&address, 10_000.0);
        assert!(asks.head().is_ok());
        thread::sleep(Duration::from_millis(1000));
        // The systems at both ends keep some, too.
        let before = *sent.lock().unwrap();
        assert!(before < 60 << 20, "{before}");
        for _ in 0..10 {
            let part = asks.next(10_000.0).unwrap();
            assert!(!part.is_empty() && part.len() <= ROOM, "{}", part.len());
        }
        drop(asks);
        server.join().unwrap();
    }

    #[test]
    fn more_at_once_than_there_is_room() {
        let alone = ops::ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let line = super::super::mos_http_line();
        let flow = Arc::new(Flow::default());
        flows(|flows| flows.insert(line, flow.clone()));
        let mut asks = Asks {
            line,
            ticket: 1_000_000 + 1000 * Ticket::from(line.unsigned_abs()),
            _alone: alone,
        };
        let all: Vec<u8> = (0..ROOM * 3 + 5).map(|at| (at % 251) as u8).collect();
        let give = |all: Vec<u8>| {
            let flow = flow.clone();
            thread::spawn(move || (&*flow).part(&all))
        };
        let system = give(all.clone());
        let mut got = Vec::new();
        while got.len() < all.len() {
            // There is only room for one of the three that are left, so the system waits.
            assert!(got.len() != ROOM || !system.is_finished());
            let part = asks.next(10_000.0).unwrap();
            assert!(!part.is_empty() && part.len() <= ROOM, "{}", part.len());
            got.extend(part);
        }
        assert!(got == all && system.join().unwrap());
        // Whoever waits for room is let go when nobody wants it.
        let system = give(all);
        drop(asks);
        assert!(!system.join().unwrap());
    }

    /// The server takes it slowly, and the program may be silent for less time than all of it takes.
    #[test]
    fn what_has_left() {
        const ALL: usize = 48 << 20;
        let (address, server) = server(|mut stream| {
            let mut some = vec![0; 1 << 20];
            for _ in 0..ALL >> 20 {
                stream.read_exact(&mut some).unwrap();
                thread::sleep(Duration::from_millis(40));
            }
            write(&mut stream, HEAD);
            write(&mut stream, "thanks");
        });
        let mut asks = Asks::with_body(&address, 1500.0, vec![b'x'; ALL]);
        let mut seen = vec![left(asks.line)];
        let head = loop {
            let arrivals = ops::arrivals().into_iter();
            let mut answers = arrivals.filter_map(|arrival| match arrival {
                Arrival::Answer(ticket, answer) if ticket == asks.ticket => Some(answer),
                _ => None,
            });
            if let Some(answer) = answers.next() {
                break answer;
            }
            if seen.last() != Some(&left(asks.line)) {
                seen.push(left(asks.line));
            }
            thread::sleep(Duration::from_millis(5));
        };
        assert!(
            matches!(&head, Answer::Http(Ok(head)) if head.status == 200),
            "{head:?}"
        );
        assert_eq!(asks.text(6), "thanks");
        assert_eq!(left(asks.line), ALL as i32);
        assert!(seen.is_sorted() && seen.len() > 5, "{seen:?}");
        server.join().unwrap();
        let line = asks.line;
        drop(asks);
        assert_eq!(left(line), 0);
    }

    #[test]
    fn packed_answers() {
        let (address, server) = server(|mut stream| {
            let head = "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nConnection: close\r\n\r\n";
            write(&mut stream, head);
            let packed = include_bytes!("../../../../mosaic_interp/tests/http/packed.gz");
            stream.write_all(packed).unwrap();
        });
        let mut asks = Asks::new(&address, 10_000.0);
        assert!(asks.head().is_ok());
        assert_eq!(asks.text(1_000_000), "x".repeat(1_000_000));
        assert_eq!(asks.next(10_000.0), Ok(Vec::new()));
        server.join().unwrap();
    }
}
