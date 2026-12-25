//! The examples as programs of their own, in a terminal of the system behind which the emulator is: whatever happens to
//! them, the terminal is as it was before.

use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::emulator::Emulator;
use super::picture;
use super::session::{Session, example};

pub const PROMPT: &str = "$ ls\na  b  c\n$ program";

#[test]
fn quits() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    assert!(session.terminal.is_on_other_page());
    assert_eq!(session.terminal.title, "Tasks");
    picture::save("tasks", &session.terminal, &picture::DARK);
    // Down, done, a new one, which is typed and entered, and one that is deleted.
    session.type_in(b"\x1b[B ");
    session.wait_for("3 of 6");
    session.type_in(b"n");
    session.type_in("Call 花子".as_bytes());
    assert_eq!(
        session.terminal.cursor(),
        Some((13, 4)),
        "{}",
        session.terminal.text()
    );
    session.type_in(b"\r");
    session.wait_for("3 of 7");
    picture::save("tasks_typed", &session.terminal, &picture::DARK);
    session.type_in(b"\x1b\t\td");
    session.wait_for("Delete this task?");
    picture::save("tasks_dialog", &session.terminal, &picture::DARK);
    session.type_in(b"\t\r");
    session.wait_for("3 of 6");
    session.type_in(b"q");
    let status = session.end();
    assert!(status.success(), "{status:?}");
    session.is_clean();
    assert_eq!(session.terminal.text().trim_end(), PROMPT);
}

#[test]
fn control_c_ends_it() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"\x03");
    assert!(session.end().success());
    session.is_clean();
}

#[test]
fn signals() {
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
        let mut session = Session::start("tasks", &[], (80, 24));
        session.wait_for("Water the plants");
        session.signal(signal);
        let status = session.end();
        assert_eq!(status.signal(), Some(signal), "{status:?}");
        session.is_clean();
        assert_eq!(session.terminal.text().trim_end(), PROMPT);
    }
}

/// Even when it can't do anything anymore, as after an access to memory that isn't there.
#[test]
fn crashes() {
    for signal in [libc::SIGSEGV, libc::SIGABRT] {
        let mut session = Session::start("tasks", &[], (80, 24));
        session.wait_for("Water the plants");
        session.signal(signal);
        let status = session.end();
        assert_eq!(status.signal(), Some(signal), "{status:?}");
        session.is_clean();
    }
    let mut session = Session::start("tasks", &["--crash"], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"\x1b[24~");
    let status = session.end();
    assert!(!status.success());
    session.is_clean();
    // The message can be read.
    let text = session.terminal.text();
    assert!(
        text.starts_with(PROMPT) && text.contains("this is what was asked for"),
        "{text}"
    );
}

/// A shell is needed for that, as nobody else could continue it.
#[test]
fn stops_and_goes_on() {
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    let mut session = Session::start_with(
        "/bin/bash",
        &["--norc", "--noprofile", "-i"],
        (80, 24),
        true,
        |c| {
            c.env("PS1", "% ");
        },
    );
    session.wait_for("%");
    session.type_in(format!("{}\r", example("tasks").display()).as_bytes());
    session.wait_for("Water the plants");
    let before = session.terminal.text();
    session.type_in(b"\x1a");
    session.wait_for("Stopped");
    let is_quiet = |session: &Session| {
        let t = &session.terminal;
        // The shell wants to know what is pasted.
        assert_eq!(
            t.modes
                .iter()
                .copied()
                .filter(|m| *m != 2004)
                .collect::<Vec<_>>(),
            [7, 25]
        );
        assert!(!t.is_on_other_page() && t.keyboard.is_empty() && t.title == "sh");
    };
    is_quiet(&session);
    session.type_in(b"echo $((6*7))\r");
    session.wait_for("42");
    session.type_in(b"fg\r");
    session.wait_for("Water the plants");
    assert_eq!(session.terminal.text(), before);
    session.type_in(b" ");
    session.wait_for("3 of 6");
    session.type_in(b"q");
    session.wait_until("shell", |t| !t.is_on_other_page());
    is_quiet(&session);
    session.type_in(b"exit\r");
    session.end();
}

/// A shell ends a stopped program with a signal, and then continues it without giving it the terminal. It must not touch
/// that then, which would stop it for good.
#[test]
fn ends_while_it_is_stopped() {
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    let args = ["--norc", "--noprofile", "-i"];
    for name in ["tasks", "ask"] {
        let mut session = Session::start_with("/bin/bash", &args, (80, 24), true, |c| {
            c.env("PS1", "% ");
        });
        session.wait_for("%");
        session.type_in(format!("{}\r", example(name).display()).as_bytes());
        session.wait_until("start", |t| {
            t.find("Water").is_some() || t.find("What").is_some()
        });
        session.type_in(b"\x1a");
        session.wait_for("Stopped");
        session.type_in(b"clear() { printf '\\e[2J\\e[H'; }; clear; kill %1; wait\r");
        session.wait_for("Terminated");
        let t = &session.terminal;
        assert!(!t.is_on_other_page() && t.keyboard.is_empty());
        session.type_in(b"exit\r");
        session.end();
    }
}

/// Moves of the mouse and answers that arrive while the program ends aren't typed into the shell.
#[test]
fn nothing_is_left_for_the_shell() {
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    let args = ["--norc", "--noprofile", "-i"];
    let mut session = Session::start_with("/bin/bash", &args, (80, 24), true, |c| {
        c.env("PS1", "% ");
    });
    session.wait_for("%");
    for end in [&b"q"[..], b"\x1a"] {
        session.type_in(format!("{}\r", example("tasks").display()).as_bytes());
        session.wait_for("Water the plants");
        // All in one piece: the end, and what the mouse did until the terminal knew of it.
        let mut all = end.to_vec();
        for x in 1..40 {
            all.extend_from_slice(format!("\x1b[<35;{x};4M").as_bytes());
        }
        session.type_in(&all);
        session.wait_until("shell", |t| !t.is_on_other_page());
        session.type_in(b"echo $((6*7))\r");
        session.wait_for("42");
        let text = session.terminal.text();
        assert!(!text.contains(";4M") && !text.contains("[0n"), "{text}");
    }
    session.type_in(b"kill %1; exit\r");
    session.type_in(b"exit\r");
    session.end();
}

/// Without a shell it can't be stopped, and just goes on.
#[test]
fn goes_on_without_a_shell() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"\x1a");
    session.wait_for("Water the plants");
    session.type_in(b" ");
    session.wait_for("3 of 6");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// Nothing is done and nothing is sent while nothing happens.
#[test]
fn rests() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    // The probes for answers that never came are over by now.
    session.pump(Duration::from_millis(1500));
    let count = session.received.len();
    let wakes = || {
        let status = std::fs::read_to_string(format!("/proc/{}/status", session.child.id()))
            .unwrap_or_default();
        let line = status
            .lines()
            .find(|l| l.starts_with("voluntary_ctxt_switches"))
            .map(str::to_owned);
        line.unwrap_or_default()
    };
    let before = wakes();
    std::thread::sleep(Duration::from_secs(2));
    let after = wakes();
    assert_eq!(before, after);
    session.pump(Duration::from_millis(50));
    assert_eq!(session.received.len(), count);
    session.type_in(b"q");
    session.end();
}

#[test]
fn resizes() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    let mut resize = |columns: u16, rows: u16| {
        session.resize(columns, rows);
        session.pump(Duration::from_millis(150));
        session.terminal.text()
    };
    assert!(resize(100, 30).contains("Water the plants"));
    let small = resize(30, 8);
    assert!(
        small.contains("More room, please") && small.contains("30 × 8 → 50 × 12"),
        "{small}"
    );
    assert!(resize(60, 20).contains("Water the"));
}

/// What people do with a mouse, and with text that they copy.
#[test]
fn mouse_and_clipboard() {
    let mut session = Session::start("tasks", &[], (90, 26));
    session.wait_for("Water the plants");
    let find = |session: &Session, words: &str| {
        let found = session.terminal.find(words);
        found.unwrap_or_else(|| panic!("no {words:?} in\n{}", session.terminal.text()))
    };
    let mouse = |session: &mut Session, button: u32, times: usize, words: &str| {
        let (x, y) = find(session, words);
        let (x, y) = (x + 2, y + 1);
        for _ in 0..times {
            let up = if button < 64 {
                format!("\x1b[<{button};{x};{y}m")
            } else {
                String::new()
            };
            session.type_in(format!("\x1b[<{button};{x};{y}M{up}").as_bytes());
        }
    };
    // Later, the name of the chosen one is above the text too.
    let (x, y) = find(&session, "Fix the bike");
    mouse(&mut session, 0, 1, "Fix the bike");
    let behind = |t: &Emulator, y: usize| t.cell(x, y).pen.bg;
    session.wait_until("chosen line", |t| behind(t, y) != behind(t, y + 1));
    // The wheel moves the text at the right.
    assert!(session.terminal.find("Everything about it").is_some());
    mouse(&mut session, 65, 1, "lines as it takes");
    session.wait_until("a scrolled text", |t| {
        t.find("Everything about it").is_none()
    });
    mouse(&mut session, 64, 3, "This text is longer");
    session.wait_for("Everything about it");
    // A double click selects a word, which is copied.
    mouse(&mut session, 0, 1, "What is there");
    session.type_in("one zwölf three".as_bytes());
    mouse(&mut session, 0, 2, "zwölf");
    session.type_in(b"\x03");
    session.wait_until("a copied word", |t| t.clipboard == "zwölf".as_bytes());
    // It is pasted over all of it. The terminal doesn't tell what is on its clipboard, but the program knows.
    session.type_in(b"\x01\x16");
    let start = Instant::now();
    while session.terminal.find("one zwölf").is_some() {
        session.pump(Duration::from_millis(100));
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "nothing was pasted"
        );
    }
    session.wait_for("▏ zwölf");
    // With nothing to copy, the same key ends the program.
    std::thread::sleep(Duration::from_millis(1100));
    session.type_in(b"\x03");
    assert!(session.end().success());
    session.is_clean();
}

/// A terminal that says nothing at all, and one that calls itself dumb.
#[test]
fn silent_and_dumb() {
    let mut session = Session::start_with("tasks", &[], (80, 24), false, |_| {});
    session.wait_for("Water the plants");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
    let mut session = Session::start_with("tasks", &[], (80, 24), true, |c| {
        c.env("TERM", "dumb");
    });
    assert!(session.end().success());
    assert!(!session.received.contains(&0x1b));
    assert!(session.terminal.text().contains("Water the plants"));
}

#[test]
fn into_a_pipe() {
    let mut command = Command::new(example("tasks"));
    command
        .env_clear()
        .env("TERM", "xterm-256color")
        .stdin(Stdio::null());
    let output = command.output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("Water the plants") && !text.contains('\x1b'),
        "{text}"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn in_lines() {
    let mut session = Session::start("ask", &["Who is there?"], (60, 8));
    session.wait_for("Type your answer");
    assert!(!session.terminal.is_on_other_page());
    let text = session.terminal.text();
    assert!(
        text.starts_with(&format!("{PROMPT}\n? Who is there?")),
        "{text}"
    );
    picture::save("ask", &session.terminal, &picture::DARK);
    session.type_in(b"Ana");
    assert_eq!(session.terminal.cursor(), Some((5, 4)));
    session.type_in(b"\r");
    assert!(session.end().success());
    session.is_clean();
    // The answer stays, the hint doesn't, and what the program prints comes after it.
    assert_eq!(
        session.terminal.text().trim_end(),
        format!("{PROMPT}\n? Who is there?\n▸ Ana\nAna")
    );
    assert_eq!(session.terminal.cursor(), Some((0, 6)));
}

/// At the end of the screen, what was there before moves up.
#[test]
fn in_lines_at_the_bottom() {
    let mut session = Session::start("ask", &["Who is there?"], (60, 4));
    session.wait_for("Type your answer");
    session.type_in(b"\x1b");
    session.pump(Duration::from_millis(200));
    assert_eq!(session.end().code(), Some(1));
    session.is_clean();
    let history: Vec<String> = session
        .terminal
        .history
        .iter()
        .map(|row| row.iter().map(|c| &*c.text).collect::<String>())
        .collect();
    let all = format!(
        "{}\n{}",
        history
            .iter()
            .map(|l| l.trim_end())
            .collect::<Vec<_>>()
            .join("\n"),
        session.terminal.text()
    );
    assert!(
        all.trim_end()
            .starts_with(&format!("{PROMPT}\n? Who is there?")),
        "{all}"
    );
}
