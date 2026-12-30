//! A small WebSocket server on 127.0.0.1, for tests of everything that uses sockets. It sends back what it gets, and does what some texts say.
//!
//! | Text | What it does |
//! | --- | --- |
//! | `close 1001 later` | Closes with this code and reason |
//! | `drop` | Ends the connection without a word |
//! | `many 1000` | Sends the numbers from 0 to 999, each as a text |
//! | `ping` | Asks whether the client is there, and sends `pong` when it has answered |
//! | `parts` | Sends a text in three parts, with a question in between |
//! | `broken` | Sends something that no server may send |
//! | `count` | Sends how many connections there were |
//!
//! With the path `/status/403` it refuses with this status.

use std::io::{self, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use crate::protocol::accepted;

/// Answers until the program ends.
#[derive(Debug)]
pub struct Server {
    port: u16,
    seen: Arc<Seen>,
}

#[derive(Debug, Default)]
struct Seen {
    connections: AtomicUsize,
    /// Heads of questions, texts, and `closed 1000`, in order.
    log: Mutex<Vec<String>>,
}

impl Seen {
    fn note(&self, what: String) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.push(what);
    }
}

impl Server {
    /// Starts one at a port that is free.
    ///
    /// # Errors
    /// If the system has none.
    pub fn start() -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let seen = Arc::new(Seen::default());
        let all = seen.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let seen = all.clone();
                // A connection that breaks is what many tests want.
                thread::spawn(move || drop(serve(stream, &seen)));
            }
        });
        Ok(Self { port, seen })
    }

    /// The address with a path: `ws://127.0.0.1:4000/path`.
    pub fn url(&self, path: &str) -> String {
        format!("ws://127.0.0.1:{}{path}", self.port)
    }

    /// What has come until now: the first lines of questions, texts, `N bytes`, and `closed 1000`.
    pub fn log(&self) -> Vec<String> {
        let log = self.seen.log.lock();
        log.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

const TEXT: u8 = 1;
const BYTES: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

fn send(stream: &mut TcpStream, first: u8, data: &[u8]) -> io::Result<()> {
    let mut out = vec![first];
    match data.len() {
        length @ 0..126 => out.push(length as u8),
        length @ 126..0x1_0000 => {
            out.push(126);
            out.extend((length as u16).to_be_bytes());
        }
        length => {
            out.push(127);
            out.extend((length as u64).to_be_bytes());
        }
    }
    out.extend(data);
    stream.write_all(&out)
}

fn receive(stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0; 2];
    stream.read_exact(&mut head)?;
    let is_masked = head[1] & 0x80 != 0;
    if head[0] & 0x80 == 0 || !is_masked {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let length = match head[1] & 127 {
        126 => {
            let mut bytes = [0; 2];
            stream.read_exact(&mut bytes)?;
            u64::from(u16::from_be_bytes(bytes))
        }
        127 => {
            let mut bytes = [0; 8];
            stream.read_exact(&mut bytes)?;
            u64::from_be_bytes(bytes)
        }
        length => length.into(),
    };
    let mut mask = [0; 4];
    stream.read_exact(&mut mask)?;
    let mut data = Vec::new();
    stream.take(length).read_to_end(&mut data)?;
    for (i, byte) in data.iter_mut().enumerate() {
        *byte ^= mask[i % 4];
    }
    Ok((head[0] & 15, data))
}

fn serve(mut stream: TcpStream, seen: &Seen) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        reader.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let value = |wanted: &str| {
        let mut lines = head.lines().filter_map(|line| line.split_once(':'));
        let found = lines.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        found.map(|(_, value)| value.trim().to_owned())
    };
    let path = head.split(' ').nth(1).unwrap_or_default();
    seen.note(format!("GET {path}"));
    if let Some(status) = path.strip_prefix("/status/") {
        return write!(stream, "HTTP/1.1 {status} No\r\nContent-Length: 0\r\n\r\n");
    }
    let count = seen.connections.fetch_add(1, Ordering::Relaxed) + 1;
    let accept = accepted(&value("sec-websocket-key").unwrap_or_default());
    let protocol = value("sec-websocket-protocol").map_or_else(String::new, |names| {
        let first = names.split(',').next().unwrap_or_default();
        format!("Sec-WebSocket-Protocol: {first}\r\n")
    });
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n{protocol}\r\n"
    )?;
    loop {
        let (kind, data) = receive(&mut reader)?;
        match kind {
            TEXT => {
                let text = String::from_utf8_lossy(&data).into_owned();
                seen.note(text.clone());
                let (word, rest) = text.split_once(' ').unwrap_or((&text, ""));
                match word {
                    "close" => {
                        let (code, why) = rest.split_once(' ').unwrap_or((rest, ""));
                        let code: u16 = code.parse().unwrap_or(1000);
                        let why = [&code.to_be_bytes(), why.as_bytes()].concat();
                        send(&mut stream, 0x80 | CLOSE, &why)?;
                    }
                    "drop" => return Ok(()),
                    "many" => {
                        for i in 0..rest.parse().unwrap_or(0) {
                            send(&mut stream, 0x80 | TEXT, i.to_string().as_bytes())?;
                        }
                    }
                    "ping" => send(&mut stream, 0x80 | PING, b"there?")?,
                    "parts" => {
                        send(&mut stream, TEXT, b"one \xc3")?;
                        send(&mut stream, 0x80 | PING, b"")?;
                        send(&mut stream, 0, b"\xa4 ")?;
                        send(&mut stream, 0x80, b"three")?;
                    }
                    "broken" => send(&mut stream, 0xf0 | TEXT, b"")?,
                    "count" => send(&mut stream, 0x80 | TEXT, count.to_string().as_bytes())?,
                    _ => send(&mut stream, 0x80 | TEXT, &data)?,
                }
            }
            BYTES => {
                seen.note(format!("{} bytes", data.len()));
                send(&mut stream, 0x80 | BYTES, &data)?;
            }
            PONG if data == b"there?" => send(&mut stream, 0x80 | TEXT, b"pong")?,
            PING => send(&mut stream, 0x80 | PONG, &data)?,
            CLOSE => {
                let code = match data[..] {
                    [a, b, ..] => u16::from_be_bytes([a, b]),
                    _ => 1005,
                };
                seen.note(format!("closed {code}"));
                // Who has closed first gets no second answer from us, but the end of the connection.
                let _ = send(&mut stream, 0x80 | CLOSE, &data);
                return Ok(());
            }
            _ => {}
        }
    }
}
