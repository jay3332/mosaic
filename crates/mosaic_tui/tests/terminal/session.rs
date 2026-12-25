//! A program of its own in a terminal of the system, behind which the emulator is.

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

/// A running program.
pub struct Session {
    pub child: Child,
    pub master: File,
    /// Keeps the terminal alive when the program is gone, as a shell would, and tells its modes.
    pub slave: File,
    before: libc::termios,
    pub terminal: Emulator,
    /// What the terminal answers when it is asked for its attributes.
    pub answers: bool,
    /// Answers that it didn't give, then.
    pub unsaid: Vec<u8>,
    pub received: Vec<u8>,
}

fn modes(file: &File) -> libc::termios {
    unsafe {
        let mut out = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(file.as_raw_fd(), &mut out), 0);
        out
    }
}

impl Session {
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
            .env("LANG", "en_US.UTF-8");
        change(&mut command);
        unsafe {
            command.pre_exec(|| {
                // It gets this terminal, as if a shell in it had started it.
                libc::setsid();
                // The standard input may be something else.
                libc::ioctl(1, libc::TIOCSCTTY as _, 0);
                Ok(())
            });
        }
        let before = modes(&slave);
        let mut terminal = Emulator::new(columns.into(), rows.into());
        terminal.title = "sh".into();
        // What was there before.
        terminal.feed(b"$ ls\r\na  b  c\r\n$ program\r\n");
        let child = command.spawn().unwrap();
        Self {
            child,
            master,
            slave,
            before,
            terminal,
            answers,
            unsaid: Vec::new(),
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
                "]11" => "\x1b]11;rgb:1212/1212/1212\x1b\\".into(),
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
        let now = modes(&self.slave);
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
