//! Pasted text, which arrives in any pieces and with any pauses between them.

/// What comes after it.
const END: &[u8] = b"\x1b[201~";
/// The most that is pasted at once.
const LONGEST: usize = 64 << 20;

/// Text that is being pasted.
#[derive(Debug, Default)]
pub(super) struct Paste {
    text: Vec<u8>,
    /// The last thing in what was handed out is a carriage return, whose line feed may follow.
    is_after_return: bool,
    /// Nothing came for a while, so what there was is handed out already.
    has_paused: bool,
    /// Nothing came since then.
    is_quiet: bool,
    /// What came first after a pause isn't looked at yet.
    is_new: bool,
    /// How much of the end was there before the pause.
    kept: usize,
}

/// What becomes of bytes.
pub(super) enum Step {
    /// The end is missing.
    More,
    /// It is complete. Nothing if all of it was handed out before.
    Done(Option<String>),
    /// Its end was lost, and this is a key.
    Key,
}

impl Paste {
    /// Notes that there are more bytes.
    pub fn arrived(&mut self) {
        self.is_new |= self.is_quiet;
        self.is_quiet = false;
    }

    /// Whether it is worth waiting for more.
    pub fn is_waiting(&self) -> bool {
        !self.is_quiet
    }

    /// Whether everything arrived without a pause until now, so that one is probably short.
    pub fn is_steady(&self) -> bool {
        !self.has_paused
    }

    /// Takes bytes in, and returns how many.
    pub fn take(&mut self, rest: &[u8]) -> (usize, Step) {
        if self.is_new {
            if rest.len() < END.len() && END.starts_with(rest) {
                return (0, Step::More);
            }
            // Terminals send a paste at once, so this is a person who wants out.
            let is_key = |b: u8| b < b' ' && !matches!(b, b'\t' | b'\r' | b'\n');
            if self.kept == 0 && is_key(rest[0]) && !rest.starts_with(END) {
                return (0, Step::Key);
            }
            self.is_new = false;
        }
        if let Some(end) = rest.windows(END.len()).position(|w| w == END) {
            self.text.extend_from_slice(&rest[..end]);
            let text = self.clean();
            let is_all = self.has_paused && text.is_empty();
            return (end + END.len(), Step::Done((!is_all).then_some(text)));
        }
        // The end may be cut in two.
        let kept = (1..END.len()).rev().find(|n| rest.ends_with(&END[..*n]));
        let whole = rest.len() - kept.unwrap_or(0);
        if self.text.len() < LONGEST {
            self.text.extend_from_slice(&rest[..whole]);
        }
        (whole, Step::More)
    }

    /// Nothing more came for a while. Returns what there is, or an error if it is a key that has to be read as one. `rest`
    /// is what wasn't taken.
    pub fn pause(&mut self, rest: &[u8]) -> Result<Option<String>, ()> {
        if self.is_new {
            return Err(());
        }
        self.kept = rest.len();
        self.has_paused = true;
        self.is_quiet = true;
        let cut = self.text.split_off(self.text.len() - cut_off(&self.text));
        let text = self.clean();
        self.text = cut;
        Ok((!text.is_empty()).then_some(text))
    }

    /// The text without what only a terminal understands.
    fn clean(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.text);
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\r' => out.push('\n'),
                '\n' if self.is_after_return => {}
                '\n' | '\t' => out.push(c),
                c if c.is_control() => {}
                c => out.push(c),
            }
            self.is_after_return = c == '\r';
        }
        self.text.clear();
        out
    }
}

/// How many bytes at the end are the start of a character.
fn cut_off(text: &[u8]) -> usize {
    let len = |b: u8| match b {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 0,
    };
    let is_start = |n: &usize| text.len() >= *n && len(text[text.len() - n]) > *n;
    (1..4).find(is_start).unwrap_or(0)
}
