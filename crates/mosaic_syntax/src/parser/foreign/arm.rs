//! Match arms from other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::recover::is_closer;
use crate::ast::{ArgKind, Block, Expr, ExprKind, Match, Pattern, PatternKind, Stmt};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// The pattern of an arm that doesn't start with `case`, or `None` when this is no arm.
    #[cold]
    pub(in super::super) fn arm_without_case(&mut self, group: usize) -> Option<Pattern> {
        let span = self.tok.span;
        let any = self.at(T::Else) || (self.at(T::Ident) && self.word() == "default");
        if any && matches!(self.nth(1), T::FatArrow | T::Colon | T::Arrow | T::LBrace) {
            // `case else`
            let has_case = self.prev.kind == T::Case && self.same_line();
            let (word, better) = match has_case {
                true => ("case else", "_"),
                false => (self.word(), "case _"),
            };
            let message = format!("`{word}` is written `case _`");
            self.report(Diagnostic::error("syntax.arm", span, message).fix(
                FixStatus::Certain,
                "write `case _`",
                span,
                better,
            ));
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

    /// `when (a) { 1 -> … }`, from Kotlin, at the `{` after the call `when(a)`.
    #[cold]
    pub(in super::super) fn kotlin_when(&mut self, call: Expr) -> Expr {
        let start = call.span.start;
        let value = match call.kind {
            ExprKind::Call(call) => {
                self.keyword_mistake(call.callee.span, "match");
                let first = call.args.into_iter().flatten().next().map(|a| a.kind);
                match first {
                    Some(ArgKind::Value { value, .. }) => value,
                    _ => self.missing_expr(),
                }
            }
            _ => call,
        };
        let arms = self.deeper(Self::arms).unwrap_or_default();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Match(Box::new(Match { value, arms })),
        }
    }

    /// `case 1, 2`, from Swift, Kotlin and Go, at the first `,`.
    #[cold]
    pub(in super::super) fn patterns_with_commas(&mut self, first: Pattern) -> Pattern {
        let start = first.span.start;
        let group = self.pos;
        let mut all = vec![first];
        while self.at(T::Comma) {
            let comma = self.tok.span;
            self.bump();
            if !self.starts_pattern() {
                self.expected("a pattern after `,`");
                break;
            }
            self.grouped(
                group,
                Diagnostic::error(
                    "syntax.arm",
                    comma,
                    "patterns with the same arm are joined with `|`",
                )
                .fix(FixStatus::Certain, "write `|`", comma, " |"),
            );
            all.push(self.pattern());
        }
        Pattern {
            span: self.span_from(start),
            kind: PatternKind::Or(all),
        }
    }

    /// `case 1:` with nothing below it, from C, at the `:`: what comes below the next `case` is for this one, too.
    #[cold]
    pub(in super::super) fn cases_in_a_row(&mut self, first: Pattern) -> Pattern {
        let start = first.span.start;
        let group = self.pos;
        let mut all = vec![first];
        while self.at(T::Colon) {
            let next = self.nth(1);
            let is_other = next == T::Else || self.nth_word(1) == "default";
            if !(next == T::Case || is_other && self.nth(2) == T::Colon) {
                break;
            }
            let from = self.prev.span.end;
            let colon = self.tok.span;
            self.bump();
            let word = self.tok.span;
            let text = if is_other { " | _" } else { " |" };
            let edit = self.edit(from, word.end, text);
            // In Go nothing happens for such a case.
            self.grouped(
                group,
                Diagnostic::error(
                    "syntax.arm",
                    colon,
                    "patterns with the same arm are joined with `|`",
                )
                .fix_edits(FixStatus::Likely, "write `|`", vec![edit]),
            );
            self.bump();
            all.push(if is_other {
                Pattern {
                    span: word,
                    kind: PatternKind::Any,
                }
            } else if self.starts_pattern() {
                self.pattern()
            } else {
                self.expected("a pattern after `case`");
                self.missing_pattern()
            });
        }
        match all.len() {
            1 => all.remove(0),
            _ => Pattern {
                span: self.span_from(start),
                kind: PatternKind::Or(all),
            },
        }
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
                // The arrow belongs to another arm, and `b = 2` changes something.
                T::Case | T::Semi | T::Eq if depth == 0 => return false,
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
            let count = self.pool::<Stmt>().len();
            self.beside(Self::stmt);
            if self.pos == at {
                // A value that is missing stands behind the braces.
                self.pool::<Stmt>().truncate(count);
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
