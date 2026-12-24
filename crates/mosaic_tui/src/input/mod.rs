//! What a terminal sends: keys, the mouse, pasted text, and answers.
//!
//! It is all in one stream of bytes, which arrives in any pieces, and some of it is ambiguous: a lone Escape is the
//! beginning of most other things. What isn't understood is dropped as a whole, so that its rest is never taken for
//! typed text.

mod base64;
mod keys;
mod mouse;
mod reply;

use mosaic_scene::{Key, NamedKey};

pub(crate) use base64::{decode, encode};
pub(crate) use keys::by_word;
pub use mouse::Mouse;
pub use reply::Reply;

/// Something that arrived.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A key went down.
    Key(Key),
    /// A key went up. Only some terminals tell.
    Released(Key),
    /// The mouse did something.
    Mouse(Mouse),
    /// The terminal got or lost the keyboard focus.
    Focus(bool),
    /// Pasted text.
    Paste(String),
    /// An answer to a question.
    Reply(Reply),
}

/// The longest sequence that is waited for, and the longest string in one.
const LONGEST: usize = 256;
const LONGEST_STRING: usize = 8 << 20;
/// The most that is pasted at once.
const LONGEST_PASTE: usize = 64 << 20;

const ESC: u8 = 0x1b;
const PASTE_END: &[u8] = b"\x1b[201~";

/// Takes the bytes of a terminal apart.
#[derive(Debug, Default)]
pub struct Parser {
    bytes: Vec<u8>,
    /// How much of `bytes` is done.
    done: usize,
    /// Text that is being pasted.
    paste: Option<Vec<u8>>,
    /// Inside of a string that is too long or belongs to nothing.
    skips: bool,
    /// How much of what comes next was already looked at without finding its end, so that long strings in many pieces
    /// aren't read again and again.
    searched: usize,
    /// The Backspace key sends Ctrl+H, as on some old terminals, and Ctrl with it sends the other one.
    pub(crate) swaps_erase: bool,
    /// Keys come in the protocol of Kitty. Control characters are then no keys, but what the terminal has for others.
    pub(crate) modern_keys: bool,
    /// Positions of the cursor that were asked for. They look the same as F3 with Shift.
    pub(crate) awaits_positions: u32,
}

/// What was found at the start of the bytes.
enum Found {
    /// Something of a length.
    Item(Item, usize),
    /// The start of pasted text.
    Paste(usize),
    /// Something without a meaning.
    Nothing(usize),
    /// Its end is missing.
    Part,
}

impl Parser {
    /// An empty one.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds bytes. Call [`next`](Self::next) until there is nothing more.
    pub fn feed(&mut self, bytes: &[u8]) {
        if self.done > 0 {
            self.bytes.drain(..self.done);
            self.done = 0;
        }
        self.bytes.extend_from_slice(bytes);
    }

    /// Whether the end of something is missing. If it doesn't arrive soon, call [`give_up`](Self::give_up).
    pub fn is_waiting(&self) -> bool {
        self.done < self.bytes.len() || self.paste.is_some() || self.skips
    }

    /// Whether what is missing is a part of something long, for which it is worth waiting longer.
    pub fn is_in_string(&self) -> bool {
        self.paste.is_some() || self.skips || self.bytes.len() - self.done > 16
    }

    /// The next thing that is complete.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Item> {
        loop {
            if self.paste.is_some() {
                return self.pasted();
            }
            if self.skips && !self.skip() {
                return None;
            }
            let rest = &self.bytes[self.done..];
            if rest.is_empty() {
                return None;
            }
            match self.find(rest, false) {
                Found::Item(item, len) => {
                    self.advance(len);
                    if matches!(item, Item::Reply(Reply::Position { .. })) {
                        self.awaits_positions -= 1;
                    }
                    return Some(item);
                }
                Found::Paste(len) => {
                    self.advance(len);
                    self.paste = Some(Vec::new());
                }
                Found::Nothing(len) => self.advance(len.max(1)),
                Found::Part if rest.len() > LONGEST_STRING => {
                    self.advance(self.bytes.len() - self.done);
                    self.skips = true;
                }
                Found::Part => {
                    self.searched = rest.len();
                    return None;
                }
            }
        }
    }

    fn advance(&mut self, by: usize) {
        self.done += by;
        self.searched = 0;
    }

    /// Takes what is there as it is, as nothing followed for a while: Escape, for one.
    pub fn give_up(&mut self) -> Option<Item> {
        self.searched = 0;
        if self.skips {
            self.skips = false;
            self.done = self.bytes.len();
            return None;
        }
        if let Some(text) = self.paste.take() {
            self.done = self.bytes.len();
            return Some(Item::Paste(clean(&text)));
        }
        let rest = &self.bytes[self.done..];
        if rest.is_empty() {
            return None;
        }
        let found = self.find(rest, true);
        let all = rest.len();
        match found {
            Found::Item(item, len) => {
                self.done += len;
                Some(item)
            }
            Found::Paste(len) | Found::Nothing(len) => {
                self.done += len.clamp(1, all);
                None
            }
            Found::Part => {
                self.done += all;
                None
            }
        }
    }

    /// Goes on with a paste.
    fn pasted(&mut self) -> Option<Item> {
        let rest = &self.bytes[self.done..];
        let text = self.paste.as_mut()?;
        if let Some(end) = rest.windows(PASTE_END.len()).position(|w| w == PASTE_END) {
            text.extend_from_slice(&rest[..end]);
            self.done += end + PASTE_END.len();
            let text = self.paste.take()?;
            return Some(Item::Paste(clean(&text)));
        }
        // The end may be cut in two.
        let kept = (1..PASTE_END.len())
            .rev()
            .find(|&n| rest.ends_with(&PASTE_END[..n]))
            .unwrap_or(0);
        let whole = rest.len() - kept;
        if text.len() < LONGEST_PASTE {
            text.extend_from_slice(&rest[..whole]);
        }
        self.done += whole;
        None
    }

    /// Drops bytes until the end of a string. Whether it was there.
    fn skip(&mut self) -> bool {
        let rest = &self.bytes[self.done..];
        if let Some((_, len)) = string_end(rest, 0) {
            self.done += len;
            self.skips = false;
            return true;
        }
        // An Escape could be the start of the end.
        self.done = self.bytes.len() - usize::from(rest.last() == Some(&ESC));
        false
    }

    fn find(&self, rest: &[u8], is_last: bool) -> Found {
        match rest[0] {
            ESC => self.escape(rest, is_last),
            b if b < 0x20 || b == 0x7f => Found::Item(Item::Key(self.control(b)), 1),
            _ => match first_char(rest) {
                Ok((c, len)) => Found::Item(Item::Key(keys::typed(c)), len),
                Err(true) if !is_last => Found::Part,
                Err(_) => Found::Nothing(1),
            },
        }
    }

    fn escape(&self, rest: &[u8], is_last: bool) -> Found {
        let Some(&second) = rest.get(1) else {
            return match is_last {
                true => Found::Item(escape_key(), 1),
                false => Found::Part,
            };
        };
        let part = |rest: &[u8]| match is_last && rest.len() == 2 {
            // Alt with what would start a sequence.
            true => Found::Item(
                Item::Key(keys::with_alt(keys::typed(char::from(second)))),
                2,
            ),
            false => Found::Part,
        };
        match second {
            b'[' => match sequence(rest) {
                Ok(Some(found)) => self.control_sequence(&found, rest),
                // rxvt ends some with what has something after it everywhere else.
                Ok(None) if is_last && rest.ends_with(b"$") => {
                    self.control_sequence(&ending_early(rest), rest)
                }
                Ok(None) => part(rest),
                Err(len) if rest[..len].ends_with(b"$") => {
                    self.control_sequence(&ending_early(&rest[..len]), rest)
                }
                Err(len) => Found::Nothing(len),
            },
            b'O' => match keys::application(&rest[2..]) {
                Some((key, len)) => key.map_or(Found::Nothing(2 + len), |key| {
                    Found::Item(Item::Key(key), 2 + len)
                }),
                None => part(rest),
            },
            b']' | b'P' | b'_' if rest.get(2).is_none_or(|b| *b >= b' ') => {
                match string_end(&rest[2..], self.searched.saturating_sub(3)) {
                    Some((end, len)) => match reply::string(second, &rest[2..2 + end]) {
                        Some(reply) => Found::Item(Item::Reply(reply), 2 + len),
                        None => Found::Nothing(2 + len),
                    },
                    None => part(rest),
                }
            }
            ESC => match rest.get(2) {
                // Some send Escape before the sequence of a key for Alt.
                Some(b'[' | b'O') => match self.escape(&rest[1..], is_last) {
                    Found::Item(Item::Key(key), len) => {
                        Found::Item(Item::Key(keys::with_alt(key)), len + 1)
                    }
                    Found::Item(..) => Found::Item(escape_key(), 1),
                    Found::Nothing(len) => Found::Nothing(len + 1),
                    Found::Paste(_) => Found::Nothing(1),
                    Found::Part => Found::Part,
                },
                None if !is_last => Found::Part,
                _ => Found::Item(escape_key(), 1),
            },
            b if b < 0x20 || b == 0x7f => {
                Found::Item(Item::Key(keys::with_alt(self.control(b))), 2)
            }
            _ => match first_char(&rest[1..]) {
                Ok((c, len)) => Found::Item(Item::Key(keys::with_alt(keys::typed(c))), 1 + len),
                Err(true) if !is_last => Found::Part,
                Err(_) => Found::Nothing(2),
            },
        }
    }

    fn control(&self, b: u8) -> Key {
        if self.modern_keys
            && let Some(key) = keys::for_command(b)
        {
            return key;
        }
        keys::control(match b {
            0x08 if self.swaps_erase => 0x7f,
            0x7f if self.swaps_erase => 0x08,
            _ => b,
        })
    }

    fn control_sequence(&self, found: &Sequence<'_>, rest: &[u8]) -> Found {
        let len = found.len;
        let key = |key: Option<(Key, bool)>| match key {
            Some((key, false)) => Found::Item(Item::Key(key), len),
            Some((key, true)) => Found::Item(Item::Released(key), len),
            None => Found::Nothing(len),
        };
        match (found.lead, found.middle, found.last) {
            (b'<', b"", b'M' | b'm') => match mouse::modern(found) {
                Some(mouse) => Found::Item(Item::Mouse(mouse), len),
                None => Found::Nothing(len),
            },
            (0, b"", b'M') if found.params.is_empty() => match rest.get(len..len + 3) {
                Some(raw) => match mouse::old(raw) {
                    Some(mouse) => Found::Item(Item::Mouse(mouse), len + 3),
                    None => Found::Nothing(len + 3),
                },
                None => Found::Part,
            },
            // The function keys of the console of Linux.
            (0, b"", b'[') => match rest.get(len) {
                Some(&b) => match keys::console(b) {
                    Some(key) => Found::Item(Item::Key(key), len + 1),
                    None => Found::Nothing(len + 1),
                },
                None => Found::Part,
            },
            (0, b"", b'I') if found.params.is_empty() => Found::Item(Item::Focus(true), len),
            (0, b"", b'O') if found.params.is_empty() => Found::Item(Item::Focus(false), len),
            (0, b"", b'~') if found.number(0) == 200 => Found::Paste(len),
            (0, b"", b'R') if self.awaits_positions > 0 => {
                let position = Reply::Position {
                    row: found.number(0).max(1),
                    column: found.number(1).max(1),
                };
                Found::Item(Item::Reply(position), len)
            }
            (0, b"", _) if found.last != b't' => key(keys::sequence(found)),
            _ => match reply::sequence(found) {
                Some(reply) => Found::Item(Item::Reply(reply), len),
                None => Found::Nothing(len),
            },
        }
    }
}

/// A control sequence, `ESC [ … letter`.
pub(crate) struct Sequence<'a> {
    /// `<`, `=`, `>` or `?` at its start, or 0.
    pub lead: u8,
    /// Numbers, divided by `;`, and by `:` within one.
    pub params: &'a [u8],
    /// What comes between them and the last letter.
    pub middle: &'a [u8],
    pub last: u8,
    /// Of all of it.
    pub len: usize,
}

impl Sequence<'_> {
    /// A parameter. 0 if there is none.
    pub fn number(&self, at: usize) -> u32 {
        self.part(at, 0)
    }

    /// The number after some `:` in a parameter.
    pub fn part(&self, at: usize, part: usize) -> u32 {
        let param = self.params.split(|b| *b == b';').nth(at).unwrap_or(b"");
        let part = param.split(|b| *b == b':').nth(part).unwrap_or(b"");
        part.iter().fold(0, |sum: u32, b| {
            sum.saturating_mul(10)
                .saturating_add(u32::from(b.saturating_sub(b'0')))
        })
    }

    pub fn count(&self) -> usize {
        self.params.split(|b| *b == b';').count()
    }
}

/// Takes a control sequence apart. None if its end is missing, and how much to drop if it is broken.
fn sequence(rest: &[u8]) -> Result<Option<Sequence<'_>>, usize> {
    let body = &rest[2..];
    let lead = match body.first() {
        Some(b @ b'<'..=b'?') => *b,
        _ => 0,
    };
    let from = usize::from(lead != 0);
    let count = |bytes: &[u8], range: std::ops::RangeInclusive<u8>| {
        bytes.iter().take_while(|b| range.contains(b)).count()
    };
    let params = from + count(&body[from..], b'0'..=b';');
    let middle = params + count(&body[params..], b' '..=b'/');
    match body.get(middle) {
        Some(&last @ 0x40..=0x7e) => Ok(Some(Sequence {
            lead,
            params: &body[from..params],
            middle: &body[params..middle],
            last,
            len: 2 + middle + 1,
        })),
        None if middle < LONGEST => Ok(None),
        // What broke it is the start of something else.
        _ => Err(2 + middle),
    }
}

/// A sequence that ends with `$`.
fn ending_early(bytes: &[u8]) -> Sequence<'_> {
    Sequence {
        lead: 0,
        params: &bytes[2..bytes.len() - 1],
        middle: b"",
        last: b'$',
        len: bytes.len(),
    }
}

fn escape_key() -> Item {
    Item::Key(keys::named(NamedKey::Escape))
}

/// Where the content of a string ends, and where all of it does. The end isn't before `from`.
fn string_end(bytes: &[u8], from: usize) -> Option<(usize, usize)> {
    let found = bytes
        .get(from..)?
        .iter()
        .position(|b| matches!(*b, 0x07 | ESC))?;
    let at = from + found;
    if bytes[at] == 0x07 {
        return Some((at, at + 1));
    }
    match bytes.get(at + 1)? {
        b'\\' => Some((at, at + 2)),
        // Something else starts, so this one was broken off.
        _ => Some((at, at)),
    }
}

/// The first character. Otherwise whether its end is missing.
fn first_char(bytes: &[u8]) -> Result<(char, usize), bool> {
    let len = match bytes[0] {
        ..0x80 => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return Err(false),
    };
    let found = &bytes[..len.min(bytes.len())];
    match std::str::from_utf8(found) {
        Ok(s) => s.chars().next().map(|c| (c, len)).ok_or(false),
        Err(e) => Err(e.error_len().is_none()),
    }
}

/// Pasted text without what only a terminal understands.
fn clean(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    for c in text.chars() {
        match c {
            '\r' => out.push('\n'),
            '\n' if before == '\r' => {}
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
        before = c;
    }
    out
}
