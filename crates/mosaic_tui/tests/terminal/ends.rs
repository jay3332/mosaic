//! The examples as programs of their own, in a terminal of the system behind which the emulator is: whatever happens to
//! them, the terminal is as it was before.

use std::os::fd::AsRawFd;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::emulator::{Color, Emulator};
use super::picture;
pub use super::session::PROMPT;
use super::session::{Session, example};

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
    for signal in [libc::SIGSEGV, libc::SIGBUS, libc::SIGABRT] {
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
    // A crash that nobody sent, and what the standard library says about it.
    let mut session = Session::start("tasks", &["--crash"], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"\x1b[23~");
    let status = session.end();
    assert_eq!(status.signal(), Some(libc::SIGABRT), "{status:?}");
    session.is_clean();
    let text = session.terminal.text();
    assert!(
        text.starts_with(PROMPT) && text.contains("has overflowed its stack"),
        "{text}"
    );
}

/// A shell is needed for that, as nobody else could continue it.
#[test]
fn stops_and_goes_on() {
    let Some(mut session) = Session::shell((80, 24)) else {
        return;
    };
    session.type_in(format!("{}\r", example("tasks").display()).as_bytes());
    session.wait_for("Water the plants");
    let before = session.terminal.text();
    session.type_in(b"\x1a");
    session.wait_for("Stopped");
    let is_quiet = |session: &Session| {
        let t = &session.terminal;
        // The shell wants to know what is pasted, and that of macOS sends 8 bits for keys with Option.
        assert_eq!(
            t.modes
                .iter()
                .copied()
                .filter(|m| ![1034, 2004].contains(m))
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
    // Stopped without being asked. Several times, as it matters what the system does first.
    let before = session.terminal.text();
    for _ in 0..4 {
        let program = unsafe { libc::tcgetpgrp(session.master.as_raw_fd()) };
        assert!(program > 0 && program != session.child.id() as i32);
        unsafe { libc::kill(program, libc::SIGSTOP) };
        session.wait_for("Stopped");
        session.type_in(b"fg\r");
        session.wait_until("the same as before", |t| t.text() == before);
    }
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
    for (name, option, shown) in [("tasks", "", "Water"), ("trouble", "--lines", "ready")] {
        let Some(mut session) = Session::shell((80, 24)) else {
            return;
        };
        session.type_in(format!("{} {option}\r", example(name).display()).as_bytes());
        session.wait_for(shown);
        session.type_in(b"\x1a");
        session.wait_for("Stopped");
        session.type_in(b"kill %1; sleep 0.5\r");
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
    let Some(mut session) = Session::shell((80, 24)) else {
        return;
    };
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

/// Without a shell it can't be stopped, and just goes on, without giving the terminal back in between.
#[test]
fn goes_on_without_a_shell() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"\x1a");
    session.pump(Duration::from_millis(100));
    assert!(session.terminal.is_on_other_page());
    session.wait_for("Water the plants");
    session.type_in(b" ");
    session.wait_for("3 of 6");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// How often the threads of a program began to run or stopped.
#[cfg(target_os = "macos")]
fn wakes(id: u32) -> i32 {
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    let to = (&raw mut info).cast();
    let got = unsafe { libc::proc_pidinfo(id as i32, libc::PROC_PIDTASKINFO, 0, to, size) };
    assert_eq!(got, size, "{}", std::io::Error::last_os_error());
    info.pti_csw
}

/// How often a program had to wait for something.
#[cfg(not(target_os = "macos"))]
fn wakes(id: u32) -> String {
    let status = std::fs::read_to_string(format!("/proc/{id}/status")).unwrap_or_default();
    let mut lines = status.lines();
    let line = lines.find(|l| l.starts_with("voluntary_ctxt_switches"));
    line.expect("the system tells it").to_owned()
}

/// Nothing is done and nothing is sent while nothing happens.
#[test]
fn rests() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    // The probes for answers that never came are over by now.
    session.pump(Duration::from_millis(1500));
    let count = session.received.len();
    let before = wakes(session.child.id());
    std::thread::sleep(Duration::from_secs(2));
    let after = wakes(session.child.id());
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

#[cfg(target_os = "macos")]
const CLIPBOARD: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/clipboard");

/// Fills it with programs that stand for those of macOS for the clipboard, but write to a file. A line above the text says
/// which locale they were started with.
#[cfg(target_os = "macos")]
fn fake_clipboard() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::path::PathBuf::from(CLIPBOARD);
    std::fs::create_dir_all(&dir).unwrap();
    let text = dir.join("text");
    let _ = std::fs::remove_file(&text);
    let text = text.display();
    for (name, script) in [
        ("pbcopy", format!("(echo \"$LC_ALL\"; /bin/cat) > '{text}'")),
        ("pbpaste", format!("/usr/bin/tail -n +2 '{text}'")),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    }
}

/// What people do with a mouse, and with text that they copy.
#[test]
fn mouse_and_clipboard() {
    let mut session = Session::start_with("tasks", &[], (90, 26), true, |c| {
        #[cfg(target_os = "macos")]
        {
            fake_clipboard();
            c.env("PATH", CLIPBOARD).env_remove("LANG");
        }
        #[cfg(not(target_os = "macos"))]
        let _ = c;
    });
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
    session.type_in(b"\x1b[97;5u\x16");
    let start = Instant::now();
    while session.terminal.find("one zwölf").is_some() {
        session.pump(Duration::from_millis(100));
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "nothing was pasted"
        );
    }
    session.wait_for("▏ zwölf");
    #[cfg(target_os = "macos")]
    assert_eq!(
        std::fs::read_to_string(format!("{CLIPBOARD}/text")).unwrap(),
        "en_US.UTF-8\nzwölf"
    );
    // With nothing to copy, the same key ends the program.
    std::thread::sleep(Duration::from_millis(1100));
    session.type_in(b"\x03");
    assert!(session.end().success());
    session.is_clean();
}

/// Option and Command with keys, as the terminals of macOS send them.
#[test]
fn keys_of_a_mac() {
    let mut session = Session::start("tasks", &[], (80, 24));
    session.wait_for("Water the plants");
    session.type_in(b"none two three");
    // Option with Left twice, from Terminal and Ghostty and then from kitty, and with Right.
    session.type_in(b"\x1bb\x1b[1;3D1");
    session.wait_for("▏ one 1two three");
    session.type_in(b"\x1bf2");
    session.wait_for("▏ one 1two2 three");
    // Option with Backspace.
    session.type_in(b"\x1b\x7f");
    session.wait_for("▏ one  three");
    // Letters that Option types.
    session.type_in("å∂é".as_bytes());
    session.wait_for("▏ one å∂é three");
    // Command with Left, Right and Backspace, from Ghostty.
    session.type_in(b"\x01<\x05>");
    session.wait_for("▏ <one å∂é three>");
    session.type_in(b"\x1b[D\x15");
    session.wait_for("▏ > ");
    session.type_in(b"\x03");
    assert!(session.end().success());
    session.is_clean();
}

/// The terminal of macOS shows many questions instead of answering them, but tells its colors: at the start, and after
/// another program had it. What it still answers at the end is taken in as well.
#[test]
fn light_terminal_of_a_mac() {
    let mut session = Session::start_with("tasks", &[], (80, 24), true, |c| {
        c.env("TERM_PROGRAM", "Apple_Terminal")
            .env("TERM_PROGRAM_VERSION", "466");
    });
    session.background = "ffff/ffff/ffff";
    session.wait_for("Water the plants");
    #[track_caller]
    fn is_light(session: &Session) {
        let (x, y) = session.terminal.find("Book the train").unwrap();
        let pen = &session.terminal.cell(x, y).pen;
        let Color::Rgb(color) = pen.fg else {
            panic!("{pen:?}")
        };
        let parts = color.to_be_bytes();
        let is_dark = parts[1..].iter().all(|part| *part < 0x60);
        assert!(is_dark, "{color:06x} on white");
    }
    is_light(&session);
    // It got a dark one while the program was stopped.
    session.background = "1212/1212/1212";
    session.signal(libc::SIGSTOP);
    std::thread::sleep(Duration::from_millis(30));
    session.signal(libc::SIGCONT);
    session.wait_until("light letters", |t| {
        let at = t.find("Book the train");
        at.is_some_and(|(x, y)| matches!(t.cell(x, y).pen.fg, Color::Rgb(c) if c & 0xff > 0xa0))
    });
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
    let sent = String::from_utf8_lossy(&session.received).into_owned();
    for unknown in ["$p", "\x1bP", "\x1b[?u", "\x1b[5n", "\x1b[6n", "\x1b[>0q"] {
        assert!(!sent.contains(unknown), "{unknown:?}");
    }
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
