//! The words and signs of JavaScript.

use super::{Problem, Result};

/// What a [`Token`] is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A name or keyword.
    Word,
    /// `12`, `.5`, `1n`
    Number,
    /// A text with its quotes.
    Text,
    /// The first quote of a template.
    Template,
    /// Anything else.
    Sign,
    /// The end of the text.
    End,
}

/// A piece of the text.
#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub start: usize,
    /// It is the first one on its line.
    pub after_line: bool,
}

/// All signs, the longest first.
const SIGNS: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", ">>", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%",
    "&", "|", "^", "!", "~", "?", ":", "=", ".",
];

#[derive(Clone)]
pub struct Lexer<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Lexer<'a> {
    pub const fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }

    pub const fn at(&self) -> usize {
        self.at
    }

    pub const fn go_to(&mut self, at: usize) {
        self.at = at;
    }

    fn byte(&self, ahead: usize) -> u8 {
        *self.text.as_bytes().get(self.at + ahead).unwrap_or(&0)
    }

    /// Skips spaces and comments, and tells whether there was the end of a line.
    fn space(&mut self) -> bool {
        let mut line = false;
        loop {
            match (self.byte(0), self.byte(1)) {
                (b'\n', _) => {
                    line = true;
                    self.at += 1;
                }
                (b' ' | b'\t' | b'\r', _) => self.at += 1,
                (b'/', b'/') => {
                    let rest = &self.text[self.at..];
                    self.at += rest.find('\n').unwrap_or(rest.len());
                }
                (b'/', b'*') => {
                    let rest = &self.text[self.at..];
                    let end = rest.find("*/").map_or(rest.len(), |end| end + 2);
                    line |= rest[..end].contains('\n');
                    self.at += end;
                }
                _ => return line,
            }
        }
    }

    pub fn token(&mut self) -> Result<Token<'a>> {
        let after_line = self.space();
        let start = self.at;
        let is_word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || b > 127;
        let kind = match self.byte(0) {
            0 => Kind::End,
            b'`' => {
                self.at += 1;
                Kind::Template
            }
            quote @ (b'\'' | b'"') => {
                self.at += 1;
                while self.byte(0) != quote {
                    if self.byte(0) == 0 {
                        return Err((start, "a text without an end".into()));
                    }
                    self.at += if self.byte(0) == b'\\' { 2 } else { 1 };
                }
                self.at += 1;
                Kind::Text
            }
            b'0'..=b'9' => {
                self.number();
                Kind::Number
            }
            b'.' if self.byte(1).is_ascii_digit() => {
                self.number();
                Kind::Number
            }
            b if is_word(b) => {
                while is_word(self.byte(0)) {
                    self.at += 1;
                }
                Kind::Word
            }
            _ => {
                let rest = &self.text[start..];
                let sign = SIGNS.iter().find(|s| rest.starts_with(**s));
                let sign = sign.ok_or_else(|| -> Problem { (start, "a strange sign".into()) })?;
                // `a?.5:b`
                let sign = if *sign == "?." && self.byte(2).is_ascii_digit() {
                    "?"
                } else {
                    sign
                };
                self.at += sign.len();
                Kind::Sign
            }
        };
        Ok(Token {
            kind,
            text: &self.text[start..self.at],
            start,
            after_line,
        })
    }

    fn number(&mut self) {
        // Hexadecimal numbers are written as numbers of BigInt or in regular expressions only, but `0x…` is easy to read.
        let mut before = 0;
        loop {
            match self.byte(0) {
                b'0'..=b'9' | b'.' | b'a'..=b'f' | b'A'..=b'F' | b'x' | b'n' => {}
                b'-' | b'+' if matches!(before, b'e' | b'E') => {}
                _ => return,
            }
            before = self.byte(0);
            self.at += 1;
        }
    }

    /// The regular expression that starts at a place, with its flags.
    pub fn regex(&mut self, start: usize) -> Result<&'a str> {
        self.at = start + 1;
        let mut in_class = false;
        loop {
            match self.byte(0) {
                0 | b'\n' => return Err((start, "a regular expression without an end".into())),
                b'\\' => self.at += 1,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => break,
                _ => {}
            }
            self.at += 1;
        }
        self.at += 1;
        while self.byte(0).is_ascii_alphabetic() {
            self.at += 1;
        }
        Ok(&self.text[start..self.at])
    }

    /// The text up to the next `${` or the end of the template, and whether it goes on.
    pub fn template_part(&mut self) -> Result<(String, bool)> {
        let start = self.at;
        loop {
            match (self.byte(0), self.byte(1)) {
                (0, _) => return Err((start, "a template without an end".into())),
                (b'`', _) | (b'$', b'{') => break,
                (b'\\', _) => self.at += 2,
                _ => self.at += 1,
            }
        }
        let text = unescape(&self.text[start..self.at]);
        let goes_on = self.byte(0) == b'$';
        self.at += if goes_on { 2 } else { 1 };
        Ok((text.ok_or((start, "a text".to_owned()))?, goes_on))
    }
}

/// The text that is meant, if it is one.
pub fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0' => '\0',
            'u' => {
                let rest = chars.as_str();
                let (digits, skipped) = match rest.strip_prefix('{') {
                    Some(inner) => {
                        let end = inner.find('}')?;
                        (&inner[..end], end + 2)
                    }
                    None => (rest.get(..4)?, 4),
                };
                chars = rest[skipped..].chars();
                char::from_u32(u32::from_str_radix(digits, 16).ok()?)?
            }
            other => other,
        });
    }
    Some(out)
}
