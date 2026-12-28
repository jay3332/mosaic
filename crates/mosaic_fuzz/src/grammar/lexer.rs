//! Tokens, as chapter 2 of the specification describes them. A port of the lexer in
//! `spec/check_grammar.py`.

use std::ops::Range;

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A name or a word of the language.
    Word,
    /// A number, with its unit.
    Number,
    /// The number after a `.`, as in `pair.0`.
    Index,
    /// A whole string without interpolation.
    Str,
    /// `"` before a string with interpolation.
    StrStart,
    /// The text between two interpolations.
    StrText,
    /// `$name` in a string.
    StrName,
    /// `"` after a string with interpolation.
    StrEnd,
    /// A character in `'…'`.
    Char,
    /// `#` and hexadecimal digits.
    Color,
    /// Any sign.
    Symbol,
    /// The end of the text.
    End,
}

/// A token with its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// Whether a line break stands before it.
    pub newline: bool,
    /// Its bytes.
    pub range: Range<usize>,
}

/// Why a text isn't a program: the code that the specification gives for it, and the place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    /// The code, or `syntax` if the productions don't match.
    pub code: &'static str,
    /// The byte at which it was noticed.
    pub at: usize,
    /// What is wrong, for people.
    pub message: String,
}

/// Words that are never names.
pub const HARD: [&str; 28] = [
    "let", "var", "func", "return", "if", "else", "match", "case", "for", "in", "while", "break",
    "continue", "import", "export", "struct", "enum", "trait", "extend", "const", "true", "false",
    "none", "async", "await", "defer", "is", "spawn",
];

/// Signs, the longer ones first.
pub const SYMBOLS: [&str; 46] = [
    "..<", "<<=", "..", "?.", "??", "=>", "==", "!=", "<=", "<<", "->", "+=", "-=", "*=", "/=",
    "%=", "&=", "|=", "^=", "&&", "||", "(", ")", "{", "}", "[", "]", ",", ";", ":", ".", "?", "=",
    "!", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "@", "${",
];

const UNITS: [&str; 13] = [
    "px", "fr", "deg", "ms", "s", "min", "h", "%", "x", "b", "kb", "mb", "gb",
];

type Done = Result<(), Wrong>;

fn wrong<T>(code: &'static str, at: usize, message: &str) -> Result<T, Wrong> {
    Err(Wrong {
        code,
        at,
        message: message.to_string(),
    })
}

/// Splits a text into tokens. The last one is the end.
pub fn tokens(text: &str) -> Result<Vec<Token>, Wrong> {
    let mut lexer = Lexer {
        text,
        at: 0,
        newline: true,
        tokens: Vec::new(),
    };
    if text.starts_with('\u{feff}') {
        lexer.at = 3;
    }
    lexer.until_close(None)?;
    lexer.push(Kind::End, text.len()..text.len());
    lexer.tokens.last_mut().expect("the end").newline = true;
    Ok(lexer.tokens)
}

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    newline: bool,
    tokens: Vec<Token>,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn sees(&self, what: &str) -> bool {
        self.rest().starts_with(what)
    }

    /// Where the letters and digits end that start here.
    fn word_end(&self, from: usize) -> usize {
        let rest = &self.text[from..];
        from + rest
            .find(|c| !unicode_ident::is_xid_continue(c))
            .unwrap_or(rest.len())
    }

    fn push(&mut self, kind: Kind, range: Range<usize>) {
        self.at = range.end;
        self.tokens.push(Token {
            kind,
            newline: std::mem::take(&mut self.newline),
            range,
        });
    }

    /// Refuses text that turns the direction of what is shown and not back.
    fn turned(&self, range: Range<usize>) -> Done {
        let mut ends = Vec::new();
        for (i, c) in self.text[range.clone()].char_indices() {
            match c {
                '\u{202a}' | '\u{202b}' | '\u{202d}' | '\u{202e}' => ends.push((i, '\u{202c}')),
                '\u{2066}'..='\u{2068}' => ends.push((i, '\u{2069}')),
                '\u{202c}' | '\u{2069}' if ends.last().is_some_and(|e| e.1 == c) => {
                    ends.pop();
                }
                _ => {}
            }
        }
        match ends.first() {
            Some((i, _)) => wrong(
                "syntax.character",
                range.start + i,
                "text that isn't turned back",
            ),
            None => Ok(()),
        }
    }

    /// Tokens up to the end of the text or, in an interpolation of a string with these `quotes`, to
    /// the `}` that closes it.
    fn until_close(&mut self, quotes: Option<&str>) -> Done {
        let mut depth = 0;
        while let Some(c) = self.rest().chars().next() {
            let at = self.at;
            match c {
                ' ' | '\t' => self.at += 1,
                '\n' | '\r' if c == '\n' || self.sees("\r\n") => {
                    if quotes == Some("\"") {
                        return wrong(
                            "syntax.unclosed_string",
                            at,
                            "a line break in a string on one line",
                        );
                    }
                    self.newline = true;
                    self.at += if c == '\n' { 1 } else { 2 };
                }
                '/' if self.sees("//") => {
                    let line = self.rest().split('\n').next().unwrap_or_default();
                    let is_last = at + line.len() == self.text.len();
                    self.at += if !is_last && line.ends_with('\r') {
                        line.len() - 1
                    } else {
                        line.len()
                    };
                    let ends = ['\r', '\u{85}', '\u{2028}', '\u{2029}'];
                    if let Some(i) = self.text[at..self.at].find(ends) {
                        return wrong(
                            "syntax.character",
                            at + i,
                            "a line comment that seems to end",
                        );
                    }
                    self.turned(at..self.at)?;
                }
                '/' if self.sees("/*") => self.block_comment(quotes)?,
                '0'..='9' => self.number()?,
                '"' => self.string()?,
                '\'' => self.char()?,
                '#' if self.rest().trim_start_matches('#').starts_with('"') => {
                    self.raw_string(quotes)?;
                }
                '#' => {
                    let end = self.word_end(at + 1);
                    let digits = &self.text[at + 1..end];
                    if !matches!(digits.len(), 6 | 8)
                        || !digits.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        return wrong("syntax.color", at, "not a color");
                    }
                    self.push(Kind::Color, at..end);
                }
                c if c == '_' || unicode_ident::is_xid_start(c) => {
                    let end = self.word_end(at + c.len_utf8());
                    self.push(Kind::Word, at..end);
                }
                '}' if depth == 0 && quotes.is_some() => return Ok(()),
                _ => {
                    let Some(symbol) = SYMBOLS.iter().find(|s| **s != "${" && self.sees(s)) else {
                        return wrong("syntax.character", at, "an unexpected character");
                    };
                    depth += i32::from(*symbol == "{") - i32::from(*symbol == "}");
                    self.push(Kind::Symbol, at..at + symbol.len());
                }
            }
        }
        if quotes.is_some() {
            return wrong(
                "syntax.unclosed_string",
                self.at,
                "an interpolation isn't closed",
            );
        }
        Ok(())
    }

    fn block_comment(&mut self, quotes: Option<&str>) -> Done {
        let start = self.at;
        let mut depth = 0;
        while !self.rest().is_empty() {
            if self.sees("/*") {
                depth += 1;
                self.at += 2;
            } else if self.sees("*/") {
                depth -= 1;
                self.at += 2;
                if depth == 0 {
                    return self.turned(start..self.at);
                }
            } else {
                if self.sees("\n") {
                    if quotes == Some("\"") {
                        return wrong(
                            "syntax.unclosed_string",
                            self.at,
                            "a line break in a string on one line",
                        );
                    }
                    self.newline = true;
                }
                self.at += self.rest().chars().next().map_or(0, char::len_utf8);
            }
        }
        wrong("syntax.unclosed_comment", start, "a comment isn't closed")
    }

    /// Where digits with single `_` between them end, or `None` if there are none.
    fn digits(&self, from: usize, is_digit: impl Fn(u8) -> bool) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let is = |at: usize| bytes.get(at).is_some_and(|b| is_digit(*b));
        let mut end = from;
        while is(end) || (end > from && bytes.get(end) == Some(&b'_') && is(end + 1)) {
            end += 1;
        }
        (end > from).then_some(end)
    }

    fn number(&mut self) -> Done {
        let start = self.at;
        let bytes = self.text.as_bytes();
        let decimal = |b: u8| b.is_ascii_digit();
        if let Some(last) = self.tokens.last()
            && matches!(&self.text[last.range.clone()], "." | "?.")
            && last.range.end == start
        {
            let end = start + self.rest().bytes().take_while(u8::is_ascii_digit).count();
            self.push(Kind::Index, start..end);
            return Ok(());
        }
        // `0b` with nothing after it is zero bytes.
        let has_base = self.sees("0x") || self.sees("0b") && self.word_end(start) > start + 2;
        let digits = if self.sees("0x") {
            self.digits(start + 2, |b| b.is_ascii_hexdigit())
        } else if has_base {
            self.digits(start + 2, |b| matches!(b, b'0' | b'1'))
        } else {
            None
        };
        let (mut end, is_whole) = if has_base {
            (digits.unwrap_or(start + 1), digits.is_some())
        } else {
            let mut end = self.digits(start, decimal).expect("a digit");
            let mut is_whole = true;
            if bytes.get(end) == Some(&b'.')
                && let Some(after) = self.digits(end + 1, decimal)
            {
                (end, is_whole) = (after, false);
            }
            if matches!(bytes.get(end), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
                if let Some(after) = self.digits(end + 1 + sign, decimal) {
                    (end, is_whole) = (after, false);
                }
            }
            (end, is_whole)
        };
        let number_end = end;
        end = self.word_end(end);
        if end == number_end && bytes.get(end) == Some(&b'%') {
            end += 1;
        }
        let suffix = &self.text[number_end..end];
        if suffix.starts_with('_') || (has_base && !suffix.is_empty()) {
            return wrong("syntax.number", start, "not a number");
        }
        if !suffix.is_empty() && !UNITS.contains(&suffix) {
            return wrong("syntax.unit", number_end, "an unknown unit");
        }
        let plain: String = self.text[start..number_end]
            .chars()
            .filter(|c| *c != '_')
            .collect();
        let fits = match (is_whole, plain.get(..2)) {
            (true, Some("0x")) => u64::from_str_radix(&plain[2..], 16).is_ok(),
            (true, Some("0b")) => u64::from_str_radix(&plain[2..], 2).is_ok(),
            (true, _) => plain.parse::<u64>().is_ok(),
            (false, _) => plain.parse::<f64>().is_ok_and(f64::is_finite),
        };
        if !fits {
            return wrong("syntax.number", start, "a number that is too large");
        }
        self.push(Kind::Number, start..end);
        Ok(())
    }

    fn escape(&mut self) -> Done {
        let at = self.at;
        let after = &self.text[at + 1..];
        let length = match after.as_bytes().first() {
            Some(b'n' | b'r' | b't' | b'\\' | b'"' | b'\'' | b'0' | b'$') => Some(2),
            Some(b'u') => after.strip_prefix("u{").and_then(|rest| {
                let digits = rest.split('}').next().filter(|d| d.len() < rest.len())?;
                let is_hex =
                    matches!(digits.len(), 1..=6) && digits.bytes().all(|b| b.is_ascii_hexdigit());
                let number = u32::from_str_radix(digits, 16).ok().filter(|_| is_hex)?;
                char::from_u32(number).map(|_| digits.len() + 4)
            }),
            _ => None,
        };
        match length {
            Some(length) => {
                self.at += length;
                Ok(())
            }
            None => wrong("syntax.escape", at, "an unknown escape"),
        }
    }

    fn char(&mut self) -> Done {
        let start = self.at;
        self.at += 1;
        match self.rest().chars().next() {
            Some('\\') => self.escape()?,
            None | Some('\'' | '\n' | '\r') => {
                return wrong("syntax.quotes", start, "not one character");
            }
            Some(c) => self.at += c.len_utf8(),
        }
        if !self.sees("'") {
            return wrong("syntax.quotes", start, "not one character");
        }
        self.turned(start..self.at)?;
        self.push(Kind::Char, start..self.at + 1);
        Ok(())
    }

    /// `#"…"#` or `#"""…"""#`, with as many `#` before as after it.
    fn raw_string(&mut self, around: Option<&str>) -> Done {
        let start = self.at;
        let hashes = self.rest().len() - self.rest().trim_start_matches('#').len();
        let is_long = self.rest()[hashes..].starts_with("\"\"\"");
        let quotes = if is_long { "\"\"\"" } else { "\"" };
        let from = start + hashes + quotes.len();
        let closing = format!("{quotes}{}", &self.text[start..start + hashes]);
        let unclosed = wrong("syntax.unclosed_string", start, "a string isn't closed");
        let Some(length) = self.text[from..].find(&closing) else {
            return unclosed;
        };
        let has_break = self.text[from..from + length].contains(['\n', '\r']);
        if has_break && (!is_long || around == Some("\"")) {
            return unclosed;
        }
        self.turned(from..from + length)?;
        self.push(Kind::Str, start..from + length + closing.len());
        Ok(())
    }

    fn string(&mut self) -> Done {
        let start = self.at;
        let quotes = if self.sees("\"\"\"") { "\"\"\"" } else { "\"" };
        let first = self.tokens.len();
        self.push(Kind::StrStart, start..start + quotes.len());
        let mut piece = self.at;
        let mut is_plain = true;
        loop {
            let at = self.at;
            let Some(c) = self
                .rest()
                .chars()
                .next()
                .filter(|c| quotes.len() > 1 || !matches!(c, '\n' | '\r'))
            else {
                return wrong("syntax.unclosed_string", start, "a string isn't closed");
            };
            if self.sees(quotes) {
                self.text_until(piece, at)?;
                self.push(Kind::StrEnd, at..at + quotes.len());
                break;
            }
            let after = self.text[at + c.len_utf8()..].chars().next();
            if c == '\\' {
                self.escape()?;
            } else if c == '$' && after == Some('{') {
                is_plain = false;
                self.text_until(piece, at)?;
                self.push(Kind::Symbol, at..at + 2);
                self.until_close(Some(quotes))?;
                self.push(Kind::Symbol, self.at..self.at + 1);
                piece = self.at;
            } else if c == '$' && after.is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
            {
                is_plain = false;
                self.text_until(piece, at)?;
                let end = self.word_end(at + 1);
                let word = &self.text[at + 1..end];
                if word == "_" || HARD.contains(&word) {
                    return wrong("syntax.interpolation", at, "not a name");
                }
                self.push(Kind::StrName, at..end);
                piece = end;
            } else {
                self.at += c.len_utf8();
            }
        }
        if is_plain {
            let newline = self.tokens[first].newline;
            self.tokens.truncate(first);
            self.tokens.push(Token {
                kind: Kind::Str,
                newline,
                range: start..self.at,
            });
        }
        Ok(())
    }

    fn text_until(&mut self, piece: usize, end: usize) -> Done {
        if piece < end {
            self.turned(piece..end)?;
            self.push(Kind::StrText, piece..end);
        }
        Ok(())
    }
}
