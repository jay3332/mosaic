//! What a terminal sends: keys, the mouse, pasted text, and answers.
//!
//! It is all in one stream of bytes, which arrives in any pieces, and some of it is ambiguous: a lone Escape is the
//! beginning of most other things. What isn't understood is dropped as a whole, so that its rest is never taken for
//! typed text.

mod base64;
mod keys;
mod mouse;
mod paste;
mod reply;

use mosaic_scene::{Key, NamedKey};

pub(crate) use base64::{decode, encode};
pub(crate) use keys::by_word;
pub use mouse::Mouse;
use paste::{Paste, Step};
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

/// The longest sequence, and the longest string in one. Longer ones are dropped.
const LONGEST: usize = 1024;
const LONGEST_STRING: usize = 8 << 20;

const ESC: u8 = 0x1b;

/// Takes the bytes of a terminal apart.
#[derive(Debug, Default)]
pub struct Parser {
    bytes: Vec<u8>,
    /// How much of `bytes` is done.
    done: usize,
    /// Text that is being pasted.
    paste: Option<Paste>,
    /// Inside of something that is too long, whose rest is dropped.
    skips: Option<Skip>,
    /// How much of what comes next was already looked at without finding its end, so that long strings in many pieces
    /// aren't read again and again.
    searched: usize,
    /// The Backspace key sends Ctrl+H, as on some old terminals, and Ctrl with it sends the other one.
    pub(crate) swaps_erase: bool,
    /// Keys come in the protocol of Kitty. Control characters are then no keys, but what the terminal has for others.
    pub(crate) modern_keys: bool,
    /// Positions of the cursor that were asked for.
    pub(crate) awaits_positions: u32,
}

/// Why something isn't complete, see [`Parser::missing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// There is nothing but Escape, which is a key as well.
    First,
    /// There are two characters, which are a key held with Alt if nothing follows.
    Second,
    /// It can only be the start of an answer.
    Answer,
    /// It can't be a key.
    Rest,
}

/// What is dropped until its end.
#[derive(Clone, Copy, Debug)]
enum Skip {
    String,
    Sequence,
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
    /// The same, but it is too long already.
    Endless(Skip),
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
        if let Some(paste) = &mut self.paste
            && !bytes.is_empty()
        {
            paste.arrived();
        }
    }

    /// Whether the end of something is missing. If it doesn't arrive soon, call [`give_up`](Self::give_up).
    pub fn is_waiting(&self) -> bool {
        match &self.paste {
            Some(paste) => paste.is_waiting(),
            None => self.done < self.bytes.len() || self.skips.is_some(),
        }
    }

    /// What is missing, if [`is_waiting`](Self::is_waiting) says that something is. It tells how long to wait: someone who
    /// presses Escape doesn't want to, but the rest of a sequence that is given up too early would be typed.
    pub fn missing(&self) -> Missing {
        let rest = &self.bytes[self.done..];
        if let Some(paste) = &self.paste {
            return if paste.is_steady() {
                Missing::Rest
            } else {
                Missing::First
            };
        }
        // These are no keys, so they arrive in the end even if the connection is stuck.
        let answers = [
            &b"\x1b]1"[..],
            b"\x1b]5",
            b"\x1bP1$",
            b"\x1bP>|",
            b"\x1b_G",
            b"\x1b[?",
        ];
        match rest.len() {
            _ if self.skips.is_some() => Missing::Rest,
            _ if answers.iter().any(|start| rest.starts_with(start)) => Missing::Answer,
            0 | 1 => Missing::First,
            2 => Missing::Second,
            _ => Missing::Rest,
        }
    }

    /// The next thing that is complete.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Item> {
        loop {
            if let Some(paste) = &mut self.paste {
                let (len, step) = paste.take(&self.bytes[self.done..]);
                self.advance(len);
                match step {
                    Step::More => return None,
                    Step::Done(text) => {
                        self.paste = None;
                        if let Some(text) = text {
                            return Some(Item::Paste(text));
                        }
                    }
                    Step::Key => self.paste = None,
                }
                continue;
            }
            if let Some(what) = self.skips
                && !self.skip(what)
            {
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
                    self.paste = Some(Paste::default());
                }
                Found::Nothing(len) => self.advance(len.max(1)),
                Found::Endless(what) => {
                    self.advance(self.bytes.len() - self.done);
                    self.skips = Some(what);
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
        if !self.is_waiting() {
            return None;
        }
        self.searched = 0;
        if self.skips.take().is_some() {
            self.done = self.bytes.len();
            return None;
        }
        if let Some(paste) = &mut self.paste {
            match paste.pause(&self.bytes[self.done..]) {
                Ok(text) => return text.map(Item::Paste),
                Err(()) => self.paste = None,
            }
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
            Found::Part | Found::Endless(_) => {
                self.done += all;
                None
            }
        }
    }

    /// Drops bytes until the end of something. Whether it was there.
    fn skip(&mut self, what: Skip) -> bool {
        let rest = &self.bytes[self.done..];
        let end = match what {
            Skip::String => string_end(rest, 0).map(|end| end.whole),
            Skip::Sequence => {
                let inside = rest.iter().position(|b| !IN_SEQUENCE.contains(b));
                inside.map(|at| at + usize::from(is_last_letter(rest[at])))
            }
        };
        if let Some(len) = end {
            self.done += len;
            self.skips = None;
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
                // C1 control characters aren't text either.
                Ok((c, len)) if c.is_control() => Found::Nothing(len),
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
                Ok(None) if rest.len() > LONGEST => Found::Endless(Skip::Sequence),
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
                    Some(end) => match reply::string(second, &rest[2..2 + end.content]) {
                        // Half of an answer is none.
                        Some(reply) if end.is_complete => {
                            Found::Item(Item::Reply(reply), 2 + end.whole)
                        }
                        _ => Found::Nothing(2 + end.whole),
                    },
                    None if rest.len() > LONGEST_STRING => Found::Endless(Skip::String),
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
                    other => other,
                },
                None if !is_last => Found::Part,
                _ => Found::Item(escape_key(), 1),
            },
            b if b < 0x20 || b == 0x7f => {
                Found::Item(Item::Key(keys::with_alt(self.control(b))), 2)
            }
            _ => match first_char(&rest[1..]) {
                Ok((c, len)) if c.is_control() => Found::Nothing(1 + len),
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
            // In the first row it would look like F3 with keys held, so nobody asks there.
            (0, b"", b'R') if found.number(0) > 1 => match self.awaits_positions {
                0 => Found::Nothing(len),
                _ => {
                    let position = Reply::Position {
                        row: found.number(0),
                        column: found.number(1).max(1),
                    };
                    Found::Item(Item::Reply(position), len)
                }
            },
            (0, b"", _) if !matches!(found.last, b't' | b'n') => key(keys::sequence(found)),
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
        self.parts(at).nth(part).unwrap_or(0)
    }

    /// The numbers between the `:` in a parameter.
    pub fn parts(&self, at: usize) -> impl Iterator<Item = u32> {
        self.param(at).split(|b| *b == b':').map(value)
    }

    /// A parameter that can be less than 0.
    pub fn signed(&self, at: usize) -> Option<i32> {
        const MOST: u32 = 1 << 20;
        let param = self.param(at);
        let (digits, sign) = match param.strip_prefix(b"-") {
            Some(digits) => (digits, -1),
            None => (param, 1),
        };
        let is_number = digits.iter().all(u8::is_ascii_digit) && (sign == 1 || !digits.is_empty());
        is_number.then(|| value(digits).min(MOST) as i32 * sign)
    }

    fn param(&self, at: usize) -> &[u8] {
        self.params.split(|b| *b == b';').nth(at).unwrap_or(b"")
    }

    pub fn count(&self) -> usize {
        self.params.split(|b| *b == b';').count()
    }
}

/// A number, or the largest one if it is too large.
fn value(digits: &[u8]) -> u32 {
    digits.iter().fold(0, |sum: u32, b| {
        sum.saturating_mul(10)
            .saturating_add(u32::from(b.saturating_sub(b'0')))
    })
}

/// What there can be between the start of a sequence and its last letter.
const IN_SEQUENCE: std::ops::RangeInclusive<u8> = b' '..=b'?';

fn is_last_letter(b: u8) -> bool {
    matches!(b, 0x40..=0x7e)
}

/// Takes a control sequence apart. None if its end is missing, and how much to drop if it is broken.
fn sequence(rest: &[u8]) -> Result<Option<Sequence<'_>>, usize> {
    let body = &rest[2..];
    let count = |bytes: &[u8], is_part: &dyn Fn(u8) -> bool| {
        bytes.iter().take_while(|b| is_part(**b)).count()
    };
    let end = count(body, &|b| IN_SEQUENCE.contains(&b));
    let len = 2 + end + 1;
    let last = match body.get(end) {
        Some(last) if is_last_letter(*last) => *last,
        None => return Ok(None),
        // What broke it is the start of something else.
        _ => return Err(2 + end),
    };
    if len > LONGEST {
        return Err(len);
    }
    let lead = match body.first() {
        Some(b @ b'<'..=b'?') => *b,
        _ => 0,
    };
    let from = usize::from(lead != 0);
    // The mouse can be to the left of the window, or above it.
    let is_param = |b: u8| matches!(b, b'0'..=b';') || b == b'-' && lead == b'<';
    let params = from + count(&body[from..end], &is_param);
    let middle = params + count(&body[params..end], &|b| b < b'0');
    if middle < end {
        return Err(len);
    }
    Ok(Some(Sequence {
        lead,
        params: &body[from..params],
        middle: &body[params..middle],
        last,
        len,
    }))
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

/// Where a string ends.
struct End {
    content: usize,
    /// With what ends it.
    whole: usize,
    /// Nothing else starts there.
    is_complete: bool,
}

/// The end of a string, which isn't before `from`.
fn string_end(bytes: &[u8], from: usize) -> Option<End> {
    let found = bytes
        .get(from..)?
        .iter()
        .position(|b| matches!(*b, 0x07 | ESC))?;
    let content = from + found;
    let (len, is_complete) = match (bytes[content], bytes.get(content + 1)) {
        (0x07, _) => (1, true),
        (_, Some(b'\\')) => (2, true),
        (_, Some(_)) => (0, false),
        (_, None) => return None,
    };
    Some(End {
        content,
        whole: content + len,
        is_complete,
    })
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
