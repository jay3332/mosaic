//! Strings.
//!
//! The text of a string is never changed. The expressions in it are printed on one line, and if that isn't
//! possible the whole string stays as it is. A `"""` string moves with the code around it when its value
//! doesn't depend on that.

use super::doc::Shift;
use super::walk::{Hug, Walker};
use crate::ast::{Expr, ExprKind, StrPart};
use crate::token::TokenKind as T;

impl<'a> Walker<'a> {
    /// A string that is an expression.
    pub fn string(&mut self, expr: &'a Expr) -> Option<Hug> {
        let at = self.doc.entries.len();
        let end = expr.span.end;
        let multi_line = if self.next() == T::Str {
            self.plain_string()
        } else {
            let ExprKind::Str(parts) = &expr.kind else {
                self.lost = true;
                return None;
            };
            self.before_token();
            self.interpolated(parts, expr.span.start, end)
        };
        multi_line.then_some(Hug { at, block: false })
    }

    /// The next token, a string without values in it. Returns whether it has several lines.
    pub fn plain_string(&mut self) -> bool {
        let Some(token) = self.tokens.get(self.at) else {
            self.lost = true;
            return false;
        };
        let (start, end) = (token.span.start, token.span.end);
        let text = &self.src[start as usize..end as usize];
        if token.kind != T::Str || !text.contains('\n') {
            self.tok(T::Str);
            return false;
        }
        self.before_token();
        let shift = self.shift(start, text);
        self.doc.lines(text, shift);
        self.took();
        true
    }

    /// How the string `text`, which begins at `start`, can be moved.
    fn shift(&self, start: u32, text: &str) -> Shift {
        let start = start as usize;
        let line = self.src[..start].rfind('\n').map_or(0, |at| at + 1);
        let before = &self.src[line..start];
        let from = before.len() - before.trim_start_matches(' ').len();
        Shift {
            first: true,
            from: from as u32,
            least: least_indent(text),
        }
    }

    /// The text of the next string, with something short for the values in it, which can have line breaks of their own.
    fn text_around_values(&self) -> String {
        let mut text = String::new();
        let mut depth = 0u32;
        for token in &self.tokens[self.at..] {
            match token.kind {
                T::StrOpen => depth += 1,
                T::StrClose => {
                    depth -= 1;
                    if depth == 0 {
                        text.push('$');
                    }
                }
                _ if depth > 0 => {}
                kind => {
                    text.push_str(&self.src[token.span.start as usize..token.span.end as usize]);
                    if kind == T::StrEnd {
                        break;
                    }
                }
            }
        }
        text
    }

    fn interpolated(&mut self, parts: &'a [StrPart], start: u32, end: u32) -> bool {
        let source = &self.src[start as usize..end as usize];
        let has_breaks = source.starts_with("\"\"\"") && source.contains('\n');
        let text = if has_breaks {
            self.text_around_values()
        } else {
            String::new()
        };
        let multi_line = text.contains('\n');
        let mut shift = if multi_line {
            self.shift(start, &text)
        } else {
            Shift {
                first: true,
                from: 0,
                least: None,
            }
        };
        let (mark, first_token, first_comment) = (self.doc.mark(), self.at, self.comment);
        let context = self.enter(true);
        let mut values = parts.iter().filter_map(|part| match part {
            StrPart::Expr(value) => Some(value),
            StrPart::Text(_) => None,
        });
        let mut whole = false;
        while !self.lost {
            let kind = self.next();
            match kind {
                T::StrStart | T::StrText | T::StrEnd if multi_line => {
                    let span = self.tokens[self.at].span;
                    self.doc
                        .lines(&self.src[span.start as usize..span.end as usize], shift);
                    shift.first = false;
                    self.took();
                }
                T::StrOpen => {
                    let before = self.doc.mark();
                    whole |= !self.value_in_string(values.next());
                    whole |= self.doc.breaks_since(before);
                }
                T::StrName => {
                    values.next();
                    self.any();
                }
                T::StrStart | T::StrText | T::StrEnd => self.any(),
                _ => self.lost = true,
            }
            if whole || kind == T::StrEnd {
                break;
            }
        }
        self.context = context;
        if whole && !self.lost {
            self.doc.reset(mark);
            self.at = first_token;
            self.go_to_comment(first_comment);
            self.leave(source, start, end);
            return has_breaks;
        }
        multi_line
    }

    /// `${value}`, on one line. False if there are comments in it.
    fn value_in_string(&mut self, value: Option<&'a Expr>) -> bool {
        let Some(value) = value else {
            self.lost = true;
            return false;
        };
        if self.has_comment_before(value.span.end) {
            return false;
        }
        self.tok(T::StrOpen);
        let group = self.doc.open();
        self.doc.stiffen(group);
        self.expr(value);
        self.doc.close(group);
        if self.has_comment() {
            return false;
        }
        self.tok(T::StrClose);
        true
    }

    /// Adds the tokens and comments up to `end` as they are.
    fn leave(&mut self, source: &'a str, start: u32, end: u32) {
        if source.contains('\n') {
            let shift = Shift {
                first: true,
                from: 0,
                least: None,
            };
            self.doc.lines(source, shift);
        } else {
            self.doc.text(source);
        }
        while self.tokens.get(self.at).is_some_and(|t| t.span.end <= end) {
            self.took();
        }
        while self.has_comment_before(end) {
            self.go_to_comment(self.comment + 1);
        }
        debug_assert!(self.prev_end == end && start < end);
    }
}

/// The least number of spaces before a line of a `"""` string other than the first, or `None` if the string
/// depends on where it stands: with tabs, or without a line break before the text.
fn least_indent(string: &str) -> Option<u32> {
    let mut least = None;
    let mut lines = string.split('\n').skip(1).peekable();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let content = line.trim_start_matches(' ');
        if content.starts_with('\t') {
            return None;
        }
        if content.is_empty() && lines.peek().is_some() {
            continue;
        }
        let indent = (line.len() - content.len()) as u32;
        least = Some(least.map_or(indent, |l: u32| l.min(indent)));
    }
    least
}
