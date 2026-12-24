//! Tokens of preprocessed C, each with its place in a header.

use std::collections::HashMap;

/// What a token is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// A name or a keyword.
    Word,
    /// A number, as it is written.
    Number,
    /// A string with its quotes.
    Text,
    /// A character with its quotes.
    Char,
    /// Anything else. `...` is one token, and so are the operators with two characters that constants use.
    Sign,
}

/// A line of a header.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(super) struct At {
    /// The index in [`Tokens::files`].
    pub file: u32,
    /// From 1.
    pub line: u32,
}

/// One token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub at: At,
}

/// `#define NAME VALUE`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Macro<'a> {
    pub name: &'a str,
    /// Whether it has parameters.
    pub is_function: bool,
    /// What it stands for.
    pub value: &'a str,
    pub at: At,
}

/// A preprocessed file.
#[derive(Clone, Debug, Default)]
pub(super) struct Tokens<'a> {
    pub tokens: Vec<Token<'a>>,
    /// The macros that are defined at the end, in the order of their definitions.
    pub macros: Vec<Macro<'a>>,
    /// The paths of the files, as the compiler names them.
    pub files: Vec<String>,
    /// The file that included each file first.
    pub within: Vec<Option<u32>>,
}

/// The macros so far. What is defined again comes last.
#[derive(Default)]
struct Macros<'a> {
    all: Vec<Option<Macro<'a>>>,
    places: HashMap<&'a str, usize>,
}

impl<'a> Macros<'a> {
    /// `NAME VALUE` or `NAME(PARAMETERS) VALUE`
    fn define(&mut self, text: &'a str, at: At) {
        let end = text.find(|c: char| !is_word(c)).unwrap_or(text.len());
        let (name, value) = text.split_at(end);
        self.undefine(name);
        self.places.insert(name, self.all.len());
        self.all.push(Some(Macro {
            name,
            is_function: value.starts_with('('),
            value: value.trim(),
            at,
        }));
    }

    fn undefine(&mut self, name: &str) {
        if let Some(place) = self.places.remove(name) {
            self.all[place] = None;
        }
    }
}

const SIGNS: &[&str] = &["...", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "##"];

impl<'a> Tokens<'a> {
    /// Reads the output of a preprocessor.
    pub(super) fn read(text: &'a str) -> Self {
        let mut out = Self::default();
        let mut known = HashMap::new();
        let mut macros = Macros::default();
        let mut at = At {
            file: out.file(&mut known, "<start>".into(), None),
            line: 0,
        };
        for line in text.split('\n') {
            at.line += 1;
            let Some(directive) = line.trim_start().strip_prefix('#') else {
                out.line(line, at);
                continue;
            };
            let directive = directive.trim();
            let (word, rest) = directive.split_once([' ', '\t']).unwrap_or((directive, ""));
            let rest = rest.trim();
            match word {
                "define" => macros.define(rest, at),
                "undef" => macros.undefine(rest),
                _ => {
                    // `# 12 "zlib.h" 1` or `#line 12 "zlib.h"`: the number is that of the next line.
                    let place = if word == "line" { rest } else { directive };
                    if let Some(next) = out.place(&mut known, place, at.file) {
                        at = At {
                            line: next.line - 1,
                            ..next
                        };
                    }
                }
            }
        }
        out.macros = macros.all.into_iter().flatten().collect();
        out
    }

    fn file(&mut self, known: &mut HashMap<String, u32>, path: String, within: Option<u32>) -> u32 {
        if let Some(file) = known.get(&path) {
            return *file;
        }
        let file = self.files.len() as u32;
        self.files.push(path.clone());
        self.within.push(within);
        known.insert(path, file);
        file
    }

    fn place(&mut self, known: &mut HashMap<String, u32>, text: &str, from: u32) -> Option<At> {
        let (number, rest) = text.split_once(' ').unwrap_or((text, ""));
        let (path, flags) = rest.trim().strip_prefix('"')?.rsplit_once('"')?;
        let path = path.replace("\\\\", "\\").replace("\\\"", "\"");
        // Numbers are at least 1, except for `# 0 "<built-in>"`.
        let line = number.parse::<u32>().ok()?.max(1);
        // 1 says that a file begins. Visual Studio's compiler doesn't say it.
        let begins = flags.split(' ').any(|flag| flag == "1") || flags.is_empty() && line == 1;
        let file = self.file(known, path, begins.then_some(from));
        Some(At { file, line })
    }

    fn line(&mut self, line: &'a str, at: At) {
        let mut rest = line.trim_start();
        while let Some(first) = rest.chars().next() {
            let (kind, len) = if is_word(first) && !first.is_ascii_digit() {
                // `L"text"`
                let len = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                match rest[len..].chars().next() {
                    Some('"') if len <= 2 => (Kind::Text, len + quoted(&rest[len..])),
                    Some('\'') if len <= 2 => (Kind::Char, len + quoted(&rest[len..])),
                    _ => (Kind::Word, len),
                }
            } else if first.is_ascii_digit()
                || first == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())
            {
                (Kind::Number, number(rest))
            } else if first == '"' {
                (Kind::Text, quoted(rest))
            } else if first == '\'' {
                (Kind::Char, quoted(rest))
            } else {
                let sign = SIGNS.iter().find(|sign| rest.starts_with(**sign));
                (Kind::Sign, sign.map_or(first.len_utf8(), |sign| sign.len()))
            };
            let (text, after) = rest.split_at(len);
            self.tokens.push(Token { kind, text, at });
            rest = after.trim_start();
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The length of `0x1fUL`, `1.5e-3`.
fn number(text: &str) -> usize {
    let bytes = text.as_bytes();
    let is_hex = text.starts_with("0x") || text.starts_with("0X");
    let mut end = 0;
    while let Some(&c) = bytes.get(end) {
        let is_sign = matches!(c, b'+' | b'-')
            && end > 0
            && matches!(
                (bytes[end - 1], is_hex),
                (b'e' | b'E', false) | (b'p' | b'P', _)
            );
        // `1'000`
        let is_gap = c == b'\'' && bytes.get(end + 1).is_some_and(u8::is_ascii_alphanumeric);
        if !(c.is_ascii_alphanumeric() || c == b'.' || is_sign || is_gap && end > 0) {
            break;
        }
        end += 1;
    }
    end
}

/// The length of a string or character with its quotes. One that doesn't end goes to the end of the line.
fn quoted(text: &str) -> usize {
    let quote = text.as_bytes()[0];
    let mut escaped = false;
    for (i, c) in text.bytes().enumerate().skip(1) {
        match c {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            _ if c == quote => return i + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_macros() {
        let text = "# 0 \"<stdin>\"\n#define A 1\n# 1 \"a.h\" 1\nint a;\n#define A (2)\n#define F(x) x\n\n#undef B\n#pragma once\nint\n  b;\n#line 40 \"c:\\\\b.h\"\nint c;\n";
        let read = Tokens::read(text);
        let shown: Vec<String> = (read.tokens.iter())
            .map(|t| {
                format!(
                    "{}@{}:{}",
                    t.text, read.files[t.at.file as usize], t.at.line
                )
            })
            .collect();
        let wanted = "int@a.h:1 a@a.h:1 ;@a.h:1 int@a.h:7 b@a.h:8 ;@a.h:8 int@c:\\b.h:40 c@c:\\b.h:40 ;@c:\\b.h:40";
        assert_eq!(shown.join(" "), wanted);
        assert_eq!(read.within[1..], [Some(0), Some(1), None]);
        let macros: Vec<_> = read
            .macros
            .iter()
            .map(|m| (m.name, m.value, m.is_function, m.at.line))
            .collect();
        assert_eq!(macros, [("A", "(2)", false, 2), ("F", "(x) x", true, 3)]);
    }

    #[test]
    fn tokens() {
        let read = Tokens::read("x=0x1fUL+1.5e-3f-.5 'a' '\\'' L\"a\\\"b\"... <<$y;\"open");
        let shown: Vec<&str> = read.tokens.iter().map(|t| t.text).collect();
        let wanted = [
            "x",
            "=",
            "0x1fUL",
            "+",
            "1.5e-3f",
            "-",
            ".5",
            "'a'",
            "'\\''",
            "L\"a\\\"b\"",
            "...",
            "<<",
            "$y",
            ";",
            "\"open",
        ];
        assert_eq!(shown, wanted);
    }
}
