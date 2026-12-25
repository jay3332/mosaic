//! A program of its own in a terminal of the system, behind which the emulator is.

use crate::left_out::left_out;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::emulator::Emulator;

/// Where cargo puts the examples. It makes them for `cargo test`, but not for `cargo test --test terminal`.
pub fn example(name: &str) -> PathBuf {
    let own = std::env::current_exe().unwrap();
    // This test is in `deps`, or deeper in `build` with a newer cargo.
    own.ancestors()
        .map(|folder| folder.join("examples").join(name))
        .find(|path| path.exists())
        .expect("first run `cargo build -p mosaic_tui --examples`")
}

/// What is in the terminal before the program starts.
pub const PROMPT: &str = "$ ls\na  b  c\n$ program";

/// A running program.
pub struct Session {
    pub child: Child,
    pub master: File,
    /// Keeps the terminal alive when the program is gone, as a shell would.
    pub slave: File,
    before: libc::termios,
    pub terminal: Emulator,
    /// Whether the terminal answers when it is asked for something.
    pub answers: bool,
    /// Answers that it didn't give, then.
    pub unsaid: Vec<u8>,
    /// What it says is behind letters.
    pub background: &'static str,
    pub received: Vec<u8>,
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

/// Where the programs are that shells start.
pub const PROGRAMS: &str = "/usr/bin:/bin";

impl Session {
    /// A shell with the prompt `%`, if there is one.
    pub fn shell(size: (u16, u16)) -> Option<Self> {
        const BASH: &str = "/bin/bash";
        if !std::path::Path::new(BASH).exists() {
            left_out("there is no bash");
            return None;
        }
        let args = ["--norc", "--noprofile", "-i"];
        let mut session = Self::start_with(BASH, &args, size, true, |c| {
            c.env("PS1", "% ").env("PATH", PROGRAMS);
        });
        session.wait_for("%");
        Some(session)
    }

    pub fn start(name: &str, args: &[&str], size: (u16, u16)) -> Self {
        Self::start_with(name, args, size, true, |_| {})
    }

    pub fn start_with(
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
        unsafe {
            // Before what a test changes, which may be the same signals.
            command.pre_exec(|| {
                // It gets this terminal, as if a shell in it had started it.
                libc::setsid();
                // The standard input may be something else.
                libc::ioctl(1, libc::TIOCSCTTY as _, 0);
                // A test that runs in the background of a script would pass on that they are ignored.
                for signal in [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTSTP] {
                    libc::signal(signal, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        change(&mut command);
        let before = modes(&master);
        let mut terminal = Emulator::new(columns.into(), rows.into());
        terminal.title = "sh".into();
        // What was there before.
        terminal.feed(PROMPT.replace('\n', "\r\n").as_bytes());
        terminal.feed(b"\r\n");
        let child = command.spawn().unwrap();
        Self {
            child,
            master,
            slave,
            before,
            terminal,
            answers,
            unsaid: Vec::new(),
            background: "1212/1212/1212",
            received: Vec::new(),
        }
    }

    /// Passes on what the program sends, and answers it, until it has been quiet for a while.
    pub fn pump(&mut self, quiet: Duration) {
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

    pub fn answer(&mut self) {
        for asked in std::mem::take(&mut self.terminal.asked) {
            let (x, y) = self.terminal.position();
            let answer = match asked.as_str() {
                "c" => "\x1b[?62;22c".into(),
                "6n" => format!("\x1b[{};{}R", y + 1, x + 1),
                "?2026$p" => "\x1b[?2026;2$y".into(),
                "?u" => "\x1b[?0u".into(),
                "5n" => "\x1b[0n".into(),
                "]11" => format!("\x1b]11;rgb:{}\x1b\\", self.background),
                "]10" => "\x1b]10;rgb:eeee/eeee/eeee\x1b\\".into(),
                _ => String::new(),
            };
            if self.answers {
                self.master.write_all(answer.as_bytes()).unwrap();
            } else {
                self.unsaid.extend_from_slice(answer.as_bytes());
            }
        }
    }

    /// Waits until some words are on the screen.
    #[track_caller]
    pub fn wait_for(&mut self, words: &str) {
        self.wait_until(words, |t| t.find(words).is_some());
    }

    #[track_caller]
    pub fn wait_until(&mut self, what: &str, is_so: impl Fn(&Emulator) -> bool) {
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

    pub fn type_in(&mut self, bytes: &[u8]) {
        self.master.write_all(bytes).unwrap();
        self.pump(Duration::from_millis(100));
    }

    pub fn signal(&self, signal: i32) {
        unsafe { libc::kill(self.child.id() as i32, signal) };
    }

    pub fn end(&mut self) -> ExitStatus {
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

    /// The system treats the terminal as before.
    #[track_caller]
    pub fn has_system_modes(&self) {
        let now = modes(&self.master);
        let flags = |m: &libc::termios| (m.c_iflag, m.c_oflag, m.c_cflag, m.c_lflag, m.c_cc);
        assert_eq!(flags(&now), flags(&self.before));
    }

    /// Everything is as it was: the modes of the system and those of the terminal.
    #[track_caller]
    pub fn is_clean(&self) {
        self.has_system_modes();
        let t = &self.terminal;
        assert!(t.is_done(), "the end of something is missing");
        assert!(!t.is_on_other_page());
        assert_eq!(t.modes.iter().copied().collect::<Vec<_>>(), [7, 25]);
        assert_eq!((t.keyboard.len(), t.other_keys, t.cursor_style), (0, 0, 0));
        assert_eq!(t.title, "sh");
        assert_eq!(t.pen, Default::default());
        assert!(t.cursor().is_some());
    }

    /// Changes the size of the terminal, and tells the program.
    pub fn resize(&mut self, columns: u16, rows: u16) {
        self.terminal.resize(columns.into(), rows.into());
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ as _, &size) };
    }
}
