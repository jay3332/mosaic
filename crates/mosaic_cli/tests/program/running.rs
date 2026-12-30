//! A program that runs, and what `apps`, `tree`, `render`, `try`, `state` and `log` do with it.

use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, Stdio};

use mosaic_base::json::Json;

use crate::common::{Folder, Ran};

const BOARD: &str = "\
enum Filter { case all, case mine }

app Board {
  title = \"Cards\"
  window Main { Cards() }
}

component Cards {
  state filter: Filter = .mine
  state cards = [\"Paint the door\"]
  state title = \"\"

  Column(gap: 8px, pad: 16px) {
    if filter == .all { Text(\"All of them\") }
    for card in cards key card { Text(card) }
    TextField(label: \"Title\", value: bind title)
    Button(\"Add\", on click {
      cards.push(title)
      title = \"\"
    })
  }
}
import std.ui.{Button, TextField}
";

/// The program with other words, in a folder where only this test looks.
fn command(folder: &Folder, words: &[&str]) -> Command {
    let mut command = folder.command(words);
    command
        .env("MOSAIC_LIVE", folder.path().join("live"))
        .env("MOSAIC_DATA", folder.path().join("data"))
        // Longer than anything here takes, also on a computer with much to do.
        .env("MOSAIC_PATIENCE", "600");
    for name in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        command.env_remove(name);
    }
    command
}

fn run(folder: &Folder, words: &[&str]) -> Ran {
    Ran::of(command(folder, words).output().expect("the program starts"))
}

/// A program that runs until this is gone.
struct Running {
    child: Child,
    lines: BufReader<ChildStdout>,
}

impl Running {
    fn start(folder: &Folder, words: &[&str]) -> Self {
        let words = [&["run", "--hidden", "--json"], words].concat();
        let mut command = command(folder, &words);
        let mut child = command
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let lines = BufReader::new(child.stdout.take().expect("it is piped"));
        Self { child, lines }
    }

    /// Waits until this happens, and gives what the program says about it.
    #[track_caller]
    fn wait_for(&mut self, event: &str) -> Json {
        loop {
            let mut line = String::new();
            let length = self.lines.read_line(&mut line).expect("it is text");
            assert!(length > 0, "the program has ended before `{event}`");
            let json = Json::parse(&line).expect("each line is a value");
            if json.get("event").and_then(Json::as_str) == Some(event) {
                return json;
            }
        }
    }

    /// Its number, as soon as it runs.
    #[track_caller]
    fn number(&mut self) -> String {
        match self.wait_for("shown").get("number") {
            Some(Json::Num(number)) => number.to_string(),
            other => panic!("no number: {other:?}"),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_program_is_found_seen_and_used() {
    let folder = Folder::package(BOARD);
    assert!(
        run(&folder, &["apps"])
            .ended(0)
            .starts_with("nothing is running")
    );
    let mut program = Running::start(&folder, &[]);
    assert_eq!(program.number(), "1");
    let apps = run(&folder, &["apps"]).ended(0);
    assert!(apps.starts_with("1  Board  hidden  "), "{apps}");
    let json = run(&folder, &["apps", "--json"]).json(0);
    let apps = json.get("apps").expect("a list of them");
    assert!(matches!(apps, Json::Arr(all) if all.len() == 1), "{json}");

    // By its number, its name, or where it is from.
    let tree = run(&folder, &["tree", "1"]).ended(0);
    assert!(tree.starts_with("Board "), "{tree}");
    assert!(tree.contains("Text \"Paint the door\""), "{tree}");
    assert!(tree.ends_with("problems: none\n"), "{tree}");
    for words in [
        &["tree", "board"][..],
        &["tree", "--live"],
        &["tree", "src/main.mos", "--live"],
    ] {
        assert_eq!(run(&folder, words).ended(0), tree, "{words:?}");
    }

    let actions = "type \"Title\" \"Ship it\"; click button \"Add\"";
    let tried = run(&folder, &["try", "1", actions]).ended(0);
    assert!(
        tried.contains("Cards.title: \"\" -> \"Ship it\"\n"),
        "{tried}"
    );
    assert!(tried.contains("+ Text \"Ship it\""), "{tried}");
    // It goes on with that, unlike something that is shown by itself.
    let state = run(&folder, &["state", "1", "Cards.cards"]).ended(0);
    let cards = "Cards\n  cards = [\"Paint the door\", \"Ship it\"]\n";
    assert!(state.ends_with(cards), "{state}");
    let set = run(&folder, &["state", "1", "filter = .all"]).ended(0);
    assert!(set.contains("Cards.filter: .mine -> .all\n"), "{set}");
    assert!(set.contains("+ Text \"All of them\""), "{set}");
    let tree = run(&folder, &["tree", "1"]).ended(0);
    assert!(
        tree.contains("All of them") && tree.contains("Ship it"),
        "{tree}"
    );
    // The one from the files is as it always was.
    let own = run(&folder, &["tree"]).ended(0);
    assert!(!own.contains("Ship it"), "{own}");

    let picture = folder.path().join("board.png");
    let picture = picture.to_str().expect("the path is text");
    run(&folder, &["render", "1", "--out", picture]).ended(0);
    let bytes = std::fs::read(picture).expect("the picture is there");
    assert!(bytes.starts_with(b"\x89PNG"));
    // Nothing can be found when it is gone.
    drop(program);
    let ran = run(&folder, &["tree", "1"]);
    assert_eq!(ran.code, Some(2), "{ran:?}");
    assert!(
        ran.err
            .contains("no program that is running has the number 1"),
        "{ran:?}"
    );
}

/// Whoever is in another folder than the file sees the way to it, with nothing twice in it.
#[test]
fn where_a_file_is_that_runs() {
    let folder = Folder::new(&[(
        "parts/one.mos",
        "app Small { window Main { Text(\"One\") } }\n\ncomponent Other { Text(\"Two\") }\n",
    )]);
    let mut program = Running::start(&folder, &["parts/one.mos"]);
    program.number();
    let mut other = Running::start(&folder, &["parts/one.mos:Other"]);
    other.number();
    let apps = run(&folder, &["apps"]).ended(0);
    let places: Vec<_> = apps.lines().map(|line| line.rsplit("  ").next()).collect();
    assert_eq!(places, [Some("parts/one.mos"); 2], "{apps}");
    drop(other);
    let tree = run(&folder, &["tree", "parts/one.mos", "--live"]).ended(0);
    assert!(tree.contains("Text \"One\""), "{tree}");
}

#[test]
fn a_change_of_the_files_is_there_for_tools_too() {
    let folder = Folder::package(BOARD);
    let mut program = Running::start(&folder, &[]);
    program.number();
    run(&folder, &["try", "1", "type \"Title\" \"Ship it\""]).ended(0);
    folder.write(
        "src/main.mos",
        BOARD.replace("Text(card)", "Text(\"* $card\")"),
    );
    program.wait_for("loaded");
    let tree = run(&folder, &["tree", "1"]).ended(0);
    assert!(tree.contains("Text \"* Paint the door\""), "{tree}");
    // What somebody has typed before is still there.
    assert!(tree.contains("Ship it"), "{tree}");
    // With mistakes in the files, the program before that goes on, and tools hear of it.
    folder.write("src/main.mos", BOARD.replace("Text(card)", "Text(crad)"));
    program.wait_for("problems");
    let tree = loop {
        // The window hears of them a moment later than whoever has started it.
        let tree = run(&folder, &["tree", "1"]).ended(0);
        if tree.contains("The files have mistakes since") {
            break tree;
        }
    };
    assert!(tree.contains("Text \"* Paint the door\""), "{tree}");
}

#[test]
fn a_program_that_begins_with_mistakes_says_so() {
    let folder = Folder::package(&BOARD.replace("Text(card)", "Text(crad)"));
    let mut program = Running::start(&folder, &[]);
    program.wait_for("waiting");
    let ran = run(&folder, &["tree", "1"]);
    assert_eq!(ran.code, Some(3), "{ran:?}");
    assert!(ran.err.contains("it doesn't run yet"), "{ran:?}");
    folder.write("src/main.mos", BOARD);
    program.wait_for("shown");
    let tree = run(&folder, &["tree", "1"]).ended(0);
    assert!(tree.contains("Paint the door"), "{tree}");
}

#[test]
fn what_makes_no_sense_for_a_running_program() {
    let folder = Folder::package(BOARD);
    let mut first = Running::start(&folder, &[]);
    first.number();
    let mut second = Running::start(&folder, &[]);
    assert_eq!(second.number(), "2");
    let fails = |words: &[&str], expected: &[&str]| {
        let ran = run(&folder, words);
        assert_eq!(ran.code, Some(2), "{words:?} {ran:?}");
        for expected in expected {
            assert!(ran.err.contains(expected), "{words:?} {ran:?}");
        }
    };
    fails(
        &["tree", "board"],
        &[
            "2 programs fit `board`",
            "1 is Board from",
            "2 is Board from",
        ],
    );
    fails(&["tree", "7"], &["has the number 7", "1 is Board"]);
    fails(
        &["tree", "1", "--dark"],
        &["`--dark` is for something that is shown by itself"],
    );
    fails(
        &["try", "mail", "--live", "press enter"],
        &["`mail`", "1 is Board"],
    );
    fails(&["state", "1", "Card"], &["`Card`", "There is `Cards`"]);
    let alone = "`--hidden` runs a program as it is in a window";
    fails(&["run", "--hidden", "--target", "web"], &[alone]);
    fails(&["run", "--hidden", "--port", "0"], &[alone]);
    let ran = run(&folder, &["try", "1", "click button \"Remove\""]);
    assert_eq!(ran.code, Some(1), "{ran:?}");
    assert!(
        ran.out
            .contains("can't be done: there is no button \"Remove\""),
        "{ran:?}"
    );
}

const FILLED: &str = "type \"Password\" \"hunter2\"";

/// What has happened since the first look, and nothing of a password in any answer.
#[test]
fn what_has_happened_is_told_without_passwords() {
    let login = "\
export component App {
  state word = \"\"
  state said = \"\"
  Column(gap: 8px, pad: 16px) {
    TextField(label: \"Password\", value: bind word, input: .password)
    Button(\"Log in\", on click { said = \"Welcome, $word\"; print(said); word = \"\" })
    Text(said)
  }
}\nimport std.ui.{Button, TextField}
";
    let folder = Folder::package(login);
    let mut program = Running::start(&folder, &[]);
    program.number();
    let empty = run(&folder, &["log", "1"]).ended(0);
    assert!(empty.contains("nothing has happened"), "{empty}");
    let actions = "type \"Password\" \"hunter2\"; click button \"Log in\"; wait text \"Welcome\"";
    let mut answers = vec![run(&folder, &["try", "1", actions]).ended(0)];
    for command in [
        &["log", "1"][..],
        &["log", "1", "--json"],
        &["tree", "1"],
        &["tree", "1", "--json"],
        &["state", "1"],
        &["state", "1", "--json"],
        &["try", "1", "hover button \"Log in\"", "--json"],
        // And of one that isn't running.
        &["tree", "src/main.mos", "--after", FILLED, "--json"],
        &[
            "render",
            "src/main.mos",
            "--after",
            FILLED,
            "--dark",
            "both",
            "--out",
            "a.png",
        ],
        &[
            "render",
            "src/main.mos",
            "--after",
            FILLED,
            "--json",
            "--out",
            "b.png",
        ],
        &["try", "src/main.mos", "hover \"Log in\"", "--after", FILLED],
        &[
            "try",
            "src/main.mos",
            "hover \"Log in\"",
            "--after",
            FILLED,
            "--json",
        ],
        &["why", "src/main.mos", "text_field", "--after", FILLED],
        &[
            "why",
            "src/main.mos",
            "text_field",
            "value",
            "--after",
            FILLED,
            "--json",
        ],
        &["profile", "src/main.mos", FILLED],
        &["try", "src/main.mos", actions],
        &[
            "tree",
            "src/main.mos",
            "--after",
            "type \"Password\" \"hunter2\"; click button \"Log in\"",
        ],
        &[
            "why",
            "src/main.mos",
            "--updates",
            "type \"Password\" \"hunter2\"",
        ],
    ] {
        answers.push(run(&folder, command).ended(0));
    }
    for answer in &answers {
        assert!(!answer.contains("hunt"), "{answer}");
    }
    let log = &answers[1];
    for expected in [
        "change text_field \"Password\" •••  by a tool",
        "App.said: \"\" -> \"Welcome, •••\"",
        "printed Welcome, •••",
    ] {
        assert!(log.contains(expected), "{expected} in {log}");
    }
    let ran = run(&folder, &["log", "src/main.mos"]);
    assert_eq!(ran.code, Some(2), "{ran:?}");
    let ran = run(&folder, &["log", "1", "--since", "soon"]);
    assert!(ran.err.contains("`soon` isn't a time"), "{ran:?}");
}
