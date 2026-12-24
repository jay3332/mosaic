//! Patterns.

use mosaic_base::{Diagnostic, FixStatus, Symbol};

use super::Parser;
use crate::ast::{Expr, ExprKind, Path, Pattern, PatternKind, StrPart, UnaryOp};
use crate::lexer::{color_value, number_value};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// A pattern with alternatives.
    pub(super) fn pattern(&mut self) -> Pattern {
        match self.deeper(Self::pattern_here) {
            Some(pattern) => pattern,
            None => self.missing_pattern(),
        }
    }

    pub(super) fn missing_pattern(&self) -> Pattern {
        Pattern {
            span: self.missing(),
            kind: PatternKind::Error,
        }
    }

    pub(super) fn starts_pattern(&self) -> bool {
        self.tok.kind.is_name()
            || matches!(
                self.tok.kind,
                T::Underscore
                    | T::Dot
                    | T::Number
                    | T::Minus
                    | T::Str
                    | T::StrStart
                    | T::Char
                    | T::Color
                    | T::True
                    | T::False
                    | T::None
                    | T::LParen
                    | T::Let
                    | T::Var
                    | T::LBracket
            )
    }

    fn pattern_here(&mut self) -> Pattern {
        let first = self.beside(Self::single_pattern);
        if !self.at(T::Pipe) {
            return first;
        }
        let start = first.span.start;
        let mut all = vec![first];
        while self.eat(T::Pipe) {
            let next = self.beside(Self::single_pattern);
            all.push(next);
        }
        Pattern {
            span: self.span_from(start),
            kind: PatternKind::Or(all),
        }
    }

    fn single_pattern(&mut self) -> Pattern {
        let start = self.tok.span.start;
        let kind = match self.tok.kind {
            T::Underscore => {
                self.bump();
                PatternKind::Any
            }
            T::Dot => {
                self.bump();
                let name = self.member_name();
                let args = self.pattern_args();
                PatternKind::Case {
                    path: None,
                    name,
                    args,
                }
            }
            T::LParen => return self.tuple_pattern(),
            T::Number | T::Minus => return self.number_pattern(),
            T::Str | T::StrStart | T::Char | T::Color | T::True | T::False | T::None => {
                return self.literal_pattern();
            }
            T::Let | T::Var => return self.let_in_pattern(),
            T::LBracket => return self.list_pattern(),
            kind if kind.is_name() => return self.name_pattern(),
            _ => {
                self.expected("a pattern");
                return self.missing_pattern();
            }
        };
        Pattern {
            span: self.span_from(start),
            kind,
        }
    }

    /// `(p, q)` after a case name.
    fn pattern_args(&mut self) -> Option<Vec<Pattern>> {
        if !(self.at(T::LParen) && self.same_line()) {
            return None;
        }
        Some(self.list("a pattern", |p| {
            if p.nth(1) == T::Colon && p.tok.kind.is_word() {
                p.labeled_pattern();
            }
            p.starts_pattern().then(|| p.pattern())
        }))
    }

    /// `name:` before a payload pattern.
    #[cold]
    fn labeled_pattern(&mut self) {
        let label = self.tok.span;
        self.bump();
        self.bump();
        let end = self.tok.span.start.max(self.prev.span.end);
        let edit = self.edit(label.start, end, "");
        self.report(
            Diagnostic::error(
                "syntax.pattern",
                label.to(self.prev.span),
                "the parts of a case are matched in order, without their names",
            )
            .fix_edits(FixStatus::Certain, "remove the name", vec![edit]),
        );
    }

    fn tuple_pattern(&mut self) -> Pattern {
        let start = self.tok.span.start;
        let mut parts = self.list("a pattern", |p| p.starts_pattern().then(|| p.pattern()));
        if parts.len() == 1 {
            return parts.remove(0);
        }
        let span = self.span_from(start);
        if parts.is_empty() {
            self.structural(|_| {
                Diagnostic::error("syntax.pattern", span, "a tuple pattern needs parts")
            });
            return Pattern {
                span,
                kind: PatternKind::Error,
            };
        }
        Pattern {
            span,
            kind: PatternKind::Tuple(parts),
        }
    }

    fn name_pattern(&mut self) -> Pattern {
        let start = self.tok.span.start;
        if self.at(T::Ident) {
            match self.word() {
                "None" | "nil" | "null" | "undefined" if self.nth(1) != T::Dot => {
                    self.foreign_none();
                    return Pattern {
                        span: self.span_from(start),
                        kind: PatternKind::Literal(Box::new(Expr {
                            span: self.span_from(start),
                            kind: ExprKind::None,
                        })),
                    };
                }
                "Some" if self.nth(1) == T::LParen => return self.some_pattern(),
                _ => {}
            }
        }
        let mut parts = vec![self.ident()];
        while self.at(T::Dot) {
            self.bump();
            parts.push(self.member_name());
        }
        let args = self.pattern_args();
        let span = self.span_from(start);
        let kind = match parts.pop() {
            Some(name) if parts.is_empty() && args.is_none() => PatternKind::Name(name.name),
            Some(name) => PatternKind::Case {
                path: (!parts.is_empty()).then_some(Path { parts }),
                name,
                args,
            },
            None => PatternKind::Error,
        };
        Pattern { span, kind }
    }

    /// `Some(x)`, from Rust: the same as `x` where an optional is unwrapped.
    #[cold]
    fn some_pattern(&mut self) -> Pattern {
        let name = self.tok.span;
        self.bump();
        let open = self.tok.span;
        let mut inner = self
            .list("a pattern", |p| p.starts_pattern().then(|| p.pattern()))
            .into_iter();
        let close = self.prev.span;
        let edits = vec![
            self.edit(name.start, open.end, ""),
            self.edit(close.start, close.end, ""),
        ];
        self.report(
            Diagnostic::error(
                "syntax.none",
                name,
                "an optional holds its value directly, without `Some`",
            )
            .fix_edits(FixStatus::Certain, "remove `Some`", edits),
        );
        inner.next().unwrap_or_else(|| self.missing_pattern())
    }

    /// `.ready(let x)`, from Swift.
    #[cold]
    fn let_in_pattern(&mut self) -> Pattern {
        let word = self.tok.span;
        self.bump();
        let end = self.tok.span.start.max(word.end);
        let edit = self.edit(word.start, end, "");
        self.report(
            Diagnostic::error(
                "syntax.pattern",
                word,
                "names in a pattern bind without `let`",
            )
            .fix_edits(FixStatus::Certain, "remove `let`", vec![edit]),
        );
        self.single_pattern_after_let()
    }

    fn single_pattern_after_let(&mut self) -> Pattern {
        if self.starts_pattern() && !matches!(self.tok.kind, T::Let | T::Var) {
            self.single_pattern()
        } else {
            self.expected("a pattern");
            self.missing_pattern()
        }
    }

    /// `[a, b]`, from JavaScript.
    #[cold]
    fn list_pattern(&mut self) -> Pattern {
        let start = self.tok.span;
        let parts = self.list("a pattern", |p| p.starts_pattern().then(|| p.pattern()));
        let end = self.prev.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.pattern",
            start.to(end),
            "a list can't be taken apart by a pattern; tuples are written with parentheses",
        );
        if parts.len() > 1 && end.len() == 1 {
            diagnostic = diagnostic.fix_edits(
                FixStatus::Likely,
                "use parentheses",
                vec![
                    self.edit(start.start, start.end, "("),
                    self.edit(end.start, end.end, ")"),
                ],
            );
        }
        self.report(diagnostic);
        Pattern {
            span: self.span_from(start.start),
            kind: if parts.len() > 1 {
                PatternKind::Tuple(parts)
            } else {
                PatternKind::Error
            },
        }
    }

    /// `5`, `-5`, `1..5`
    fn number_pattern(&mut self) -> Pattern {
        let first = self.signed_number();
        let exclusive = match self.tok.kind {
            T::DotDot => false,
            T::DotDotLt => true,
            _ => {
                return Pattern {
                    span: first.span,
                    kind: PatternKind::Literal(Box::new(first)),
                };
            }
        };
        self.bump();
        let end = if matches!(self.tok.kind, T::Number | T::Minus) {
            self.signed_number()
        } else {
            self.expected("the end of the range");
            self.missing_expr()
        };
        Pattern {
            span: self.span_from(first.span.start),
            kind: PatternKind::Range {
                exclusive,
                start: Box::new(first),
                end: Box::new(end),
            },
        }
    }

    fn signed_number(&mut self) -> Expr {
        let start = self.tok.span.start;
        let negative = self.eat(T::Minus);
        if !self.at(T::Number) {
            self.expected("a number");
            return self.missing_expr();
        }
        let number = Expr {
            span: self.tok.span,
            kind: ExprKind::Number(number_value(self.word())),
        };
        self.bump();
        if !negative {
            return number;
        }
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Unary(UnaryOp::Neg, Box::new(number)),
        }
    }

    fn literal_pattern(&mut self) -> Pattern {
        let start = self.tok.span;
        let kind = match self.tok.kind {
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::None => ExprKind::None,
            T::Color => ExprKind::Color(color_value(self.word())),
            T::Char => ExprKind::Char(self.char_value()),
            _ => {
                let string = self.string();
                let interpolated = matches!(&string.kind, ExprKind::Str(parts)
                    if parts.iter().any(|p| matches!(p, StrPart::Expr(_))));
                if interpolated {
                    self.report(Diagnostic::error(
                        "syntax.pattern",
                        string.span,
                        "a string in a pattern can't have values in it; compare in a guard: `case s if s == …`",
                    ));
                }
                return self.char_range(Pattern {
                    span: string.span,
                    kind: PatternKind::Literal(Box::new(string)),
                });
            }
        };
        self.bump();
        self.char_range(Pattern {
            span: start,
            kind: PatternKind::Literal(Box::new(Expr { span: start, kind })),
        })
    }

    /// `'a'..'z'`
    fn char_range(&mut self, first: Pattern) -> Pattern {
        let exclusive = match self.tok.kind {
            T::DotDot => false,
            T::DotDotLt => true,
            _ => return first,
        };
        let PatternKind::Literal(low) = first.kind else {
            return first;
        };
        self.bump();
        let high = if self.at(T::Char) {
            let span = self.tok.span;
            let value = self.char_value();
            self.bump();
            Expr {
                span,
                kind: ExprKind::Char(value),
            }
        } else {
            self.expected("the end of the range");
            self.missing_expr()
        };
        Pattern {
            span: self.span_from(first.span.start),
            kind: PatternKind::Range {
                exclusive,
                start: low,
                end: Box::new(high),
            },
        }
    }

    /// The name bound by a pattern that is only a name.
    pub(super) fn bound_name(pattern: &Pattern) -> Option<Symbol> {
        match pattern.kind {
            PatternKind::Name(name) => Some(name),
            _ => None,
        }
    }
}
