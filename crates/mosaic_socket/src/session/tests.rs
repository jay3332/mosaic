use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use super::*;

/// A connection without encryption, whose waiting is short sleeps.
struct Plain(TcpStream);

impl Stream for Plain {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(into)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn wait(&mut self, _: bool, _: bool, _: Duration) -> io::Result<()> {
        thread::sleep(Duration::from_millis(1));
        Ok(())
    }
}

const QUICK: Times = Times {
    question: Duration::from_millis(500),
    silence: Duration::from_millis(100),
    patience: Duration::from_millis(100),
    parting: Duration::from_millis(200),
};

/// Runs a connection to a server that does `answer` when it has the question, and gives what the program hears.
fn with(
    answer: impl FnOnce(TcpStream, String) + Send + 'static,
) -> (Arc<Shared>, Receiver<(u64, News)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        let (_, key) = head.split_once("Sec-WebSocket-Key: ").unwrap();
        let key = protocol::accepted(key.lines().next().unwrap());
        answer(stream, key);
    });
    let (to, from) = channel();
    let to = std::sync::Mutex::new(to);
    let shared = Shared::new(Arc::new(move |key, news| {
        let _ = to.lock().unwrap().send((key, news));
    }));
    let there = shared.clone();
    thread::spawn(move || {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_nonblocking(true).unwrap();
        let call = Call {
            url: format!("ws://127.0.0.1:{port}/"),
            protocols: Vec::new(),
            agent: String::new(),
        };
        run(Plain(stream), &call, 1, &there, QUICK);
        // Nothing comes after the end.
        there.answer(99, News::Done);
    });
    (shared, from)
}

fn yes(stream: &mut TcpStream, key: &str, more: &[u8]) {
    let mut text = format!("HTTP/1.1 101 Yes\r\nUpgrade: websocket\r\nConnection: upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n").into_bytes();
    text.extend(more);
    stream.write_all(&text).unwrap();
}

fn next(from: &Receiver<(u64, News)>) -> (u64, News) {
    from.recv_timeout(Duration::from_secs(10))
        .expect("something")
}

const BROKE: News = News::Closed(BROKEN, String::new());

#[test]
fn a_message_right_behind_the_answer() {
    let (shared, from) = with(|mut stream, key| {
        yes(&mut stream, &key, b"\x81\x02hi\x88\x02\x0f\xa0");
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).unwrap();
    });
    assert_eq!(next(&from), (1, News::Open));
    shared.ask(2);
    assert_eq!(next(&from), (2, News::Text("hi".into())));
    shared.ask(3);
    assert_eq!(next(&from), (3, News::Closed(4000, String::new())));
    assert_eq!(next(&from), (99, News::Done));
}

#[test]
fn servers_that_say_nothing() {
    let (_, from) = with(|stream, _| {
        thread::sleep(Duration::from_secs(2));
        drop(stream);
    });
    let start = Instant::now();
    assert_eq!(next(&from), (1, News::Offline));
    assert!(start.elapsed() >= QUICK.question);
}

/// It is asked once, and doesn't answer.
#[test]
fn a_server_that_is_gone() {
    let (shared, from) = with(|mut stream, key| {
        yes(&mut stream, &key, b"");
        let mut head = [0; 2];
        stream.read_exact(&mut head).unwrap();
        assert_eq!(head, [0x89, 0x80]);
        thread::sleep(Duration::from_secs(2));
    });
    assert_eq!(next(&from), (1, News::Open));
    let start = Instant::now();
    shared.ask(2);
    assert_eq!(next(&from), (2, BROKE));
    assert!(start.elapsed() >= Duration::from_millis(150));
}

/// One that answers stays, however long it says nothing else.
#[test]
fn a_silent_server() {
    let (shared, from) = with(|mut stream, key| {
        yes(&mut stream, &key, b"");
        for _ in 0..4 {
            let mut frame = [0; 6];
            stream.read_exact(&mut frame).unwrap();
            assert_eq!(frame[..2], [0x89, 0x80]);
            stream.write_all(&[0x8a, 0]).unwrap();
        }
        stream.write_all(b"\x81\x05still").unwrap();
        thread::sleep(Duration::from_millis(50));
    });
    assert_eq!(next(&from), (1, News::Open));
    shared.ask(2);
    assert_eq!(next(&from), (2, News::Text("still".into())));
    shared.ask(3);
    assert_eq!(next(&from), (3, BROKE));
}

/// A program that takes nothing holds up the server, and still gets everything.
#[test]
fn a_program_that_is_slow() {
    const COUNT: usize = 400;
    let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let there = sent.clone();
    let (shared, from) = with(move |mut stream, key| {
        yes(&mut stream, &key, b"");
        let mut frame = vec![0x82, 127];
        frame.extend((100_000_u64).to_be_bytes());
        frame.resize(frame.len() + 100_000, 7);
        for _ in 0..COUNT {
            stream.write_all(&frame).unwrap();
            there.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        thread::sleep(Duration::from_millis(500));
    });
    assert_eq!(next(&from), (1, News::Open));
    thread::sleep(Duration::from_millis(600));
    // What the system keeps for a connection is some MB more.
    let ahead = sent.load(std::sync::atomic::Ordering::Relaxed);
    assert!(ahead < COUNT / 2, "{ahead} of {COUNT} were taken");
    for key in 0..COUNT as u64 {
        shared.ask(key);
        assert_eq!(next(&from), (key, News::Bytes(vec![7; 100_000])));
    }
}

/// A server that stops reading: what doesn't leave has no answer, and the connection counts as broken in the end.
#[test]
fn a_server_that_is_slow() {
    let (shared, from) = with(|mut stream, key| {
        yes(&mut stream, &key, b"");
        thread::sleep(Duration::from_secs(3));
    });
    assert_eq!(next(&from), (1, News::Open));
    let mut state = shared.state();
    state.out.push_back((5, Data::Text("small".into())));
    state.out.push_back((6, Data::Bytes(vec![0; 60 << 20])));
    drop(state);
    assert_eq!(next(&from), (5, News::Done));
    shared.ask(7);
    assert_eq!(next(&from), (7, BROKE));
}

#[test]
fn a_program_that_closes() {
    let (shared, from) = with(|mut stream, key| {
        yes(&mut stream, &key, b"");
        let mut frame = [0; 8];
        stream.read_exact(&mut frame).unwrap();
        let code = [frame[6] ^ frame[2], frame[7] ^ frame[3]];
        assert_eq!((frame[0], frame[1], code), (0x88, 0x82, [3, 232]));
        // Late, and nobody hears it.
        stream.write_all(b"\x81\x02hi\x88\x02\x03\xe8").unwrap();
    });
    assert_eq!(next(&from), (1, News::Open));
    shared.ask(2);
    shared.state().is_closing = true;
    assert_eq!(next(&from), (99, News::Done));
}
