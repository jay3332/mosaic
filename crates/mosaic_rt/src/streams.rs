//! The command line around a program: what it reads and writes, and what somebody wants who presses Ctrl+C.
//!
//! `mosaic run` has the same code for the same purpose, so a program behaves alike in both. It needs nothing but the standard library and `libc`.

use std::ffi::OsString;
use std::io::{self, ErrorKind, IsTerminal, Read, Write};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

/// How much is written at once when nobody waits for each line.
const ROOM: usize = 1 << 16;

/// How long a program has to end by itself when somebody wants that.
const LAST: Duration = Duration::from_secs(1);

/// The code of a program whose output nobody wants any more, as when `head` has seen enough: that of a program which a signal has ended.
const NOBODY_READS: u8 = 128 + 13;

/// Where the output goes. In a terminal each line is there at once, and in a file or a pipe many go together.
pub struct Output {
    waiting: Vec<u8>,
    is_terminal: bool,
    /// Whether nobody reads the output any more, or it can't be written. [`ended_by`] says so then.
    is_broken: bool,
}

impl Output {
    /// That of this program.
    pub fn new() -> Self {
        Self {
            waiting: Vec::new(),
            is_terminal: io::stdout().is_terminal(),
            is_broken: false,
        }
    }

    /// Writes a text, or a complaint, before which everything else is written that waits.
    pub fn put(&mut self, text: &str, is_complaint: bool) {
        if is_complaint {
            self.flush();
            // Nobody may be there to read it.
            let _ = io::stderr().write_all(text.as_bytes());
            return;
        }
        if self.is_broken {
            return;
        }
        self.waiting.extend_from_slice(text.as_bytes());
        if self.is_terminal || self.waiting.len() >= ROOM {
            self.flush();
        }
    }

    /// Writes what waits. Do this before waiting for anything, and at the end.
    pub fn flush(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        let mut output = io::stdout().lock();
        let done = output
            .write_all(&self.waiting)
            .and_then(|()| output.flush());
        self.waiting.clear();
        if let Err(why) = done {
            self.is_broken = true;
            if why.kind() == ErrorKind::BrokenPipe {
                end_soon(NOBODY_READS);
            } else {
                let _ = writeln!(io::stderr(), "error: the output can't be written: {why}");
                end_soon(1);
            }
        }
    }
}

/// What is known of the surroundings, by the number of the case in the library's `Fact`.
pub fn fact(number: u32) -> bool {
    match number {
        0 => io::stdin().is_terminal(),
        1 => io::stdout().is_terminal(),
        2 => io::stdout().is_terminal() && wants_colors(),
        _ => io::stderr().is_terminal() && wants_colors(),
    }
}

fn wants_colors() -> bool {
    let var = |name| std::env::var_os(name).filter(|value: &OsString| !value.is_empty());
    var("NO_COLOR").is_none() && var("TERM").is_none_or(|term| term != "dumb")
}

/// The input, in parts that end with a line break.
#[derive(Default)]
pub struct Input {
    /// The beginning of a line whose end wasn't read yet.
    rest: Vec<u8>,
    is_over: bool,
}

impl Input {
    /// The next part, which waits for it. Nothing at the end.
    pub fn next(&mut self) -> Option<String> {
        self.next_of(&mut io::stdin().lock())
    }

    fn next_of(&mut self, input: &mut dyn Read) -> Option<String> {
        while !self.is_over {
            let before = self.rest.len();
            self.rest.resize(before + ROOM, 0);
            let read = input.read(&mut self.rest[before..]);
            self.rest.truncate(before + *read.as_ref().unwrap_or(&0));
            match read {
                Err(why) if why.kind() == ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => self.is_over = true,
                Ok(_) => {
                    let new = &self.rest[before..];
                    if let Some(at) = new.iter().rposition(|byte| *byte == b'\n') {
                        let rest = self.rest.split_off(before + at + 1);
                        return Some(text_of(std::mem::replace(&mut self.rest, rest)));
                    }
                }
            }
        }
        let rest = std::mem::take(&mut self.rest);
        (!rest.is_empty()).then(|| text_of(rest))
    }
}

/// Bytes that aren't UTF-8 become `�`, so that one of them doesn't end a program that reads a file of another age.
fn text_of(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|wrong| {
        let bytes = wrong.into_bytes();
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// The code with which a signal ends the program, or 0 while there was none.
static ENDED_BY: AtomicI32 = AtomicI32::new(0);

/// The code to end with, if somebody has pressed Ctrl+C or told the program to end, or the output is of no use any more.
pub fn ended_by() -> Option<u8> {
    let code = ENDED_BY.load(Ordering::Acquire);
    (code != 0).then_some(code as u8)
}

/// Gives the program a second to end by itself. One that writes on and on without waiting for anything would never learn that nobody reads it.
fn end_soon(code: u8) {
    let before = ENDED_BY.compare_exchange(0, code.into(), Ordering::AcqRel, Ordering::Acquire);
    if before.is_ok() {
        std::thread::spawn(|| {
            std::thread::sleep(LAST);
            end_now();
        });
    }
}

/// Somebody has pressed Ctrl+C while the program had the keys of the terminal, so that it was no signal.
#[allow(dead_code)] // Not every program for the command line shows something there.
pub fn interrupt() {
    end_soon(128 + 2);
}

/// Ends the program without anything that it would still do.
fn end_now() {
    let code = ENDED_BY.load(Ordering::Acquire);
    #[cfg(unix)]
    // SAFETY: nothing else runs afterwards.
    unsafe {
        libc::_exit(code)
    };
    #[cfg(not(unix))]
    std::process::exit(code);
}

/// From now on a signal doesn't end the program at once: `tell` is called on another thread, and [`ended_by`] says which code it ends with. If it
/// is still there a second later, or with the second signal, it ends without having said anything more.
#[cfg(unix)]
pub fn listen(tell: impl FnOnce() + Send + 'static) {
    use std::fs::File;
    use std::os::fd::FromRawFd;

    /// The end of a pipe that a signal can write to.
    static TO_THREAD: AtomicI32 = AtomicI32::new(-1);

    extern "C" fn arrived(signal: libc::c_int) {
        let code = 128 + signal;
        // SAFETY: a signal may call `_exit` and `write`, and the pipe stays open.
        unsafe {
            if ENDED_BY.swap(code, Ordering::AcqRel) != 0 {
                libc::_exit(code);
            }
            libc::write(TO_THREAD.load(Ordering::Relaxed), b"!".as_ptr().cast(), 1);
        }
    }

    // Whoever writes to a pipe that nobody reads hears of it, and has a second to end.
    // SAFETY: no other thread runs yet that would mind.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let mut ends = [0; 2];
    // SAFETY: `pipe` writes two numbers. If it can't, a signal does what it always does.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return;
    }
    for end in ends {
        // SAFETY: programs that are started from here don't get it.
        unsafe { libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    TO_THREAD.store(ends[1], Ordering::Relaxed);
    // SAFETY: this end belongs to nobody else.
    let mut from_signal = unsafe { File::from_raw_fd(ends[0]) };
    std::thread::spawn(move || {
        if from_signal.read_exact(&mut [0]).is_ok() {
            tell();
            std::thread::sleep(LAST);
            end_now();
        }
    });
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: `arrived` does nothing that a signal may not do. A signal that somebody wants to be ignored, as `nohup` does, stays ignored.
        unsafe {
            let mut before: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &raw mut before);
            if before.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = arrived as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigaction(signal, &raw const action, std::ptr::null_mut());
        }
    }
}

/// Windows ends the program at once.
#[cfg(not(unix))]
pub fn listen(_: impl FnOnce() + Send + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives as much at a time as each part has.
    struct Parts(Vec<&'static [u8]>);

    impl Read for Parts {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let part = self.0.remove(0);
            into[..part.len()].copy_from_slice(part);
            Ok(part.len())
        }
    }

    #[test]
    fn parts_of_the_input_end_with_a_line() {
        let mut from = Parts(vec![b"one\ntw", b"o", b"\n\nthree", b"\xff"]);
        let mut input = Input::default();
        let mut next = || input.next_of(&mut from);
        assert_eq!(next().as_deref(), Some("one\n"));
        assert_eq!(next().as_deref(), Some("two\n\n"));
        assert_eq!(next().as_deref(), Some("three\u{fffd}"));
        assert_eq!(next(), None);
        assert_eq!(next(), None);
    }
}
