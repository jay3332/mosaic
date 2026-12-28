//! What commands show while they work, in a terminal and where there is none.

use std::os::unix::process::ExitStatusExt;

use super::common::{Folder, MOSAIC};
use super::play::examples;
use super::session::Session;

/// Two tests, one of which computes for some seconds, so that also a fast machine shows it for a while.
const SLOW: &str = "func fib(n: int) -> int {
  if n < 2 { return n }
  return fib(n - 1) + fib(n - 2)
}

test \"quick\" {
  expect fib(2) == 1
}

test \"slow\" {
  expect fib(39) == 63245986
}
";

/// What moves the cursor up.
const UP: &str = "\r\x1b[";

fn start(folder: &Folder, words: &[&str], variables: &[(&str, &str)]) -> Session {
    Session::start_with(MOSAIC, words, (80, 24), true, |command| {
        command
            .current_dir(folder.path())
            .env("MOSAIC_LIVE", "off")
            .env("PATH", "/usr/bin:/bin")
            .envs(variables.iter().copied());
    })
}

fn received(session: &Session) -> String {
    String::from_utf8_lossy(&session.received).into_owned()
}

#[test]
fn it_goes_when_the_answer_comes() {
    let folder = Folder::new(&[("slow.mos", SLOW)]);
    let mut session = start(&folder, &["test", "slow.mos"], &[]);
    session.wait_for("1 of 2 tests");
    let text = session.terminal.text();
    assert!(text.contains("\n  testing "), "{text}");
    assert!(session.end().success());
    session.is_clean();
    let text = session.terminal.text();
    let mut lines = text.lines().skip_while(|line| !line.ends_with("program"));
    lines.next();
    let answer = lines.next().unwrap_or_default();
    assert!(answer.starts_with("2 tests passed in slow"), "{text}");
    assert!(lines.all(str::is_empty), "{text}");
    assert_eq!(session.terminal.position(), (0, 4), "{text}");
}

#[test]
fn ctrl_c_leaves_the_terminal_as_it_was() {
    let folder = Folder::new(&[("slow.mos", SLOW)]);
    let mut session = start(&folder, &["test", "slow.mos"], &[]);
    session.wait_for("1 of 2 tests");
    session.type_in(b"\x03");
    assert_eq!(session.end().signal(), Some(libc::SIGINT));
    session.is_clean();
    // What comes next stands below, on a line of its own.
    let (_, row) = session.terminal.position();
    let above = session.terminal.line(row - 1);
    assert!(above.contains("tests"), "{}", session.terminal.text());
}

#[test]
fn a_window_can_become_narrow() {
    let folder = Folder::new(&[("slow.mos", SLOW)]);
    // This terminal cuts lines, too.
    let mut session = start(
        &folder,
        &["test", "slow.mos"],
        &[("XTERM_VERSION", "XTerm(390)")],
    );
    session.wait_for("1 of 2 tests");
    session.resize(24, 10);
    session.wait_for("testing");
    let count = session.terminal.text().matches("testing").count();
    assert_eq!(count, 1, "{}", session.terminal.text());
    assert!(session.end().success());
    let text = session.terminal.text();
    assert!(text.starts_with("$ ls\na  b  c\n"), "{text}");
    assert!(!text.contains("testing"), "{text}");
}

#[test]
fn nothing_moves_where_nobody_wants_it() {
    // It runs often here, and nobody has to look at it.
    let shorter = SLOW.replace("fib(39) == 63245986", "fib(37) == 24157817");
    let folder = Folder::new(&[("slow.mos", &shorter)]);
    let run = |words: &[&str], variables: &[(&str, &str)]| {
        let mut session = start(&folder, &[&["test", "slow.mos"], words].concat(), variables);
        assert!(session.end().success());
        received(&session)
    };
    for (words, variables) in [
        (&["--quiet"][..], &[][..]),
        (&["-q"], &[]),
        (&["--json"], &[]),
        (&[], &[("TERM", "dumb")]),
        (&[], &[("CI", "true")]),
    ] {
        let text = run(words, variables);
        let is_plain = !text.contains(UP) && !text.contains("testing");
        assert!(is_plain, "{words:?} {variables:?}: {text:?}");
    }
    // It has no colors, but it is there.
    let text = run(&[], &[("NO_COLOR", "1")]);
    assert!(text.contains(UP) && !text.contains("\x1b[2m"), "{text:?}");
}

#[test]
fn a_build_says_how_long_each_step_took() {
    let folder = Folder::new(&[]);
    let hello = examples().join("hello.mos");
    let hello = hello.to_str().expect("a path");
    let build = |words: &[&str], variables: &[(&str, &str)]| {
        let words = [&["build", hello, "-t", "web", "-o", "site"], words].concat();
        let mut session = start(&folder, &words, variables);
        assert!(session.end().success());
        session.is_clean();
        session.terminal.text()
    };
    for text in [build(&[], &[]), build(&[], &[("TERM", "dumb")])] {
        assert!(text.contains("index.html"), "{text}");
        assert!(text.contains("\n  checking "), "{text}");
        assert!(text.contains(" lines a second"), "{text}");
        assert!(text.contains("s  optimizing 0."), "{text}");
    }
    let text = build(&["--quiet"], &[]);
    assert!(
        text.contains("index.html") && !text.contains("checking"),
        "{text}"
    );
}
