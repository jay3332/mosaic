//! Characters that make a program look like another one than it is: those that turn the direction of the text around,
//! those that end a line for some editors only, and those in names that nobody sees.
//!
//! Where they could hide what a program does they are errors: in a comment or string that turns the text around and not
//! back, and in a `//` comment that seems to end before it does. Elsewhere in comments, strings and names they come up as
//! warnings.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::{Lexer, memchr_newline};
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

/// The first character in `text` that turns it around and isn't followed by the one that turns it back.
///
/// They have to be nested like brackets. Unicode also lets U+2069 end what began after its U+2066, but an editor that
/// begins a new line between those two doesn't know about the first.
fn unturned(text: &str) -> Option<(usize, char)> {
    let mut open: Vec<(usize, char)> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| turns(*c)) {
        let is_isolate = |c: char| c >= '\u{2066}';
        if !matches!(c, '\u{202c}' | '\u{2069}') {
            open.push((i, c));
        } else if open
            .last()
            .is_some_and(|o| is_isolate(o.1) == is_isolate(c))
        {
            open.pop();
        }
    }
    open.first().copied()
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
                if kind != CommentKind::Block && !self.text_of(self.line_of(span)).contains('\r') {
                    self.lines_in_comment(comment);
                }
                from = span.end as usize;
            } else if matches!(token.kind, T::Str | T::StrText | T::Char) {
                let escape: fn(char) -> String = |c| format!("\\u{{{:x}}}", u32::from(c));
                let what = match token.kind {
                    T::Char => "character",
                    T::StrText => "piece of the string",
                    _ => "string",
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
        let (Some(first), mut edits) = self.edits(span, turns, better) else {
            return;
        };
        let mut status = FixStatus::Likely;
        if escape.is_some() {
            // An escape means the same.
            status = FixStatus::Certain;
            for edit in &mut edits {
                let before = self.text_of(self.span(span.start as usize, edit.span.start as usize));
                let signs = before.bytes().rev().take_while(|b| *b == b'\\').count();
                // Behind a `\` that is no escape, which has a fix of its own, it needs no other one.
                if signs % 2 == 1 {
                    edit.span.start -= 1;
                    status = FixStatus::Likely;
                }
            }
        }
        let number = |c: char| format!("U+{:04X}", u32::from(c));
        let found = if let Some((at, c)) = unturned(self.text_of(span)) {
            let start = span.start as usize + at;
            let back = if c >= '\u{2066}' {
                '\u{2069}'
            } else {
                '\u{202c}'
            };
            Diagnostic::error(
                "syntax.character",
                self.span(start, start + c.len_utf8()),
                format!(
                    "{} turns the text around, and this {what} ends without {}, which turns it back",
                    number(c),
                    number(back)
                ),
            )
            .note("So the code after it is shown in another order than it is read.")
        } else {
            Diagnostic::warning(
                "syntax.character",
                edits[0].span,
                format!(
                    "this {what} holds {}, which shows the text after it in another order than it is read",
                    number(first)
                ),
            )
            .note("With such characters code can look like a comment, and a comment like code.")
        };
        let title = if escape.is_some() {
            "write it as an escape"
        } else {
            "remove it"
        };
        self.add(found.fix_edits(status, title, edits));
    }

    /// The whole line of the `//` comment `span`, also the white space at its end.
    fn line_of(&self, span: Span) -> Span {
        let start = span.start as usize;
        let end = memchr_newline(self.bytes, start);
        let is_windows = end < self.bytes.len() && self.bytes[end - 1] == b'\r';
        self.span(start, end - usize::from(is_windows))
    }

    /// A `//` comment that goes on where some editors begin a new line.
    pub(super) fn lines_in_comment(&mut self, comment: usize) {
        let line = self.line_of(self.out.comments[comment].span);
        let (Some(first), edits) = self.edits(line, ends_line, |_| "\n".to_owned()) else {
            return;
        };
        let name = match first {
            '\r' => "a carriage return alone".to_owned(),
            c => format!("U+{:04X}", u32::from(c)),
        };
        self.add(
            Diagnostic::error(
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
        self.add(warning);
    }

    /// Adds a diagnostic, unless there are more already than anyone reads. An error is never lost for a warning.
    fn add(&mut self, diagnostic: Diagnostic) {
        let all = &mut self.out.diagnostics;
        if all.len() < MAX_DIAGNOSTICS {
            all.push(diagnostic);
        } else if diagnostic.is_error()
            && let Some(last) = all.last_mut()
            && !last.is_error()
        {
            *last = diagnostic;
        }
    }
}
