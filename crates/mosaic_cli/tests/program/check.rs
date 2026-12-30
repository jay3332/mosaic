//! `check`: all that can be wrong with a package.

use crate::left_out::left_out;
use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST, Ran};

/// The place and the message of every problem, read as the extension for VS Code does it.
fn problems(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let head = ["error[", "warning[", "info["]
            .iter()
            .find_map(|start| line.strip_prefix(start));
        let Some((code, message)) = head.and_then(|rest| rest.split_once("]: ")) else {
            continue;
        };
        let place = lines
            .next()
            .and_then(|line| line.trim_start().strip_prefix("--> "));
        let place = place.unwrap_or_else(|| panic!("no place after `{line}`"));
        found.push((place.to_owned(), format!("{code}: {message}")));
    }
    found
}

fn count(json: &Json, name: &str) -> i64 {
    json.at(name)
        .and_then(Json::as_i64)
        .unwrap_or_else(|| panic!("{name} in {json}"))
}

#[test]
fn a_package_without_problems() {
    let folder = Folder::package("export const answer = 42\n");
    assert_eq!(
        folder.run(&["check"]).ended(0),
        "no problems in small, 1 file\n"
    );
    let json = folder.run(&["check", "--json"]).json(0);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(true));
    assert_eq!((count(&json, "errors"), count(&json, "warnings")), (0, 0));
    // From inside of the package, and for one of its files.
    let mut command = folder.command::<&str>(&["check"]);
    let output = command
        .current_dir(folder.path().join("src"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    folder.run(&["check", "src/main.mos"]).ended(0);
}

#[test]
fn a_problem_with_its_place_and_fix() {
    let folder =
        Folder::package("//! Counts.\n\nexport const größe = 1\nexport const b = grösse + 1\n");
    let text = folder.run(&["check"]).ended(1);
    let found = problems(&text);
    assert_eq!(found.len(), 1, "{text}");
    assert_eq!(found[0].0, "src/main.mos:4:18");
    assert!(found[0].1.starts_with("name.unknown: "), "{text}");
    assert!(
        text.contains("4 | export const b = grösse + 1\n  |                  ^^^^^^"),
        "{text}"
    );
    assert!(text.contains("4 + export const b = größe + 1"), "{text}");
    assert!(
        text.ends_with("1 error in 1 file\n") || text.contains("\n1 error"),
        "{text}"
    );
    let json = folder.run(&["check", "--json"]).json(1);
    assert_eq!(count(&json, "errors"), 1);
    let first = &json.at("diagnostics").and_then(Json::as_arr).unwrap()[0];
    assert_eq!(
        first.at("code").and_then(Json::as_str),
        Some("name.unknown")
    );
    assert!(
        first
            .at("fixes")
            .and_then(Json::as_arr)
            .is_some_and(|fixes| !fixes.is_empty()),
        "{first}"
    );
}

#[test]
fn no_package() {
    let folder = Folder::new(&[]);
    let text = folder.run(&["check"]).ended(2);
    assert!(
        text.starts_with("error: ") && text.contains("mosaic new"),
        "{text}"
    );
    let text = folder.run(&["check", "not here"]).ended(2);
    assert!(text.contains("`not here`"), "{text}");
    // A single file needs no package.
    folder.write("one.mos", "const a: int = 1\n");
    folder.run(&["check", "one.mos"]).ended(0);
    // Another kind of file does.
    folder.write("note.txt", "hello");
    let text = folder.run(&["check", "note.txt"]).ended(2);
    assert!(text.contains("note.txt"), "{text}");
}

#[test]
fn a_broken_manifest() {
    let folder = Folder::package("export const a = 1\n");
    folder.write("mosaic.toml", "name = \"small\nversion = 1\n");
    let text = folder.run(&["check"]).ended(1);
    let found = problems(&text);
    assert!(
        !found.is_empty() && found[0].0.starts_with("mosaic.toml:1:"),
        "{text}"
    );
    // Nor does it stop the rest from being checked.
    folder.write("src/main.mos", "export const a = b\n");
    let text = folder.run(&["check"]).ended(1);
    assert!(
        problems(&text)
            .iter()
            .any(|(place, _)| place == "src/main.mos:1:18"),
        "{text}"
    );
}

#[test]
fn a_file_that_isnt_utf8() {
    let folder = Folder::package("export const a = 1\n");
    folder.write("src/old.mos", b"const a = 1\nconst b = \"gr\xf6\xdfe\"\n");
    let text = folder.run(&["check"]).ended(1);
    let found = problems(&text);
    assert_eq!(found.len(), 1, "{text}");
    assert_eq!(found[0].0, "src/old.mos:2:14", "{text}");
}

/// The memory of a program can't be read from its start by anybody, not even by an administrator.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_cant_be_read() {
    let folder = Folder::package("export const a = 1\n");
    std::os::unix::fs::symlink("/proc/self/mem", folder.path().join("src/memory.mos")).unwrap();
    let text = folder.run(&["check"]).ended(1);
    assert!(
        text.contains("src/memory.mos") && text.contains("can't be read"),
        "{text}"
    );
    let json = folder.run(&["check", "--json"]).json(1);
    assert_eq!(count(&json, "errors"), 1);
}

#[cfg(unix)]
#[test]
fn a_file_without_permission() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::package("export const a = 1\n");
    folder.write("src/secret.mos", "const b = 1\n");
    let place = folder.path().join("src/secret.mos");
    std::fs::set_permissions(&place, PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::read(&place).is_ok() {
        return left_out("administrators can read everything");
    }
    let text = folder.run(&["check"]).ended(1);
    assert!(
        text.contains("src/secret.mos") && text.contains("ermission"),
        "{text}"
    );
}

fn many_errors(count: usize) -> Folder {
    let lines = (0..count).map(|i| format!("const a{i}: int = missing_{i}\n"));
    Folder::package(&lines.collect::<String>())
}

#[test]
fn thousands_of_errors() {
    let folder = many_errors(2000);
    let text = folder.run(&["check"]).ended(1);
    assert_eq!(problems(&text).len(), 50);
    let end = "2,000 errors in small, 1 file, 1,950 not shown (`--limit all` shows them)\n";
    assert!(text.ends_with(end), "{}", &text[text.len() - 200..]);
    assert_eq!(
        problems(&folder.run(&["check", "--limit", "all"]).ended(1)).len(),
        2000
    );
    let json = folder.run(&["check", "--json"]).json(1);
    let shown = json.at("diagnostics").and_then(Json::as_arr).unwrap().len() as i64;
    assert_eq!(count(&json, "errors"), 2000);
    assert_eq!(count(&json, "omitted") + shown, 2000);
    let folder = many_errors(20);
    assert_eq!(
        problems(&folder.run(&["check", "--limit=7"]).ended(1)).len(),
        7
    );
}

/// Commands that never say how many problems a program has.
const WITHOUT_REPORT: [&str; 22] = [
    "new",
    "apps",
    "log",
    "search",
    "add",
    "remove",
    "update",
    "bind",
    "languages",
    "outline",
    "docs",
    "icons",
    "explain",
    "share",
    "doctor",
    "lsp",
    "mcp",
    "skills",
    "completions",
    "help",
    // This one needs a repository, and says it as `states` does.
    "diff",
    // It writes files, and has the options of `check`.
    "fix",
];

/// Whatever a command names for the problems that it leaves out has to work.
#[test]
fn what_shows_the_others_is_there() {
    let mut main = "\
app Small {
  title = \"Small\"
  window Main(title: \"Small\") { App() }
}

export component App {
  Text(\"Hello\")
}

"
    .to_owned();
    for i in 0..60 {
        main += &format!("const a{i}: int = missing_{i}\n");
    }
    let folder = Folder::package(&main);
    for i in 0..60 {
        folder.write(&format!("src/f{i}.mos"), "export const  a=1\n");
    }
    let calls: [&[&str]; 14] = [
        &["check"],
        &["fmt", "--check"],
        &["build"],
        &["test"],
        &["prove"],
        &["audit"],
        &["states", "App"],
        &["run", "--target", "terminal"],
        &["state", "App"],
        &["tree"],
        &["render", "--out", "app.png"],
        &["try", "wait 1s"],
        &["why", "App"],
        &["profile"],
    ];
    let help = folder.run(&["help", "--json"]).json(0);
    for command in help.at("commands").and_then(Json::as_arr).unwrap() {
        let name = command.at("name").and_then(Json::as_str).unwrap();
        let is_tried = calls.iter().any(|call| call[0] == name);
        assert!(
            is_tried != WITHOUT_REPORT.contains(&name),
            "`{name}` belongs into one of the two lists"
        );
    }
    let said = |words: &[&str]| {
        let ran = folder.run(words);
        assert_eq!(ran.code, Some(1), "{words:?}: {ran:#?}");
        ran.out + &ran.err
    };
    for call in calls {
        let text = said(call);
        let Some((_, rest)) = text.split_once(", 10 not shown (`") else {
            panic!("{call:?} says nothing of the others: {text}");
        };
        let (all, _) = rest.split_once("` shows them)").unwrap();
        let words: Vec<&str> = match all.strip_prefix("mosaic ") {
            Some(other) => other.split(' ').collect(),
            None => call.iter().copied().chain(all.split(' ')).collect(),
        };
        let text = said(&words);
        assert!(!text.contains("not shown"), "{words:?}: {text}");
        assert_eq!(problems(&text).len(), 60, "{words:?}");
    }
}

#[test]
fn thousands_of_fixes() {
    let program = format!(
        "export func last() -> int {{\n  var n = 0\n{}  return n\n}}\n",
        "  n++\n".repeat(300)
    );
    let folder = Folder::package(&program);
    let text = folder.run(&["fix", "--all"]).ended(0);
    let is_fixed = |line: &&str| line.starts_with("fixed ");
    assert_eq!(text.lines().filter(is_fixed).count(), 50, "{text}");
    assert!(
        text.ends_with("300 problems fixed in 1 file, 250 not shown\n"),
        "{}",
        &text[text.len() - 200..]
    );
    folder.write("src/main.mos", &program);
    let json = folder
        .run(&["fix", "--all", "--json", "--limit", "7"])
        .json(0);
    let shown = json.at("fixed").and_then(Json::as_arr).unwrap().len();
    assert_eq!((shown, count(&json, "fixed_omitted")), (7, 293));
    folder.write("src/main.mos", &program);
    let text = folder.run(&["fix", "--all", "--limit", "all"]).ended(0);
    assert_eq!(text.lines().filter(is_fixed).count(), 300);
}

/// Windows saves the output of a command like this.
#[test]
fn a_file_in_another_encoding() {
    let folder = Folder::package("");
    let text = "\u{feff}const a = 1\n".encode_utf16();
    let bytes: Vec<u8> = text.flat_map(u16::to_le_bytes).collect();
    folder.write("src/main.mos", bytes);
    let text = folder.run(&["check"]).ended(1);
    assert!(text.contains("saved as UTF-16"), "{text}");
    assert!(text.ends_with("1 error in small\n"), "{text}");
}

/// As in `mosaic check | head -1`: the rest isn't written, and that isn't worth a message.
#[test]
fn a_pipe_that_closes_early() {
    let folder = many_errors(2000);
    let mut command = folder.command(&["check", "--limit", "all"]);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::with_capacity(64, child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.starts_with("error[name.unknown]"), "{line}");
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert_eq!(err, "");
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn windows_line_endings() {
    let folder = Folder::package("//! Counts.\r\n\r\nexport const a = b\r\n");
    let text = folder.run(&["check"]).ended(1);
    assert_eq!(problems(&text)[0].0, "src/main.mos:3:18");
    assert!(!text.contains('\r'), "{text:?}");
}

/// A package beside the one that is checked, and one that isn't there.
#[test]
fn dependencies() {
    let folder = Folder::new(&[
        (
            "app/mosaic.toml",
            "name = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nshapes = { path = \"../shapes\" }\n",
        ),
        (
            "app/src/main.mos",
            "import shapes.round.{area}\n\nexport const a = area(2.0)\n",
        ),
        (
            "shapes/mosaic.toml",
            "name = \"shapes\"\nversion = \"1.0.0\"\n",
        ),
        (
            "shapes/src/round.mos",
            "export func area(radius: float) -> float = radius * radius * 3.14\n",
        ),
    ]);
    let ran: Ran = folder.run(&["check", "app"]);
    assert_eq!(ran.ended(0), "no problems in app, 1 file\n");
    folder.write(
        "shapes/src/round.mos",
        "export func area(radius: float) -> float = radius * rdius\n",
    );
    let text = folder.run(&["check", "app"]).ended(1);
    assert_eq!(problems(&text)[0].0, "shapes/src/round.mos:1:53", "{text}");
    folder.write(
        "app/mosaic.toml",
        "name = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nshapes = { path = \"../forms\" }\n",
    );
    let text = folder.run(&["check", "app"]).ended(1);
    assert!(
        problems(&text)[0].0.starts_with("app/mosaic.toml:4:"),
        "{text}"
    );
}

/// Names of the folder and characters in a program can't change the terminal.
#[test]
fn control_characters_stay_visible() {
    let folder = Folder::package("export const a = \"\u{1b}[2J\" + b\n");
    let text = folder.run(&["check"]).ended(1);
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn the_manifest_alone_is_a_package() {
    let folder = Folder::new(&[("mosaic.toml", MANIFEST)]);
    let ran = folder.run(&["check"]);
    assert!(matches!(ran.code, Some(0 | 1)), "{ran:?}");
    assert!(!ran.out.is_empty());
}
