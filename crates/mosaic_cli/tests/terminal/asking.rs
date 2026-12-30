//! `cli.show`: what a program for the command line shows below the prompt. With `mosaic run` and compiled, both have to do the same.

use std::fs::{self, File};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitStatus};

use super::common::{Folder, MOSAIC};
use super::play::examples;
use super::session::{PROMPT, Session};

/// Asks twice, and writes before, meanwhile and afterwards.
const TWICE: &str = r#"
import std.cli.{cli}
import std.ui.{Button}

app Twice { run = main }

component Picker {
  property names: List<string>
  event choose(name: string)
  Column(focus_group: .vertical) {
    for name in names key name {
      Button(name, on click {
        print("chosen: $name")
        choose(name)
      })
    }
  }
}

async func pick(names: List<string>) -> string? needs { cli } =
  await cli.show<string>(answer => Picker(names, on choose(name) => answer(name)))

async func main(args: List<string>) -> int needs { cli } {
  cli.print("Before")
  defer { cli.print("Done") }
  let first = await pick(["Ada", "Bob"]) else { return 3 }
  cli.print("First $first")
  let second = await pick(["Cleo", "Dan"]) else { return 4 }
  cli.print("Second $second")
  return 0
}
"#;

/// A program for the command line in a terminal, with files in the place of the input and the output where a test says so.
fn start(program: &[&str], input: Option<&Path>, output: Option<&Path>) -> Session {
    let open = |path: &Path| File::open(path).expect("the input");
    let make = |path: &Path| File::create(path).expect("the output");
    Session::start_with(program[0], &program[1..], (60, 16), true, |command| {
        command.env("MOSAIC_LIVE", "off");
        if let Some(path) = input {
            command.stdin(open(path));
        }
        if let Some(path) = output {
            command.stdout(make(path));
            // SAFETY: it only makes a system call.
            unsafe {
                command.pre_exec(|| {
                    // The terminal is still at the complaints.
                    libc::ioctl(2, libc::TIOCSCTTY as _, 0);
                    Ok(())
                });
            }
        }
    })
}

/// What is below the prompt when the program has ended, without spaces at the ends of lines.
fn end(mut session: Session) -> (ExitStatus, String) {
    let status = session.end();
    session.is_clean();
    let text = session.terminal.text();
    let text = text.strip_prefix(PROMPT).unwrap_or(&text);
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    (status, lines.join("\n").trim().to_owned())
}

fn asks_twice(program: &[&str]) {
    let mut session = start(program, None, None);
    session.wait_for("Bob");
    session.type_in(b"\x1b[B");
    session.type_in(b"\r");
    session.wait_for("First Bob");
    session.wait_for("Dan");
    session.type_in(b"\r");
    let (status, text) = end(session);
    assert_eq!(status.code(), Some(0), "{text}");
    let order = [
        "Before",
        "Ada",
        "Bob",
        "First Bob",
        "Cleo",
        "Dan",
        "Second Cleo",
        "Done",
    ];
    let mut rest = text.as_str();
    for words in order {
        let at = rest.find(words);
        rest = &rest[at.unwrap_or_else(|| panic!("no {words:?} in its place in\n{text}"))..];
    }
    assert!(text.contains("chosen: Bob"), "{text}");

    // Escape gives nothing, and Ctrl+C ends the program.
    for (key, code) in [(&b"\x1b"[..], 3), (b"\x03", 130)] {
        let mut session = start(program, None, None);
        session.wait_for("Bob");
        session.type_in(key);
        let (status, text) = end(session);
        assert_eq!(status.code(), Some(code), "{text}");
        assert!(text.contains("Ada") && text.ends_with("Done"), "{text}");
    }
}

/// The lines come from a pipe and the result goes into one, while somebody types.
fn picks_a_line(program: &[&str], folder: &Folder) {
    let (input, output) = (folder.path().join("input"), folder.path().join("output"));
    fs::write(&input, "apple\nbanana\ncherry\n").expect("the input");
    let mut session = start(program, Some(&input), Some(&output));
    session.wait_for("3 of 3");
    session.type_in(b"a");
    session.wait_for("2 of 3");
    session.type_in(b"\x1b[B");
    session.type_in(b"\r");
    let (status, text) = end(session);
    assert_eq!(status.code(), Some(0), "{text}");
    assert_eq!(text, "Pick one: banana");
    assert_eq!(folder.read("output"), "banana\n");
}

/// A folder with both programs.
fn programs() -> Folder {
    let pick = fs::read_to_string(examples().join("command_line/pick.mos")).expect("an example");
    Folder::new(&[("twice.mos", TWICE), ("pick.mos", &pick)])
}

#[test]
fn asks_below_the_prompt() {
    let folder = programs();
    let path = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    asks_twice(&[MOSAIC, "run", &path("twice.mos")]);
    picks_a_line(&[MOSAIC, "run", &path("pick.mos")], &folder);
}

#[test]
fn nobody_can_be_asked() {
    let folder = programs();
    let ran = folder.run_with(&["run", "pick.mos"], "apple\nbanana\n");
    assert_eq!((ran.code, ran.out.as_str()), (Some(1), ""), "{ran:#?}");
}

/// Compiles the library the first time, unless the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn a_compiled_program_asks_too() {
    let folder = programs();
    let build = |name: &str| {
        let ran = folder.run(&["build", &format!("{name}.mos"), "--out", "made"]);
        assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
        let made = folder.path().join("made").join(std::env::consts::OS);
        made.join(name).to_str().unwrap().to_owned()
    };
    asks_twice(&[&build("twice")]);
    picks_a_line(&[&build("pick")], &folder);
    let ran = Command::new(build("pick"))
        .stdin(std::process::Stdio::null())
        .output();
    assert_eq!(ran.expect("it starts").status.code(), Some(1));
}
