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

/// Where such strings can end, as far as it was looked for. A long line can have many that never do, and each would look
/// through all of it.
#[derive(Default)]
pub(super) struct Ends {
    /// How far.
    before: usize,
    /// Places of quotes, with how many `#` are behind them: only those that have more than all that follow.
    quotes: Vec<(usize, usize)>,
}

impl Ends {
    /// Whether one with so many `#` ends at `from` or after it.
    fn has(&self, from: usize, hashes: usize) -> bool {
        let next = self.quotes.partition_point(|(at, _)| *at < from);
        (self.quotes.get(next)).is_some_and(|(_, most)| *most >= hashes)
    }

    fn add(&mut self, at: usize, hashes: usize) {
        while self.quotes.pop_if(|(_, less)| *less <= hashes).is_some() {}
        self.quotes.push((at, hashes));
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
        let quotes = marks.quotes().as_bytes();
        let in_line = !marks.is_long || self.is_in_line();
        let kind = usize::from(marks.is_long) + usize::from(!in_line);
        let known = &self.raw_ends[kind];
        let is_open = start < known.before && !known.has(inside, marks.hashes);
        let mut ends = Ends::default();
        // Most likely only a `#` is missing after the quotes.
        let mut likely = None;
        let mut at = inside;
        while !(is_open && likely.is_some()) {
            let stops = |b: &u8| *b == b'"' || in_line && matches!(b, b'\n' | b'\r');
            let rest = &self.bytes[at..];
            at += rest.iter().position(stops).unwrap_or(rest.len());
            if self.bytes.get(at) != Some(&b'"') {
                ends.before = at;
                break;
            }
            if let Some(after) = self.bytes[at..].strip_prefix(quotes) {
                let found = hashes(after);
                if found >= marks.hashes {
                    self.pos = at + marks.len();
                    self.push(T::Str, start, self.pos);
                    return true;
                }
                if likely.is_none() && ends_value(&after[found..]) {
                    likely = Some((at + quotes.len() + found, found));
                }
                ends.add(at, found);
            }
            at += 1;
        }
        if !is_open {
            self.raw_ends[kind] = ends;
        }
        self.unclosed_raw(marks, start, at, likely);
        true
    }

    /// The string at `start` has no end up to `limit`. It is `likely` to end before that, where some `#` are.
    #[cold]
    fn unclosed_raw(
        &mut self,
        marks: Marks,
        start: usize,
        limit: usize,
        likely: Option<(usize, usize)>,
    ) {
        let inside = start + marks.len();
        let quotes = marks.quotes();
        let closing = format!("{quotes}{}", "#".repeat(marks.hashes));
        let is_open = likely.is_none();
        let (end, missing) = match likely {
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
                if signs % 2 == 0 || ends_value(&self.bytes[at + 1..]) {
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

/// Whether nothing but the end of a list, of a statement or of the line follows.
fn ends_value(rest: &[u8]) -> bool {
    let next = rest.iter().find(|b| !matches!(b, b' ' | b'\t'));
    next.is_none_or(|b| matches!(b, b')' | b']' | b'}' | b',' | b';' | b'\n' | b'\r'))
}

fn hashes(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| **b == b'#').count()
}
