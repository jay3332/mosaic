//! What requests send and answers bring, with a real server on this machine: `crates/mosaic_interp/tests/http`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::native::{Kind, Native};
use crate::root;
use crate::source::Case;

/// A million times the same byte, packed with gzip.
const PACKED: &[u8] = include_bytes!("../../../mosaic_interp/tests/http/packed.gz");

/// Whether nobody wanted more of `/on`, which has no end.
static IS_CLOSED: AtomicBool = AtomicBool::new(false);

/// Answers that come in parts, with a pause behind each: the head of the answer with its length, and what is sent.
fn parts(path: &str) -> Option<(Option<usize>, Vec<Vec<u8>>)> {
    let texts = |all: &[&[u8]]| all.iter().map(|part| part.to_vec()).collect();
    Some(match path {
        "/events" => (
            None,
            texts(&[
                b"id: 1\ndata: Gr\xc3",
                b"\xbc\xc3\x9fe\n\n: still here\n\nevent: b",
                b"\r\ndata: 1\r",
                b"\ndata: 2\r\n\r\ndata: never",
            ]),
        ),
        "/lines" => (None, texts(&[b"{\"a\": 1}\n{\"a\"", b": 2}"])),
        "/cut" => (Some(10), texts(&[b"xxx", b"xx"])),
        "/film" => (Some(3_000_000), vec![vec![b'x'; 1_500_000]; 2]),
        "/cut-film" => (Some(3_000_000), vec![vec![b'x'; 1_500_000]]),
        _ => return None,
    })
}

/// Reads a request, and answers as the server in `crates/mosaic_interp/tests/bodies.rs` does.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut types, mut length) = (Vec::new(), 0);
    let (mut secrets, mut host) = (Vec::new(), String::new());
    let mut last_event = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-type" => types.push(value.to_owned()),
            "content-length" => length = value.parse().expect("a number"),
            "authorization" | "cookie" | "x-key" => secrets.push(name.to_ascii_lowercase()),
            "host" => host = value.to_owned(),
            "last-event-id" => last_event = value.to_owned(),
            _ => {}
        }
    }
    let mut sent = vec![0; length];
    reader.read_exact(&mut sent)?;
    let text = "Content-Type: text/plain\r\n".to_owned();
    const OPEN: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n";
    // Without a type, macOS keeps the first bytes back to find out what they are, and gives none of them if the answer breaks off.
    const BYTES: &str = "Content-Type: application/octet-stream\r\n";
    let mut words = first.split(' ');
    let method = words.next().unwrap_or("");
    let path = words.next().unwrap_or("");
    let port = host.rsplit(':').next().unwrap_or("");
    if let Some((length, parts)) = parts(path) {
        let length = length.map_or(String::new(), |n| format!("Content-Length: {n}\r\n"));
        let type_ = if path == "/cut" { BYTES } else { "" };
        write!(stream, "{OPEN}{type_}{length}\r\n")?;
        for part in parts {
            stream.write_all(&part)?;
            std::thread::sleep(Duration::from_millis(30));
        }
        return Ok(());
    }
    let lead = |to: &str| ("302 Found", format!("Location: {to}\r\n"), Vec::new());
    let (status, headers, body) = match path {
        "/seen" => {
            let type_ = types.first().map_or("nothing", |name| &**name);
            let seen = format!("{method}, {type_}, {length} bytes");
            secrets.sort();
            let secrets = secrets.join(" ");
            let headers = format!("X-Seen: {seen}\r\nX-Secrets: {secrets}\r\n");
            ("200 OK", headers, seen.into_bytes())
        }
        "/trailer" => {
            let answer = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                          5\r\nhello\r\n0\r\nX-T: trailer\r\n\r\n";
            return stream.write_all(answer.as_bytes());
        }
        "/packed" => (
            "200 OK",
            "Content-Encoding: gzip\r\n".to_owned(),
            PACKED.to_vec(),
        ),
        "/silent" => {
            write!(stream, "{OPEN}{BYTES}\r\nx")?;
            // Until the other side closes it.
            _ = reader.read(&mut [0]);
            return Ok(());
        }
        "/live" => {
            // Goes on behind the event that the program has already.
            let (length, event) = match &*last_event {
                "" => ("", "retry: 100\nid: 日\ndata: a\n\n"),
                "日" => ("Content-Length: 1000\r\n", "id: 2\ndata: b\n\n"),
                _ => {
                    return write!(
                        stream,
                        "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
                    );
                }
            };
            let type_ = "Content-Type: text/event-stream\r\n";
            write!(stream, "{OPEN}{type_}{length}\r\n{event}")?;
            std::thread::sleep(Duration::from_millis(30));
            return Ok(());
        }
        "/on" => {
            IS_CLOSED.store(false, Ordering::Relaxed);
            write!(stream, "{OPEN}\r\n")?;
            while stream.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(5));
            }
            IS_CLOSED.store(true, Ordering::Relaxed);
            return Ok(());
        }
        "/closed" => {
            let is_closed = IS_CLOSED.load(Ordering::Relaxed);
            ("200 OK", text, is_closed.to_string().into_bytes())
        }
        "/nowhere" => ("302 Found", String::new(), b"nowhere".to_vec()),
        "/round" | "/slowly-round" => {
            if path == "/slowly-round" {
                std::thread::sleep(Duration::from_millis(100));
            }
            lead(path)
        }
        "/led" => lead("/lines"),
        "/file" => lead("file:///etc/passwd"),
        "/far" => lead(&format!("http://localhost:{port}/seen")),
        "/far-and-back" => lead(&format!("http://localhost:{port}/back")),
        "/back" => lead(&format!("http://127.0.0.1:{port}/seen")),
        "/same" => {
            let headers = types
                .iter()
                .map(|name| format!("Content-Type: {name}\r\nX-Sent-Type: {name}\r\n"));
            ("200 OK", headers.collect(), sent)
        }
        "/mark" => ("200 OK", text, b"\xef\xbb\xbfhi".to_vec()),
        "/none" => ("204 No Content", String::new(), Vec::new()),
        "/missing" => ("404 Not Found", text, b"\xffno".to_vec()),
        _ if path.starts_with("/lead/") => (
            &path["/lead/".len()..],
            "Location: /seen\r\n".to_owned(),
            Vec::new(),
        ),
        _ => {
            let body = format!("a{}", "ä".repeat(40_000));
            ("500 Internal Server Error", text, body.into_bytes())
        }
    };
    let length = body.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    if method == "HEAD" {
        return Ok(());
    }
    // Who has enough doesn't wait for the end.
    stream.write_all(&body)
}

/// Runs a program that asks `http://server.example`.
fn same_as(name: &str, source: &str, expected: &str) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let address = listener.local_addr().expect("it has a port");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // An answer that waits doesn't keep others from theirs.
            std::thread::spawn(|| answer(stream));
        }
    });
    let source = source.replace("http://server.example", &format!("http://{address}"));
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&file, source).expect("a file for a test");
    let source = Case::new(&file)
        .read()
        .unwrap_or_else(|why| panic!("{why}"));
    let native = Native::new(&root());
    for kind in [Kind::Checked, Kind::Release] {
        let made = native.build_with(&source, kind);
        let made = made.unwrap_or_else(|why| panic!("{why}"));
        let printed = made.run_with_server().unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(printed, expected, "{kind:?}");
        made.remove();
    }
}

#[test]
fn bodies_there_and_back() {
    let source = include_str!("../../../mosaic_interp/tests/http/bodies.mos");
    let expected = include_str!("../../../mosaic_interp/tests/http/bodies.txt");
    same_as("bodies.mos", source, expected);
}

#[test]
fn answers_in_parts() {
    let source = include_str!("../../../mosaic_interp/tests/http/parts.mos");
    let expected = include_str!("../../../mosaic_interp/tests/http/parts.txt");
    same_as("parts.mos", source, expected);
}

#[test]
fn streams_and_uploads() {
    let source = include_str!("../../../mosaic_interp/tests/http/again.mos");
    let expected = include_str!("../../../mosaic_interp/tests/http/again.txt");
    same_as("again.mos", source, expected);
}

#[test]
fn answers_that_lead_elsewhere() {
    let source = include_str!("../../../mosaic_interp/tests/http/elsewhere.mos");
    let expected = include_str!("../../../mosaic_interp/tests/http/elsewhere.txt");
    same_as("elsewhere.mos", source, expected);
}
