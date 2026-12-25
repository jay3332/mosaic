//! A program that `mosaic run` shows, and what somebody does with it.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::common::{Folder, MOSAIC};
use super::emulator::Emulator;
use super::picture::{self, DARK, LIGHT};
use super::session::{PROMPT, Session};

/// How a terminal looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub is_dark: bool,
    /// 24 for all of them, 8 for 256 and 4 for 16.
    pub bits: u8,
}

pub const KINDS: [Kind; 4] = [
    Kind {
        is_dark: true,
        bits: 24,
    },
    Kind {
        is_dark: false,
        bits: 24,
    },
    Kind {
        is_dark: true,
        bits: 4,
    },
    Kind {
        is_dark: false,
        bits: 4,
    },
];

impl Kind {
    pub fn name(self) -> String {
        let shade = if self.is_dark { "dark" } else { "light" };
        format!("{shade}{}", self.bits)
    }
}

/// A running program.
pub struct Play {
    pub session: Session,
    pub kind: Kind,
    /// Where it keeps its files.
    pub data: Folder,
}

/// Where the examples are.
pub fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

impl Play {
    pub fn new(program: &Path, kind: Kind, size: (u16, u16)) -> Self {
        Self::with_files(program, kind, size, &[])
    }

    /// With files that the program finds.
    pub fn with_files(
        program: &Path,
        kind: Kind,
        size: (u16, u16),
        files: &[(&str, &str)],
    ) -> Self {
        Self::with_data(program, kind, size, Folder::new(files))
    }

    /// With what it has left there before.
    pub fn with_data(program: &Path, kind: Kind, size: (u16, u16), data: Folder) -> Self {
        let program = program.to_str().expect("the path is text");
        Self::with_words(&["run", program, "--target", "terminal"], kind, size, data)
    }

    /// The same with all words of the command.
    pub fn with_words(words: &[&str], kind: Kind, size: (u16, u16), data: Folder) -> Self {
        // Another one is good for looking at things while this one is changed.
        let mosaic = std::env::var("MOSAIC").unwrap_or(MOSAIC.to_owned());
        Self::start(&mosaic, words, kind, size, data)
    }

    /// Any program for a terminal, such as a compiled one.
    pub fn start(command: &str, args: &[&str], kind: Kind, size: (u16, u16), data: Folder) -> Self {
        let session = Session::start_with(command, args, size, true, |command| {
            let colors = if kind.bits == 24 { "truecolor" } else { "" };
            command.env("COLORTERM", colors);
            command.env("MOSAIC_DATA", data.path()).env("TZ", "UTC");
            command.env("MOSAIC_LIVE", "off");
            command.env("MOSAIC_RUN", "terminal");
            // This is for the test, and a compiled program would do it by itself.
            command.env_remove("MOSAIC_SCRIPT");
            if kind.bits == 4 {
                command.env("TERM", "xterm-16color");
            }
            // A test is the same without a network.
            for name in ["http_proxy", "https_proxy", "HTTPS_PROXY", "ALL_PROXY"] {
                command.env(name, "http://127.0.0.1:9");
            }
        });
        let mut play = Self {
            session,
            kind,
            data,
        };
        if !kind.is_dark {
            play.session.background = "fbfb/fbfb/fcfc";
        }
        play
    }

    pub fn screen(&self) -> &Emulator {
        &self.session.terminal
    }

    #[track_caller]
    pub fn wait_for(&mut self, words: &str) {
        self.session.wait_for(words);
    }

    /// Waits until some words are gone.
    #[track_caller]
    pub fn wait_without(&mut self, words: &str) {
        let what = format!("end of {words}");
        self.session.wait_until(&what, |t| t.find(words).is_none());
    }

    #[track_caller]
    pub fn sees(&self, words: &str) {
        let screen = self.screen();
        assert!(
            screen.find(words).is_some(),
            "no {words:?} in\n{}",
            screen.text()
        );
    }

    /// Presses keys one after the other: `a`, `Enter`, `Ctrl+S`, `Shift+Tab`, `"some text"`.
    pub fn press(&mut self, keys: &str) {
        let mut rest = keys.trim_start();
        while !rest.is_empty() {
            let (key, after) = match rest.strip_prefix('"') {
                Some(text) => text.split_once('"').expect("the text ends"),
                None => rest.split_once(' ').unwrap_or((rest, "")),
            };
            let is_text = rest.starts_with('"');
            let bytes = match is_text {
                true => key.as_bytes().to_vec(),
                false => bytes_of(key, !self.screen().keyboard.is_empty()),
            };
            self.session.type_in(&bytes);
            rest = after.trim_start();
        }
    }

    fn mouse(&mut self, button: u8, at: (usize, usize), is_down: bool) {
        let end = if is_down { 'M' } else { 'm' };
        let bytes = format!("\x1b[<{button};{};{}{end}", at.0 + 1, at.1 + 1);
        self.session.type_in(bytes.as_bytes());
    }

    /// Clicks on the first letter of some words, or a few columns after it.
    #[track_caller]
    pub fn click(&mut self, words: &str, after: usize) {
        let Some((x, y)) = self.screen().find(words) else {
            panic!("no {words:?} in\n{}", self.screen().text());
        };
        self.click_at((x + after, y));
    }

    pub fn click_at(&mut self, at: (usize, usize)) {
        self.mouse(35, at, true);
        self.mouse(0, at, true);
        self.mouse(0, at, false);
    }

    /// Moves the mouse from one place to another with its button held.
    pub fn drag(&mut self, from: (usize, usize), to: (usize, usize)) {
        let middle = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
        self.mouse(35, from, true);
        self.mouse(0, from, true);
        self.mouse(32, middle, true);
        self.mouse(32, to, true);
        self.mouse(0, to, false);
    }

    /// Whether the program has ended by itself. While the terminal is as it was before, it is about to, or has only been
    /// stopped for a moment.
    #[track_caller]
    pub fn has_ended(&mut self) -> bool {
        let start = Instant::now();
        loop {
            let child = &mut self.session.child;
            if child.try_wait().expect("it is a child").is_some() {
                return true;
            }
            if self.screen().is_on_other_page() {
                return false;
            }
            assert!(
                start.elapsed().as_secs() < 60,
                "it neither ends nor goes on"
            );
            self.rest(20);
        }
    }

    /// Moves the mouse to some words.
    #[track_caller]
    pub fn point(&mut self, words: &str) {
        let Some(at) = self.screen().find(words) else {
            panic!("no {words:?} in\n{}", self.screen().text());
        };
        self.mouse(35, at, true);
    }

    /// Turns the wheel, down if `steps` isn't negative.
    pub fn wheel(&mut self, at: (usize, usize), steps: i32) {
        for _ in 0..steps.abs() {
            self.mouse(if steps < 0 { 64 } else { 65 }, at, true);
        }
    }

    pub fn paste(&mut self, text: &str) {
        let bytes = format!("\x1b[200~{text}\x1b[201~");
        self.session.type_in(bytes.as_bytes());
    }

    pub fn resize(&mut self, size: (u16, u16)) {
        // What the program has written before it knows of it can be for more room, for as long as the machine is busy.
        self.session.terminal.is_changing = true;
        self.session.resize(size.0, size.1);
        self.rest(300);
    }

    /// Lets time pass, in ms.
    pub fn rest(&mut self, ms: u64) {
        self.session.pump(Duration::from_millis(ms));
    }

    /// Writes a picture to look at, if somebody wants one.
    pub fn save(&self, name: &str) {
        let palette = if self.kind.is_dark { DARK } else { LIGHT };
        let name = format!("{name}-{}", self.kind.name());
        picture::save(&name, self.screen(), &palette);
    }

    /// Ends the program as people do, and looks whether the terminal is as it was. Gives what there is below the prompt then.
    #[track_caller]
    pub fn quit(self) -> String {
        self.finish().0
    }

    /// The same. Gives the files of the program.
    #[track_caller]
    pub fn end(self) -> Folder {
        self.finish().1
    }

    fn finish(mut self) -> (String, Folder) {
        for keys in [b"\x03".as_slice(), b"\x03\x03"] {
            if !self.has_ended() {
                // It may have ended since. How it did is looked at below.
                let _ = self.session.master.write_all(keys);
                self.rest(150);
            }
        }
        let status = self.session.end();
        let text = self.screen().text();
        assert!(status.success(), "{status:?}\n{text}");
        // What the program has told can have moved it away, and a smaller terminal cuts it off.
        let after = text.strip_prefix(PROMPT).unwrap_or(&text);
        self.session.has_system_modes();
        let screen = self.screen();
        assert!(!screen.is_on_other_page(), "{text}");
        assert_eq!(screen.title, "sh", "{text}");
        (after.trim_start_matches('\n').to_owned(), self.data)
    }
}

/// What a terminal sends for a key. With `is_modern` the program has asked for the protocol of Kitty, where an old code that
/// is still sent means something else: 0x01 is Command with Left.
fn bytes_of(name: &str, is_modern: bool) -> Vec<u8> {
    let mut parts: Vec<&str> = name.split('+').collect();
    if name.ends_with('+') {
        parts = vec!["+"];
    }
    let key = parts.pop().expect("there is a key");
    let held = |name: &str, bit: u8| if parts.contains(&name) { bit } else { 0 };
    let held = held("Shift", 1) | held("Alt", 2) | held("Ctrl", 4);
    let arrow = |letter: char| match held {
        0 => format!("\x1b[{letter}"),
        held => format!("\x1b[1;{}{letter}", held + 1),
    };
    let numbered = |number: u8| match held {
        0 => format!("\x1b[{number}~"),
        held => format!("\x1b[{number};{}~", held + 1),
    };
    let text = match key {
        "Enter" => "\r".into(),
        "Tab" if held == 1 => "\x1b[Z".into(),
        "Tab" => "\t".into(),
        "Escape" if is_modern => "\x1b[27u".into(),
        // It ends when nothing follows, as with a real key.
        "Escape" => "\x1b".into(),
        "Space" => " ".into(),
        "Backspace" => "\x7f".into(),
        "Up" => arrow('A'),
        "Down" => arrow('B'),
        "Right" => arrow('C'),
        "Left" => arrow('D'),
        "Home" => arrow('H'),
        "End" => arrow('F'),
        "Insert" => numbered(2),
        "Delete" => numbered(3),
        "PageUp" => numbered(5),
        "PageDown" => numbered(6),
        "F1" => "\x1bOP".into(),
        "F2" => "\x1bOQ".into(),
        "F3" => "\x1bOR".into(),
        "F4" => "\x1bOS".into(),
        "F5" => numbered(15),
        "F6" => numbered(17),
        "F7" => numbered(18),
        "F8" => numbered(19),
        "F9" => numbered(20),
        "F10" => numbered(21),
        "F11" => numbered(23),
        "F12" => numbered(24),
        letter => {
            let c = letter.chars().next().expect("a key has a name");
            assert_eq!(letter.chars().count(), 1, "there is no key {name:?}");
            match held {
                0 => c.to_string(),
                held if is_modern => format!("\x1b[{};{}u", u32::from(c), held + 1),
                2 => format!("\x1b{c}"),
                4 if c.is_ascii_alphabetic() => char::from(c as u8 & 0x1f).to_string(),
                // As terminals say it that know more than the old codes.
                held => format!("\x1b[{};{}u", u32::from(c), held + 1),
            }
        }
    };
    text.into_bytes()
}
