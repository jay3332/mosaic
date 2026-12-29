//! What requests send and answers bring, with a real server on this machine: `crates/mosaic_interp/tests/http`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use crate::native::{Kind, Native};
use crate::root;
use crate::source::Case;

/// A million times the same byte, packed with gzip.
const PACKED: &[u8] = include_bytes!("../../../mosaic_interp/tests/http/packed.gz");

/// Reads a request, and answers as the server in `crates/mosaic_interp/tests/bodies.rs` does.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut types, mut length) = (Vec::new(), 0);
    let (mut secrets, mut host) = (Vec::new(), String::new());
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
            _ => {}
        }
    }
    let mut sent = vec![0; length];
    reader.read_exact(&mut sent)?;
    let text = "Content-Type: text/plain\r\n".to_owned();
    let mut words = first.split(' ');
    let method = words.next().unwrap_or("");
    let path = words.next().unwrap_or("");
    let port = host.rsplit(':').next().unwrap_or("");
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
        "/nowhere" => ("302 Found", String::new(), b"nowhere".to_vec()),
        "/round" | "/slowly-round" => {
            if path == "/slowly-round" {
                std::thread::sleep(Duration::from_millis(100));
            }
            lead(path)
        }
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
            _ = answer(stream);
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
fn answers_that_lead_elsewhere() {
    let source = include_str!("../../../mosaic_interp/tests/http/elsewhere.mos");
    let expected = include_str!("../../../mosaic_interp/tests/http/elsewhere.txt");
    same_as("elsewhere.mos", source, expected);
}
