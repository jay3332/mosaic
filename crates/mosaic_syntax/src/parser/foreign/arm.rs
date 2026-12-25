//! Match arms from other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::recover::is_closer;
use crate::ast::{Block, Pattern, PatternKind, Stmt};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// The pattern of an arm that doesn't start with `case`, or `None` when this is no arm.
    #[cold]
    pub(in super::super) fn arm_without_case(&mut self, group: usize) -> Option<Pattern> {
        let span = self.tok.span;
        let any = self.at(T::Else) || (self.at(T::Ident) && self.word() == "default");
        if any && matches!(self.nth(1), T::FatArrow | T::Colon | T::Arrow | T::LBrace) {
            let word = self.word();
            self.report(
                Diagnostic::error("syntax.arm", span, format!("`{word}` is written `case _`")).fix(
                    FixStatus::Certain,
                    "write `case _`",
                    span,
                    "case _",
                ),
            );
            self.bump();
            return Some(Pattern {
                span,
                kind: PatternKind::Any,
            });
        }
        if !self.starts_pattern() || !self.arm_follows() {
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.expected",
                    span,
                    format!("expected `case` or `}}`, but found {}", p.found_text()),
                )
            });
            return None;
        }
        self.grouped(
            group,
            Diagnostic::error(
                "syntax.arm",
                span,
                "each arm of a `match` starts with `case`",
            )
            .fix(FixStatus::Certain, "add `case`", span.at_start(), "case "),
        );
        Some(self.pattern())
    }

    /// True when an arrow, colon or block follows on this line.
    pub(in super::super) fn arm_follows(&self) -> bool {
        let mut depth = 0u32;
        for (i, token) in self.tokens[self.pos..].iter().enumerate().take(256) {
            if i > 0 && token.newline_before && depth == 0 {
                return false;
            }
            match token.kind {
                T::FatArrow | T::Arrow | T::Colon | T::LBrace if depth == 0 => return true,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace => match depth.checked_sub(1) {
                    Some(d) => depth = d,
                    None => return false,
                },
                T::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// `case p: …` and `case p -> …`, at the sign.
    #[cold]
    pub(in super::super) fn odd_arm_separator(&mut self, group: usize) -> (Block, bool) {
        let sign = self.tok.span;
        let before = self.prev.span.end;
        self.bump();
        // Apart from the missing `case`s, which have the same code.
        let group = usize::MAX - group;
        let message = "a case is written `case p => value` or `case p { … }`";
        // One statement on the same line, or several below as in C and Swift.
        let several = self.tok.newline_before || {
            let line_end = self.tokens[self.pos..]
                .iter()
                .take(256)
                .find(|t| t.newline_before || matches!(t.kind, T::Semi | T::RBrace | T::Case))
                .map(|t| t.kind);
            line_end == Some(T::Semi)
        };
        if !several || self.at(T::LBrace) {
            let edit = self.edit(before, sign.end, " =>");
            self.grouped(
                group,
                Diagnostic::error("syntax.arm", sign, message).fix_edits(
                    FixStatus::Certain,
                    "write `=>`",
                    vec![edit],
                ),
            );
            return self.arrow_body();
        }
        let start = self.tok.span.start;
        let first = self.pool::<Stmt>().len();
        let mut edits = vec![self.edit(before, sign.end, " {")];
        let mut end = sign.end;
        while !(is_closer(self.tok.kind)
            || matches!(self.tok.kind, T::Case | T::Else)
            || (self.at(T::Ident) && self.word() == "default" && self.nth(1) == T::Colon))
        {
            if self.eat(T::Semi) {
                continue;
            }
            let at = self.pos;
            if self.at(T::Break) {
                // It ends the arm in C, but would end a loop here.
                let from = self.prev.span.end;
                self.bump();
                edits.push(self.edit(from, self.prev.span.end, ""));
                continue;
            }
            self.beside(Self::stmt);
            if self.pos == at {
                break;
            }
            end = self.prev.span.end;
            self.end_stmt();
        }
        edits.push(self.edit(end, end, " }"));
        edits.sort_by_key(|e| e.span.start);
        self.grouped(
            group,
            Diagnostic::error("syntax.arm", sign, message).fix_edits(
                FixStatus::Likely,
                "use braces",
                edits,
            ),
        );
        let span = mosaic_base::Span::new(self.file, start.min(end), end);
        let stmts = self.take_from(first);
        (Block { span, stmts }, false)
    }
}
