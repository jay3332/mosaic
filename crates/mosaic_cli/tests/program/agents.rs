//! `mosaic mcp` and `mosaic skills`. `mosaic_mcp` has the tests of what the server answers and of what is written.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::Stdio;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::common::Folder;

fn call(tool: &str, arguments: Json) -> String {
    let params = obj! { "name" => tool, "arguments" => arguments };
    let begin =
        obj! { "jsonrpc" => "2.0", "id" => 1, "method" => "initialize", "params" => obj! {} };
    let call = obj! { "jsonrpc" => "2.0", "id" => 2, "method" => "tools/call", "params" => params };
    format!("{begin}\n{call}\n")
}

#[test]
fn serves_an_agent() {
    let folder = Folder::package("func f() -> string = 1\n");
    folder.write("src/deep/other.mos", "func g() {}\n");
    let input = call("check", obj! {});
    let first = folder.run_with(&["mcp"], &input).ended(0);
    assert_eq!(first.lines().count(), 2);
    // Paths begin in the project, wherever it was started.
    assert!(
        first.contains(r#""text":"src/main.mos:1:22 error type.mismatch"#),
        "{first}"
    );
    assert_eq!(
        folder.run_with(&["mcp", "src/deep"], &input).ended(0),
        first
    );
    // It ends with its agent.
    assert_eq!(folder.run_with(&["mcp"], "").ended(0), "");
    let failure = folder.run(&["mcp", "nowhere"]).ended(2);
    assert!(failure.contains("no folder `nowhere`"), "{failure}");
}

/// Starts a server over HTTP. Gives where it is and the word behind that, and what it answers there and without the word.
fn over_http(folder: &Folder, options: &[&str]) -> (String, String, [String; 2]) {
    let mut words = vec!["mcp", "--http", "0"];
    words.extend(options);
    let mut command = folder.command(&words);
    let mut server = command
        .stdout(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut line = String::new();
    BufReader::new(server.stdout.take().expect("it is piped"))
        .read_line(&mut line)
        .expect("a line");
    let address = line.trim_end().strip_prefix("http://");
    let (address, key) = address
        .and_then(|address| address.split_once('/'))
        .expect("an address");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"check"}}"#;
    let answers = [key, "mcp"].map(|path| {
        let mut stream = TcpStream::connect(address).expect("it listens");
        let head = format!(
            "POST /{path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json"
        );
        write!(
            stream,
            "{head}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .expect("it reads");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("an answer");
        answer
    });
    server.kill().expect("it runs");
    server.wait().expect("it ends");
    (address.to_owned(), key.to_owned(), answers)
}

#[test]
fn serves_over_http() {
    let folder = Folder::package("func f() {}\n");
    let (address, key, [answer, without]) = over_http(&folder, &[]);
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    assert!(
        key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{key}"
    );
    assert!(
        answer.starts_with("HTTP/1.1 200 OK") && answer.contains("no problems"),
        "{answer}"
    );
    assert!(without.starts_with("HTTP/1.1 404 "), "{without}");
    // Another one each time, unless somebody has chosen it.
    assert_ne!(over_http(&folder, &[]).1, key);
    let (_, key, [answer, _]) = over_http(&folder, &["--key", "a-Word_1"]);
    assert_eq!(key, "a-Word_1");
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");

    let failure = folder.run(&["mcp", "--http", "x"]).ended(2);
    assert!(failure.contains("isn't a port"), "{failure}");
    let failure = folder.run(&["mcp", "--http", "0", "--key", "a/b"]).ended(2);
    assert!(failure.contains("can't be `a/b`"), "{failure}");
    let failure = folder.run(&["mcp", "--key", "a"]).ended(2);
    assert!(failure.contains("--http 8000 --key"), "{failure}");
}

#[test]
fn installs_the_guides() {
    // The home folder is one of those here, so that nothing of whoever runs the tests is looked at.
    let folder = Folder::new(&[("home/.cline/a", ""), ("project/mosaic.toml", "")]);
    let run = |words: &[&str]| {
        let mut command = folder.command(words);
        command.current_dir(folder.path().join("project"));
        for name in ["HOME", "USERPROFILE"] {
            command.env(name, folder.path().join("home"));
        }
        let output = command.output().expect("the program starts");
        (
            output.status.code(),
            String::from_utf8(output.stdout).expect("text"),
        )
    };
    let (code, text) = run(&["skills"]);
    assert_eq!(code, Some(0));
    assert!(
        text.contains("mosaic-design") && text.contains("mosaic skills --install ."),
        "{text}"
    );
    let (code, text) = run(&["skills", "--install", "."]);
    assert_eq!((code, text.lines().count()), (Some(0), 6), "{text}");
    assert!(text.starts_with("added .agents/skills/mosaic\n"), "{text}");
    assert!(
        folder
            .read("project/.claude/skills/mosaic/SKILL.md")
            .starts_with("---\nname: mosaic\n")
    );
    let (_, text) = run(&["skills", "--install", "../home"]);
    assert_eq!(text.matches("added").count(), 9, "{text}");
    folder.write("project/.claude/skills/mosaic/SKILL.md", "mine");
    let (code, text) = run(&["skills", "--install", "."]);
    assert_eq!(code, Some(1));
    assert!(text.contains("changed .claude/skills/mosaic\n"), "{text}");
    assert_eq!(
        folder.read("project/.claude/skills/mosaic/SKILL.md"),
        "mine"
    );
    // Nobody is there to be asked, so settings that are there stay.
    folder.write("home/.config/zed/settings.json", "{}\n");
    let (_, text) = run(&["skills", "--install", "../home"]);
    assert!(
        text.contains("has no server yet. Add this:\n{\n  \"context_servers\""),
        "{text}"
    );
    assert_eq!(folder.read("home/.config/zed/settings.json"), "{}\n");
    let (_, text) = run(&["skills", "--json"]);
    let json = Json::parse(&text).expect("JSON");
    let count = |path: &str| json.at(path).and_then(Json::as_arr).map(<[Json]>::len);
    assert_eq!((count("skills"), count("installed")), (Some(3), Some(15)));
}

#[test]
fn answers_hooks() {
    let folder = Folder::new(&[("a.mos", "component A {\n  Text(1 + \"a\" * 2)\n}\n")]);
    let event = r#"{"hook_event_name": "PostToolUse", "tool_input": {"file_path": "a.mos"}}"#;
    let text = folder.run_with(&["check", "--edited"], event).ended(0);
    let json = Json::parse(text.trim()).expect("JSON");
    let told = json.at("hookSpecificOutput.additionalContext");
    let told = told.and_then(Json::as_str).expect("a text");
    assert!(told.contains("a.mos:2:12 error"), "{told}");
    let event = event.replace("a.mos", "b.txt");
    assert_eq!(folder.run_with(&["check", "--edited"], event).ended(0), "");
    let failure = folder.run_with(&["check", "--edited"], "a.mos").ended(3);
    assert!(failure.contains("isn't an event"), "{failure}");
}

/// Some programs start the server of a plugin in the plugin's folder, and say nothing about the project.
#[test]
fn finds_the_project_of_an_agent() {
    const WRONG: &str = "component A {\n  Text(1 + \"a\" * 2)\n}\n";
    let folder = Folder::new(&[
        ("plugin/.claude-plugin/plugin.json", "{}"),
        ("work/.git/HEAD", ""),
        (
            "work/one/mosaic.toml",
            "name = \"one\"\nversion = \"1.0.0\"\n",
        ),
        ("work/one/src/main.mos", WRONG),
        ("work/two.mos", WRONG),
        ("other.mos", WRONG),
    ]);
    let whole = |path: &str| folder.path().join(path).display().to_string();
    let check = |id: usize, path: &str| {
        let arguments = obj! { "path" => path };
        obj! {
            "jsonrpc" => "2.0", "id" => id, "method" => "tools/call",
            "params" => obj! { "name" => "check", "arguments" => arguments },
        }
    };
    let ask = |paths: &[&str], named: Option<&str>| -> Vec<String> {
        let mut command = folder.command(&["mcp"]);
        command.current_dir(folder.path().join("plugin"));
        for name in ["CLAUDE_PROJECT_DIR", "COPILOT_SESSION_CWD"] {
            command.env_remove(name);
        }
        if let Some(path) = named {
            command.env("CLAUDE_PROJECT_DIR", whole(path));
        }
        let mut server = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let mut input = server.stdin.take().expect("it is piped");
        let begin =
            obj! { "jsonrpc" => "2.0", "id" => 0, "method" => "initialize", "params" => obj! {} };
        writeln!(input, "{begin}").expect("the server reads");
        for (i, path) in paths.iter().enumerate() {
            writeln!(input, "{}", check(i + 1, path)).expect("the server reads");
        }
        drop(input);
        let output = server.wait_with_output().expect("the server ends");
        let text = String::from_utf8(output.stdout).expect("text");
        let answers = text.lines().skip(1).map(|line| {
            let json = Json::parse(line).expect("JSON");
            let text = json.at("result.content.0.text").and_then(Json::as_str);
            text.expect("a text").to_owned()
        });
        answers.collect()
    };
    let (one, other) = (whole("work/one/src/main.mos"), whole("other.mos"));
    let answers = ask(&["src/main.mos", &one, "two.mos", &other], None);
    assert!(answers[0].contains("doesn't know yet"), "{answers:?}");
    assert!(
        answers[1].starts_with("one/src/main.mos:2:12 error"),
        "{answers:?}"
    );
    assert!(answers[2].starts_with("two.mos:2:12 error"), "{answers:?}");
    assert!(answers[3].contains("is outside of"), "{answers:?}");
    let answers = ask(&["two.mos"], Some("work"));
    assert!(answers[0].starts_with("two.mos:2:12 error"), "{answers:?}");
}
