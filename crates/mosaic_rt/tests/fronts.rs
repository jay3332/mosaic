//! Windows and terminals, with somebody who presses keys.

#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{command, example, has, left_out};

/// Ends a program when the test is over, whatever happens.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Waits until something is so.
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "waited too long: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the program has kept a text.
fn has_kept(data: &Path, text: &str) -> bool {
    let kept = std::fs::read(data.join("storage")).unwrap_or_default();
    kept.windows(text.len()).any(|part| part == text.as_bytes())
}

/// A display of its own, that nobody sees.
fn display() -> Option<(Running, String)> {
    display_with(&[])
}

/// The same, with more arguments.
fn display_with(more: &[&str]) -> Option<(Running, String)> {
    if !has("Xvfb") {
        return None;
    }
    let mut server = Command::new("Xvfb")
        .args([
            "-displayfd",
            "1",
            "-screen",
            "0",
            "800x600x24",
            "-nolisten",
            "tcp",
            // Otherwise it starts anew whenever its last client leaves, and refuses who comes at that moment.
            "-noreset",
        ])
        .args(more)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("Xvfb starts");
    let mut number = String::new();
    let out = server.stdout.take().expect("it is a pipe");
    let server = Running(server);
    BufReader::new(out)
        .read_line(&mut number)
        .expect("it says its number");
    Some((server, format!(":{}", number.trim())))
}

#[test]
fn a_window() {
    let Some((_server, display)) = display() else {
        return;
    };
    let Some(program) = example("todo") else {
        return;
    };
    // It ends by itself after its first picture.
    let mut once = command(&program);
    let done = once
        .env("DISPLAY", &display)
        .env("MOSAIC_RUN", "window")
        .env("MOSAIC_ONCE", "1")
        .env("MOSAIC_DATA", common::folder().join("window-once"))
        .output()
        .expect("it starts");
    common::output("todo", &done);

    if !has("xdotool") {
        return;
    }
    let tool = |arguments: &[&str]| {
        let done = Command::new("xdotool")
            .env("DISPLAY", &display)
            .args(arguments)
            .output();
        let done = done.expect("xdotool starts");
        String::from_utf8_lossy(&done.stdout).trim().to_owned()
    };
    let data = common::folder().join("window-data");
    let mut command = command(&program);
    command
        .env("DISPLAY", &display)
        .env("MOSAIC_RUN", "window")
        .env("MOSAIC_DATA", &data);
    let mut running = Running(command.spawn().expect("it starts"));
    until("the window", || {
        !tool(&["search", "--name", "^todo$"]).is_empty()
    });
    until("keys that reach the text field", || {
        tool(&["mousemove", "200", "135", "click", "1"]);
        tool(&["type", "Water the plants"]);
        tool(&["key", "Return"]);
        has_kept(&data, "Water the plants")
    });
    assert!(
        running.0.try_wait().expect("it can be asked").is_none(),
        "it still runs"
    );
}

/// The pixels of a display, out of the file in which `Xvfb` keeps them: a header of numbers, a table of colors, and rows.
fn pixels(folder: &Path) -> Vec<u8> {
    let file = std::fs::read(folder.join("Xvfb_screen0")).expect("the display writes it");
    let number = |i: usize| {
        let bytes = file[4 * i..].first_chunk().expect("the header is there");
        u32::from_be_bytes(*bytes) as usize
    };
    let (header, colors) = (number(0), number(19));
    file[header + 12 * colors..].to_vec()
}

/// The painter only gets what changed, and pixels are moved in the memory that is shown. After some scrolling the window looks as if all of it
/// had been painted at once, which is what happens when it gets another size.
#[test]
fn a_window_stays_whole() {
    let folder = common::folder().join("display");
    std::fs::create_dir_all(&folder).expect("the folder can be written");
    let path = folder.to_str().expect("a path of cargo");
    let Some((_server, display)) = display_with(&["-fbdir", path]) else {
        return;
    };
    let Some(program) = example("rows").filter(|_| has("xdotool")) else {
        return;
    };
    let tool = |arguments: &str| {
        let done = Command::new("xdotool")
            .env("DISPLAY", &display)
            .args(arguments.split(' '))
            .output();
        let done = done.expect("xdotool starts");
        String::from_utf8_lossy(&done.stdout).trim().to_owned()
    };
    // Nothing changes any more for longer than scroll bars stay.
    let still = || {
        let (mut last, mut since) = (pixels(&folder), Instant::now());
        until("a window at rest", || {
            let now = pixels(&folder);
            if now != last {
                (last, since) = (now, Instant::now());
            }
            since.elapsed() > Duration::from_secs(3)
        });
        last
    };
    let empty = pixels(&folder);
    let mut command = command(&program);
    command
        .env("DISPLAY", &display)
        .env("MOSAIC_RUN", "window")
        .env("MOSAIC_DATA", common::folder().join("window-rows"));
    let _running = Running(command.spawn().expect("it starts"));
    let mut window = String::new();
    until("the window", || {
        window = tool("search --name ^rows$");
        !window.is_empty()
    });
    tool(&format!("windowmove {window} 0 0"));
    tool(&format!("windowsize {window} 780 580"));
    let before = still();
    assert!(before != empty, "it shows something");
    tool("mousemove 80 85 click 1");
    let rows = still();
    assert!(rows != before, "the button makes rows");
    tool("mousemove 300 400");
    for button in [5, 5, 5, 4, 5, 5, 4, 4, 5] {
        tool(&format!("click {button}"));
        std::thread::sleep(Duration::from_millis(30));
    }
    let scrolled = still();
    assert!(scrolled != rows, "the wheel moves them");
    tool(&format!("windowsize {window} 770 580"));
    still();
    tool(&format!("windowsize {window} 780 580"));
    let painted = still();
    let wrong = scrolled.iter().zip(&painted).filter(|(a, b)| a != b);
    assert_eq!(wrong.count(), 0, "bytes that differ");
}

/// What a screen reader finds, and what happens when it presses a button. The bridge to the system is tested in `mosaic_shell`.
#[test]
#[cfg(target_os = "linux")]
fn a_screen_reader() {
    let script = Path::new(common::CRATE).join("tests/reader.py");
    let runs_it = |python: &&str| {
        let mut command = Command::new(python);
        command.arg(&script).arg("check").stderr(Stdio::null());
        command.status().is_ok_and(|status| status.success())
    };
    // Only one of the versions that are installed may have what it needs.
    let versions = [
        "python3",
        "/usr/bin/python3",
        "/usr/bin/python3.12",
        "/usr/bin/python3.13",
    ];
    let Some(python) = versions.into_iter().find(runs_it) else {
        return left_out("PyGObject with Atspi, dbus-daemon or at-spi2-core isn't installed");
    };
    let Some((_server, display)) = display() else {
        return;
    };
    let Some(program) = example("counter") else {
        return;
    };
    let folder = common::folder().join("reader");
    std::fs::create_dir_all(&folder).expect("the folder of the build can be written");
    let mut command = Command::new(python);
    for (name, value) in common::command(&program).get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
        .env("DISPLAY", display)
        .env("MOSAIC_RUN", "window")
        .arg(&script)
        .arg(folder)
        .arg(&program);
    common::expect(
        "reader",
        &common::output("reader", &command.output().expect("it starts")),
    );
}

/// The graphics processor paints, or a program that says it is one. Where there is none, the processor does.
#[test]
fn a_window_with_the_graphics_processor() {
    let Some((_server, display)) = display() else {
        return;
    };
    let Some(program) = example("todo") else {
        return;
    };
    let mut command = command(&program);
    command
        .env("DISPLAY", &display)
        .env("MOSAIC_RUN", "window")
        .env("MOSAIC_ONCE", "1")
        .env("MOSAIC_RENDERER", "gpu")
        .env("MOSAIC_DATA", common::folder().join("gpu-data"));
    common::output("todo", &command.output().expect("it starts"));
}

/// A terminal with a program in it.
struct Terminal {
    keys: std::fs::File,
    seen: std::sync::Arc<std::sync::Mutex<String>>,
}

impl Terminal {
    fn new(command: &mut Command) -> (Self, Running) {
        use std::os::fd::{FromRawFd, OwnedFd};
        let (mut ours, mut theirs) = (0, 0);
        let size = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: both are places for a number, and nothing else is given.
        let opened = unsafe {
            let nothing = std::ptr::null_mut();
            libc::openpty(
                &raw mut ours,
                &raw mut theirs,
                nothing,
                std::ptr::null_mut(),
                (&raw const size).cast_mut(),
            )
        };
        assert_eq!(opened, 0, "there are terminals");
        // SAFETY: `openpty` made both, and nobody else has them.
        let (ours, theirs) = unsafe { (OwnedFd::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs)) };
        let copy = || Stdio::from(theirs.try_clone().expect("it can be copied"));
        let child = command.stdin(copy()).stdout(copy()).stderr(copy()).spawn();
        let running = Running(child.expect("it starts"));
        let keys = std::fs::File::from(ours);
        let mut screen = keys.try_clone().expect("it can be copied");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let writer = seen.clone();
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = screen.read(&mut bytes) {
                let text = String::from_utf8_lossy(&bytes[..count]);
                writer.lock().expect("no panics").push_str(&text);
            }
        });
        (Self { keys, seen }, running)
    }

    fn press(&mut self, keys: &str) {
        self.keys.write_all(keys.as_bytes()).expect("it reads");
    }

    fn until(&self, text: &str) {
        until(text, || self.seen.lock().expect("no panics").contains(text));
    }
}

#[test]
fn a_terminal() {
    let Some(program) = example("todo") else {
        return;
    };
    let data = common::folder().join("terminal-data");
    let mut command = command(&program);
    command
        .env("TERM", "xterm-256color")
        // On a Mac there always is one.
        .envs(cfg!(target_os = "macos").then_some(("MOSAIC_RUN", "terminal")))
        .env("MOSAIC_DATA", &data);
    // There is no display, so nothing has to be said.
    let (mut terminal, mut running) = Terminal::new(&mut command);
    // The first field has the focus from the beginning.
    terminal.until("What needs doing?");
    // The field has the focus from the start.
    terminal.press("Feed the cat");
    terminal.until("cat");
    terminal.press("\r");
    until("the item", || has_kept(&data, "Feed the cat"));
    // Control and C end it, and the terminal is as it was.
    terminal.press("\x03");
    let mut ended = None;
    until("the end", || {
        ended = running.0.try_wait().expect("it can be asked");
        ended.is_some()
    });
    assert_eq!(ended.and_then(|status| status.code()), Some(0));
    terminal.until("\x1b[?1049l");
}

/// The program and its scene each want to be woken at some time, and the first one counts: a hint comes while the program waits.
#[test]
fn a_hint_while_the_program_waits() {
    let source = Path::new(common::CRATE).join("tests/c/hint.c");
    let Some(program) = common::program(&source) else {
        return;
    };
    let mut command = command(&program);
    command
        .env("TERM", "xterm-256color")
        .env("MOSAIC_RUN", "terminal");
    let (mut terminal, _running) = Terminal::new(&mut command);
    terminal.until("rest here");
    // The pointer moves there.
    terminal.press("\x1b[<35;3;1M");
    terminal.until("the hint");
}

/// Whoever starts a program can name a place in it, and the system does so with an address of the program's own. Links to places go the same way,
/// and others to the system.
#[test]
fn places_from_outside() {
    let source = Path::new(common::CRATE).join("tests/c/places.c");
    let Some(program) = common::program(&source) else {
        return;
    };
    let script = |text: &str| {
        let script = common::folder().join("places.txt");
        std::fs::write(&script, text).expect("the folder of the build can be written");
        let mut command = command(&program);
        let started = command.arg("/notes/1").env("MOSAIC_SCRIPT", &script);
        started.output().expect("it starts")
    };
    let done = script("click #inside\nclick #outside\nopen /notes?tag=a b\ndone\n");
    let found = common::output("places", &done);
    assert_eq!(
        found,
        "place: /notes/1\n> click #inside\nplace: /notes/7\n> click #outside\n> open /notes?tag=a b\nplace: /notes?tag=a b\n> done\n  \
         opens https://example.org/\n"
    );
    // This is another site.
    let refused = script("open //example.org/x\n");
    assert!(!refused.status.success());
    assert!(!String::from_utf8_lossy(&refused.stdout).contains("place: //"));

    let mut inside = command(&program);
    inside
        .arg("places://notes/2")
        .env("TERM", "xterm-256color")
        .env("MOSAIC_RUN", "terminal");
    let (terminal, _running) = Terminal::new(&mut inside);
    terminal.until("place: /notes/2");

    let Some((_server, display)) = display() else {
        return;
    };
    let mut window = command(&program);
    window
        // What comes after an address isn't read any more.
        .args(["/notes/3", "places:/notes/4", "/notes/5"])
        .env("DISPLAY", &display)
        .env("MOSAIC_RUN", "window")
        .env("MOSAIC_ONCE", "1");
    let done = window.output().expect("it starts");
    let found = common::output("places", &done);
    assert_eq!(found, "place: /notes/3\nplace: /notes/4\n");
}

#[test]
#[cfg(not(target_os = "macos"))]
fn without_a_terminal_and_a_display() {
    let Some(program) = example("hello") else {
        return;
    };
    // Into a file or another program goes text.
    let done = command(&program)
        .stdin(Stdio::null())
        .output()
        .expect("it starts");
    assert!(common::output("hello", &done).contains("Hello, world"));
    // Who asks for a window learns that there can't be one.
    let done = command(&program)
        .env("MOSAIC_RUN", "window")
        .output()
        .expect("it starts");
    assert_eq!(done.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(errors.contains("platform.none"), "{errors}");
}
