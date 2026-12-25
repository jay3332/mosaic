//! Messages over HTTP, for agents that can't start a program themselves, or several that share one server.
//!
//! The protocol needs very little of HTTP: one address that takes a message with `POST` and gives the answer. What is more work is not to
//! trust anybody. Only this computer is listened to, but everybody on it can send requests, and every page in a browser, too. So the
//! address ends with a [`Key`], which only those know who were told. And a request has to name this computer (`Host`), which one from a
//! page that has made its own name lead here doesn't, and it can't come from a page (`Origin`).

use std::fmt;
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::base64;
use mosaic_base::json::Json;

use crate::LONGEST;
use crate::project::Project;
use crate::protocol::{
    self, Era, MODERN, Message, Problem, Request, acknowledged, answer, refusal,
};
use crate::server::{Job, Step, start_worker, step};

/// How many clients can be connected.
const CLIENTS: usize = 64;
/// How long the lines before a message can be together.
const HEAD: usize = 16 << 10;
/// How long a client can take to send a request after its first byte, and to take an answer.
const SLOW: Duration = Duration::from_secs(20);
/// How long a connection stays open without a request.
const IDLE: Duration = Duration::from_secs(120);
/// How often it is looked whether a client is still there while a tool works for it.
const LOOK: Duration = Duration::from_millis(200);
/// How often a client that waits for changes gets a sign of life.
const ALIVE: Duration = Duration::from_secs(15);

/// The word in the address of a server, `http://127.0.0.1:8000/<key>`. Who doesn't know it learns nothing and can do nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// One that nobody can guess: 128 bits from the system.
    pub fn random() -> io::Result<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    /// One that somebody has chosen, of letters, digits, `-` and `_`. Everything else could mean something in an address.
    pub fn new(word: &str) -> Option<Self> {
        let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        (!word.is_empty() && word.bytes().all(is_plain)).then(|| Self(word.to_owned()))
    }

    /// Whether a path is `/` and this word. How long that takes doesn't tell how much of it is right.
    fn opens(&self, path: &str) -> bool {
        let given = path.strip_prefix('/').unwrap_or_default();
        let pairs = given.bytes().zip(self.0.bytes());
        let different = pairs.fold(0, |all, (a, b)| black_box(all | (a ^ b)));
        given.len() == self.0.len() && different == 0
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Serves everybody who knows the key, for as long as the program runs. The listener has to be one of this computer alone.
pub fn serve(listener: &TcpListener, key: &Key, project: Project) -> io::Result<()> {
    let address = listener.local_addr()?;
    if !address.ip().is_loopback() {
        let message = "only programs on this computer may connect";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, message));
    }
    let count = AtomicUsize::new(0);
    thread::scope(|scope| {
        let jobs = start_worker(scope, project)?;
        loop {
            let stream = match listener.accept() {
                Ok((stream, _)) => stream,
                // Somebody has changed their mind, or there are too many open files.
                Err(_) => {
                    thread::sleep(Duration::from_millis(20));
                    continue;
                }
            };
            let mut client = Client {
                stream,
                start: Vec::new(),
                address,
                key,
            };
            if count.fetch_add(1, Ordering::Relaxed) >= CLIENTS {
                count.fetch_sub(1, Ordering::Relaxed);
                let _ = client.stream.set_write_timeout(Some(LOOK));
                let _ = client.refuse(503, "too many clients are connected");
                continue;
            }
            let (jobs, count) = (jobs.clone(), &count);
            let started = thread::Builder::new().spawn_scoped(scope, move || {
                // When it fails the client is gone, and there is nobody to tell.
                let _ = client.serve(&jobs);
                count.fetch_sub(1, Ordering::Relaxed);
            });
            if started.is_err() {
                count.fetch_sub(1, Ordering::Relaxed);
            }
        }
    })
}

/// A connection.
struct Client<'a> {
    stream: TcpStream,
    /// What was read of the next request already.
    start: Vec<u8>,
    /// Where this server is.
    address: SocketAddr,
    key: &'a Key,
}

/// What comes before a message.
#[derive(Default, Debug)]
struct Head {
    method: String,
    path: String,
    /// Names in small letters.
    fields: Vec<(String, String)>,
    /// Whether another request can follow on the same connection.
    stays: bool,
}

/// Why a request isn't even looked at: the status, and the reason for people.
type Refusal = (u16, &'static str);

impl Head {
    /// Reads the lines, without the empty one at the end.
    fn read(text: &[u8]) -> Result<Self, Refusal> {
        const BROKEN: Refusal = (400, "this isn't HTTP/1.1");
        let text = std::str::from_utf8(text).map_err(|_| BROKEN)?;
        let mut lines = text.split("\r\n");
        let first: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
        let [method, target, version] = first[..] else {
            return Err(BROKEN);
        };
        if !["HTTP/1.1", "HTTP/1.0"].contains(&version) {
            return Err(BROKEN);
        }
        let mut head = Self {
            method: method.into(),
            path: target.split('?').next().unwrap_or_default().into(),
            fields: Vec::new(),
            stays: version == "HTTP/1.1",
        };
        for line in lines {
            let (name, value) = line.split_once(':').ok_or(BROKEN)?;
            let is_name =
                |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte);
            if name.is_empty() || !name.bytes().all(is_name) || value.contains(['\r', '\n', '\0']) {
                return Err(BROKEN);
            }
            head.fields
                .push((name.to_ascii_lowercase(), value.trim().into()));
        }
        if let Some(connection) = head.get("connection")? {
            head.stays &= !connection.to_ascii_lowercase().contains("close");
        }
        Ok(head)
    }

    /// A field that can be there once. If two programs that read a request take different ones, somebody can deceive one of them.
    fn get(&self, name: &str) -> Result<Option<&str>, Refusal> {
        let mut all = self.fields.iter().filter(|(known, _)| known == name);
        let value = all.next().map(|(_, value)| value.as_str());
        match all.next() {
            Some(_) => Err((400, "a header is there twice")),
            None => Ok(value),
        }
    }

    /// Checks everything that can be known without the message, and gives its length.
    fn check(&self, address: SocketAddr, key: &Key) -> Result<usize, Refusal> {
        if !key.opens(&self.path) {
            return Err((
                404,
                "messages go to the address that `mosaic mcp` has printed",
            ));
        }
        let host = self.get("host")?.ok_or((400, "`Host` is missing"))?;
        if !is_here(host) {
            return Err((403, "`Host` has to be this computer"));
        }
        if let Some(origin) = self.get("origin")? {
            let host = origin.strip_prefix("http://").unwrap_or_default();
            let port = format!(":{}", address.port());
            if !is_here(host) || !host.ends_with(&port) {
                return Err((403, "pages in a browser can't use this server"));
            }
        }
        if self.method != "POST" {
            return Err((405, "messages come with `POST`"));
        }
        let kind = self.get("content-type")?.unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or_default().trim();
        if !kind.eq_ignore_ascii_case("application/json") {
            return Err((415, "`Content-Type` has to be `application/json`"));
        }
        if self.get("transfer-encoding")?.is_some() {
            return Err((411, "send `Content-Length` instead of `Transfer-Encoding`"));
        }
        let length = self.get("content-length")?;
        let length = length.ok_or((411, "`Content-Length` is missing"))?;
        if length.is_empty() || !length.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err((400, "`Content-Length` has to be a number"));
        }
        // A number that is too large even to be read is too long, too.
        match length.parse() {
            Ok(length) if length <= LONGEST => Ok(length),
            _ => Err((413, "the message is too long")),
        }
    }
}

/// Whether this is a name of this computer, with a port or without.
fn is_here(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    name.eq_ignore_ascii_case("localhost") || ["127.0.0.1", "[::1]"].contains(&name)
}

impl Client<'_> {
    /// Answers one request after the other until the client is done.
    fn serve(&mut self, jobs: &SyncSender<Job<'_>>) -> io::Result<()> {
        self.stream.set_nodelay(true)?;
        self.stream.set_write_timeout(Some(SLOW))?;
        loop {
            let head = match self.head()? {
                Some(Ok(head)) => head,
                Some(Err((status, reason))) => return self.refuse(status, reason),
                None => return Ok(()),
            };
            let length = match head.check(self.address, self.key) {
                Ok(length) => length,
                Err((status, reason)) => return self.refuse(status, reason),
            };
            if head.get("expect").is_ok_and(|expect| expect.is_some()) {
                self.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            }
            let until = Instant::now() + SLOW;
            while self.start.len() < length {
                if !self.fill(until)? {
                    return Ok(());
                }
            }
            let rest = self.start.split_off(length);
            let message = std::mem::replace(&mut self.start, rest);
            if !self.message(&head, &message, jobs)? || !head.stays {
                return Ok(());
            }
        }
    }

    /// Reads up to the empty line. Gives nothing if the client is done.
    fn head(&mut self) -> io::Result<Option<Result<Head, Refusal>>> {
        let mut until = Instant::now() + if self.start.is_empty() { IDLE } else { SLOW };
        loop {
            // Some clients end a message with an empty line that doesn't belong to it.
            while self.start.starts_with(b"\r\n") {
                self.start.drain(..2);
            }
            if let Some(end) = self.start.windows(4).position(|part| part == b"\r\n\r\n") {
                let rest = self.start.split_off(end + 4);
                let head = std::mem::replace(&mut self.start, rest);
                return Ok(Some(Head::read(&head[..end])));
            }
            if self.start.len() > HEAD {
                return Ok(Some(Err((431, "the headers are too long"))));
            }
            let is_first = self.start.is_empty();
            if !self.fill(until)? {
                return Ok(None);
            }
            if is_first {
                until = Instant::now() + SLOW;
            }
        }
    }

    /// Reads what there is. Gives whether there was anything before the client closed the connection.
    fn fill(&mut self, until: Instant) -> io::Result<bool> {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut part = [0; 8 << 10];
        match self.stream.read(&mut part) {
            Ok(0) => Ok(false),
            Ok(count) => {
                self.start.extend_from_slice(&part[..count]);
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// Does what a message says. Gives whether the connection can still be used.
    fn message(
        &mut self,
        head: &Head,
        text: &[u8],
        jobs: &SyncSender<Job<'_>>,
    ) -> io::Result<bool> {
        let request = match protocol::read(text) {
            Ok(Message::Request(request)) => request,
            Ok(_) => return self.respond(202, None, head.stays),
            Err((id, problem)) => {
                return self.respond(400, Some(refusal(&id, &problem)), head.stays);
            }
        };
        let id = &request.id;
        let era = match check(head, &request) {
            Ok(era) => era,
            Err(problem) => return self.respond(400, Some(refusal(id, &problem)), head.stays),
        };
        let call = match step(&request, era) {
            Step::Done(Ok(result)) => {
                return self.respond(200, Some(answer(id, era, result)), head.stays);
            }
            Step::Done(Err(problem)) => {
                let is_unknown = era == Era::Modern && problem.code == Problem::NO_METHOD;
                let status = if is_unknown { 404 } else { 200 };
                return self.respond(status, Some(refusal(id, &problem)), head.stays);
            }
            Step::Listen => return self.keep_quiet(id),
            Step::Call(call) => call,
        };
        let (done, result) = mpsc::sync_channel(1);
        let is_wanted = Arc::new(AtomicBool::new(true));
        let job = Job {
            id: id.to_string(),
            call,
            is_wanted: Box::new({
                let is_wanted = is_wanted.clone();
                move || is_wanted.load(Ordering::Relaxed)
            }),
            done: Box::new(move |result| {
                // Nobody may be there any more.
                let _ = done.send(result);
            }),
        };
        let _ = jobs.send(job);
        loop {
            match result.recv_timeout(LOOK) {
                Ok(result) => return self.respond(200, Some(answer(id, era, result)), head.stays),
                Err(RecvTimeoutError::Timeout) if self.is_gone() => {
                    is_wanted.store(false, Ordering::Relaxed);
                    return Ok(false);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    let problem = Problem::new(Problem::INTERNAL, "mosaic itself is broken");
                    return self.respond(500, Some(refusal(id, &problem)), false);
                }
            }
        }
    }

    /// Whether the client has closed the connection.
    fn is_gone(&self) -> bool {
        let look = || {
            self.stream.set_nonblocking(true)?;
            let seen = self.stream.peek(&mut [0]);
            self.stream.set_nonblocking(false)?;
            seen
        };
        match look() {
            Ok(count) => count == 0,
            Err(error) => error.kind() != io::ErrorKind::WouldBlock,
        }
    }

    /// Holds the connection of a client that waits for changes until it goes.
    fn keep_quiet(&mut self, id: &Json) -> io::Result<bool> {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
                    X-Accel-Buffering: no\r\nConnection: close\r\n\r\n";
        write!(self.stream, "{head}data: {}\n\n", acknowledged(id))?;
        let mut last = Instant::now();
        while !self.is_gone() {
            thread::sleep(LOOK);
            if last.elapsed() > ALIVE {
                self.stream.write_all(b":\n\n")?;
                last = Instant::now();
            }
        }
        Ok(false)
    }

    /// Writes an answer. Gives whether the connection can still be used.
    fn respond(&mut self, status: u16, body: Option<Json>, stays: bool) -> io::Result<bool> {
        let reason = match status {
            200 => "OK",
            202 => "Accepted",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            411 => "Length Required",
            413 => "Content Too Large",
            415 => "Unsupported Media Type",
            431 => "Request Header Fields Too Large",
            503 => "Service Unavailable",
            _ => "Internal Server Error",
        };
        let mut out = format!("HTTP/1.1 {status} {reason}\r\nCache-Control: no-store\r\n");
        if status == 405 {
            out.push_str("Allow: POST\r\n");
        }
        if !stays {
            out.push_str("Connection: close\r\n");
        }
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        if !body.is_empty() {
            out.push_str("Content-Type: application/json\r\nX-Content-Type-Options: nosniff\r\n");
        }
        out.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        self.stream.write_all(out.as_bytes())?;
        Ok(stays)
    }

    /// Says why a request isn't looked at, and closes the connection: where the next one would begin isn't known.
    fn refuse(&mut self, status: u16, reason: &str) -> io::Result<()> {
        let problem = Problem::new(Problem::NOT_A_REQUEST, reason);
        self.respond(status, Some(refusal(&Json::Null, &problem)), false)?;
        // Closing with something unread would take the answer away from a client that still sends.
        self.stream.shutdown(Shutdown::Write)?;
        let until = Instant::now() + Duration::from_secs(1);
        while self.fill(until)? {
            self.start.clear();
        }
        Ok(())
    }
}

/// Checks that the headers say the same as the message, and finds out how the client speaks. What is between a client and a server may
/// look at the headers alone, so they can't be allowed to differ.
fn check(head: &Head, request: &Request) -> Result<Era, Problem> {
    let get = |name: &str| {
        let value = head.get(name);
        value.map_err(|(_, reason)| Problem::new(Problem::HEADERS, format!("{reason}: `{name}`")))
    };
    let version = get("mcp-protocol-version")?;
    if request.version().is_none() && version != Some(MODERN) {
        return Ok(Era::Legacy);
    }
    let differs = |name: &str| {
        let message =
            format!("Header mismatch: `{name}` has to be there, and the same as in the message");
        Problem::new(Problem::HEADERS, message)
    };
    if request.version().is_some() && version != request.version() {
        return Err(differs("MCP-Protocol-Version"));
    }
    request.check_meta()?;
    if get("mcp-method")? != Some(&request.method) {
        return Err(differs("Mcp-Method"));
    }
    let name = match request.method.as_str() {
        "tools/call" | "prompts/get" => "name",
        "resources/read" => "uri",
        _ => return Ok(Era::Modern),
    };
    // Without a text in the message there is nothing to compare, and the request is refused for that.
    if let Some(expected) = request.params.get(name).and_then(Json::as_str) {
        let given = get("mcp-name")?.map(decoded);
        if given.as_deref() != Some(expected.as_bytes()) {
            return Err(differs("Mcp-Name"));
        }
    }
    Ok(Era::Modern)
}

/// The value of a header, which is in Base64 if it isn't made of plain letters: `=?base64?…?=`.
fn decoded(value: &str) -> Vec<u8> {
    let inside = value
        .strip_prefix("=?base64?")
        .and_then(|rest| rest.strip_suffix("?="));
    inside
        .and_then(base64::decode)
        .unwrap_or_else(|| value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_this_computer() {
        for here in [
            "localhost",
            "LOCALHOST:80",
            "127.0.0.1:1",
            "[::1]",
            "[::1]:8000",
        ] {
            assert!(is_here(here), "{here}");
        }
        for other in [
            "",
            ":80",
            "example.com",
            "localhost.example.com:80",
            "127.0.0.1.example.com",
            "127.0.0.2",
            "localhost:80:80",
            "localhost:x",
            "user@localhost",
            "0.0.0.0:80",
        ] {
            assert!(!is_here(other), "{other}");
        }
    }

    #[test]
    fn keys() {
        let key = Key::new("a-Word_1").unwrap();
        assert!(key.opens("/a-Word_1"));
        for path in [
            "",
            "/",
            "a-Word_1",
            "//a-Word_1",
            "/a-Word_1/",
            "/a-Word_",
            "/a-Word_12",
            "/a-word_1",
            "/a-Word%5F1",
        ] {
            assert!(!key.opens(path), "{path}");
        }
        for word in ["", "a b", "a/b", "..", "a?b", "a%20", "ü", "a\n"] {
            assert!(Key::new(word).is_none(), "{word}");
        }
        let (one, other) = (Key::random().unwrap(), Key::random().unwrap());
        assert!(one != other);
        assert_eq!(Key::new(&one.to_string()).map(|key| key.0.len()), Some(32));
    }

    #[test]
    fn heads() {
        let head = Head::read(b"POST /key?a HTTP/1.1\r\nHost: a\r\nX-A:  b c \r\nx-a: d").unwrap();
        assert_eq!((head.method.as_str(), head.path.as_str()), ("POST", "/key"));
        assert_eq!(head.get("host"), Ok(Some("a")));
        assert_eq!(head.get("nothing"), Ok(None));
        assert!(head.get("x-a").is_err() && head.stays);
        for broken in [
            "",
            "POST /key",
            "POST /key HTTP/2",
            "POST  /key HTTP/1.1",
            "POST /key HTTP/1.1\r\nno colon",
            "POST /key HTTP/1.1\r\nHost : a",
            "POST /key HTTP/1.1\r\nA: b\r\n folded: c",
            "POST /key HTTP/1.1\r\nA: b\nC: d",
        ] {
            assert!(Head::read(broken.as_bytes()).is_err(), "{broken}");
        }
    }

    #[test]
    fn values_in_base64() {
        assert_eq!(decoded("=?base64?w7xiZXI=?="), "über".as_bytes());
        assert_eq!(decoded("=?base64??="), b"");
        assert_eq!(decoded("=?base64?*?="), b"=?base64?*?=");
        assert_eq!(decoded("plain"), b"plain");
    }
}
