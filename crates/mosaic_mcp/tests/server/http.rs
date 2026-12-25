//! Requests as bytes, because what matters most is what no proper client sends.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_mcp::Key;

use crate::common::{Folder, call, code, old, request, said};

/// The word in its address.
const KEY: &str = "a-word_4711";

/// One server for all tests, as there would be for all agents. It ends with them.
static PORT: LazyLock<u16> = LazyLock::new(start);

fn start() -> u16 {
    static FOLDER: LazyLock<Folder> = LazyLock::new(Folder::package);
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let project = FOLDER.project();
    let key = Key::new(KEY).expect("a word");
    thread::spawn(move || mosaic_mcp::serve_http(&listener, &key, project));
    port
}

fn connect() -> TcpStream {
    connect_to(*PORT)
}

fn connect_to(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("it listens");
    let wait = Some(Duration::from_secs(20));
    stream.set_read_timeout(wait).expect("a time");
    stream
}

/// A request with the headers that a client of the newer kind sends.
fn headers(message: &Json) -> Vec<(&'static str, String)> {
    let text = |path: &str| {
        message
            .at(path)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut headers = vec![
        ("Host", format!("127.0.0.1:{}", *PORT)),
        ("Content-Type", "application/json".into()),
        ("Accept", "application/json, text/event-stream".into()),
    ];
    if message.at("params._meta").is_some() {
        headers.push(("MCP-Protocol-Version", "2026-07-28".into()));
        headers.push(("Mcp-Method", text("method")));
        let name = [text("params.name"), text("params.uri")].concat();
        if !name.is_empty() {
            headers.push(("Mcp-Name", name));
        }
    }
    headers
}

fn bytes(headers: &[(&str, String)], body: &str) -> String {
    let headers: String = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    format!(
        "POST /{KEY} HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// Reads one answer: its status and its message.
fn read(stream: &mut TcpStream) -> (u16, Json) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        assert_eq!(
            stream.read(&mut byte).expect("an answer"),
            1,
            "it has hung up"
        );
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).expect("text");
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .expect("a status");
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "));
    let mut body = vec![0; length.map_or(0, |length| length.parse().expect("a number"))];
    stream.read_exact(&mut body).expect("a body");
    let body = String::from_utf8(body).expect("text");
    (
        status,
        if body.is_empty() {
            Json::Null
        } else {
            Json::parse(&body).expect("JSON")
        },
    )
}

fn send(bytes: impl AsRef<[u8]>) -> (u16, Json) {
    let mut stream = connect();
    stream.write_all(bytes.as_ref()).expect("it reads");
    read(&mut stream)
}

/// Sends a message with some headers changed. Those without a value are left out.
fn with(message: &Json, changes: &[(&'static str, &str)]) -> (u16, Json) {
    let mut headers = headers(message);
    for (name, value) in changes {
        headers.retain(|(known, _)| known != name);
        if !value.is_empty() {
            headers.push((name, (*value).to_owned()));
        }
    }
    send(bytes(&headers, &message.to_string()))
}

#[test]
fn answers() {
    let (status, answer) = with(&call(1, "check", obj! {}), &[]);
    assert_eq!(status, 200);
    assert!(said(&answer).1.contains("1 error"));
    let (status, answer) = with(
        &old(2, "initialize", obj! { "protocolVersion" => "2025-06-18" }),
        &[],
    );
    assert_eq!(
        (status, answer.at("result.protocolVersion")),
        (200, Some(&"2025-06-18".into()))
    );
    let (status, answer) = with(
        &old(3, "tools/call", obj! { "name" => "check" }),
        &[("MCP-Protocol-Version", "2025-06-18")],
    );
    assert!(status == 200 && said(&answer).1.contains("1 error"));
    let notification = obj! { "jsonrpc" => "2.0", "method" => "notifications/initialized" };
    assert_eq!(with(&notification, &[]), (202, Json::Null));
}

#[test]
fn only_this_computer() {
    let message = call(1, "check", obj! {});
    let port = *PORT;
    for host in [
        "evil.example",
        "evil.example:80",
        "127.0.0.1.evil.example",
        "192.168.0.1",
        "localhost@evil.example",
    ] {
        assert_eq!(with(&message, &[("Host", host)]).0, 403, "{host}");
    }
    assert_eq!(with(&message, &[("Host", "")]).0, 400);
    for host in [
        "localhost",
        &format!("localhost:{port}"),
        &format!("[::1]:{port}"),
    ] {
        assert_eq!(with(&message, &[("Host", host)]).0, 200, "{host}");
    }
    let next = format!("http://localhost:{}", port ^ 1);
    for origin in [
        "https://evil.example",
        "http://127.0.0.1.evil.example",
        "null",
        "file://",
        "http://localhost",
        "chrome-extension://abc",
        &next,
    ] {
        assert_eq!(with(&message, &[("Origin", origin)]).0, 403, "{origin}");
    }
    assert_eq!(
        with(&message, &[("Origin", &format!("http://localhost:{port}"))]).0,
        200
    );
    // Two answers to the question who asks are none.
    let mut headers = headers(&message);
    headers.push(("Host", "evil.example".into()));
    assert_eq!(send(bytes(&headers, &message.to_string())).0, 400);
    // What a page can send without asking first.
    assert_eq!(with(&message, &[("Content-Type", "text/plain")]).0, 415);
    let options = format!(
        "OPTIONS /{KEY} HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: https://evil.example\r\n\r\n"
    );
    assert_eq!(send(options).0, 403);
}

#[test]
fn never_on_other_addresses() {
    let listener = TcpListener::bind(("0.0.0.0", 0)).expect("a port");
    let folder = Folder::package();
    let key = Key::random().expect("the system has random numbers");
    let error =
        mosaic_mcp::serve_http(&listener, &key, folder.project()).expect_err("it doesn't start");
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
}

#[test]
fn headers_and_message_agree() {
    let message = call(1, "check", obj! {});
    for change in [
        ("MCP-Protocol-Version", ""),
        ("MCP-Protocol-Version", "2025-11-25"),
        ("Mcp-Method", ""),
        ("Mcp-Method", "tools/list"),
        ("Mcp-Name", ""),
        ("Mcp-Name", "fix"),
    ] {
        let (status, answer) = with(&message, &[change]);
        assert_eq!(
            (status, code(&answer), answer.get("id")),
            (400, Some(-32020), Some(&1.into())),
            "{change:?}"
        );
    }
    assert_eq!(
        with(&message, &[("Mcp-Name", "=?base64?Y2hlY2s=?=")]).0,
        200
    );
    // The headers claim what the message doesn't say.
    let bare = old(1, "tools/list", obj! {});
    let (status, answer) = with(&bare, &[("MCP-Protocol-Version", "2026-07-28")]);
    assert_eq!((status, code(&answer)), (400, Some(-32602)));
}

#[test]
fn statuses() {
    let (status, answer) = with(&request(1, "nothing/here", obj! {}), &[]);
    assert_eq!((status, code(&answer)), (404, Some(-32601)));
    let (status, answer) = with(&old(1, "nothing/here", obj! {}), &[]);
    assert_eq!((status, code(&answer)), (200, Some(-32601)));
    let host = format!("Host: 127.0.0.1:{}\r\n", *PORT);
    for method in ["GET", "DELETE", "PUT"] {
        assert_eq!(
            send(format!("{method} /{KEY} HTTP/1.1\r\n{host}\r\n")).0,
            405
        );
    }
}

/// Whoever doesn't know the word gets the same answer to everything.
#[test]
fn only_with_the_key() {
    let message = call(1, "check", obj! {});
    let text = bytes(&headers(&message), &message.to_string());
    let expected = send(text.replace(KEY, "mcp"));
    assert_eq!(expected.0, 404);
    assert!(!expected.1.to_string().contains(KEY));
    let start = &KEY[..KEY.len() - 1];
    for path in [
        "/",
        "/mcp",
        &format!("/{start}"),
        &format!("/{start}2"),
        &format!("/{KEY}/"),
        &format!("/{KEY}{KEY}"),
        &format!("//{KEY}"),
        &format!("/../{KEY}"),
        &format!("/?{KEY}"),
        &format!("/{}", KEY.to_uppercase()),
    ] {
        let sent = text.replacen(&format!("/{KEY}"), path, 1);
        assert_eq!(send(&sent), expected, "{path}");
        // Nor does anybody learn what else would be wrong.
        for (from, to) in [
            ("Host: 127.0.0.1", "Host: evil.example"),
            ("Host:", "Origin: https://evil.example\r\nHost:"),
            ("POST", "GET"),
            ("Content-Type", "Kind"),
        ] {
            assert_eq!(send(sent.replacen(from, to, 1)), expected, "{path}, {to}");
        }
    }
}

#[test]
fn damaged_requests() {
    let host = format!(
        "Host: localhost:{}\r\nContent-Type: application/json\r\n",
        *PORT
    );
    for (rest, status) in [
        ("\r\n", 411),
        ("Content-Length: x\r\n\r\n", 400),
        ("Content-Length: -1\r\n\r\n", 400),
        ("Content-Length: +1\r\n\r\n", 400),
        ("Content-Length: 1\r\nContent-Length: 2\r\n\r\n", 400),
        ("Content-Length: 99999999999999999999999999\r\n\r\n", 413),
        ("Content-Length: 1048577\r\n\r\n", 413),
        ("Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n", 411),
        (
            "Content-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            411,
        ),
        ("Content-Length: 5\r\n\r\nhello", 400),
        ("Content-Length: 2\r\n\r\n[]", 400),
        ("Content-Length: 0\r\n\r\n", 400),
        ("no colon\r\n\r\n", 400),
    ] {
        let sent = format!("POST /{KEY} HTTP/1.1\r\n{host}{rest}");
        assert_eq!(send(&sent).0, status, "{rest}");
    }
    for start in [
        "hello\r\n\r\n",
        "\u{16}\u{3}\u{1}\r\n\r\n",
        "PRI * HTTP/2.0\r\n\r\n",
    ] {
        assert_eq!(send(start).0, 400, "{start}");
    }
    let long = format!(
        "POST /{KEY} HTTP/1.1\r\n{host}X: {}\r\n\r\n",
        "x".repeat(100_000)
    );
    assert_eq!(send(long).0, 431);
}

/// Somebody sends all of something that is too long before they look at the answer.
#[test]
fn huge_requests() {
    let message = call(1, "docs", obj! { "words" => "x".repeat(4 << 20) });
    let mut stream = connect();
    // The server may hang up in the middle.
    let _ = stream.write_all(bytes(&headers(&message), &message.to_string()).as_bytes());
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    assert!(
        answer.is_empty() || answer.starts_with("HTTP/1.1 413 "),
        "{answer}"
    );
    assert_eq!(with(&call(1, "check", obj! {}), &[]).0, 200);
}

#[test]
fn requests_in_pieces() {
    let message = call(1, "check", obj! {});
    let text = bytes(&headers(&message), &message.to_string());
    let mut stream = connect();
    stream.set_nodelay(true).expect("small pieces");
    for piece in text.as_bytes().chunks(7) {
        stream.write_all(piece).expect("it reads");
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(read(&mut stream).0, 200);
    // Two at once on the same connection, and then one that never ends.
    stream
        .write_all(format!("{text}{text}").as_bytes())
        .expect("it reads");
    assert_eq!((read(&mut stream).0, read(&mut stream).0), (200, 200));
    stream
        .write_all(&text.as_bytes()[..text.len() - 5])
        .expect("it reads");
    stream.shutdown(Shutdown::Write).expect("an end");
    let mut rest = Vec::new();
    stream.read_to_end(&mut rest).expect("it hangs up");
    assert!(rest.is_empty());
}

#[test]
fn waits_for_the_message() {
    let message = call(1, "check", obj! {}).to_string();
    let mut headers = headers(&call(1, "check", obj! {}));
    headers.push(("Expect", "100-continue".into()));
    let text = bytes(&headers, &message);
    let (head, body) = text.split_at(text.len() - message.len());
    let mut stream = connect();
    stream.write_all(head.as_bytes()).expect("it reads");
    assert_eq!(read(&mut stream), (100, Json::Null));
    stream.write_all(body.as_bytes()).expect("it reads");
    assert_eq!(read(&mut stream).0, 200);
}

#[test]
fn many_at_once() {
    thread::scope(|scope| {
        for _ in 0..16 {
            scope.spawn(|| {
                let message = call(1, "check", obj! {});
                let text = bytes(&headers(&message), &message.to_string());
                let mut stream = connect();
                for _ in 0..10 {
                    stream.write_all(text.as_bytes()).expect("it reads");
                    let (status, answer) = read(&mut stream);
                    assert!(status == 200 && said(&answer).1.contains("1 error"));
                }
            });
        }
    });
}

#[test]
fn clients_that_wait_or_leave() {
    // A server of its own, because others get no place in it as long as those who have left aren't noticed.
    let port = start();
    let listen = request(
        "a",
        "subscriptions/listen",
        obj! { "notifications" => obj! {} },
    );
    let mut stream = connect_to(port);
    stream
        .write_all(bytes(&headers(&listen), &listen.to_string()).as_bytes())
        .expect("it reads");
    let mut start = [0; 400];
    let mut seen = 0;
    while !start[..seen].ends_with(b"}\n\n") {
        let count = stream.read(&mut start[seen..]).expect("a beginning");
        assert!(count > 0, "it has hung up");
        seen += count;
    }
    let text = String::from_utf8_lossy(&start[..seen]);
    assert!(
        text.contains("text/event-stream") && text.contains("subscriptions/acknowledged"),
        "{text}"
    );
    drop(stream);
    // Those who go without their answer don't take anything with them.
    let message = call(1, "check", obj! {});
    let ask = || {
        let mut stream = connect_to(port);
        stream
            .write_all(bytes(&headers(&message), &message.to_string()).as_bytes())
            .expect("it reads");
        stream
    };
    for _ in 0..100 {
        ask();
    }
    let until = Instant::now() + Duration::from_secs(20);
    while read(&mut ask()).0 != 200 {
        assert!(Instant::now() < until, "there is no place for others");
        thread::sleep(Duration::from_millis(100));
    }
}
