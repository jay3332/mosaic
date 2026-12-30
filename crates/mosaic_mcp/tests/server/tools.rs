//! What the tools answer.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::common::{Folder, MAIN, MANIFEST, answer, call, lines, said, talk};

fn ask(folder: &Folder, tool: &str, arguments: Json) -> (bool, String) {
    let answers = folder.talk(lines(&[call(1, tool, arguments)]));
    let (failed, text) = said(answer(&answers, 1));
    (failed, text.to_owned())
}

#[test]
fn problems_are_short() {
    let folder = Folder::package();
    let (failed, text) = ask(&folder, "check", obj! {});
    assert!(
        !failed,
        "problems in a program are an answer, not a failure"
    );
    let place = text.find("src/main.mos:2:24 error type.mismatch: ");
    assert!(place.is_some(), "{text}");
    assert!(
        text.contains("\n  | func number() -> int = 1.0\n"),
        "{text}"
    );
    assert!(text.contains(": `1.0` -> `1`"), "{text}");
    assert!(
        text.ends_with("1 error in small, 1 file; `fix` repairs 1"),
        "{text}"
    );
}

#[test]
fn fixes_and_checks_again() {
    let folder = Folder::package();
    let (failed, text) = ask(&folder, "fix", obj! {});
    assert!(!failed && text.starts_with("fixed "), "{text}");
    assert!(text.ends_with("no problems in small, 1 file"), "{text}");
    assert_eq!(folder.read("src/main.mos"), MAIN.replace("1.0", "1"));
    let (_, text) = ask(&folder, "fix", obj! {});
    assert!(text.starts_with("nothing has a certain fix"), "{text}");
}

#[test]
fn sees_changes_between_calls() {
    let folder = Folder::package();
    let mut answers = Vec::new();
    // Both in one session, with an edit between them.
    let (to, input) = std::sync::mpsc::channel::<Vec<u8>>();
    let (output, from) = std::sync::mpsc::channel();
    let project = folder.project();
    let server = std::thread::spawn(move || {
        let input = std::io::BufReader::new(Chunks(input));
        mosaic_mcp::serve(input, Sink(output), project)
    });
    for (id, main) in [
        (1, None),
        (2, Some("func name() -> string = \"a\"\n")),
        (3, Some("func f( {")),
    ] {
        if let Some(main) = main {
            folder.write("src/main.mos", main);
        }
        to.send(lines(&[call(id, "check", obj! {})]).into())
            .expect("it listens");
        let line: Vec<u8> = from.recv().expect("an answer");
        answers.push(Json::parse(std::str::from_utf8(&line).expect("UTF-8")).expect("JSON"));
    }
    drop(to);
    server.join().expect("no panic").expect("no error");
    assert!(said(&answers[0]).1.contains("type.mismatch"));
    assert!(said(&answers[1]).1.starts_with("no problems"));
    assert!(said(&answers[2]).1.contains("syntax."));
}

struct Chunks(std::sync::mpsc::Receiver<Vec<u8>>);

impl std::io::Read for Chunks {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let part = self.0.recv().unwrap_or_default();
        buffer[..part.len()].copy_from_slice(&part);
        Ok(part.len())
    }
}

/// Sends what is there at each `flush`, which is after each message.
struct Sink(std::sync::mpsc::Sender<Vec<u8>>);

impl std::io::Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // The end of the line comes by itself.
        if bytes != b"\n" {
            let _ = self.0.send(bytes.to_vec());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn wrong_arguments() {
    let folder = Folder::package();
    for (tool, arguments, expected) in [
        (
            "check",
            obj! { "pth" => "a" },
            "`check` has no parameter `pth`\nIs it `path`?",
        ),
        (
            "check",
            obj! { "xyz" => 1 },
            "`check` has no parameter `xyz`\nIt takes `path` and `limit`.",
        ),
        ("check", obj! { "path" => 1 }, "`path` has to be a text"),
        (
            "check",
            obj! { "limit" => 0 },
            "`limit` has to be a whole number above 0",
        ),
        (
            "fix",
            obj! { "all" => "yes" },
            "`all` has to be `true` or `false`",
        ),
        ("icons", obj! {}, "`icons` needs `words`"),
        ("check", vec![1].into(), "`arguments` has to be an object"),
    ] {
        assert_eq!(ask(&folder, tool, arguments), (true, expected.into()));
    }
    // Many clients write down what they leave out.
    let nothing = obj! { "path" => Json::Null, "limit" => Json::Null };
    assert!(!ask(&folder, "check", nothing).0);
}

#[test]
fn tries_the_program_against_wcag() {
    let folder = Folder::package();
    folder.write(
        "src/main.mos",
        "component Main { Box(on click => print(\"\")) }\napp A { title = \"A\"; window Main(title: \"A\") { Main() } }\n",
    );
    let (failed, text) = ask(&folder, "audit", obj! {});
    assert!(!failed, "{text}");
    assert!(text.contains("4.1.2 Name, Role, Value"), "{text}");
    assert!(text.contains("src/main.mos:1:18"), "{text}");
    assert!(!folder.path().join("audit.md").exists(), "it only reads");
}

#[test]
fn limits() {
    let main = "func f() -> string = 1\n".replace("f()", "f_()");
    let main: String = (0..30)
        .map(|i| main.replace("f_", &format!("f{i}")))
        .collect();
    let folder = Folder::new(&[("mosaic.toml", MANIFEST), ("src/main.mos", &main)]);
    let shown = |text: &str| {
        text.lines()
            .filter(|line| line.contains("type.mismatch"))
            .count()
    };
    let (_, text) = ask(&folder, "check", obj! {});
    assert_eq!(shown(&text), 20);
    assert!(
        text.contains("30 errors in small, 1 file, 10 not shown"),
        "{text}"
    );
    assert_eq!(shown(&ask(&folder, "check", obj! { "limit" => 3 }).1), 3);
    assert_eq!(
        shown(&ask(&folder, "check", obj! { "limit" => 1000 }).1),
        30
    );
}

#[test]
fn several_names() {
    let folder = Folder::package();
    let (failed, text) = ask(
        &folder,
        "docs",
        obj! { "words" => "Button, Nonsense123, List.sorted" },
    );
    assert!(!failed);
    assert!(
        text.starts_with("import std.ui.{Button}\n\ncomponent Button")
            && text.contains("Nonsense123")
            && text.contains("sorted")
    );
    assert!(
        ask(
            &folder,
            "docs",
            obj! { "words" => "skill://mosaic/none.md" }
        )
        .0
    );
    // Without words, it says what there is.
    assert!(!ask(&folder, "docs", obj! { "words" => " " }).0);
    assert!(
        ask(&folder, "docs", obj! {})
            .1
            .contains("Lists, maps and sets")
    );
    let long = obj! { "words" => "x ".repeat(501) };
    assert!(ask(&folder, "docs", long).0);
}

#[test]
fn which_package() {
    let folder = Folder::new(&[
        ("a/mosaic.toml", "name = \"a\"\nversion = \"1.0.0\"\n"),
        ("a/src/main.mos", "func f() {}\n"),
        (
            "node_modules/x/mosaic.toml",
            "name = \"x\"\nversion = \"1.0.0\"\n",
        ),
        ("alone.mos", "func f() -> int = \"\"\n"),
    ]);
    // The only one there is.
    assert!(ask(&folder, "check", obj! {}).1.contains(" in a, 1 file"));
    assert!(
        ask(&folder, "check", obj! { "path" => "alone.mos" })
            .1
            .contains("type.mismatch")
    );
    folder.write(
        "deep/er/b/mosaic.toml",
        "name = \"b\"\nversion = \"1.0.0\"\n",
    );
    folder.write("deep/er/b/src/main.mos", "func g() {}\n");
    let (failed, text) = ask(&folder, "check", obj! {});
    assert!(failed && text.contains("There are `a`, `deep"), "{text}");
    // Without a package, there is the library.
    assert!(!ask(&folder, "docs", obj! { "words" => "Button" }).0);
    // All packages in one session, more than stay open.
    let paths = [
        "a",
        "deep/er/b/src/main.mos",
        "alone.mos",
        "a/src/main.mos",
        "deep/er/b",
        "alone.mos",
    ];
    let calls = paths
        .iter()
        .zip(1..)
        .map(|(path, id)| call(id, "check", obj! { "path" => *path }));
    let answers = folder.talk(lines(&calls.collect::<Vec<_>>()));
    for (id, expected) in (1..).zip(["in a,", "in b,", "alone", "in a,", "in b,", "alone"]) {
        assert!(said(answer(&answers, id)).1.contains(expected), "{id}");
    }
}

#[test]
fn from_inside_of_a_package() {
    let folder = Folder::package();
    let answers = talk(
        folder.project_in("src"),
        lines(&[call(1, "check", obj! { "path" => "src/main.mos" })]),
    );
    assert!(said(answer(&answers, 1)).1.contains("1 error in small"));
}
