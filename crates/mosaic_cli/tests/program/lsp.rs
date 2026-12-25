//! `mosaic lsp`, as an editor uses it. `mosaic_lsp` has the tests of what it answers.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::common::Folder;

struct Editor {
    server: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Editor {
    fn new(folder: &Folder, words: &[&str]) -> Self {
        let mut command = folder.command(words);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut server = command.spawn().expect("the program starts");
        let to = server.stdin.take();
        let from = BufReader::new(server.stdout.take().expect("it is piped"));
        Self { server, to, from }
    }

    fn send(&mut self, message: Json) {
        let text = message.to_string();
        let to = self.to.as_mut().expect("it is running");
        write!(to, "Content-Length: {}\r\n\r\n{text}", text.len()).expect("it listens");
        to.flush().expect("it listens");
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.send(obj! { "jsonrpc" => "2.0", "method" => method, "params" => params });
    }

    fn read(&mut self) -> Json {
        let mut length = 0;
        loop {
            let mut line = String::new();
            self.from.read_line(&mut line).expect("a line");
            assert!(!line.is_empty(), "it has ended");
            match line.trim_end().strip_prefix("Content-Length: ") {
                Some(number) => length = number.parse().expect("a number"),
                None if line == "\r\n" => break,
                None => panic!("not a header: {line}"),
            }
        }
        let mut body = vec![0; length];
        self.from.read_exact(&mut body).expect("a message");
        Json::parse(&String::from_utf8(body).expect("UTF-8")).expect("JSON")
    }

    /// Reads until a message is what is waited for.
    fn until(&mut self, is_it: impl Fn(&Json) -> bool) -> Json {
        loop {
            let message = self.read();
            if is_it(&message) {
                return message;
            }
        }
    }

    fn request(&mut self, id: i64, method: &str, params: Json) -> Json {
        self.send(obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => params });
        let answer = self.until(|message| message.get("id").and_then(Json::as_i64) == Some(id));
        let result = answer.get("result").cloned();
        result.unwrap_or_else(|| panic!("{method}: {answer}"))
    }

    /// The code that it ends with, and what it has complained about.
    fn end(mut self) -> (Option<i32>, String) {
        self.to = None;
        let mut errors = String::new();
        let mut output = self.server.stderr.take().expect("it is piped");
        output.read_to_string(&mut errors).expect("text");
        (self.server.wait().expect("it ends").code(), errors)
    }
}

#[test]
fn serves_an_editor() {
    let folder = Folder::package("func f() -> int = 1\n");
    for words in [&["lsp"][..], &["lsp", "--stdio"]] {
        let mut editor = Editor::new(&folder, words);
        let path = folder.path().to_str().expect("text");
        let uri = format!(
            "file://{}/src/main.mos",
            path.replace(' ', "%20").replace('ö', "%C3%B6")
        );
        let started = editor.request(1, "initialize", obj! { "capabilities" => obj! {} });
        let version = started.at("serverInfo.version").and_then(Json::as_str);
        assert_eq!(version, Some(env!("CARGO_PKG_VERSION")));
        editor.notify("initialized", obj! {});
        let document = obj! {
            "uri" => uri.as_str(),
            "languageId" => "mosaic",
            "version" => 1,
            "text" => "func name() -> string = \"a\"\nfunc f() -> int = nam",
        };
        editor.notify("textDocument/didOpen", obj! { "textDocument" => document });
        let told = editor.until(|message| {
            message.get("method").and_then(Json::as_str) == Some("textDocument/publishDiagnostics")
        });
        assert_eq!(
            told.at("params.uri").and_then(Json::as_str),
            Some(uri.as_str())
        );
        let code = told.at("params.diagnostics.0.code").and_then(Json::as_str);
        assert_eq!(code, Some("name.unknown"), "{told}");
        let params = obj! {
            "textDocument" => obj! { "uri" => uri.as_str() },
            "position" => obj! { "line" => 1, "character" => 21 },
        };
        let list = editor.request(2, "textDocument/completion", params);
        let first = list.at("items.0.label").and_then(Json::as_str);
        assert_eq!(first, Some("name"), "{list}");
        editor.request(3, "shutdown", Json::Null);
        editor.notify("exit", Json::Null);
        assert_eq!(editor.end(), (Some(0), String::new()));
    }
}

#[test]
fn ends_with_its_editor() {
    let folder = Folder::package("func f() {}\n");
    let mut editor = Editor::new(&folder, &["lsp"]);
    editor.request(1, "initialize", obj! { "capabilities" => obj! {} });
    assert_eq!(editor.end(), (Some(1), String::new()));
}

#[test]
fn says_why_it_gives_up() {
    let folder = Folder::package("func f() {}\n");
    let text = folder
        .run_with(&["lsp"], "Content-Length: many\r\n\r\n{}")
        .ended(3);
    assert!(text.contains("`Content-Length: many`"), "{text}");
}
