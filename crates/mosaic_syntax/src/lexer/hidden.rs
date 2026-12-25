//! Characters that make a program look like another one than it is: those that turn the direction of the text around,
//! those that end a line for some editors only, and those in names that nobody sees.
//!
//! They come up as warnings where the grammar allows them, which is in comments, in strings and in names.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::Lexer;
use crate::parser::recover::MAX_DIAGNOSTICS;
use crate::token::{Comment, CommentKind, TokenKind as T};

/// Characters that aren't shown, or are shown as empty space.
pub(super) fn is_invisible(c: char) -> bool {
    is_ignorable(c)
        || c.is_control()
        || c.is_whitespace()
        || matches!(c, '\u{2800}' | '\u{fff9}'..='\u{fffb}')
}

/// Characters that take no room at all. Unicode calls them "default ignorable".
pub(super) fn is_ignorable(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Characters that change in which direction the text after them is shown.
fn turns(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Characters that end a line in some editors, but not in Mosaic.
fn ends_line(c: char) -> bool {
    matches!(c, '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

impl Lexer<'_> {
    /// Looks for such characters once the tokens are known.
    pub(super) fn find_hidden(&mut self) {
        if self.text.is_ascii() {
            // Only carriage returns are ASCII, and those are known.
            return;
        }
        let mut from = if self.text.starts_with('\u{feff}') {
            3
        } else {
            0
        };
        let mut next = self.next_hidden(from);
        while let Some(at) = next {
            let ends_after = |span: Span| span.end as usize > at;
            let comments = &self.out.comments;
            let comment = comments.partition_point(|c| !ends_after(c.span));
            let tokens = &self.out.tokens;
            let token = tokens[tokens.partition_point(|t| !ends_after(t.span))];
            from = token.span.end as usize;
            if let Some(Comment { span, kind, .. }) = comments.get(comment).copied()
                && span.start as usize <= at
            {
                self.turned(span, "comment", None);
                // With a carriage return it is known.
                if kind != CommentKind::Block && !self.text_of(span).contains('\r') {
                    self.lines_in_comment(comment);
                }
                from = span.end as usize;
            } else if matches!(token.kind, T::Str | T::StrText | T::Char) {
                let escape: fn(char) -> String = |c| format!("\\u{{{:x}}}", u32::from(c));
                let what = if token.kind == T::Char {
                    "character"
                } else {
                    "string"
                };
                // Nothing is special in `#"…"#`, nor in `r"…"`, which becomes that.
                let before = self.text[..token.span.start as usize].bytes().next_back();
                let is_raw = self.text_of(token.span).starts_with('#')
                    || matches!(before, Some(b'r' | b'R'));
                self.turned(token.span, what, (!is_raw).then_some(escape));
            } else if token.kind == T::Ident {
                self.hidden_in_name(token.span);
            }
            next = self.next_hidden(from);
        }
        self.out.diagnostics.sort_by_key(|d| d.span.start);
    }

    /// Where the next character is that this is about, at `from` or after it.
    fn next_hidden(&self, from: usize) -> Option<usize> {
        const SIZE: usize = 64;
        // Whether bytes are ASCII can be seen for many of them at once.
        let chunks = self.bytes[from..].chunks(SIZE).enumerate();
        let mut others = chunks.filter(|(_, chunk)| !chunk.is_ascii());
        others.find_map(|(n, chunk)| {
            let start = from + n * SIZE;
            // The first byte of a character that has several.
            let mut firsts = (start..start + chunk.len()).filter(|i| self.bytes[*i] >= 0xc0);
            firsts.find(|i| {
                self.text[*i..].starts_with(|c| is_ignorable(c) || turns(c) || ends_line(c))
            })
        })
    }

    fn text_of(&self, span: Span) -> &str {
        &self.text[span.start as usize..span.end as usize]
    }

    /// The characters in `span` that `is` says something about, with what to write instead.
    fn edits(
        &self,
        span: Span,
        is: impl Fn(char) -> bool,
        better: impl Fn(char) -> String,
    ) -> (Option<char>, Vec<Edit>) {
        let found = self.text_of(span).char_indices().filter(|(_, c)| is(*c));
        let mut first = None;
        let edits = found.map(|(i, c)| {
            first.get_or_insert(c);
            let start = span.start as usize + i;
            Edit {
                span: self.span(start, start + c.len_utf8()),
                text: better(c),
            }
        });
        let edits = edits.collect();
        (first, edits)
    }

    /// A comment or a string that is shown in another order than it is read. `escape` writes such a character in
    /// another way, where there is one.
    fn turned(&mut self, span: Span, what: &str, escape: Option<fn(char) -> String>) {
        let better = escape.unwrap_or(|_| String::new());
        let (Some(first), edits) = self.edits(span, turns, better) else {
            return;
        };
        let warning = Diagnostic::warning(
            "syntax.character",
            edits[0].span,
            format!(
                "this {what} holds U+{:04X}, which shows the text after it in another order than it is read",
                u32::from(first)
            ),
        )
        .note("With such characters code can look like a comment, and a comment like code.");
        // An escape means the same.
        let warning = if escape.is_some() {
            warning.fix_edits(FixStatus::Certain, "write it as an escape", edits)
        } else {
            warning.fix_edits(FixStatus::Likely, "remove it", edits)
        };
        self.warn(warning);
    }

    /// A `//` comment that goes on where some editors begin a new line.
    pub(super) fn lines_in_comment(&mut self, comment: usize) {
        let span = self.out.comments[comment].span;
        let (Some(first), edits) = self.edits(span, ends_line, |_| "\n".to_owned()) else {
            return;
        };
        let name = match first {
            '\r' => "a carriage return alone".to_owned(),
            c => format!("U+{:04X}", u32::from(c)),
        };
        self.warn(
            Diagnostic::warning(
                "syntax.character",
                edits[0].span,
                format!("{name} doesn't end this comment, though some editors show a new line"),
            )
            .note("What follows on the line is a part of the comment.")
            .fix_edits(FixStatus::Likely, "end the line there", edits),
        );
    }

    /// A name that looks like another one.
    fn hidden_in_name(&mut self, span: Span) {
        let text = self.text_of(span);
        // Persian and the languages of India need joiners between their letters.
        let joins = |i: usize, c: char| {
            let is_letter = |c: Option<char>| c.is_some_and(|c| c >= '\u{600}' && !is_ignorable(c));
            matches!(c, '\u{200c}' | '\u{200d}')
                && is_letter(text[..i].chars().next_back())
                && is_letter(text[i + c.len_utf8()..].chars().next())
        };
        let hidden = |(i, c): &(usize, char)| is_ignorable(*c) && !joins(*i, *c);
        let Some((_, first)) = text.char_indices().find(hidden) else {
            return;
        };
        let seen: String = text
            .char_indices()
            .filter(|at| !hidden(at))
            .map(|(_, c)| c)
            .collect();
        let mut warning = Diagnostic::warning(
            "syntax.character",
            span,
            format!(
                "this name holds U+{:04X}, which nobody sees",
                u32::from(first)
            ),
        )
        .note("It is another name than the one without it.");
        if !seen.is_empty() {
            warning = warning.fix(FixStatus::Likely, format!("write `{seen}`"), span, seen);
        }
        self.warn(warning);
    }

    /// Adds a warning, unless there are more problems already than anyone reads.
    fn warn(&mut self, warning: Diagnostic) {
        if self.out.diagnostics.len() < MAX_DIAGNOSTICS {
            self.out.diagnostics.push(warning);
        }
    }
}
