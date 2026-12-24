//! The examples as programs of their own, in a terminal of the system behind which the emulator is: whatever happens to
//! them, the terminal is as it was before.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::emulator::{Color, Emulator};
use super::picture;

/// Where cargo puts the examples. It makes them for `cargo test`, but not for `cargo test --test terminal`.
fn example(name: &str) -> PathBuf {
    let own = std::env::current_exe().unwrap();
    let path = own
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join(name);
    assert!(
        path.exists(),
        "first run `cargo build -p mosaic_tui --examples`"
    );
    path
}

struct Session {
    child: Child,
    master: File,
    /// Keeps the terminal alive when the program is gone, as a shell would.
    _slave: File,
    before: libc::termios,
    terminal: Emulator,
    /// Whether the terminal answers when it is asked for something.
    answers: bool,
    /// What it says is behind letters.
    background: &'static str,
    received: Vec<u8>,
}

/// The modes of a terminal, asked at the end that the emulator has. At the other one, macOS answers nobody anymore when
/// the first program of a session has ended, which here is the one that is tested.
fn modes(master: &File) -> libc::termios {
    unsafe {
        let mut out = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(master.as_raw_fd(), &mut out), 0);
        out
    }
}

impl Session {
    fn start(name: &str, args: &[&str], size: (u16, u16)) -> Self {
        Self::start_with(name, args, size, true, |_| {})
    }

    fn start_with(
        name: &str,
        args: &[&str],
        (columns, rows): (u16, u16),
        answers: bool,
        change: impl FnOnce(&mut Command),
    ) -> Self {
        let (mut master, mut slave) = (0, 0);
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let (master, slave) = unsafe {
            let none = std::ptr::null_mut();
            assert_eq!(
                libc::openpty(
                    &mut master,
                    &mut slave,
                    none,
                    none.cast(),
                    (&raw const size).cast_mut()
                ),
                0
            );
            libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
            (File::from_raw_fd(master), File::from_raw_fd(slave))
        };
        let end = || Stdio::from(OwnedFd::from(slave.try_clone().unwrap()));
        // A shell has a name of its own.
        let mut command = if name.starts_with('/') {
            Command::new(name)
        } else {
            Command::new(example(name))
        };
        command.args(args).stdin(end()).stdout(end()).stderr(end());
        command
            .env_clear()
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("LANG", "en_US.UTF-8")
            // Nothing is found there: on macOS it would write to the clipboard of whoever runs the tests.
            .env("PATH", "/nowhere");
        change(&mut command);
        unsafe {
            command.pre_exec(|| {
                // It gets this terminal, as if a shell in it had started it.
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                // A test that runs in the background of a script would pass on that they are ignored.
                for signal in [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
                    libc::signal(signal, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        let before = modes(&master);
        let mut terminal = Emulator::new(columns.into(), rows.into());
        terminal.title = "sh".into();
        // What was there before.
        terminal.feed(b"$ ls\r\na  b  c\r\n$ program\r\n");
        let child = command.spawn().unwrap();
        Self {
            child,
            master,
            _slave: slave,
            before,
            terminal,
            answers,
            background: "1212/1212/1212",
            received: Vec::new(),
        }
    }

    /// Passes on what the program sends, and answers it, until it has been quiet for a while.
    fn pump(&mut self, quiet: Duration) {
        let mut last = Instant::now();
        let start = Instant::now();
        while last.elapsed() < quiet && start.elapsed() < Duration::from_secs(30) {
            let mut poll = libc::pollfd {
                fd: self.master.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut poll, 1, 10) } != 1 {
                continue;
            }
            let mut bytes = [0; 4096];
            let count = self.master.read(&mut bytes).unwrap_or(0);
            if count == 0 {
                return;
            }
            last = Instant::now();
            self.received.extend_from_slice(&bytes[..count]);
            // One by one, as answers depend on where the cursor is.
            for byte in &bytes[..count] {
                self.terminal.feed(std::slice::from_ref(byte));
                self.answer();
            }
        }
    }

    fn answer(&mut self) {
        for asked in std::mem::take(&mut self.terminal.asked) {
            let (x, y) = self.terminal.position();
            let answer = match asked.as_str() {
                "c" => "\x1b[?62;22c".into(),
                "6n" => format!("\x1b[{};{}R", y + 1, x + 1),
                "?2026$p" => "\x1b[?2026;2$y".into(),
                "?u" => "\x1b[?0u".into(),
                "]11" => format!("\x1b]11;rgb:{}\x1b\\", self.background),
                "]10" => "\x1b]10;rgb:eeee/eeee/eeee\x1b\\".into(),
                _ => String::new(),
            };
            if self.answers {
                self.master.write_all(answer.as_bytes()).unwrap();
            }
        }
    }

    /// Waits until some words are on the screen.
    #[track_caller]
    fn wait_for(&mut self, words: &str) {
        self.wait_until(words, |t| t.find(words).is_some());
    }

    #[track_caller]
    fn wait_until(&mut self, what: &str, is_so: impl Fn(&Emulator) -> bool) {
        let start = Instant::now();
        while !is_so(&self.terminal) {
            self.pump(Duration::from_millis(20));
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no {what:?} in\n{}",
                self.terminal.text()
            );
        }
        self.pump(Duration::from_millis(60));
    }

    fn type_in(&mut self, bytes: &[u8]) {
        self.master.write_all(bytes).unwrap();
        self.pump(Duration::from_millis(100));
    }

    fn signal(&self, signal: i32) {
        unsafe { libc::kill(self.child.id() as i32, signal) };
    }

    fn end(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            self.pump(Duration::from_millis(20));
            if let Some(status) = self.child.try_wait().unwrap() {
                self.pump(Duration::from_millis(50));
                return status;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "it doesn't end");
        }
    }

    /// Everything is as it was: the modes of the system and those of the terminal.
    #[track_caller]
    fn is_clean(&self) {
        let now = modes(&self.master);
        let flags = |m: &libc::termios| (m.c_iflag, m.c_oflag, m.c_cflag, m.c_lflag, m.c_cc);
        assert_eq!(flags(&now), flags(&self.before));
        let t = &self.terminal;
        assert!(t.is_done(), "the end of something is missing");
        assert!(!t.is_on_other_page());
        assert_eq!(t.modes.iter().copied().collect::<Vec<_>>(), [7, 25]);
        assert_eq!((t.keyboard.len(), t.other_keys, t.cursor_style), (0, 0, 0));
        assert_eq!(t.title, "sh");
        assert_eq!(t.pen, Default::default());
        assert!(t.cursor().is_some());
    }
}

const PROMPT: &str = "$ ls\na  b  c\n$ program";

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
    line.unwrap_or_default().to_owned()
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
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        session.terminal.resize(columns.into(), rows.into());
        unsafe { libc::ioctl(session.master.as_raw_fd(), libc::TIOCSWINSZ as _, &size) };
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

/// Fills it with programs that stand for those of macOS for the clipboard, but write to a file. A line above the text says which
/// locale they were started with.
#[cfg(target_os = "macos")]
fn fake_clipboard() {
    use std::os::unix::fs::PermissionsExt;
    let dir = PathBuf::from(CLIPBOARD);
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

/// The terminal of macOS shows many questions instead of answering them, but tells its colors.
#[test]
fn light_terminal_of_a_mac() {
    let mut session = Session::start_with("tasks", &[], (80, 24), true, |c| {
        c.env("TERM_PROGRAM", "Apple_Terminal")
            .env("TERM_PROGRAM_VERSION", "466");
    });
    session.background = "ffff/ffff/ffff";
    session.wait_for("Water the plants");
    let sent = String::from_utf8_lossy(&session.received).into_owned();
    assert!(!sent.contains("$p") && !sent.contains("\x1bP") && !sent.contains("\x1b[?u"));
    let (x, y) = session.terminal.find("Book the train").unwrap();
    let pen = &session.terminal.cell(x, y).pen;
    let Color::Rgb(color) = pen.fg else {
        panic!("{pen:?}")
    };
    assert!(
        color.to_be_bytes()[1..].iter().all(|part| *part < 0x60),
        "{color:06x} on white"
    );
    session.type_in(b"q");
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
