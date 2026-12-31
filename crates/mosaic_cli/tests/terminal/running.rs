//! What `mosaic run` does with a program: showing it, following its files, and what happens when it goes wrong.

use std::process::Stdio;

use super::common::{Folder, MOSAIC};
use super::play::{KINDS, Play, examples};

const SIZE: (u16, u16) = (60, 24);
/// `SIGTERM`
const TERM: i32 = 15;

/// A program with a number, a field and a button that breaks it.
const PROGRAM: &str = r#"
app Small {
  title = "Small"
  window Main(width: 480px, height: 256px) { App() }
}

component App {
  state count = 0
  state name = "Ana"
  Column(pad: space.lg, gap: space.md) {
    Text("You have $count trips")
    TextField(label: "Name", value: bind name)
    Row(gap: space.md) {
      Button(on click => count += 1) { "More" }
      Button(on click => count = 10 / (count - count)) { "Break" }
      Button(on click {
        while count >= 0 { count = (count + 1) % 7 }
      }) { "Hang" }
      Button(on click => print("count is $count")) { "Say" }
    }
  }
}
import std.ui.{Button, TextField}
"#;

fn small() -> (Folder, Play) {
    let folder = Folder::new(&[("small.mos", PROGRAM)]);
    let mut play = Play::new(&folder.path().join("small.mos"), KINDS[0], SIZE);
    play.wait_for("You have 0 trips");
    (folder, play)
}

#[test]
fn keys_and_mouse() {
    let mut play = Play::new(&examples().join("counter.mos"), KINDS[0], SIZE);
    play.wait_for("More");
    // The first button is disabled, so the second one gets the focus.
    play.press("Tab Enter");
    play.wait_for("1");
    play.click("More", 0);
    play.wait_for("2");
    play.click("Less", 0);
    play.wait_for("1");
    // It has the focus now.
    play.press("Space");
    play.wait_for("0");
    assert_eq!(play.screen().title, "Counter");
    assert_eq!(play.quit(), "");
}

/// A key can open what the next ones are for, and all of them can arrive at once.
#[test]
fn typed_ahead() {
    let folder = Folder::new(&[(
        "cells.mos",
        r#"
app Cells {
  title = "Cells"
  window Main(width: 480px, height: 256px) { App() }
}

component App {
  state text = ""
  state edits = false
  state said = "nothing"
  Column(
    pad: space.lg,
    gap: space.md,
    on key(k) {
      if edits || k.text != "=" { return false }
      text = "="
      edits = true
      return true
    },
  ) {
    Text("Said: $said")
    if edits {
      TextInput(label: "Formula", value: bind text, autofocus: true, on submit {
        said = text
        edits = false
      })
    } else {
      Box(focusable: true, autofocus: true, label: "Cell", height: 16px)
    }
  }
}
import std.ui.{Base}
"#,
    )]);
    let mut play = Play::new(&folder.path().join("cells.mos"), KINDS[0], SIZE);
    play.wait_for("Said: nothing");
    // The first one before there was a frame, perhaps.
    play.press("\"=B2*2\" Enter");
    play.wait_for("Said: =B2*2");
    play.press("\"=C3\" Enter \"=D4\" Enter");
    play.wait_for("Said: =D4");
    assert_eq!(play.quit(), "");
}

/// A program goes on with its state when its files change. What is wrong with them is shown over it.
#[test]
fn changes_while_it_runs() {
    let (folder, mut play) = small();
    play.click("More", 0);
    play.wait_for("You have 1 trips");
    play.click("Ana", 3);
    play.press("\" Lima\"");
    play.wait_for("Ana Lima");

    folder.write(
        "small.mos",
        PROGRAM.replace("You have $count trips", "Trips so far: $count"),
    );
    play.wait_for("Trips so far: 1");
    play.sees("Ana Lima");

    folder.write(
        "small.mos",
        PROGRAM.replace("$count trips", "$number trips"),
    );
    play.wait_for("small.mos:11:");
    play.sees("number");
    // What is over the program can be closed, and it still runs.
    play.press("Escape");
    play.wait_without("small.mos:11:");
    play.sees("Trips so far: 1");
    play.press("\"!\"");
    play.wait_for("Ana Lima!");

    folder.write("small.mos", PROGRAM);
    play.wait_for("You have 1 trips");
    play.sees("Ana Lima!");
    // What was wrong is told where the terminal was before.
    let told = play.quit();
    assert_eq!(told.matches("small.mos:11:").count(), 1, "{told}");
}

/// Files that the program reads while it is compiled are as much a part of it as its modules.
#[test]
fn changes_in_files_that_it_reads() {
    let program = "app Notes { window Main(width: 480px, height: 256px) { App() } }
component App {
  state count = 0
  Column(pad: space.lg) {
    Button(on click => count += 1) { \"More $count\" }
    Text(asset.text(\"note.md\"))
    for name in asset.names(\"notes\") { Text(name) }
  }
}
import std.ui.{Button}
";
    let files = [
        ("notes.mos", program),
        ("note.md", "First"),
        ("notes/a.md", ""),
    ];
    let folder = Folder::new(&files);
    let mut play = Play::new(&folder.path().join("notes.mos"), KINDS[0], SIZE);
    play.wait_for("First");
    play.sees("a.md");
    play.click("More", 0);
    play.wait_for("More 1");
    folder.write("note.md", "Second");
    play.wait_for("Second");
    folder.write("notes/more/b.md", "");
    play.wait_for("more/b.md");
    play.sees("More 1");
    // Both changes are told where the terminal was before.
    let told = play.quit();
    let kept = "Changed, with the 1 value that it had.";
    assert_eq!(told.matches(kept).count(), 2, "{told}");
}

/// A program can be wrong from the start.
#[test]
fn corrected_before_it_runs() {
    let folder = Folder::new(&[(
        "small.mos",
        &PROGRAM.replace("$count trips", "$number trips"),
    )]);
    let mut play = Play::new(&folder.path().join("small.mos"), KINDS[1], SIZE);
    play.wait_for("small.mos:11:");
    folder.write("small.mos", PROGRAM);
    play.wait_for("You have 0 trips");
    play.press("Tab Tab Enter");
    play.wait_for("You have 1 trips");
    let told = play.quit();
    assert_eq!(told.matches("small.mos:11:").count(), 1, "{told}");
}

#[test]
fn stops_and_starts_again() {
    let (folder, mut play) = small();
    play.click("More", 0);
    play.wait_for("You have 1 trips");
    play.click("Break", 0);
    play.wait_for("small.mos:15:");
    play.sees("You have 1 trips");
    // Nothing gets through to it.
    play.press("Enter");
    play.press("r");
    play.wait_for("You have 0 trips");
    play.wait_without("small.mos:15:");

    // With what is corrected, it goes on by itself.
    play.click("More", 0);
    play.wait_for("You have 1 trips");
    play.click("Break", 0);
    play.wait_for("small.mos:15:");
    folder.write("small.mos", PROGRAM.replace("10 / (count - count)", "10"));
    play.wait_without("small.mos:15:");
    play.wait_for("You have 1 trips");
    play.click("Break", 0);
    play.wait_for("You have 10 trips");
    let told = play.quit();
    assert_eq!(told.matches("division by zero").count(), 2, "{told}");
}

/// Only the program itself could end a loop, and nobody would get out of the terminal.
#[test]
fn an_endless_loop_is_stopped() {
    let (_folder, mut play) = small();
    play.click("Hang", 0);
    play.wait_for("still running after 10 seconds");
    play.press("r");
    play.wait_without("still running");
    play.sees("You have 0 trips");
    let told = play.quit();
    assert!(told.contains("still running after 10"), "{told}");
}

/// What a program prints would destroy its picture, so it is there when it has ended.
#[test]
fn prints_at_the_end() {
    let (_folder, mut play) = small();
    play.click("Say", 0);
    play.click("More", 0);
    play.wait_for("You have 1 trips");
    play.click("Say", 0);
    play.rest(200);
    assert!(play.screen().find("count is").is_none());
    let told = play.quit();
    assert!(told.ends_with("count is 0\ncount is 1"), "{told}");
}

/// As in the built program, there is only the first window. Another one covers it, and nothing of it runs before it opens.
#[test]
fn an_app_with_several_windows() {
    let more = "  window More { Other() }\n}\n\ncomponent Other {\n  mount { print(\"it is open\") }\n  Text(\"The other one\")\n}\n\ncomponent App";
    let text = PROGRAM
        .replacen("}\n\ncomponent App", more, 1)
        .replace("  state count = 0", "  consume window\n  state count = 0")
        .replace("print(\"count is $count\")", "window.open(.more)");
    let folder = Folder::new(&[("small.mos", &text)]);
    let mut play = Play::new(&folder.path().join("small.mos"), KINDS[0], SIZE);
    play.wait_for("You have 0 trips");
    play.click("More", 0);
    play.wait_for("You have 1 trips");
    play.click("Say", 0);
    play.wait_for("The other one");
    play.wait_without("You have 1 trips");
    play.press("Escape");
    play.wait_for("You have 1 trips");
    play.wait_without("The other one");
    let told = play.quit();
    assert_eq!(told.matches("it is open").count(), 1, "{told}");
}

/// What a program stores is there when it runs again, and the clipboard is that of the terminal.
#[test]
fn storage_and_clipboard() {
    const KEEPS: &str = r#"
component App {
  consume storage
  consume clipboard
  state notes = storage.get("notes") ?? ""
  Column(pad: space.lg, gap: space.md) {
    TextField(label: "Notes", value: notes, autofocus: true, on change(v) {
      notes = v
      storage.set("notes", v)
    })
    Button(on click => clipboard.write_text("copied: $notes")) { "Copy" }
  }
}
import std.ui.{Button, TextField}
"#;
    let folder = Folder::new(&[("keeps.mos", KEEPS)]);
    let program = folder.path().join("keeps.mos");
    let mut play = Play::new(&program, KINDS[0], SIZE);
    play.wait_for("Notes");
    play.press("\"milk\"");
    // Line breaks are left out where there is one line, as in browsers.
    play.paste(" and \nbread");
    play.wait_for("milk and bread");
    play.click("Copy", 0);
    play.rest(200);
    let copied = String::from_utf8_lossy(&play.screen().clipboard).into_owned();
    assert_eq!(copied, "copied: milk and bread");
    let data = play.end();
    let mut again = Play::with_data(&program, KINDS[0], SIZE, data);
    again.wait_for("milk and bread");
    assert_eq!(again.quit(), "");
}

/// Without a terminal, the first picture is written as text, and nothing else but why there is no window.
#[test]
fn without_a_terminal() {
    let folder = Folder::new(&[("small.mos", PROGRAM)]);
    // Other systems always have a display, so there it would open a window and wait for somebody to close it.
    if cfg!(target_os = "linux") {
        let ran = folder.run(&["run", "small.mos"]);
        assert_eq!(ran.code, Some(0), "{}", ran.err);
        assert!(ran.err.contains("no display"), "{}", ran.err);
    }
    let ran = folder.run(&["run", "small.mos", "--target", "terminal"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert_eq!(ran.err, "");
    assert!(ran.out.contains("You have 0 trips"), "{}", ran.out);
    assert!(!ran.out.contains('\x1b'), "{:?}", ran.out);

    folder.write(
        "small.mos",
        PROGRAM.replace("$count trips", "$number trips"),
    );
    let ran = folder.run(&["run", "small.mos", "--target", "terminal"]);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.out, "");
    assert!(ran.err.contains("small.mos:11:"), "{}", ran.err);

    let ran = folder.run(&["run", "small.mos", "--target", "toaster"]);
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("terminal"), "{}", ran.err);
    let ran = folder.run(&["run", "other.mos"]);
    assert_ne!(ran.code, Some(0));
}

/// It says so at once, and shows no empty box.
#[test]
fn a_scene_in_a_terminal() {
    let program = "import std.scene3d.{Mesh, Scene3D}\n\ncomponent Ball {\n  Scene3D(\"A ball\") { Mesh(.sphere(1)) }\n}\n";
    let folder = Folder::new(&[("ball.mos", program)]);
    let run = ["run", "ball.mos", "--target", "terminal"];
    let ran = folder.run(&run);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.out, "");
    let message = "programs in a terminal can't show things in space yet";
    assert!(ran.err.contains(message), "{}", ran.err);
    assert!(ran.err.contains("ball.mos:4:3"), "{}", ran.err);

    // A program can show something else there.
    let scene = "Scene3D(\"A ball\") { Mesh(.sphere(1)) }";
    let either = format!(
        "consume system\n  if system.platform() == \"terminal\" {{ \"No ball here\" }} else {{ {scene} }}"
    );
    folder.write("ball.mos", program.replace(scene, &either));
    let ran = folder.run(&run);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(ran.out.contains("No ball here"), "{}", ran.out);
}

/// Somebody can end it from outside, and the terminal is as it was.
#[test]
fn ended_from_outside() {
    let (_folder, mut play) = small();
    play.session.signal(TERM);
    play.session.end();
    play.session.has_system_modes();
    assert!(!play.screen().is_on_other_page());
}

/// The command says what it can do.
#[test]
fn help() {
    let output = std::process::Command::new(MOSAIC)
        .args(["run", "--help"])
        .stdin(Stdio::null())
        .output()
        .expect("the program starts");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("--target") && text.contains("terminal"),
        "{text}"
    );
}
