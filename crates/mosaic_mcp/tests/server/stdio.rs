//! Lines, whole and broken.

use std::io::{self, BufReader, Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::common::{Folder, answer, call, code, lines, meta, old, request, said};

#[test]
fn newer_clients() {
    let folder = Folder::package();
    let answers = folder.talk(lines(&[
        request(1, "server/discover", obj! {}),
        request("two", "tools/list", obj! {}),
        request(
            3,
            "resources/read",
            obj! { "uri" => "skill://mosaic/SKILL.md" },
        ),
        request(4, "resources/read", obj! { "uri" => "file:///etc/passwd" }),
        request(5, "ping", obj! {}),
        request(6, "skills/get", obj! { "uri" => "skill://mosaic/SKILL.md" }),
        request(
            7,
            "skills/get",
            obj! { "uri" => "skill://mosaic/references/state.md" },
        ),
        request(8, "tools/list", obj! { "cursor" => "2" }),
        request(9, "tools/call", obj! { "name" => "chek" }),
        request(10, "tools/call", obj! {}),
    ]));
    assert_eq!(answers.len(), 10);
    let begun = answer(&answers, 1);
    assert_eq!(begun.at("result.resultType"), Some(&"complete".into()));
    assert_eq!(
        begun.at("result.supportedVersions.0"),
        Some(&"2026-07-28".into())
    );
    let server = begun
        .at("result._meta")
        .and_then(|meta| meta.get("io.modelcontextprotocol/serverInfo"));
    assert_eq!(
        server.and_then(|server| server.get("name")),
        Some(&"mosaic".into())
    );
    let tools = answer(&answers, "two")
        .at("result.tools")
        .and_then(Json::as_arr);
    assert_eq!(tools.map(<[Json]>::len), Some(10));
    let guide = answer(&answers, 3)
        .at("result.contents.0.text")
        .and_then(Json::as_str);
    assert!(guide.is_some_and(|text| text.starts_with("---\nname: mosaic\n")));
    assert_eq!(code(answer(&answers, 4)), Some(-32602));
    assert_eq!(code(answer(&answers, 5)), Some(-32601));
    assert_eq!(
        answer(&answers, 6).at("result.skill.frontmatter.name"),
        Some(&"mosaic".into())
    );
    for id in 7..=10 {
        assert_eq!(code(answer(&answers, id)), Some(-32602), "{id}");
    }
}

#[test]
fn older_clients() {
    let folder = Folder::package();
    for (asked, spoken) in [
        ("2025-11-25", "2025-11-25"),
        ("2024-11-05", "2024-11-05"),
        ("2099-01-01", "2025-11-25"),
    ] {
        let answers = folder.talk(lines(&[
            old(1, "ping", obj! {}),
            old(2, "initialize", obj! { "protocolVersion" => asked }),
            obj! { "jsonrpc" => "2.0", "method" => "notifications/initialized" },
            old(3, "tools/list", Json::Null),
            old(4, "resources/read", obj! { "uri" => "nothing" }),
            old(5, "tools/call", obj! { "name" => "check" }),
            old(6, "server/discover", obj! {}),
        ]));
        assert_eq!(answers.len(), 6);
        let begun = answer(&answers, 2);
        assert_eq!(begun.at("result.protocolVersion"), Some(&spoken.into()));
        assert_eq!(begun.at("result.serverInfo.name"), Some(&"mosaic".into()));
        // What came later isn't there for them.
        assert_eq!(answer(&answers, 3).at("result.resultType"), None);
        assert_eq!(code(answer(&answers, 4)), Some(-32002));
        assert!(said(answer(&answers, 5)).1.contains("1 error"));
        assert_eq!(code(answer(&answers, 6)), Some(-32601));
    }
}

#[test]
fn requests_that_dont_say_what_they_speak() {
    let folder = Folder::package();
    let mut future = request(2, "tools/list", obj! {});
    let mut bare = request(3, "tools/list", obj! {});
    for (request, new) in [
        (&mut future, meta("2027-01-01")),
        (
            &mut bare,
            obj! { "io.modelcontextprotocol/protocolVersion" => "2026-07-28" },
        ),
    ] {
        let Json::Obj(fields) = request else {
            unreachable!()
        };
        fields[3].1 = obj! { "_meta" => new };
    }
    let answers = folder.talk(lines(&[old(1, "tools/list", obj! {}), future, bare]));
    assert_eq!(code(answer(&answers, 1)), Some(-32602));
    let refused = answer(&answers, 2);
    assert_eq!(code(refused), Some(-32022));
    assert_eq!(
        refused.at("error.data.supported.0"),
        Some(&"2026-07-28".into())
    );
    assert_eq!(
        refused.at("error.data.requested"),
        Some(&"2027-01-01".into())
    );
    assert_eq!(code(answer(&answers, 3)), Some(-32602));
}

#[test]
fn damaged_lines() {
    let folder = Folder::package();
    let last = request(1, "tools/list", obj! {}).to_string();
    let deep = "[".repeat(200_000);
    let deep_arguments = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"check","arguments":{}1{}}}}}"#,
        "[".repeat(300),
        "]".repeat(300)
    );
    let mut input = Vec::new();
    for line in [
        &b"hello"[..],
        b"{\"jsonrpc\":\"2.0\",\"id\":1,",
        b"\xff\xfe\x00",
        b"",
        b"   ",
        b"[]",
        b"{}",
        b"\0",
        deep.as_bytes(),
        // An answer to a question that nobody has asked, and notifications that nobody knows.
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}",
        b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/what\"}",
        b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\"}",
        b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{\"requestId\":77}}",
        deep_arguments.as_bytes(),
        // The last line has no end.
        last.as_bytes(),
    ] {
        input.extend_from_slice(line);
        input.push(b'\n');
    }
    input.pop();
    let answers = folder.talk(input);
    let without = answers.iter().filter(|answer| answer.get("id").is_none());
    let codes: Vec<_> = without.filter_map(code).collect();
    assert_eq!(
        codes,
        [-32700, -32700, -32700, -32600, -32600, -32700, -32700]
    );
    assert_eq!(code(answer(&answers, 2)), Some(-32602), "it has no `_meta`");
    assert!(answer(&answers, 1).get("result").is_some());
    assert_eq!(answers.len(), 9);
}

#[test]
fn huge_lines() {
    let folder = Folder::package();
    let huge = call(1, "docs", obj! { "words" => "x".repeat(50 << 20) });
    let large = call(2, "docs", obj! { "words" => "x ".repeat(400_000) });
    let answers = folder.talk(lines(&[huge, large, call(3, "check", obj! {})]));
    assert_eq!(answers.len(), 3);
    assert_eq!(
        (code(&answers[0]), answers[0].get("id")),
        (Some(-32600), None)
    );
    // What is wrong with a call isn't repeated in full.
    assert!(answer(&answers, 2).to_string().len() < 2000);
    assert!(said(answer(&answers, 3)).1.contains("1 error"));
}

/// Gives what comes from a channel, piece by piece.
struct Pieces(mpsc::Receiver<Vec<u8>>, Vec<u8>);

impl Read for Pieces {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.1.is_empty() {
            self.1 = self.0.recv().unwrap_or_default();
        }
        let count = self.1.len().min(buffer.len());
        buffer[..count].copy_from_slice(&self.1[..count]);
        self.1.drain(..count);
        Ok(count)
    }
}

/// Sends each line that is written.
struct Told(mpsc::Sender<Json>, Vec<u8>);

impl Write for Told {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.1.extend_from_slice(bytes);
        while let Some(end) = self.1.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.1.drain(..=end).collect();
            let text = String::from_utf8(line).expect("UTF-8");
            let message = Json::parse(&text).expect("a line is a message");
            let _ = self.0.send(message);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn lines_in_pieces() {
    let folder = Folder::package();
    let project = folder.project();
    let ((to, input), (output, from)) = (mpsc::channel(), mpsc::channel());
    let server = thread::spawn(move || {
        mosaic_mcp::serve(
            BufReader::new(Pieces(input, Vec::new())),
            Told(output, Vec::new()),
            project,
        )
    });
    let wait = Duration::from_secs(20);
    // In the middle of a letter, too.
    let text = lines(&[
        call(1, "docs", obj! { "words" => "größe" }),
        call(2, "check", obj! {}),
    ]);
    for byte in text.bytes() {
        to.send(vec![byte]).expect("it listens");
    }
    for id in 1..=2 {
        let message = from.recv_timeout(wait).expect("an answer");
        assert_eq!(message.get("id"), Some(&id.into()));
    }
    // It answers while the input is open, and a client that waits for changes hears of nothing until the end.
    let listen = request(
        3,
        "subscriptions/listen",
        obj! { "notifications" => obj! {} },
    );
    to.send(lines(&[listen]).into()).expect("it listens");
    let begun = from.recv_timeout(wait).expect("a beginning");
    assert_eq!(
        begun.get("method"),
        Some(&"notifications/subscriptions/acknowledged".into())
    );
    drop(to);
    let ended = from.recv_timeout(wait).expect("an end");
    assert_eq!(ended.get("id"), Some(&3.into()));
    assert!(ended.get("result").is_some());
    server.join().expect("no panic").expect("no error");
}

#[test]
fn many_at_once() {
    let folder = Folder::package();
    let mut messages = Vec::new();
    for id in 0..400 {
        messages.push(match id % 4 {
            0 => call(id, "check", obj! {}),
            1 => call(id, "icons", obj! { "words" => "arrow" }),
            2 => call(id, "check", obj! { "path" => "nowhere" }),
            _ => request(id, "resources/list", obj! {}),
        });
    }
    // More than can wait, all of them before the end of the input.
    let answers = folder.talk(lines(&messages));
    assert_eq!(answers.len(), 400);
    for id in 0..400 {
        let answer = answer(&answers, id);
        match id % 4 {
            0 => assert!(said(answer).1.contains("1 error")),
            1 => assert!(!said(answer).0),
            2 => assert!(said(answer).0),
            _ => assert!(answer.at("result.resources").is_some()),
        }
    }
    // Calls keep their order.
    let calls = answers
        .iter()
        .filter(|answer| answer.at("result.content").is_some());
    let ids: Vec<_> = calls
        .filter_map(|answer| answer.get("id")?.as_i64())
        .collect();
    assert!(ids.is_sorted());
}

#[test]
fn an_id_twice() {
    let folder = Folder::package();
    let twice = lines(&[
        call(1, "check", obj! {}),
        call(1, "check", obj! {}),
        call("1", "check", obj! {}),
    ]);
    let answers = folder.talk(twice);
    let of: Vec<_> = answers
        .iter()
        .filter(|answer| answer.get("id") == Some(&1.into()))
        .collect();
    assert_eq!(
        of.iter()
            .filter(|answer| code(answer) == Some(-32600))
            .count(),
        1
    );
    assert_eq!(of.len(), 2);
    // A text isn't the number that it looks like.
    assert!(!said(answer(&answers, "1")).0);
}

#[test]
fn canceled_calls() {
    let folder = Folder::package();
    // The first ones take long enough for the last line to be read before the turn of the last call.
    let mut messages: Vec<Json> = (0..20)
        .map(|id| call(id, "docs", obj! { "words" => "pick a date" }))
        .collect();
    messages.push(call("last", "fix", obj! {}));
    messages.push(obj! {
        "jsonrpc" => "2.0",
        "method" => "notifications/cancelled",
        "params" => obj! { "requestId" => "last" },
    });
    let before = folder.read("src/main.mos");
    let answers = folder.talk(lines(&messages));
    assert_eq!(answers.len(), 20);
    assert_eq!(folder.read("src/main.mos"), before);
}

#[test]
fn a_client_that_is_gone() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let folder = Folder::package();
    // The input never ends by itself.
    let line = lines(&[request(1, "tools/list", obj! {})]);
    let input = BufReader::new(Forever(line.into_bytes(), 0));
    mosaic_mcp::serve(input, Closed, folder.project()).expect("it ends");
}

struct Forever(Vec<u8>, usize);

impl Read for Forever {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        for byte in &mut *buffer {
            *byte = self.0[self.1 % self.0.len()];
            self.1 += 1;
        }
        Ok(buffer.len())
    }
}
