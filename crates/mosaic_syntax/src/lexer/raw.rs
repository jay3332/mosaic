//! Strings in which nothing is special: `#"\d+"#` and `#"""…"""#`.

use mosaic_base::{Diagnostic, FixStatus};

use super::Lexer;
use crate::token::TokenKind as T;

/// The marks around the text of a string in which nothing is special.
#[derive(Clone, Copy)]
pub(crate) struct Marks {
    /// How many `#` stand on each side.
    pub hashes: usize,
    /// Three quotes on each side, not one.
    pub is_long: bool,
}

impl Marks {
    /// The marks that `text` starts with.
    pub fn at_start_of(text: &str) -> Option<Self> {
        let hashes = text.bytes().take_while(|b| *b == b'#').count();
        let quotes = &text[hashes..];
        (hashes > 0 && quotes.starts_with('"')).then(|| Self {
            hashes,
            is_long: quotes.starts_with("\"\"\""),
        })
    }

    /// The quotes.
    pub fn quotes(self) -> &'static str {
        if self.is_long { "\"\"\"" } else { "\"" }
    }

    /// The length on one side.
    pub fn len(self) -> usize {
        self.hashes + self.quotes().len()
    }
}

impl Lexer<'_> {
    /// At `#`: a string in which nothing is special. False if it is something else.
    pub(super) fn raw_string(&mut self) -> bool {
        let start = self.pos;
        let Some(marks) = Marks::at_start_of(&self.text[start..]) else {
            return false;
        };
        let inside = start + marks.len();
        let rest = &self.bytes[inside..];
        let limit = match marks.is_long && !self.is_in_line() {
            true => rest.len(),
            // Nothing is looked for a second time in the same text, which could have many of these.
            false if inside <= self.line_end => self.line_end - inside,
            false => {
                let mut rest = rest.iter();
                let end = rest.position(|b| matches!(b, b'\n' | b'\r'));
                self.line_end = end.map_or(self.bytes.len(), |end| inside + end);
                self.line_end - inside
            }
        };
        let quotes = marks.quotes().as_bytes();
        let (fewest, before) = self.no_marks_before[usize::from(marks.is_long)];
        let has_none = marks.hashes >= fewest && inside + limit <= before;
        let mut from = if has_none { limit } else { 0 };
        while let Some(at) = rest[from..limit].iter().position(|b| *b == b'"') {
            let at = from + at;
            let after = rest[at..limit].strip_prefix(quotes);
            if after.is_some_and(|after| hashes(after) >= marks.hashes) {
                self.pos = inside + at + marks.len();
                self.push(T::Str, start, self.pos);
                return true;
            }
            from = at + 1;
        }
        if !has_none {
            self.no_marks_before[usize::from(marks.is_long)] = (marks.hashes, inside + limit);
        }
        self.unclosed_raw(marks, start, inside + limit);
        true
    }

    #[cold]
    fn unclosed_raw(&mut self, marks: Marks, start: usize, limit: usize) {
        let inside = start + marks.len();
        let quotes = marks.quotes();
        let closing = format!("{quotes}{}", "#".repeat(marks.hashes));
        // Most likely only a `#` is missing after the quotes.
        let mut end = None;
        for (at, _) in self.text[inside..limit].match_indices(quotes) {
            let after = &self.text[inside + at + quotes.len()..limit];
            let found = hashes(after.as_bytes());
            let next = after[found..].trim_start_matches([' ', '\t']);
            if next.is_empty() || next.starts_with([')', ']', '}', ',', ';', '\n', '\r']) {
                end = Some((inside + at + quotes.len() + found, found));
                break;
            }
        }
        let is_open = end.is_none();
        let (end, missing) = match end {
            Some((end, found)) => (end, closing[quotes.len() + found..].to_owned()),
            None if marks.is_long => (limit, closing.clone()),
            None => (self.guess_end(inside, limit), closing.clone()),
        };
        self.pos = end;
        self.push(T::Str, start, end);
        if let Some(last) = self.out.tokens.last_mut() {
            last.broken = true;
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.unclosed_string",
            self.span(start, inside),
            format!("this string ends with `{closing}`, which is missing"),
        )
        .fix(
            FixStatus::Likely,
            format!("add `{missing}`"),
            self.span(end, end),
            missing,
        );
        if is_open && !marks.is_long {
            diagnostic = diagnostic.note(format!(
                "Text over several lines goes between `{0}\"\"\"` and `\"\"\"{0}`.",
                "#".repeat(marks.hashes)
            ));
        }
        self.report(diagnostic);
        self.unclosed_at = Some(end);
    }

    /// After the `#` of `"…"#`, which has no `#` in front of it, or fewer. False if it is something else.
    #[cold]
    pub(super) fn unopened_raw(&mut self, start: usize) -> bool {
        let Some(string) = self.out.tokens.last().map(|t| t.span) else {
            return false;
        };
        let is_string = self.out.tokens.last().is_some_and(|t| t.kind == T::Str);
        if !is_string || string.end as usize != start {
            return false;
        }
        self.pos = start + hashes(&self.bytes[start..]);
        let more = &self.text[start..self.pos];
        let span = self.span(start, self.pos);
        self.report(
            Diagnostic::error(
                "syntax.character",
                span,
                "this string ends with more `#` than it starts with",
            )
            .fix(
                FixStatus::Likely,
                format!("begin it with `{more}`, too, so that nothing in it is special"),
                string.at_start(),
                more,
            ),
        );
        self.push(T::Error, start, self.pos);
        true
    }

    /// At the `"` of `r"\d"`, which has this name in other languages. The parser reports the name.
    pub(super) fn is_after_raw_prefix(&self) -> bool {
        self.out.tokens.last().is_some_and(|last| {
            last.kind == T::Ident
                && last.span.end as usize == self.pos
                && matches!(&self.text[last.span.start as usize..self.pos], "r" | "R")
        })
    }

    /// The end of `r"\d"`, whose first quote is at `start`. In Rust the next `"` ends it. In Python a `\` in front of a
    /// quote keeps it in the text, so there it ends the string only if the line can go on after it, or has no other.
    pub(super) fn end_after_prefix(&mut self, start: usize) -> Option<usize> {
        let inside = start + 1;
        if self.bytes[inside..].starts_with(b"\"\"") {
            return None;
        }
        let mut first = None;
        let mut at = inside;
        // Nothing is looked for a second time in the same line, which could have many of these.
        while at < self.bytes.len() && !matches!(self.bytes[at], b'\n' | b'\r') {
            if self.bytes[at] == b'"' {
                let signs = self.bytes[inside..at].iter().rev();
                let signs = signs.take_while(|b| **b == b'\\').count();
                let next = self.bytes[at + 1..].iter();
                let next = next.copied().find(|b| !matches!(b, b' ' | b'\t'));
                if signs % 2 == 0
                    || next.is_none_or(|b| {
                        matches!(b, b')' | b']' | b'}' | b',' | b';' | b'\n' | b'\r')
                    })
                {
                    return Some(at + 1);
                }
                first = first.or(Some(at + 1));
            }
            if first.is_some() && start < self.no_raw_end_before {
                return first;
            }
            at += 1;
        }
        self.no_raw_end_before = at;
        first
    }
}

fn hashes(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| **b == b'#').count()
}
