//! HTTP with the program `curl`, which macOS, Windows and most others have.

use std::io::Write;
use std::process::{Command, Stdio};

use mosaic_interp::Str;
use mosaic_interp::platform::{HttpFailure, HttpResponse};

/// What is sent.
pub struct Call {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// ms until the last byte.
    pub timeout: f64,
    /// Whether an answer that leads elsewhere is followed.
    pub redirects: bool,
}

/// What comes back.
#[derive(Debug, PartialEq)]
pub struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// The address that answered, after all redirects.
    url: String,
}

impl Reply {
    pub fn into_response(self) -> HttpResponse {
        let text = |text: &String| Str::new(text);
        HttpResponse {
            status: self.status,
            headers: self
                .headers
                .iter()
                .map(|(n, v)| (text(n), text(v)))
                .collect(),
            body: Str::new(&String::from_utf8_lossy(&self.body)),
            // What stands behind the `#` was never sent.
            url: text(&self.url.split('#').next().unwrap_or_default().to_owned()),
        }
    }
}

pub fn is_web(url: &str) -> bool {
    let scheme = url.split_once("://").map_or("", |(scheme, _)| scheme);
    ["http", "https"].contains(&scheme.to_ascii_lowercase().as_str())
}

/// What is at an address.
pub fn fetch(url: &str) -> Result<Vec<u8>, HttpFailure> {
    let reply = send(&Call {
        method: "GET",
        url: url.to_owned(),
        headers: Vec::new(),
        body: String::new(),
        timeout: 30_000.0,
        redirects: true,
    })?;
    match reply.status {
        200..300 => Ok(reply.body),
        status => Err(HttpFailure::Other(format!("the server answers {status}"))),
    }
}

/// Sends a request, and waits for the answer.
pub fn send(call: &Call) -> Result<Reply, HttpFailure> {
    if !is_web(&call.url) {
        let why = "The address must begin with http:// or https://";
        return Err(HttpFailure::Other(why.to_owned()));
    }
    let other = |why: std::io::Error| HttpFailure::Other(format!("curl: {why}"));
    // Nothing of the request is among the arguments, which everybody on the computer can read.
    let mut curl = Command::new("curl")
        .args(["-q", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(other)?;
    let mut input = curl.stdin.take().expect("it was asked for");
    input.write_all(config(call).as_bytes()).map_err(other)?;
    drop(input);
    let output = curl.wait_with_output().map_err(other)?;
    match output.status.code() {
        Some(0) => reply(&output.stdout, call.redirects)
            .ok_or_else(|| HttpFailure::Other("The answer isn't HTTP".to_owned())),
        // No name, no connection.
        Some(5..=7) => Err(HttpFailure::Offline),
        Some(28) => Err(HttpFailure::Timeout),
        _ => {
            let why = String::from_utf8_lossy(&output.stderr);
            Err(HttpFailure::Other(why.trim().to_owned()))
        }
    }
}

/// The request as a file with options of curl.
fn config(call: &Call) -> String {
    let mut out = String::from(
        "silent\nshow-error\ninclude\ncompressed\nsuppress-connect-headers\nproto = \"=http,https\"\n",
    );
    // The address stands behind the answer, on a line of its own.
    out.push_str("write-out = \"\\n%{url_effective}\"\n");
    if call.redirects {
        out.push_str("location\nmax-redirs = 20\n");
    }
    let mut option = |name: &str, value: &str| {
        let mut quoted = String::new();
        for c in value.chars() {
            match c {
                '"' | '\\' => quoted.extend(['\\', c]),
                '\n' => quoted.push_str("\\n"),
                '\r' => quoted.push_str("\\r"),
                '\t' => quoted.push_str("\\t"),
                c => quoted.push(c),
            }
        }
        out.push_str(&format!("{name} = \"{quoted}\"\n"));
    };
    option("url", &call.url);
    if call.timeout.is_finite() && call.timeout > 0.0 {
        option("max-time", &format!("{:.3}", call.timeout / 1000.0));
    }
    let mut has_type = false;
    for (name, value) in &call.headers {
        has_type |= name.eq_ignore_ascii_case("content-type");
        // Otherwise it could add others.
        option(
            "header",
            &format!("{name}: {value}").replace(['\r', '\n'], " "),
        );
    }
    if !call.body.is_empty() || call.method == "POST" {
        option("data-raw", &call.body);
        if !has_type {
            // curl would say that it is a form, also when it is nothing.
            option(
                "header",
                match call.body.is_empty() {
                    true => "Content-Type:",
                    false => "Content-Type: text/plain;charset=UTF-8",
                },
            );
        }
    }
    match call.method {
        "HEAD" => out.push_str("head\n"),
        "GET" if call.body.is_empty() => {}
        // With this option, curl would also send a POST to where the answer leads, where all others send a GET.
        "POST" => {}
        method => option("request", method),
    }
    out
}

/// Reads the answer, after those that only led to it if they were `followed`.
fn reply(bytes: &[u8], followed: bool) -> Option<Reply> {
    let end = bytes.iter().rposition(|byte| *byte == b'\n')?;
    let url = String::from_utf8_lossy(&bytes[end + 1..]).into_owned();
    let mut bytes = &bytes[..end];
    loop {
        let end = bytes.windows(4).position(|four| four == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
        bytes = &bytes[end + 4..];
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
        let mut headers: Vec<(String, String)> = Vec::new();
        for (name, value) in lines.filter_map(|line| line.split_once(':')) {
            let (name, value) = (name.to_ascii_lowercase(), value.trim());
            match headers.iter_mut().find(|(other, _)| *other == name) {
                Some((_, before)) => *before = format!("{before}, {value}"),
                None => headers.push((name, value.to_owned())),
            }
        }
        let leads_on = headers.iter().any(|(name, _)| name == "location");
        let is_followed = followed && (300..400).contains(&status) && leads_on;
        if status >= 200 && !is_followed || bytes.is_empty() {
            return Some(Reply {
                status,
                headers,
                body: bytes.to_vec(),
                url,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read};
    use std::net::{TcpListener, TcpStream};

    use super::*;

    /// Reads one request, and answers with it, or leads elsewhere.
    fn answer(stream: TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let (mut first, mut length, mut kind) = (String::new(), 0, String::from("none"));
        reader.read_line(&mut first)?;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            let Some((name, value)) = line.trim().split_once(": ") else {
                break;
            };
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.parse().unwrap_or(0),
                "content-type" => kind = value.to_owned(),
                _ => {}
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        let body = String::from_utf8_lossy(&body);
        let (status, text) = match first.split(' ').nth(1) {
            Some("/moved") => ("302 Found\r\nLocation: /echo", String::new()),
            Some("/kept") => ("307 Temporary Redirect\r\nLocation: /echo", String::new()),
            Some("/loop") => ("302 Found\r\nLocation: /loop", String::new()),
            _ => ("200 OK", format!("{} {kind}: {body}", first.trim())),
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            text.len()
        );
        let text = if first.starts_with("HEAD") { "" } else { &text };
        (&stream).write_all((head + text).as_bytes())
    }

    /// Says what came back for each request: the status, the path that answered, and the body.
    #[test]
    fn a_server_gets_what_is_sent() {
        if Command::new("curl").arg("--version").output().is_err() {
            return;
        }
        let server = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", server.local_addr().expect("an address"));
        std::thread::spawn(move || {
            for stream in server.incoming().flatten() {
                // Somebody who has had enough is no mistake.
                let _ = answer(stream);
            }
        });
        let said = |method, path: &str, body: &str, redirects| {
            let call = Call {
                method,
                url: format!("{address}{path}"),
                headers: Vec::new(),
                body: body.to_owned(),
                timeout: 20_000.0,
                redirects,
            };
            match send(&call).map(Reply::into_response) {
                Ok(reply) => {
                    let from = reply.url.replace(&address, "");
                    format!("{} {from} {}", reply.status, &*reply.body)
                }
                Err(_) => "failed".to_owned(),
            }
        };
        let plain = "text/plain;charset=UTF-8";
        for (method, path, body, redirects, right) in [
            (
                "GET",
                "/echo?a=1#b",
                "",
                true,
                "200 /echo?a=1 GET /echo?a=1 HTTP/1.1 none: ".to_owned(),
            ),
            (
                "POST",
                "/echo",
                "Hé",
                true,
                format!("200 /echo POST /echo HTTP/1.1 {plain}: Hé"),
            ),
            (
                "POST",
                "/echo",
                "",
                true,
                "200 /echo POST /echo HTTP/1.1 none: ".to_owned(),
            ),
            (
                "OPTIONS",
                "/echo",
                "",
                true,
                "200 /echo OPTIONS /echo HTTP/1.1 none: ".to_owned(),
            ),
            ("HEAD", "/echo", "", true, "200 /echo ".to_owned()),
            (
                "GET",
                "/moved",
                "",
                true,
                "200 /echo GET /echo HTTP/1.1 none: ".to_owned(),
            ),
            ("GET", "/moved", "", false, "302 /moved ".to_owned()),
            (
                "PUT",
                "/kept",
                "x",
                true,
                format!("200 /echo PUT /echo HTTP/1.1 {plain}: x"),
            ),
            ("GET", "/loop", "", true, "failed".to_owned()),
        ] {
            assert_eq!(
                said(method, path, body, redirects),
                right,
                "{method} {path}"
            );
        }
        // It becomes a GET, as in browsers. What stood in the body is gone.
        let moved = said("POST", "/moved", "x", true);
        assert!(
            moved.starts_with("200 /echo GET /echo HTTP/1.1 "),
            "{moved}"
        );
    }

    #[test]
    fn the_last_answer_counts() {
        let bytes = b"HTTP/1.1 301 Moved\r\nLocation: /b\r\n\r\nHTTP/2 200 \r\nA: 1\r\na: 2\r\n\r\nHi\r\n\r\n\nhttp://a/b";
        let headers = vec![("a".to_owned(), "1, 2".to_owned())];
        let body = b"Hi\r\n\r\n".to_vec();
        let right = Reply {
            status: 200,
            headers,
            body,
            url: "http://a/b".to_owned(),
        };
        assert_eq!(reply(bytes, true), Some(right));
        assert_eq!(reply(b"nothing", true), None);
    }

    #[test]
    fn an_answer_that_leads_elsewhere_counts_if_nobody_follows() {
        let bytes = b"HTTP/1.1 301 Moved\r\nLocation: /b\r\n\r\nMoved\nhttp://a/#b";
        let reply = reply(bytes, false).expect("it is one").into_response();
        assert_eq!((reply.status, &*reply.body), (301, "Moved"));
        assert_eq!(&*reply.url, "http://a/");
    }

    #[test]
    fn requests_stay_in_their_quotes() {
        let call = Call {
            method: "POST",
            url: "https://example.com/\"\noutput = \"x".to_owned(),
            headers: vec![("A".to_owned(), "b\r\nC: d".to_owned())],
            body: "one\n\\two".to_owned(),
            timeout: 1500.0,
            redirects: false,
        };
        let config = config(&call);
        assert!(config.contains("url = \"https://example.com/\\\"\\noutput = \\\"x\"\n"));
        assert!(config.contains("header = \"A: b  C: d\"\n"));
        assert!(config.contains("data-raw = \"one\\n\\\\two\"\n"));
        assert!(config.contains("max-time = \"1.500\"\nheader"));
        assert!(!config.contains("location\n"));
    }
}
