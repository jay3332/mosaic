use super::*;

fn call(url: &str, protocols: &[&str]) -> Call {
    Call {
        url: url.to_owned(),
        protocols: protocols.iter().map(|&name| name.to_owned()).collect(),
        agent: "chat/1.0".to_owned(),
    }
}

#[test]
fn hashes_are_right() {
    let hex = |bytes: &[u8]| {
        let digits = sha1(bytes).map(|byte| format!("{byte:02x}"));
        digits.concat()
    };
    // From FIPS 180, and around the places where another block begins.
    assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    assert_eq!(hex(long), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    assert_eq!(hex(&[b'a'; 55]), "c1c8bbdc22796e28c0e15163d20899b65621d65a");
    assert_eq!(hex(&[b'a'; 56]), "c2db330f6083854c99d4b5bfb6e8f29f201be699");
    assert_eq!(hex(&[b'a'; 64]), "0098ba824b5c16427bd7a1122a5a442a25ec644d");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
}

/// The example of the RFC, section 1.3.
#[test]
fn keys_are_answered() {
    let key = key(*b"the sample nonce");
    assert_eq!(key, "dGhlIHNhbXBsZSBub25jZQ==");
    assert_eq!(accepted(&key), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[test]
fn addresses() {
    let read = |url| Address::read(url).map(|a| (a.is_secure, a.host, a.path));
    let good = |secure, host: &str, path: &str| Ok((secure, host.to_owned(), path.to_owned()));
    assert_eq!(read("wss://a.org"), good(true, "a.org", "/"));
    assert_eq!(
        read("WS://a.org:81/b/ä c?d#e"),
        good(false, "a.org:81", "/b/%C3%A4%20c?d")
    );
    assert_eq!(read("ws://a.org?b"), good(false, "a.org", "/?b"));
    assert_eq!(
        read("ws://ada:secret@[::1]:80/"),
        good(false, "[::1]:80", "/")
    );
    for url in [
        "https://a.org",
        "a.org",
        "",
        "ws://",
        "ws:///a",
        "ws://:80",
        "ws://ä.org",
        "ws://a b/",
    ] {
        assert!(read(url).is_err(), "{url:?}");
    }
    // Nothing can be added to the question.
    assert_eq!(read("ws://a/\r\nX: y"), good(false, "a", "/%0D%0AX:%20y"));
    assert!(read("ws://a\r\nX:y/").is_err());
}

#[test]
fn protocols_are_words() {
    assert_eq!(problem(&call("ws://a", &["chat.v2", "chat"])), None);
    for names in [
        &["a", "a"][..],
        &[""],
        &["a b"],
        &["a,b"],
        &["a\r\nb"],
        &["ä"],
    ] {
        assert!(problem(&call("ws://a", names)).is_some(), "{names:?}");
    }
}

const YES: &str = "HTTP/1.1 101 Switching Protocols\r\nupgrade: WebSocket\r\nConnection: keep-alive, Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n";
const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

#[test]
fn answers_of_servers() {
    let names = ["chat".to_owned(), "log".to_owned()];
    let said = |text: &str| said(text.as_bytes(), KEY, &names);
    let yes = format!("{YES}\r\n");
    assert_eq!(said(&format!("{yes}more")), Said::Yes(yes.len()));
    for end in 0..yes.len() {
        assert_eq!(said(&yes[..end]), Said::More, "{end}");
    }
    let with = |line: &str| said(&format!("{YES}{line}\r\n\r\n"));
    assert!(matches!(with("Sec-WebSocket-Protocol: log"), Said::Yes(_)));
    for line in [
        "Sec-WebSocket-Protocol: other",
        "Sec-WebSocket-Protocol: chat, log",
        "Sec-WebSocket-Extensions: permessage-deflate",
        "Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=",
    ] {
        assert!(matches!(with(line), Said::Wrong(_)), "{line}");
    }
    for (from, to) in [
        ("s3pP", "S3pP"),
        ("upgrade: WebSocket\r\n", ""),
        ("keep-alive, Upgrade", "keep-alive"),
        ("HTTP/1.1 101", "SSH-2.0"),
    ] {
        let text = yes.replace(from, to);
        assert!(matches!(said(&text), Said::Wrong(_)), "{text}");
    }
    assert_eq!(
        said("HTTP/1.1 403 Forbidden\r\nA: b\r\n\r\n"),
        Said::No(403)
    );
    assert_eq!(said("HTTP/1.1 200 OK\r\n\r\n"), Said::No(200));
    assert!(matches!(
        said(&"a".repeat(LARGEST_ANSWER + 1)),
        Said::Wrong(_)
    ));
}

#[test]
fn questions() {
    let call = call("ws://a.org:81/b?c", &["chat", "log"]);
    let text = question(&Address::read(&call.url).unwrap(), KEY, &call);
    assert_eq!(
        text,
        "GET /b?c HTTP/1.1\r\nHost: a.org:81\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Protocol: chat, log\r\nUser-Agent: chat/1.0\r\n\r\n"
    );
}

/// The example of the RFC, section 5.7, and each way to write the length.
#[test]
fn frames_are_masked() {
    let mut out = Vec::new();
    write(&mut out, Kind::Text, b"Hello", [0x37, 0xfa, 0x21, 0x3d]);
    let wanted = [
        0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58,
    ];
    assert_eq!(out, wanted);
    for (length, head) in [
        (125, &[0x82, 0xfd][..]),
        (126, &[0x82, 0xfe, 0, 126]),
        (65535, &[0x82, 0xfe, 0xff, 0xff]),
        (65536, &[0x82, 0xff, 0, 0, 0, 0, 0, 1, 0, 0]),
    ] {
        out.clear();
        write(&mut out, Kind::Bytes, &vec![0; length], [1, 2, 3, 4]);
        assert_eq!(&out[..head.len()], head);
        assert_eq!(out.len(), head.len() + 4 + length);
        assert_eq!(out[head.len() + 4..head.len() + 9], [1, 2, 3, 4, 1]);
    }
}

/// A frame of a server.
fn frame(first: u8, data: &[u8]) -> Vec<u8> {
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
    out
}

/// What a reader makes of bytes that come in pieces of a size.
fn events(bytes: &[u8], size: usize) -> (Vec<Event>, Option<Wrong>) {
    let mut reader = Reader::default();
    let mut found = Vec::new();
    for piece in bytes.chunks(size) {
        reader.feed(piece);
        loop {
            match reader.read() {
                Ok(Some(event)) => found.push(event),
                Ok(None) => break,
                Err(wrong) => return (found, Some(wrong)),
            }
        }
    }
    (found, None)
}

#[test]
fn messages_in_pieces_of_any_size() {
    let long = vec![7; 70_000];
    let bytes = [
        frame(0x81, b"one"),
        // A text in three parts, cut in a character, with messages about the connection in between.
        frame(0x01, b"b\xc3"),
        frame(0x89, b"there?"),
        frame(0x00, b"\xa4"),
        frame(0x8a, b""),
        frame(0x80, b"r"),
        frame(0x82, &[1; 126]),
        frame(0x81, b""),
        frame(0x82, &long),
        frame(0x88, b"\x03\xe9later"),
    ]
    .concat();
    let wanted = [
        Event::Text("one".into()),
        Event::Ping(b"there?".to_vec()),
        Event::Pong,
        Event::Text("bär".into()),
        Event::Bytes(vec![1; 126]),
        Event::Text(String::new()),
        Event::Bytes(long),
        Event::Close(1001, "later".into()),
    ];
    for size in [1, 2, 3, 7, 125, 4096, bytes.len()] {
        assert_eq!(events(&bytes, size), (wanted.to_vec(), None), "{size}");
    }
}

#[test]
fn servers_that_are_wrong() {
    let large = [&[0x82, 127][..], &(LARGEST as u64 + 1).to_be_bytes()].concat();
    let negative = [&[0x82, 127][..], &u64::MAX.to_be_bytes()].concat();
    let in_parts = [
        frame(0x02, &[0; 10]),
        [&[0x80, 127][..], &(LARGEST as u64).to_be_bytes()].concat(),
    ]
    .concat();
    for (bytes, code) in [
        (frame(0xc1, b"a"), 1002),
        (vec![0x81, 0x81, 1, 2, 3, 4, 5], 1002),
        (frame(0x83, b""), 1002),
        (frame(0x8b, b""), 1002),
        // An end without a start, and a start in the middle.
        (frame(0x80, b""), 1002),
        ([frame(0x01, b"a"), frame(0x81, b"b")].concat(), 1002),
        // About the connection: in parts, or too long.
        (frame(0x09, b""), 1002),
        (frame(0x89, &[0; 126]), 1002),
        (frame(0x81, b"\xff"), 1007),
        (frame(0x81, b"\xed\xa0\x80"), 1007),
        (frame(0x81, b"\xc3"), 1007),
        (frame(0x88, b"\x03"), 1002),
        (frame(0x88, b"\x03\xed"), 1002),
        (frame(0x88, b"\x03\xee"), 1002),
        (frame(0x88, b"\x00\x01"), 1002),
        (frame(0x88, b"\x13\x88"), 1002),
        (frame(0x88, b"\x03\xe8\xff"), 1007),
        (large, 1009),
        (negative, 1009),
        (in_parts, 1009),
    ] {
        let (found, wrong) = events(&bytes, 1);
        assert_eq!(found, [], "{bytes:?}");
        assert_eq!(wrong.map(|wrong| wrong.0), Some(code), "{bytes:?}");
    }
}

#[test]
fn how_connections_end() {
    let end = |data: &[u8]| events(&frame(0x88, data), 100).0;
    assert_eq!(end(b""), [Event::Close(1005, String::new())]);
    assert_eq!(end(b"\x03\xe8"), [Event::Close(1000, String::new())]);
    assert_eq!(end(b"\x0f\xa1bye"), [Event::Close(4001, "bye".into())]);
    assert_eq!(closing(1000, ""), [3, 232]);
    let long = closing(1000, &"ä".repeat(100));
    assert_eq!(long.len(), 124);
    assert!(std::str::from_utf8(&long[2..]).is_ok());
}
