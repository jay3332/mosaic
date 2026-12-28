//! A small server for one person: it gives a page to browsers on this computer, and says when it has changed.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_base::obj;

/// The first port that is tried. If somebody has it, the next ones follow.
const PORT: u16 = 4400;
const TRIED: u16 = 20;

/// How many connections can be open. Each tab has one for changes.
const MOST: usize = 128;

/// The largest head of a request, in bytes.
const HEAD: u64 = 32 << 10;

/// How long a browser can take for a request.
const PATIENCE: Duration = Duration::from_secs(10);

/// After this time without a change, something is sent anyway, because otherwise nobody notices that a tab is closed.
const PULSE: Duration = Duration::from_secs(5);

const CLIENT: &str = include_str!("client.js");

/// What browsers get.
#[derive(Debug, Default)]
struct Content {
    files: HashMap<String, Vec<u8>>,
    /// Counts the changes.
    version: u64,
    /// The last change of something else than styles.
    script: u64,
    /// What is wrong with the source now. The files are those from before then.
    wrong: Option<String>,
}

#[derive(Debug)]
struct Shared {
    content: Mutex<Content>,
    changed: Condvar,
    /// Another one for each start, so that open tabs notice that.
    run: String,
    port: u16,
    open: AtomicUsize,
}

/// The server. It runs until the program ends.
#[derive(Debug)]
pub struct Server {
    shared: Arc<Shared>,
}

impl Server {
    /// Starts one. Only this computer can reach it.
    pub fn start(port: Option<u16>) -> std::io::Result<Self> {
        let bind = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let listener = match port {
            Some(port) => bind(port)?,
            None => (PORT..PORT + TRIED)
                .find_map(|port| bind(port).ok())
                .map_or_else(|| bind(0), Ok)?,
        };
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let shared = Arc::new(Shared {
            content: Mutex::default(),
            changed: Condvar::new(),
            run: since.unwrap_or_default().as_millis().to_string(),
            port: listener.local_addr()?.port(),
            open: AtomicUsize::new(0),
        });
        let all = shared.clone();
        let work = move || {
            for stream in listener.incoming().flatten() {
                if all.open.fetch_add(1, Ordering::Relaxed) >= MOST {
                    all.open.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
                let one = all.clone();
                let work = move || {
                    // Whoever goes away in the middle doesn't want to know more.
                    _ = one.answer(stream);
                    one.open.fetch_sub(1, Ordering::Relaxed);
                };
                if thread::Builder::new()
                    .name("page".into())
                    .spawn(work)
                    .is_err()
                {
                    all.open.fetch_sub(1, Ordering::Relaxed);
                }
            }
        };
        thread::Builder::new().name("server".into()).spawn(work)?;
        Ok(Self { shared })
    }

    /// Where the page is.
    pub fn address(&self) -> String {
        format!("http://localhost:{}/", self.shared.port)
    }

    /// There is a new version. Says whether anything is different.
    pub fn give(&self, files: Vec<(String, Vec<u8>)>) -> bool {
        let files: HashMap<_, _> = files.into_iter().collect();
        let mut content = self.shared.content();
        // Maps are only for tools, and lines move in them.
        let is_style = |path: &str| path.ends_with(".css") || path.ends_with(".map");
        let mut paths = files.keys().chain(content.files.keys());
        let is_other = |path: &&String| files.get(*path) != content.files.get(*path);
        let changed: Vec<&String> = paths.by_ref().filter(is_other).collect();
        let is_script = changed.iter().any(|path| !is_style(path));
        let is_changed = !changed.is_empty();
        if is_changed {
            content.version += 1;
            if is_script {
                content.script = content.version;
            }
        }
        content.files = files;
        content.wrong = None;
        drop(content);
        self.shared.changed.notify_all();
        is_changed
    }

    /// The newest source can't be built. What was there before stays below the message.
    pub fn complain(&self, text: String) {
        self.shared.content().wrong = Some(text);
        self.shared.changed.notify_all();
    }
}

/// What a browser asks for.
struct Request {
    path: String,
    has_body: bool,
}

impl Shared {
    fn content(&self) -> MutexGuard<'_, Content> {
        self.content.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.set_nodelay(true)?;
        let request = match self.request(&stream)? {
            Ok(request) => request,
            Err(status) => return send(&mut stream, status, "text/plain", status.as_bytes(), true),
        };
        match &*request.path {
            "/.mosaic/changes" => return self.tell(&mut stream),
            "/.mosaic/client.js" => {
                let kind = "text/javascript; charset=utf-8";
                return send(
                    &mut stream,
                    "200 OK",
                    kind,
                    CLIENT.as_bytes(),
                    request.has_body,
                );
            }
            _ => {}
        }
        let (status, kind, bytes) = self.file(&request.path);
        send(&mut stream, status, kind, &bytes, request.has_body)
    }

    /// Reads a request, or says why it gets no answer.
    fn request(&self, stream: &TcpStream) -> std::io::Result<Result<Request, &'static str>> {
        let mut lines = BufReader::new(stream.take(HEAD));
        let mut first = String::new();
        lines.read_line(&mut first)?;
        let mut host = None;
        loop {
            let mut line = String::new();
            if lines.read_line(&mut line)? == 0 {
                return Ok(Err("400 Bad Request"));
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("host")
            {
                host = Some(value.trim().to_owned());
            }
        }
        // A page elsewhere could have its name lead to this computer, and read the program of somebody.
        let names = ["localhost", "127.0.0.1"].map(|name| format!("{name}:{}", self.port));
        if !host.is_some_and(|host| names.contains(&host)) {
            return Ok(Err("403 Forbidden"));
        }
        let mut words = first.split(' ');
        let (Some(method), Some(target)) = (words.next(), words.next()) else {
            return Ok(Err("400 Bad Request"));
        };
        let has_body = match method {
            "GET" => true,
            "HEAD" => false,
            _ => return Ok(Err("405 Method Not Allowed")),
        };
        let path = target.split(['?', '#']).next().unwrap_or("/");
        Ok(decoded(path)
            .map(|path| Request { path, has_body })
            .ok_or("400 Bad Request"))
    }

    fn file(&self, path: &str) -> (&'static str, &'static str, Vec<u8>) {
        let content = self.content();
        let path = path.trim_start_matches('/');
        let page = match path.trim_end_matches('/') {
            "" => "index.html".to_owned(),
            path => format!("{path}/index.html"),
        };
        if let Some(bytes) = content.files.get(path).filter(|_| !path.ends_with(".html")) {
            return ("200 OK", kind(path), bytes.clone());
        }
        let last = path.rsplit('/').next().unwrap_or(path);
        let html = content.files.get(&page).or_else(|| content.files.get(path));
        // Addresses that the program knows itself, such as `/books/3`.
        let html = html.or_else(|| {
            let is_place = !last.contains('.');
            content.files.get("index.html").filter(|_| is_place)
        });
        let html = match html {
            Some(html) => String::from_utf8_lossy(html).into_owned(),
            // Nothing could be built yet.
            None if content.files.is_empty() => "<!doctype html><title>Mosaic</title>".to_owned(),
            None => return ("404 Not Found", "text/plain", b"404 Not Found".to_vec()),
        };
        let client = format!(
            "<script src=/.mosaic/client.js data-run={} data-version={}></script>",
            self.run, content.version
        );
        let at = html.find("<script").unwrap_or(html.len());
        let html = [&html[..at], &client, &html[at..]].concat();
        ("200 OK", kind("index.html"), html.into_bytes())
    }

    /// Tells a page about every change, until it goes away.
    fn tell(&self, stream: &mut TcpStream) -> std::io::Result<()> {
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
        let mut told = String::new();
        loop {
            let message = {
                let now = |content: &Content| {
                    let wrong = content.wrong.as_deref();
                    let message = obj! {
                        "run" => self.run.as_str(),
                        "version" => content.version as f64,
                        "script" => content.script as f64,
                        "wrong" => wrong.map_or(Json::Null, Json::from),
                    };
                    message.to_string()
                };
                let waited = self
                    .changed
                    .wait_timeout_while(self.content(), PULSE, |content| now(content) == told);
                let (content, _) = waited.unwrap_or_else(PoisonError::into_inner);
                now(&content)
            };
            if message == told {
                stream.write_all(b":\n\n")?;
            } else {
                // JSON has no line breaks of its own.
                stream.write_all(format!("data: {message}\n\n").as_bytes())?;
                told = message;
            }
            stream.flush()?;
        }
    }
}

fn send(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    bytes: &[u8],
    has_body: bool,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(head.as_bytes())?;
    if has_body {
        stream.write_all(bytes)?;
    }
    stream.flush()
}

/// `%20` is a space.
fn decoded(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let digits = [rest.next()?, rest.next()?];
            let digits = std::str::from_utf8(&digits).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

/// What a file is, by its name.
fn kind(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    use super::{Server, decoded};

    fn ask(server: &Server, request: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", server.shared.port)).expect("a server");
        let wait = Some(Duration::from_secs(20));
        stream.set_read_timeout(wait).expect("a time");
        stream.write_all(request.as_bytes()).expect("sent");
        stream
    }

    fn get(server: &Server, path: &str) -> String {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            server.shared.port
        );
        let mut answer = String::new();
        ask(server, &request)
            .read_to_string(&mut answer)
            .expect("text");
        answer
    }

    fn files(css: &str, js: &str) -> Vec<(String, Vec<u8>)> {
        let html = "<!doctype html><link rel=stylesheet href=app.css><script type=module src=app.js></script>";
        [
            ("index.html", html),
            ("app.css", css),
            ("app.js", js),
            ("a b.txt", "x"),
        ]
        .map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec()))
        .to_vec()
    }

    #[test]
    fn gives_files_and_places() {
        let server = Server::start(Some(0)).expect("a port");
        let first = get(&server, "/");
        assert!(
            first.contains("200 OK") && first.contains("client.js"),
            "{first}"
        );
        assert!(server.give(files("a{}", "1")));
        assert!(!server.give(files("a{}", "1")));
        let page = get(&server, "/?q=1");
        assert!(
            page.contains("data-version=1></script><script type=module"),
            "{page}"
        );
        assert_eq!(page, get(&server, "/books/3"));
        assert!(get(&server, "/app.css").ends_with("\r\n\r\na{}"));
        assert!(get(&server, "/a%20b.txt").ends_with("\r\n\r\nx"));
        for path in ["/none.js", "/../Cargo.toml", "/%2e%2e/a.txt"] {
            assert!(get(&server, path).starts_with("HTTP/1.1 404"), "{path}");
        }
        assert!(get(&server, "/%f").starts_with("HTTP/1.1 400"));
    }

    #[test]
    fn answers_only_this_computer() {
        let server = Server::start(Some(0)).expect("a port");
        for request in [
            "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n",
            "GET / HTTP/1.1\r\n\r\n",
        ] {
            let mut answer = String::new();
            ask(&server, request)
                .read_to_string(&mut answer)
                .expect("text");
            assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
        }
    }

    #[test]
    fn tells_what_changes() {
        let server = Server::start(Some(0)).expect("a port");
        server.give(files("a{}", "1"));
        let request = format!(
            "GET /.mosaic/changes HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            server.shared.port
        );
        let mut stream = ask(&server, &request);
        let mut heard = String::new();
        let mut until = |text: &str| {
            let mut part = [0; 4096];
            while !heard.contains(text) {
                let count = stream.read(&mut part).expect("a message");
                assert!(count > 0, "{heard}");
                heard.push_str(&String::from_utf8_lossy(&part[..count]));
            }
            heard.clear();
        };
        until("\"version\":1,\"script\":1,\"wrong\":null}\n\n");
        server.give(files("b{}", "1"));
        until("\"version\":2,\"script\":1,\"wrong\":null}\n\n");
        server.complain("no\nthing".to_owned());
        until("\"wrong\":\"no\\nthing\"}\n\n");
        server.give(files("b{}", "2"));
        until("\"version\":3,\"script\":3,\"wrong\":null}\n\n");
    }

    #[test]
    fn paths() {
        assert_eq!(decoded("/a%C3%A4%20b").as_deref(), Some("/aä b"));
        for wrong in ["%", "%4", "%zz", "%ff"] {
            assert_eq!(decoded(wrong), None, "{wrong}");
        }
    }
}
