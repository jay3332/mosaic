//! HTTP with the `curl` program, which every system comes with: Windows and macOS always, Linux nearly always. It knows the proxies and
//! certificates of the machine.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mosaic_interp::platform::HttpFailure;

/// Written behind everything else on the error output of `curl`, with the address that has answered.
const MARK: &str = "mosaic-url:";
/// The same with how many bytes of the body were sent.
pub(super) const MARK_SENT: &str = "mosaic-sent:";

/// What is sent.
#[derive(Clone, Debug)]
pub(super) struct Call {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// ms until the last byte. For an answer in parts, others count the time, and this is infinite.
    pub timeout: f64,
    /// Whether an answer that leads elsewhere is followed.
    pub redirects: bool,
    /// How many bytes of the answer are wanted, after it was unpacked. The rest isn't loaded.
    pub most: usize,
    /// Whether the error output says how much of the body has left: parts of the whole in percent, each behind `\r`, and the number at the end.
    pub counts: bool,
}

/// What comes back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address that has answered, without what stood behind its `#`, which was never sent.
    pub url: String,
    /// How long all of it was under way.
    pub took: Duration,
}

/// A call that is under way, which can be given up. It has the files that `curl` needs, and they are gone when it is.
#[derive(Clone, Debug, Default)]
pub(super) struct UnderWay(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    is_over: bool,
    child: Option<Child>,
    files: Vec<Private>,
}

impl UnderWay {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nobody waits for it any more. Afterwards, nothing of it is left on the disk: the program may end right after this, without waiting for
    /// other threads.
    pub fn give_up(&self) {
        let mut state = self.state();
        state.is_over = true;
        if let Some(mut child) = state.child.take() {
            let _ = child.kill();
            // On Windows, its files can't be removed before it is gone.
            let _ = child.wait();
        }
        state.files.clear();
    }

    /// Makes a file for `curl`.
    pub fn file(&self, content: &[u8]) -> io::Result<PathBuf> {
        let mut state = self.state();
        if state.is_over {
            return Err(io::Error::other("nobody waits for this any more"));
        }
        let (file, mut open) = Private::new()?;
        let path = file.0.clone();
        state.files.push(file);
        drop(state);
        open.write_all(content)?;
        Ok(path)
    }

    fn keep(&self, child: Child) {
        self.state().child = Some(child);
        if self.state().is_over {
            self.give_up();
        }
    }

    /// Where its files are.
    #[cfg(test)]
    pub fn files(&self) -> Vec<PathBuf> {
        self.state()
            .files
            .iter()
            .map(|file| file.0.clone())
            .collect()
    }

    /// The code of `curl`, which has closed its outputs. None if it was given up.
    pub fn code(&self) -> io::Result<Option<i32>> {
        let child = self.state().child.take();
        child.map_or(Ok(None), |mut child| Ok(child.wait()?.code()))
    }
}

/// Whether a text can be a part of the head of a request. Otherwise it could add others.
fn is_one_line(text: &str) -> bool {
    !text.contains(['\r', '\n', '\0'])
}

impl Call {
    pub fn has(&self, name: &str) -> bool {
        self.headers.iter().any(|h| h.0.eq_ignore_ascii_case(name))
    }

    /// What is wrong with it, if something is.
    fn problem(&self) -> Option<&'static str> {
        let scheme = self.url.split_once("://").map_or("", |(scheme, _)| scheme);
        let web = ["http", "https"];
        if !web.iter().any(|web| scheme.eq_ignore_ascii_case(web)) || !is_one_line(&self.url) {
            return Some("The address must begin with http:// or https://");
        }
        let is_token = |c: char| c.is_ascii_graphic() && !"()<>@,;:\\\"/[]?={}".contains(c);
        let is_good = |(name, value): &(String, String)| {
            !name.is_empty() && name.chars().all(is_token) && is_one_line(value)
        };
        if !self.headers.iter().all(is_good) {
            return Some("A header has a character that isn't possible there");
        }
        None
    }

    /// The options for `curl`. It reads them from its input, because everybody on this computer can see the arguments of a program.
    fn options(&self, head: &Path, body: Option<&Path>) -> String {
        let mut out =
            String::from("show-error\nno-buffer\ncompressed\ngloboff\nsuppress-connect-headers\n");
        out.push_str(match self.counts {
            true => "progress-bar\n",
            false => "silent\n",
        });
        if self.redirects {
            out.push_str("location\nmax-redirs = 20\n");
        }
        let mut option = |name: &str, value: &str| {
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("{name} = \"{value}\"\n"));
        };
        option("url", &self.url);
        option("proto", "=http,https");
        option("proto-redir", "=http,https");
        // Not in front of the body: what a server sends as headers behind it would be a part of it.
        option("dump-header", &head.display().to_string());
        let sent = match self.counts {
            true => format!("{MARK_SENT}%{{size_upload}}\\n"),
            false => String::new(),
        };
        option(
            "write-out",
            &format!("%{{stderr}}{MARK}%{{url_effective}}\\n{sent}"),
        );
        if self.timeout.is_finite() {
            let seconds = self.timeout.clamp(1.0, 1e9) / 1000.0;
            option("max-time", &format!("{seconds:.3}"));
        }
        match body {
            Some(body) => option("data-binary", &format!("@{}", body.display())),
            None if self.method == "POST" => option("data-binary", ""),
            None => {}
        }
        // What it adds by itself is about forms.
        for name in ["Content-Type", "Expect"] {
            if !self.has(name) {
                option("header", &format!("{name}:"));
            }
        }
        for (name, value) in &self.headers {
            // A header without a value ends with `;` there.
            match value.is_empty() {
                true => option("header", &format!("{name};")),
                false => option("header", &format!("{name}: {value}")),
            }
        }
        match (self.method, body.is_some()) {
            ("HEAD", _) => out.push_str("head\n"),
            // With `request`, a POST would also be sent to where the answer leads, where everybody else sends a GET.
            ("GET", false) | ("POST", _) => {}
            (method, _) => option("request", method),
        }
        out
    }
}

/// A file that nobody else can read, and which is gone afterwards.
#[derive(Debug)]
struct Private(PathBuf);

impl Private {
    fn new() -> io::Result<(Self, File)> {
        use std::hash::BuildHasher;
        let secret = std::hash::RandomState::new().hash_one(std::process::id());
        let path = std::env::temp_dir().join(format!("mosaic-{secret:016x}"));
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path)?;
        Ok((Self(path), file))
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Sends it, and waits for all of the answer.
pub(super) fn send(call: &Call, under_way: &UnderWay) -> Result<Reply, HttpFailure> {
    let start = Instant::now();
    let Done {
        head,
        body,
        told,
        code,
    } = run(call, under_way)?;
    // Otherwise, nobody wanted the rest.
    if code != Some(0) && body.len() < call.most {
        return Err(failure(code, &told));
    }
    let url = told.lines().find_map(|line| line.strip_prefix(MARK));
    let url = url.unwrap_or(&call.url);
    let mut reply = read(&head);
    reply.body = body;
    reply.took = start.elapsed();
    reply.url = url.split('#').next().unwrap_or_default().to_owned();
    Ok(reply)
}

/// Why there is no `curl`.
pub(super) fn not_started(why: &io::Error) -> HttpFailure {
    HttpFailure::Other(match why.kind() {
        io::ErrorKind::NotFound => {
            "requests need the program `curl`, which isn't installed".to_owned()
        }
        _ => format!("`curl` can't be started: {why}"),
    })
}

/// What a code of `curl` means, which isn't 0, with what it has said.
pub(super) fn failure(code: Option<i32>, told: &str) -> HttpFailure {
    match code {
        // No address for the proxy or the server, or nobody there.
        Some(5..=7) => HttpFailure::Offline,
        Some(28) => HttpFailure::Timeout,
        _ => HttpFailure::Other(reason(told)),
    }
}

/// `curl: (35) Something` as `Something`.
fn reason(told: &str) -> String {
    let mut lines = told.lines().filter(|line| !line.starts_with(MARK));
    // The bar of an upload can stand in front of it.
    let said = lines.clone().find(|line| line.starts_with("curl: "));
    let line = said.or_else(|| lines.next());
    let line = line.unwrap_or("the request failed").trim();
    let line = line.strip_prefix("curl: ").unwrap_or(line);
    match line
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(") "))
    {
        Some((number, rest)) if number.bytes().all(|b| b.is_ascii_digit()) => rest.to_owned(),
        _ => line.to_owned(),
    }
}

/// What `curl` leaves behind.
struct Done {
    /// The heads of all answers.
    head: String,
    body: Vec<u8>,
    /// Its error output.
    told: String,
    code: Option<i32>,
}

/// Starts `curl`, which writes the heads of the answers into the file `head`. Gives its outputs.
pub(super) fn start(
    call: &Call,
    head: &Path,
    under_way: &UnderWay,
) -> Result<(Option<ChildStdout>, Option<ChildStderr>), HttpFailure> {
    if let Some(problem) = call.problem() {
        return Err(HttpFailure::Other(problem.to_owned()));
    }
    let begin = || -> io::Result<_> {
        let body = match &call.body[..] {
            [] => None,
            content => Some(under_way.file(content)?),
        };
        let child = Command::new("curl")
            // Not what the person has set for typing it: this has to come first.
            .args(["--disable", "--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        Ok((child, body))
    };
    let (mut child, body) = begin().map_err(|why| not_started(&why))?;
    let (input, output, told) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    under_way.keep(child);
    if let Some(mut input) = input {
        // If it is gone, its other outputs say why.
        let options = call.options(head, body.as_deref());
        let _ = input.write_all(options.as_bytes());
    }
    Ok((output, told))
}

fn run(call: &Call, under_way: &UnderWay) -> Result<Done, HttpFailure> {
    let head = under_way.file(&[]).map_err(|why| not_started(&why))?;
    let (output, told) = start(call, &head, under_way)?;
    let wait = || -> io::Result<Done> {
        let mut all = Vec::new();
        if let Some(output) = output {
            // Without anybody who reads the rest, it ends by itself.
            output.take(call.most as u64).read_to_end(&mut all)?;
        }
        // One line at most, so it can't have waited for this.
        let mut words = Vec::new();
        if let Some(mut told) = told {
            told.read_to_end(&mut words)?;
        }
        let code = under_way.code()?;
        // Bytes, because a server can send anything.
        Ok(Done {
            head: String::from_utf8_lossy(&fs::read(&head)?).into_owned(),
            body: all,
            told: String::from_utf8_lossy(&words).into_owned(),
            code,
        })
    };
    let done = wait();
    // Whoever has asked may still keep the call for a while.
    under_way.state().files.clear();
    done.map_err(|why| not_started(&why))
}

/// Of several answers, as with a redirect, the last one counts. What a server adds behind the body counts nowhere.
pub(super) fn read(heads: &str) -> Reply {
    let mut reply = Reply::default();
    let mut is_over = false;
    for line in heads.lines() {
        if let Some(status) = line.strip_prefix("HTTP/") {
            is_over = false;
            reply.headers.clear();
            let code = status.split_whitespace().nth(1);
            reply.status = code.and_then(|code| code.parse().ok()).unwrap_or(0);
        } else if line.is_empty() || is_over {
            is_over = true;
        } else if let Some((name, value)) = line.split_once(':') {
            // Names mean the same in any case, and programs look them up.
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
            match reply.headers.iter_mut().find(|(other, _)| *other == name) {
                Some((_, before)) => {
                    before.push_str(", ");
                    before.push_str(value);
                }
                None => reply.headers.push((name, value.to_owned())),
            }
        }
    }
    reply
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::*;

    fn call(method: &'static str, url: &str) -> Call {
        Call {
            method,
            url: url.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: 20_000.0,
            redirects: true,
            most: 1_000_000,
            counts: false,
        }
    }

    /// Reads one request with its body.
    fn request(stream: &mut TcpStream) -> String {
        let (mut all, mut some) = (Vec::new(), [0; 4096]);
        loop {
            let text = String::from_utf8_lossy(&all).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    let is_it = name.eq_ignore_ascii_case("content-length");
                    is_it.then(|| value.trim().parse::<usize>().ok())?
                });
                if body.len() >= length.unwrap_or(0) {
                    return text;
                }
            }
            let count = stream.read(&mut some).unwrap();
            assert!(count > 0, "the request ends too early: {text}");
            all.extend_from_slice(&some[..count]);
        }
    }

    /// A server that gives these answers, one for each connection. Gives its address and what it was asked.
    fn server(answers: &'static [&'static str]) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let answer = |text: &&str| {
                let (mut stream, _) = listener.accept().unwrap();
                let asked = request(&mut stream);
                stream.write_all(text.as_bytes()).unwrap();
                asked
            };
            answers.iter().map(answer).collect()
        });
        (address, thread)
    }

    #[test]
    fn there_and_back() {
        let (address, asked) = server(&[
            "HTTP/1.1 302 Found\r\nLocation: /b\r\nX-Old: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 201 Created\r\nX-A: 1\r\nx-a: 2\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nHTTP/1.1 \"grüße\"\n",
        ]);
        let reply = send(
            &call("GET", &format!("{address}/a?b=[1]")),
            &UnderWay::default(),
        );
        let reply = reply.unwrap();
        assert_eq!(reply.status, 201);
        assert_eq!(reply.body, "HTTP/1.1 \"grüße\"\n".as_bytes());
        let header = |name: &str| reply.headers.iter().find(|h| h.0 == name).map(|h| &*h.1);
        assert_eq!((header("x-a"), header("x-old")), (Some("1, 2"), None));
        assert_eq!(reply.url, format!("{address}/b"));
        let asked = asked.join().unwrap();
        assert!(
            asked[0].starts_with("GET /a?b=[1] HTTP/1.1\r\n"),
            "{}",
            asked[0]
        );
        assert!(asked[1].starts_with("GET /b HTTP/1.1\r\n"), "{}", asked[1]);
    }

    #[test]
    fn an_answer_that_leads_elsewhere() {
        const MOVED: &str = "HTTP/1.1 302 Found\r\nLocation: /b\r\nConnection: close\r\n\r\nmoved";
        const FINE: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
        let (address, asked) = server(&[MOVED, MOVED, FINE]);
        let post = |redirects| Call {
            redirects,
            ..call("POST", &format!("{address}/a?b#c"))
        };
        let send = |redirects| send(&post(redirects), &UnderWay::default()).unwrap();
        let stayed = send(false);
        assert_eq!((stayed.status, &*stayed.body), (302, &b"moved"[..]));
        assert_eq!(stayed.url, format!("{address}/a?b"));
        assert_eq!(send(true).url, format!("{address}/b"));
        let asked = asked.join().unwrap();
        for (asked, first) in asked.iter().zip(["POST /a?b ", "POST /a?b ", "GET /b "]) {
            assert!(asked.starts_with(first), "{asked}");
        }
    }

    #[test]
    fn what_is_sent() {
        const FINE: &str = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
        let (address, asked) = server(&[FINE, FINE, FINE]);
        let body = "{\"a\": \"\\\\ \u{1f980}\"}\n@x\n".repeat(5000);
        let mut put = Call {
            body: body.clone().into(),
            ..call("PUT", &address)
        };
        put.headers = vec![
            ("X-Quote".into(), "a \"b\" \\ c".into()),
            ("X-Empty".into(), String::new()),
        ];
        assert_eq!(send(&put, &UnderWay::default()).unwrap().status, 204);
        assert_eq!(
            send(&call("DELETE", &address), &UnderWay::default())
                .unwrap()
                .status,
            204
        );
        assert_eq!(
            send(&call("HEAD", &address), &UnderWay::default())
                .unwrap()
                .status,
            204
        );
        let asked = asked.join().unwrap();
        let (head, sent) = asked[0].split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("PUT / HTTP/1.1\r\n"), "{head}");
        assert_eq!(sent, body);
        let lines: Vec<&str> = head.lines().collect();
        assert!(lines.contains(&"X-Quote: a \"b\" \\ c"), "{head}");
        assert!(lines.contains(&"X-Empty:"), "{head}");
        assert!(!head.to_lowercase().contains("content-type"), "{head}");
        assert!(asked[1].starts_with("DELETE / "), "{}", asked[1]);
        assert!(asked[2].starts_with("HEAD / "), "{}", asked[2]);
    }

    /// Nothing on the way takes them for text.
    #[test]
    fn bytes_there_and_back() {
        let all: Vec<u8> = (0..=255).cycle().take(70_000).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut post = call(
            "POST",
            &format!("http://{}", listener.local_addr().unwrap()),
        );
        post.body.clone_from(&all);
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut asked, mut some) = (Vec::new(), [0; 4096]);
            let body = loop {
                let count = stream.read(&mut some).unwrap();
                asked.extend_from_slice(&some[..count]);
                let end = asked.windows(4).position(|four| four == b"\r\n\r\n");
                if let Some(end) = end.filter(|end| count == 0 || asked.len() >= end + 4 + 70_000) {
                    break asked.split_off(end + 4);
                }
                assert!(count > 0, "the request ends too early");
            };
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        });
        let reply = send(&post, &UnderWay::default()).unwrap();
        server.join().unwrap();
        assert!(reply.body == all, "{} bytes came back", reply.body.len());
    }

    /// Answers one request with these bytes.
    fn once(answer: Vec<u8>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            request(&mut stream);
            // Who has enough doesn't wait for the end.
            let _ = stream.write_all(&answer);
        });
        (address, thread)
    }

    #[test]
    fn what_stands_behind_a_body() {
        let (address, server) = once(
            b"HTTP/1.1 200 OK\r\nX-A: 1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
              5\r\nhello\r\n0\r\nX-A: 2\r\nX-T: trailer\r\n\r\n"
                .to_vec(),
        );
        let reply = send(&call("GET", &address), &UnderWay::default()).unwrap();
        server.join().unwrap();
        assert_eq!(reply.body, b"hello");
        let header = |name: &str| reply.headers.iter().find(|h| h.0 == name).map(|h| &*h.1);
        assert_eq!((header("x-a"), header("x-t")), (Some("1"), None));
    }

    /// A million bytes come as a thousand.
    #[test]
    fn only_as_much_as_is_wanted() {
        let packed = include_bytes!("../../../../mosaic_interp/tests/http/packed.gz");
        for most in [1_000, 999_999, 1_000_000, 2_000_000] {
            let mut answer =
                b"HTTP/1.1 200 OK\r\nX-A: 1\r\nContent-Encoding: gzip\r\nConnection: close\r\n\r\n"
                    .to_vec();
            answer.extend_from_slice(packed);
            let (address, server) = once(answer);
            let wants = Call {
                most,
                ..call("GET", &address)
            };
            let reply = send(&wants, &UnderWay::default()).unwrap();
            server.join().unwrap();
            assert_eq!(reply.status, 200);
            assert!(reply.headers.contains(&("x-a".to_owned(), "1".to_owned())));
            assert_eq!(reply.body.len(), most.min(1_000_000));
        }
    }

    #[test]
    fn what_goes_wrong() {
        let way = UnderWay::default();
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let nobody = format!("http://{}", nobody.unwrap());
        assert_eq!(send(&call("GET", &nobody), &way), Err(HttpFailure::Offline));
        for url in ["file:///etc/passwd", "example.org", "http://a/\r\nX: y", ""] {
            let failure = send(&call("GET", url), &way);
            assert!(matches!(failure, Err(HttpFailure::Other(_))), "{url:?}");
        }
        let mut bad = call("GET", &nobody);
        bad.headers = vec![("A".into(), "x\r\nB: c".into())];
        assert!(matches!(send(&bad, &way), Err(HttpFailure::Other(_))));
        // It accepts, and never says anything.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", silent.local_addr().unwrap());
        let slow = Call {
            timeout: 200.0,
            ..call("GET", &address)
        };
        assert_eq!(send(&slow, &way), Err(HttpFailure::Timeout));
        // Without a limit it would wait for ever.
        let slow = Call {
            timeout: f64::INFINITY,
            ..slow
        };
        thread::scope(|scope| {
            let waits = scope.spawn(|| send(&slow, &way));
            thread::sleep(Duration::from_millis(100));
            way.give_up();
            assert!(waits.join().unwrap().is_err());
        });
    }
}
