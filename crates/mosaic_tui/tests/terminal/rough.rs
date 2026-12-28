//! Terminals and systems that aren't nice to a program: late or without answers, slow, stuck, or gone.

use crate::left_out::left_out;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::time::{Duration, Instant};

use super::ends::PROMPT;
use super::session::{Session, example};

const READY: &str = "ready for trouble";

fn trouble(args: &[&str]) -> Session {
    let mut session = Session::start("trouble", args, (80, 24));
    session.wait_for(READY);
    session
}

/// Answers that come after the program has started without them, with keys in between.
#[test]
fn late_answers() {
    let mut session = Session::start_with("trouble", &[], (80, 24), false, |_| {});
    session.wait_for(READY);
    // One of the keys looks like an answer that is still awaited.
    session.type_in(b"\x1b[1;2R");
    session.wait_for("shift+F3");
    let answers = std::mem::take(&mut session.unsaid);
    assert!(answers.windows(2).any(|w| w == b";5"), "no probe");
    let (first, rest) = answers.split_at(answers.len() / 2);
    session.type_in(first);
    std::thread::sleep(Duration::from_millis(5));
    session.type_in(rest);
    session.type_in(b"x\x1b[1;2R");
    session.wait_for("keys: shift+F3 x shift+F3");
    assert_eq!(session.terminal.keyboard, [7]);
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// Ctrl+C is known while the program is busy with a frame, whether it comes during that or was read together with the key that
/// has led to it. The program gets it afterwards, and ends.
#[test]
fn stopped_in_a_long_frame() {
    for input in [&[&b"e\x03"[..]][..], &[b"e", b"\x03"], &[b"e\x1b[99;5u"]] {
        let mut session = trouble(&["--lines"]);
        for keys in input {
            session.type_in(keys);
        }
        assert!(session.end().success());
        session.is_clean();
        let text = session.terminal.text();
        assert!(text.contains("somebody has stopped it"), "{text}");
    }
}

/// Stopped by someone who doesn't ask, and continued. Nothing is turned on twice, as it is only turned off once.
#[test]
fn stopped_without_asking() {
    for args in [&[][..], &["--lines"]] {
        let mut session = trouble(args);
        for _ in 0..3 {
            session.signal(libc::SIGSTOP);
            std::thread::sleep(Duration::from_millis(30));
            session.signal(libc::SIGCONT);
            session.pump(Duration::from_millis(150));
            assert_eq!(session.terminal.keyboard, [7], "{args:?}");
        }
        session.wait_for(READY);
        session.type_in(b"xq");
        assert!(session.end().success());
        session.is_clean();
    }
}

/// A panic in another thread gives the terminal back, so that it can be read. The program goes on, and takes the terminal
/// again without waiting for anyone to press a key.
#[test]
fn panics_that_end_nothing() {
    for args in [&[][..], &["--lines"]] {
        for (key, message) in [
            (b"t", "in another thread"),
            (b"c", "caught in the same thread"),
        ] {
            let mut session = trouble(args);
            session.type_in(key);
            session.wait_until("everything again", |t| {
                t.find(READY).is_some() && t.is_on_other_page() != args.contains(&"--lines")
            });
            session.type_in(b"x");
            session.wait_for(" x");
            session.type_in(b"q");
            assert!(session.end().success());
            session.is_clean();
            let text = session.terminal.text();
            assert!(text.contains(message), "{text}");
        }
    }
}

#[test]
fn two_threads() {
    let mut session = trouble(&[]);
    session.type_in(b"w");
    session.wait_for("40000 messages");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// Waits for the end of a program without reading anything from it.
fn ends_alone(session: &mut Session, most: Duration) -> std::process::ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = session.child.try_wait().unwrap() {
            return status;
        }
        assert!(start.elapsed() < most, "it doesn't end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A terminal that takes nothing anymore, as with Ctrl+S or a lost connection, doesn't keep the program from ending.
#[test]
fn stuck_terminal() {
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
        let mut session = trouble(&[]);
        session.master.write_all(b"a").unwrap();
        // It is busy, and nobody reads.
        std::thread::sleep(Duration::from_millis(300));
        session.signal(signal);
        let status = ends_alone(&mut session, Duration::from_secs(5));
        assert_eq!(status.signal(), Some(signal), "{status:?}");
        // The system has its own back. What the terminal wasn't told, it can't know.
        session.has_system_modes();
    }
    // When it takes something again, everything is right.
    let mut session = trouble(&[]);
    session.master.write_all(b"a").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    session.type_in(b"ax");
    session.wait_for("a a x");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// The window is closed: the program ends, also if nobody tells it, and doesn't stay to use all of a processor.
#[test]
fn closed_terminal() {
    for (args, is_told) in [(&[][..], true), (&[], false), (&["--lines"], false)] {
        for key in [b"x", b"a"] {
            let mut session = Session::start_with("trouble", args, (80, 24), true, |c| unsafe {
                if !is_told {
                    // As under `nohup`.
                    c.pre_exec(|| {
                        libc::signal(libc::SIGHUP, libc::SIG_IGN);
                        Ok(())
                    });
                }
            });
            session.wait_for(READY);
            session.type_in(key);
            let null = || std::fs::File::open("/dev/null").unwrap();
            // The last ones that have the terminal.
            drop(std::mem::replace(&mut session.slave, null()));
            drop(std::mem::replace(&mut session.master, null()));
            ends_alone(&mut session, Duration::from_secs(5));
        }
    }
}

/// What was ignored when the program started is ignored after it as well.
#[test]
fn ignored_signals() {
    if !std::path::Path::new("/proc/self/status").exists() {
        return left_out("only Linux tells which signals are ignored");
    }
    let bits = |signals: &[i32]| signals.iter().fold(0_u64, |sum, s| sum | 1 << (s - 1));
    let session = |ignored: &'static [i32]| {
        let mut session = Session::start_with("trouble", &[], (80, 24), true, |c| unsafe {
            c.pre_exec(move || {
                for signal in ignored {
                    libc::signal(*signal, libc::SIG_IGN);
                }
                Ok(())
            });
        });
        session.wait_for(READY);
        session.type_in(b"q");
        session.end();
        let text = session.terminal.text();
        let (_, mask) = text.split_once("SigIgn:").expect("what is ignored");
        // An answer of this terminal that comes too late can stand behind it.
        let mask = mask.split_whitespace().next().unwrap_or_default();
        u64::from_str_radix(mask, 16).expect("a number")
    };
    let all = bits(&[libc::SIGHUP, libc::SIGINT, libc::SIGTSTP, libc::SIGTERM]);
    assert_eq!(
        session(&[libc::SIGHUP, libc::SIGTSTP]) & all,
        bits(&[libc::SIGHUP, libc::SIGTSTP])
    );
    assert_eq!(session(&[]) & all, 0);
}

/// The size changes twice before the program looks at it, and is what it was. The terminal has cut its lines, though.
#[test]
fn there_and_back() {
    let mut session = trouble(&[]);
    session.type_in(b"x");
    let before = session.terminal.text();
    for _ in 0..5 {
        session.signal(libc::SIGSTOP);
        session.resize(10, 2);
        session.resize(80, 24);
        session.signal(libc::SIGCONT);
        session.pump(Duration::from_millis(100));
        assert_eq!(session.terminal.text(), before);
    }
    // While it is painting.
    session.type_in(b"a");
    session.terminal.is_changing = true;
    for n in 0..40 {
        session.resize(80 - n % 7 * 9, 24 - n % 5 * 4);
        session.pump(Duration::from_millis(1));
    }
    session.resize(80, 24);
    session.type_in(b"a");
    session.wait_for("x a a");
    session.terminal.is_changing = false;
    let shown = session.terminal.clone();
    assert!(shown.text().starts_with(READY), "{}", shown.text());
    // Everything is there, as it is if all of it is painted again.
    session.type_in(b"\x0c");
    let line = |t: &super::emulator::Emulator, y| (y != 1).then(|| t.line(y));
    for y in 0..24 {
        assert_eq!(line(&shown, y), line(&session.terminal, y));
    }
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// What is typed at the same time as an answer is cut in two by a slow connection.
#[test]
fn pauses_within_sequences() {
    let mut session = trouble(&[]);
    for piece in ["\x1b[1;", "5", "C", "x\x1b[<35;1", "0;4M", "y"] {
        session.type_in(piece.as_bytes());
        std::thread::sleep(Duration::from_millis(80));
    }
    session.wait_for("keys: ctrl+Right x y");
    session.type_in(b"\x1b[200~one\r");
    std::thread::sleep(Duration::from_millis(1300));
    session.type_in(b"two\r\x1b[201~");
    session.wait_for("pasted: \"two\\n\"");
    session.type_in(b"z");
    session.wait_for("keys: ctrl+Right x y z");
    session.type_in(b"q");
    assert!(session.end().success());
    session.is_clean();
}

/// A connection that takes a while for each byte, with a large buffer before it, as that of `ssh`. The program must not
/// fill it with frames that nobody will see for seconds.
#[test]
fn slow_connection() {
    const BYTES_PER_MS: usize = 40;
    const DELAY: Duration = Duration::from_millis(100);
    let mut session = Session::start_with("trouble", &[], (80, 24), true, |c| {
        c.env("SSH_CONNECTION", "192.0.2.1 1 192.0.2.2 22");
    });
    session.wait_for(READY);
    session.master.write_all(b"a").unwrap();
    unsafe {
        let flags = libc::fcntl(session.master.as_raw_fd(), libc::F_GETFL);
        libc::fcntl(
            session.master.as_raw_fd(),
            libc::F_SETFL,
            flags | libc::O_NONBLOCK,
        );
    }
    let start = Instant::now();
    let (mut buffered, mut taken, mut worst) = (Vec::new(), 0, 0);
    // When each part of it can be seen, and answers that are on their way.
    let mut answers: Vec<(Instant, Vec<u8>)> = Vec::new();
    let mut last = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        let mut bytes = [0; 65536];
        if let Ok(count) = session.master.read(&mut bytes) {
            buffered.extend_from_slice(&bytes[..count]);
        }
        let now = Instant::now();
        let most = (now - last).as_millis() as usize * BYTES_PER_MS;
        if most > 0 {
            last = now;
            let count = most.min(buffered.len() - taken);
            session.terminal.feed(&buffered[taken..taken + count]);
            taken += count;
            session.answers = false;
            session.answer();
            let said = std::mem::take(&mut session.unsaid);
            if !said.is_empty() {
                answers.push((now + DELAY, said));
            }
        }
        while answers.first().is_some_and(|(at, _)| *at <= now) {
            let (_, said) = answers.remove(0);
            session.master.write_all(&said).unwrap();
        }
        worst = worst.max(buffered.len() - taken);
        std::thread::sleep(Duration::from_millis(1));
    }
    let frames = String::from_utf8_lossy(&buffered)
        .matches("\x1b[?2026h")
        .count();
    // Half a second is the most that anyone should see late, and it still moves.
    assert!(worst < 500 * BYTES_PER_MS, "{worst} bytes late");
    assert!(frames > 12, "only {frames} frames");
    unsafe {
        let flags = libc::fcntl(session.master.as_raw_fd(), libc::F_GETFL);
        libc::fcntl(
            session.master.as_raw_fd(),
            libc::F_SETFL,
            flags & !libc::O_NONBLOCK,
        );
    }
    session.answers = true;
    session.terminal.feed(&buffered[taken..]);
    session.type_in(b"aq");
    assert!(session.end().success());
    session.is_clean();
}

/// Ctrl+C twice always ends it, and Ctrl+L brings back a screen that something else has written to.
#[test]
fn painted_over() {
    for args in [&[][..], &["--lines"]] {
        let mut session = trouble(args);
        session.type_in(b"x");
        let before = session.terminal.text();
        let (x, y) = session.terminal.position();
        // Another program, with `wall` for example. The cursor comes back, as it does for a shell in the background.
        let row = if args.is_empty() { 0 } else { 3 };
        session
            .terminal
            .feed(format!("\x1b[{};1Hsomeone else wrote this here and there", row + 1).as_bytes());
        session
            .terminal
            .feed(format!("\x1b[{};{}H", y + 1, x + 1).as_bytes());
        assert_ne!(session.terminal.text(), before);
        session.type_in(b"\x0c");
        assert_eq!(
            session.terminal.text(),
            before.replace("keys: x", "keys: x ctrl+l"),
            "{args:?}"
        );
        session.type_in(b"q");
        assert!(session.end().success());
        session.is_clean();
    }
}

/// Signals while it only has some lines.
#[test]
fn ends_in_lines() {
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGSEGV] {
        let mut session = trouble(&["--lines"]);
        session.signal(signal);
        assert_eq!(session.end().signal(), Some(signal));
        session.is_clean();
        let text = session.terminal.text();
        assert!(text.starts_with(&format!("{PROMPT}\n{READY}")), "{text}");
        // The next prompt has a line of its own. On a busy machine this terminal may answer after the program has given up
        // waiting for that, and the system shows the answer.
        if !text.ends_with("^[[0n") {
            assert_eq!(session.terminal.cursor().map(|c| c.0), Some(0));
        }
    }
}

/// Input or output that is no terminal.
#[test]
fn half_a_terminal() {
    // Input from somewhere else: keys come from the terminal itself.
    let mut session = Session::start_with("trouble", &[], (80, 24), true, |c| {
        c.stdin(std::process::Stdio::null());
    });
    session.wait_for(READY);
    session.type_in(b"xq");
    assert!(session.end().success());
    session.is_clean();
    // Output to someone who has seen enough.
    let mut child = Command::new(example("tasks"))
        .env("TERM", "xterm")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
}
