//! The parts of a JSON text, in its order.

use std::borrow::Cow;
use std::ops::Range;

/// How deep lists and objects can be nested.
pub const DEEPEST: usize = 1000;

/// What a part of a text is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `null`
    Null,
    /// `true`
    True,
    /// `false`
    False,
    /// `4.2`
    Number,
    /// With the `bool` telling whether there are escapes in it.
    Text(bool),
    /// Followed by its items.
    List,
    /// Followed by each key, a text, and the value for it.
    Object,
}

impl Kind {
    /// For people.
    pub fn name(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::True | Self::False => "a boolean",
            Self::Number => "a number",
            Self::Text(_) => "a text",
            Self::List => "a list",
            Self::Object => "an object",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Part {
    kind: Kind,
    /// Where it is in the text, for numbers and texts, without the quotes.
    start: u32,
    end: u32,
    /// The part after everything inside of this one.
    next: u32,
}

/// Why a text isn't JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wrong {
    /// The byte that can't be there. At the end of the text when something is missing.
    pub at: usize,
    /// What is wrong, with the line and column of that place.
    pub message: String,
}

/// A text that is known to be JSON.
#[derive(Debug)]
pub struct Tape<'t> {
    text: &'t str,
    parts: Vec<Part>,
}

impl<'t> Tape<'t> {
    /// Reads a text, or says what is wrong.
    pub fn new(text: &'t str) -> Result<Self, Wrong> {
        let mut parser = Parser {
            text,
            bytes: text.as_bytes(),
            at: 0,
            parts: Vec::new(),
        };
        match parser.whole() {
            Ok(()) => Ok(Self {
                text,
                parts: parser.parts,
            }),
            Err(stop) => Err(Wrong {
                at: parser.at,
                message: match stop {
                    Stop::TooDeep => "lists and objects are nested too deep".to_owned(),
                    Stop::Here => parser.complaint(),
                },
            }),
        }
    }

    /// What a part is.
    pub fn kind(&self, part: usize) -> Kind {
        self.parts[part].kind
    }

    /// The part after this one and all that is in it.
    pub fn after(&self, part: usize) -> usize {
        self.parts[part].next as usize
    }

    /// The parts directly inside of a list or object. For an object, these are keys and values by turns.
    pub fn inside(&self, part: usize) -> impl Iterator<Item = usize> + use<'_, 't> {
        let end = self.after(part);
        let first = (part + 1 < end).then_some(part + 1);
        std::iter::successors(first, move |at| {
            Some(self.after(*at)).filter(|next| *next < end)
        })
    }

    /// Keys of an object, with the parts that hold their values.
    pub fn entries(
        &self,
        part: usize,
    ) -> impl Iterator<Item = (usize, usize)> + use<'_, 't> {
        self.inside(part).step_by(2).map(|key| (key, key + 1))
    }

    /// Where a part is in the text: a text with its quotes, and only the bracket of a list or object.
    pub fn place(&self, part: usize) -> Range<usize> {
        let Part {
            kind, start, end, ..
        } = self.parts[part];
        let (start, end) = (start as usize, end as usize);
        match kind {
            Kind::Text(_) => start - 1..end + 1,
            Kind::List | Kind::Object => start - 1..end,
            _ => start..end,
        }
    }

    /// A number as it is written.
    pub fn number(&self, part: usize) -> &'t str {
        let Part { start, end, .. } = self.parts[part];
        &self.text[start as usize..end as usize]
    }

    /// The text that a part stands for, or `None` if half of a surrogate pair is in it, which is no character.
    pub fn string(&self, part: usize) -> Option<Cow<'t, str>> {
        let written = self.number(part);
        match self.kind(part) {
            Kind::Text(true) => unescaped(written).map(Cow::Owned),
            _ => Some(Cow::Borrowed(written)),
        }
    }
}

fn unescaped(mut rest: &str) -> Option<String> {
    let mut out = String::with_capacity(rest.len());
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let escape = rest.as_bytes()[at + 1];
        rest = &rest[at + 2..];
        out.push(match escape {
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let mut unit = || {
                    let unit = u32::from_str_radix(&rest[..4], 16).expect("checked before");
                    rest = &rest[4..];
                    unit
                };
                let first = unit();
                if (0xd800..0xdc00).contains(&first) {
                    rest = rest.strip_prefix("\\u")?;
                    let second = u32::from_str_radix(&rest[..4], 16).expect("checked before");
                    rest = &rest[4..];
                    if !(0xdc00..0xe000).contains(&second) {
                        return None;
                    }
                    char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00))?
                } else {
                    char::from_u32(first)?
                }
            }
            itself => char::from(itself),
        });
    }
    out.push_str(rest);
    Some(out)
}

enum Stop {
    /// What stands at the current place can't be there.
    Here,
    TooDeep,
}

struct Parser<'t> {
    text: &'t str,
    bytes: &'t [u8],
    at: usize,
    parts: Vec<Part>,
}

impl Parser<'_> {
    fn whole(&mut self) -> Result<(), Stop> {
        // Lists and objects that haven't ended.
        let mut open: Vec<usize> = Vec::new();
        self.blank();
        loop {
            // A value.
            let part = self.parts.len();
            let ended = match self.peek() {
                Some(b'{') => self.open(Kind::Object, b'}')?,
                Some(b'[') => self.open(Kind::List, b']')?,
                _ => {
                    self.plain()?;
                    true
                }
            };
            if ended {
                self.end(part);
            } else {
                if open.len() == DEEPEST {
                    return Err(Stop::TooDeep);
                }
                open.push(part);
            }
            // What follows it.
            let mut inside = !ended;
            while !inside {
                self.blank();
                let Some(&around) = open.last() else {
                    return if self.at == self.bytes.len() {
                        Ok(())
                    } else {
                        Err(Stop::Here)
                    };
                };
                let close = if self.parts[around].kind == Kind::Object {
                    b'}'
                } else {
                    b']'
                };
                if self.eat(close) {
                    self.end(around);
                    open.pop();
                } else if self.eat(b',') {
                    inside = true;
                } else {
                    return Err(Stop::Here);
                }
            }
            self.blank();
            if self.parts[open[open.len() - 1]].kind == Kind::Object {
                self.key()?;
            }
        }
    }

    /// Starts a list or object, and says whether it ends at once.
    fn open(&mut self, kind: Kind, close: u8) -> Result<bool, Stop> {
        self.at += 1;
        self.part(kind, self.at, self.at);
        self.blank();
        Ok(self.eat(close))
    }

    fn key(&mut self) -> Result<(), Stop> {
        if self.peek() != Some(b'"') {
            return Err(Stop::Here);
        }
        self.string()?;
        self.blank();
        if !self.eat(b':') {
            return Err(Stop::Here);
        }
        self.blank();
        Ok(())
    }

    fn plain(&mut self) -> Result<(), Stop> {
        match self.peek() {
            Some(b'"') => self.string(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'n') => self.word("null", Kind::Null),
            Some(b't') => self.word("true", Kind::True),
            Some(b'f') => self.word("false", Kind::False),
            _ => Err(Stop::Here),
        }
    }

    fn word(&mut self, word: &str, kind: Kind) -> Result<(), Stop> {
        if !self.bytes[self.at..].starts_with(word.as_bytes()) {
            return Err(Stop::Here);
        }
        self.part(kind, self.at, self.at + word.len());
        self.at += word.len();
        Ok(())
    }

    fn number(&mut self) -> Result<(), Stop> {
        let start = self.at;
        self.eat(b'-');
        if !self.eat(b'0') {
            self.digits()?;
        }
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            let _ = self.eat(b'+') || self.eat(b'-');
            self.digits()?;
        }
        self.part(Kind::Number, start, self.at);
        Ok(())
    }

    fn digits(&mut self) -> Result<(), Stop> {
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        if self.at > start {
            Ok(())
        } else {
            Err(Stop::Here)
        }
    }

    fn string(&mut self) -> Result<(), Stop> {
        self.at += 1;
        let start = self.at;
        let mut escapes = false;
        loop {
            match self.peek() {
                Some(b'"') => break,
                Some(b'\\') => {
                    escapes = true;
                    self.at += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.at += 1
                        }
                        Some(b'u') => {
                            self.at += 1;
                            for _ in 0..4 {
                                if !self.peek().is_some_and(|b| b.is_ascii_hexdigit()) {
                                    return Err(Stop::Here);
                                }
                                self.at += 1;
                            }
                        }
                        _ => return Err(Stop::Here),
                    }
                }
                Some(b' '..) => self.at += 1,
                _ => return Err(Stop::Here),
            }
        }
        self.part(Kind::Text(escapes), start, self.at);
        self.at += 1;
        Ok(())
    }

    fn part(&mut self, kind: Kind, start: usize, end: usize) {
        // A text has less than 2^31 bytes.
        let next = self.parts.len() as u32 + 1;
        self.parts.push(Part {
            kind,
            start: start as u32,
            end: end as u32,
            next,
        });
    }

    fn end(&mut self, part: usize) {
        self.parts[part].next = self.parts.len() as u32;
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    /// What is wrong at the current place.
    fn complaint(&self) -> String {
        let is_boundary = |at: &usize| self.text.is_char_boundary(*at);
        let at = (0..=self.at).rev().find(is_boundary).unwrap_or(0);
        let Some(found) = self.text[at..].chars().next() else {
            return "the text ends too early".to_owned();
        };
        let before = &self.text[..at];
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |line| line.chars().count())
            + 1;
        format!("unexpected '{found}' in line {line}, column {column}")
    }
}
