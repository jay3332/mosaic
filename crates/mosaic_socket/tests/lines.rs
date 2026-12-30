//! Real connections, as programs have them, to a server on this computer.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mosaic_socket::server::Server;
use mosaic_socket::{Call, Data, Lines, News};

fn lines() -> (Lines, Receiver<(u64, News)>) {
    let (to, from) = channel();
    let to = Mutex::new(to);
    let tell = Arc::new(move |key, news| {
        let _ = to.lock().unwrap().send((key, news));
    });
    (Lines::new(tell), from)
}

fn call(url: String) -> Call {
    Call {
        url,
        protocols: vec!["chat".into()],
        agent: String::new(),
    }
}

fn next(from: &Receiver<(u64, News)>) -> (u64, News) {
    from.recv_timeout(Duration::from_secs(20))
        .expect("something")
}

fn text(text: &str) -> Data {
    Data::Text(text.to_owned())
}

/// Sends a text and gives what comes back.
fn asked(lines: &mut Lines, from: &Receiver<(u64, News)>, what: &str) -> News {
    lines.send(1, 100, text(what));
    lines.receive(1, 101);
    loop {
        match next(from) {
            (101, news) => return news,
            other => assert_eq!(other, (100, News::Done)),
        }
    }
}

#[test]
fn a_conversation() {
    let server = Server::start().unwrap();
    let (mut lines, from) = lines();
    lines.open(1, 1, call(server.url("/room?a=b")));
    assert_eq!(next(&from), (1, News::Open));
    for what in ["hello", "", "grüße 🌱", &"long ".repeat(40_000)] {
        assert_eq!(asked(&mut lines, &from, what), News::Text(what.to_owned()));
    }
    assert_eq!(asked(&mut lines, &from, "ping"), News::Text("pong".into()));
    assert_eq!(
        asked(&mut lines, &from, "parts"),
        News::Text("one ä three".into())
    );
    let data: Vec<u8> = (0..5_000_000_u32).map(|i| (i % 251) as u8).collect();
    lines.send(1, 5, Data::Bytes(data.clone()));
    lines.receive(1, 6);
    assert_eq!(next(&from), (5, News::Done));
    assert_eq!(next(&from), (6, News::Bytes(data)));
    lines.close(1);
    mosaic_socket::finish();
    let start = Instant::now();
    while server.log().last().is_none_or(|last| last != "closed 1000") {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            server.log().last()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(server.log()[0], "GET /room?a=b");
}

#[test]
fn ends() {
    let server = Server::start().unwrap();
    // Windows, macOS and iOS only know that something is.
    let wrong = if cfg!(any(windows, target_vendor = "apple")) {
        "it sent something that isn't allowed"
    } else {
        "it uses bits that mean nothing"
    };
    for (what, end) in [
        ("close 1001 later", News::Closed(1001, "later".into())),
        ("close 4000", News::Closed(4000, String::new())),
        ("drop", News::Closed(1006, String::new())),
        (
            "broken",
            News::Failed(format!(
                "The connection was closed because of the server: {wrong}"
            )),
        ),
    ] {
        let (mut lines, from) = lines();
        lines.open(1, 1, call(server.url("/")));
        assert_eq!(next(&from), (1, News::Open));
        assert_eq!(asked(&mut lines, &from, what), end, "{what}");
    }
}

#[test]
fn servers_that_are_not_there() {
    let server = Server::start().unwrap();
    let (mut lines, from) = lines();
    lines.open(1, 1, call(server.url("/status/403")));
    assert_eq!(next(&from), (1, News::Refused(403)));
    // Nobody listens at this port, which was free a moment ago.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    lines.open(2, 2, call(format!("ws://127.0.0.1:{port}")));
    assert_eq!(next(&from), (2, News::Offline));
    lines.open(3, 3, call("http://127.0.0.1".into()));
    assert!(matches!(next(&from), (3, News::Impossible(_))));
}

#[test]
fn many_messages_in_one_go() {
    const COUNT: u64 = 100_000;
    let server = Server::start().unwrap();
    let (mut lines, from) = lines();
    lines.open(1, 1, call(server.url("/")));
    assert_eq!(next(&from), (1, News::Open));
    lines.send(1, 2, text(&format!("many {COUNT}")));
    assert_eq!(next(&from), (2, News::Done));
    for i in 0..COUNT {
        lines.receive(1, i);
        assert_eq!(next(&from), (i, News::Text(i.to_string())));
    }
}
