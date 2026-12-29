//! What requests send and answers bring, with a real server on this machine: `crates/mosaic_interp/tests/http`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

use crate::native::{Kind, Native};
use crate::root;
use crate::source::Case;

/// Reads a request, and answers as the server in `crates/mosaic_interp/tests/bodies.rs` does.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut types, mut length) = (Vec::new(), 0);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-type" => types.push(value.to_owned()),
            "content-length" => length = value.parse().expect("a number"),
            _ => {}
        }
    }
    let mut sent = vec![0; length];
    reader.read_exact(&mut sent)?;
    let text = "Content-Type: text/plain\r\n".to_owned();
    let (status, headers, body) = match first.split(' ').nth(1) {
        Some("/same") => {
            let headers = types
                .iter()
                .map(|name| format!("Content-Type: {name}\r\nX-Sent-Type: {name}\r\n"));
            ("200 OK", headers.collect(), sent)
        }
        Some("/mark") => ("200 OK", text, b"\xef\xbb\xbfhi".to_vec()),
        Some("/none") => ("204 No Content", String::new(), Vec::new()),
        Some("/missing") => ("404 Not Found", text, b"\xffno".to_vec()),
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
    stream.write_all(&body)
}

#[test]
fn bodies_there_and_back() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let address = listener.local_addr().expect("it has a port");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            _ = answer(stream);
        }
    });
    let source = include_str!("../../../mosaic_interp/tests/http/bodies.mos");
    let source = source.replace("http://server.example", &format!("http://{address}"));
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bodies.mos");
    std::fs::write(&file, source).expect("a file for a test");
    let source = Case::new(&file)
        .read()
        .unwrap_or_else(|why| panic!("{why}"));
    let native = Native::new(&root());
    for kind in [Kind::Checked, Kind::Release] {
        let made = native.build_with(&source, kind);
        let made = made.unwrap_or_else(|why| panic!("{why}"));
        let printed = made.run_with_server().unwrap_or_else(|why| panic!("{why}"));
        let expected = include_str!("../../../mosaic_interp/tests/http/bodies.txt");
        assert_eq!(printed, expected, "{kind:?}");
        made.remove();
    }
}
