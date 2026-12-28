//! Parts of lists as they are written in other languages: `xs[1:3]`, `xs[:3]`, `xs[..<3]`, `xs[1..]`, `xs[:-1]`.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use crate::ast::{Expr, ExprKind, UnaryOp};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// Whether a sign between brackets separates two ends that Mosaic writes in another way.
    pub(in super::super) fn at_foreign_slice(&self) -> bool {
        matches!(self.tok.kind, T::Colon | T::DotDot | T::DotDotLt)
    }

    /// `[a:b]`, `[:b]`, `[..<b]`, `[a:]` and `[:]`, at the sign.
    #[cold]
    #[inline(never)]
    pub(in super::super) fn foreign_slice(
        &mut self,
        list: Span,
        open: usize,
        first: Option<Expr>,
    ) -> Option<Expr> {
        let (sign, kind) = (self.tok.span, self.tok.kind);
        self.bump();
        let second = self.starts_operand().then(|| self.expr());
        if self.at(T::Colon) {
            // `xs[::2]`, `xs[a:b:c]`
            self.report(
                Diagnostic::error(
                    "syntax.range",
                    self.tok.span,
                    "a part of a list has two ends and no steps",
                )
                .note("`xs.chunks(2)` makes groups, and `xs.reversed()` goes backwards."),
            );
            self.bump();
            if self.starts_operand() {
                self.expr();
            }
            return Some(self.missing_expr());
        }
        if !self.at(T::RBracket) {
            self.expected("`]`");
            return Some(self.missing_expr());
        }
        let begin = self.tokens[open].span;
        let close = self.tok.span;
        let mut edits = Vec::new();
        let mut status = FixStatus::Certain;
        // `-1` counts from the end elsewhere.
        for end in [&first, &second].into_iter().flatten() {
            if let ExprKind::Unary(UnaryOp::Neg, distance) = &end.kind {
                let text = format!("{}.count - ", self.slice(list));
                edits.push(self.edit(end.span.start, distance.span.start, text));
                status = FixStatus::Likely;
            }
        }
        let (message, what) = match (&first, &second) {
            (None, None) => {
                edits.push(self.edit(begin.start, close.end, ""));
                (
                    "a list is a value, so nothing has to be written for a copy of all of it",
                    "remove the brackets",
                )
            }
            (None, Some(_)) => {
                if kind == T::DotDot {
                    // In Rust, `..b` ends before `b`.
                    status = FixStatus::Likely;
                }
                if kind == T::Colon {
                    edits.push(self.edit(sign.start, sign.end, "0..<"));
                } else {
                    edits.push(self.edit(sign.start, sign.start, "0"));
                }
                ("a range says where it begins", "begin at 0")
            }
            (Some(first), None) => {
                edits.push(self.edit(begin.start, begin.end, ".drop("));
                edits.push(self.edit(first.span.end, close.end, ")"));
                (
                    "a range has an end; `drop` gives everything from an item on",
                    "write `drop`",
                )
            }
            (Some(first), Some(second)) => {
                edits.push(self.edit(first.span.end, second.span.start, "..<"));
                ("a part of a list is written `xs[a..<b]`", "write `..<`")
            }
        };
        edits.sort_by_key(|edit| edit.span.start);
        self.report(
            Diagnostic::error("syntax.range", sign, message).fix_edits(status, what, edits),
        );
        let missing = self.missing_expr();
        Some(Expr {
            span: self.span_from(begin.end),
            kind: ExprKind::Range {
                exclusive: true,
                start: Box::new(first.unwrap_or_else(|| self.missing_expr())),
                end: Box::new(second.unwrap_or(missing)),
            },
        })
    }

    /// `xs[a..]`, at the bracket. Elsewhere, a range without an end is an unfinished expression.
    #[cold]
    #[inline(never)]
    pub(in super::super) fn range_without_end(&mut self, first: &Expr, operator: &str) -> Expr {
        let before = self.tokens[..self.pos]
            .iter()
            .rposition(|t| t.span.start == first.span.start);
        let open = before.and_then(|i| i.checked_sub(1)).filter(|&open| {
            let is_index = |last: T| {
                last.is_name()
                    || matches!(last, T::RParen | T::RBracket | T::SelfWord | T::Question)
            };
            open > 0
                && self.tokens[open].kind == T::LBracket
                && self.tokens[open - 1].span.end == self.tokens[open].span.start
                && is_index(self.tokens[open - 1].kind)
        });
        let Some(open) = open else {
            self.expected(&format!("an expression after `{operator}`"));
            return self.missing_expr();
        };
        let begin = self.tokens[open].span;
        let edits = vec![
            self.edit(begin.start, begin.end, ".drop("),
            self.edit(first.span.end, self.tok.span.end, ")"),
        ];
        self.report(
            Diagnostic::error(
                "syntax.range",
                self.prev.span,
                "a range has an end; `drop` gives everything from an item on",
            )
            .fix_edits(FixStatus::Certain, "write `drop`", edits),
        );
        self.missing_expr()
    }
}
