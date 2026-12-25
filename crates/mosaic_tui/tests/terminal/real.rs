//! The emulator of these tests against others: what they show after random programs has to be the same.
//!
//! They have to be installed, so this only happens if asked for: `MOSAIC_REAL=tmux`, or `MOSAIC_REAL=xterm` within an X
//! server. `MOSAIC_SEEDS=from..to` says how much.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::emulator::{Abilities, Emulator};
use super::{fuzz, picture};

fn run(program: &str, args: &[&str]) -> Vec<u8> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .output();
    out.unwrap_or_else(|e| panic!("{program}: {e}")).stdout
}

fn wait_for(is_there: impl Fn() -> bool, what: &str) {
    let start = Instant::now();
    while !is_there() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{what} never came"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell script that writes the bytes to its terminal, and `then` something else.
fn script(dir: &Path, bytes: &[u8], then: &str) -> String {
    std::fs::write(dir.join("bytes"), [b"\x1b[?7l\x1b[?25l", bytes].concat()).expect("a file");
    let _ = std::fs::remove_file(dir.join("done"));
    let dir = dir.display();
    format!("stty raw -echo; cat {dir}/bytes; {then}; : > {dir}/done; sleep 60")
}

/// Asks a server for these tests.
fn own(args: &[&str]) -> Vec<u8> {
    let base = ["-L", "mosaic-test", "-f", "/dev/null"];
    run("tmux", &[&base, args].concat())
}

/// The lines of the screen with their colors, as `tmux` prints them.
fn tmux(dir: &Path, (columns, rows): (i32, i32), bytes: &[u8]) -> Vec<u8> {
    let script = script(dir, bytes, "sleep 0.02");
    let (columns, rows) = (columns.to_string(), rows.to_string());
    own(&[
        "new-session",
        "-d",
        "-s",
        "one",
        "-x",
        &columns,
        "-y",
        &rows,
        &script,
    ]);
    wait_for(|| dir.join("done").exists(), "the end");
    let screen = own(&["capture-pane", "-t", "one", "-p", "-e", "-N"]);
    own(&["kill-session", "-t", "one"]);
    screen
}

/// The same from `xterm`, which can print its screen.
fn xterm(dir: &Path, (columns, rows): (i32, i32), bytes: &[u8]) -> Vec<u8> {
    let printed = dir.join("printed");
    let _ = std::fs::remove_file(&printed);
    let script = script(
        dir,
        bytes,
        "printf '\\033[i\\033[c'; dd bs=1 count=1 2>/dev/null >/dev/null",
    );
    let mut child = Command::new("xterm")
        .args([
            "-geometry",
            &format!("{columns}x{rows}"),
            "-fa",
            "DejaVu Sans Mono",
            "-tn",
            "xterm-256color",
            "-u8",
        ])
        .args([
            "-xrm",
            &format!("*printerCommand: cat > {}", printed.display()),
        ])
        .args([
            "-xrm",
            "*printAttributes: 2",
            "-xrm",
            "*printerFormFeed: false",
            "-xrm",
            "*directColor: true",
        ])
        // They are lighter otherwise, as they were on old terminals.
        .args(["-xrm", "*boldColors: false"])
        .args(["-e", "sh", "-c", &script])
        .env("LC_ALL", "C.UTF-8")
        .spawn()
        .expect("xterm");
    wait_for(|| dir.join("done").exists(), "the end");
    // A line may come in parts.
    let is_all = || {
        let text = std::fs::read(&printed).unwrap_or_default();
        text.iter().filter(|b| **b == b'\n').count() >= rows as usize
    };
    wait_for(is_all, "what xterm printed");
    let _ = child.kill();
    let _ = child.wait();
    std::fs::read(&printed).expect("what was printed")
}

/// What was printed, on a screen of its own.
fn read(printed: &[u8], columns: i32, rows: i32) -> Emulator {
    let mut out = Emulator::with(columns as usize, rows as usize, Abilities::default());
    out.modes.remove(&7);
    // Xterm puts them together.
    let printed = String::from_utf8_lossy(printed).replace('é', "e\u{301}");
    let printed = printed.as_bytes();
    let mut text: Vec<u8> = printed
        .iter()
        .copied()
        .filter(|b| *b != b'\r' && *b != 12)
        .collect();
    // How large the letters of a line are.
    while let Some(at) = text.windows(3).position(|w| w == b"\x1b#5") {
        text.drain(at..at + 3);
    }
    // The empty place is for the kind of colors.
    while let Some(at) = text.windows(4).position(|w| w == b":2::") {
        text.remove(at + 3);
    }
    for (y, line) in text.split(|b| *b == b'\n').take(rows as usize).enumerate() {
        out.feed(format!("\x1b[{}H", y + 1).as_bytes());
        out.feed(line);
    }
    out
}

/// Gives a terminal of a size some bytes, and returns those that would paint what it shows then.
type Show = fn(&Path, (i32, i32), &[u8]) -> Vec<u8>;

#[test]
fn others_show_the_same() {
    let which = std::env::var("MOSAIC_REAL").unwrap_or_default();
    let (show, can): (Show, _) = match which.as_str() {
        "tmux" => (
            tmux,
            Abilities {
                joins: false,
                erases_in_color: true,
                repeats: false,
                margins: false,
                // It does, and nobody should see it.
                slips: false,
            },
        ),
        "xterm" => (
            xterm,
            Abilities {
                joins: false,
                ..Abilities::default()
            },
        ),
        "" => return,
        other => panic!("nobody knows {other}"),
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("mosaic-{which}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    if which == "tmux" {
        // The server ends with its last session, which must not be one that is shown.
        own(&[
            "set",
            "-g",
            "status",
            "off",
            ";",
            "new-session",
            "-d",
            "-s",
            "rest",
            "sleep 7200",
        ]);
    }
    let mut wrong = Vec::new();
    for seed in fuzz::seeds(0..40) {
        let world = fuzz::play(seed, Some(can));
        let size = world.screen.size();
        let mut theirs = read(&show(&dir, size, &world.all), size.0, size.1);
        theirs.take_unprinted(&world.terminal, which == "xterm");
        if let Some(what) = world.terminal.same_cells(&theirs) {
            picture::save(
                &format!("{which}_ours_{seed}"),
                &world.terminal,
                &picture::DARK,
            );
            picture::save(&format!("{which}_theirs_{seed}"), &theirs, &picture::DARK);
            println!("seed {seed}, {size:?}: {what}\n");
            if let Ok(dir) = std::env::var("MOSAIC_PICTURES") {
                let _ = std::fs::write(format!("{dir}/{which}_{seed}.bytes"), &world.all);
            }
            wrong.push(seed);
        }
    }
    if which == "tmux" {
        own(&["kill-server"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        wrong.is_empty(),
        "{which} shows something else after {wrong:?}"
    );
}
