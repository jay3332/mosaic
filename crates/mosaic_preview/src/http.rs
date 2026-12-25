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
        out.push_str("location\n");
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
    if !call.body.is_empty() {
        if !has_type {
            option("header", "Content-Type: text/plain;charset=UTF-8");
        }
    }
    if !call.body.is_empty() || call.method == "POST" {
        option("data-raw", &call.body);
        if call.body.is_empty() && !has_type {
            // curl would say that nothing is a form.
            option("header", "Content-Type:");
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
    use super::*;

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
