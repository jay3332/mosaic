//! Loops from other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::expr::{COMPARISON, RANGE};
use super::super::{Ctx, Parser};
use crate::ast::{Expr, ExprKind, Ident, Pattern, PatternKind, Stmt, StmtKind};
use crate::lexer::no_labels;
use crate::token::TokenKind as T;

/// How strongly names, calls and members hold together, beside [`crate::ast::BinaryOp::precedence`].
pub(super) const POSTFIX: u8 = 11;

impl Parser<'_> {
    /// `for (…) {`, at `(`. `None` when the parentheses are a tuple pattern.
    pub(in super::super) fn paren_for(&mut self, start: u32) -> Option<Stmt> {
        let open = self.pos;
        // The right form first, `for (a, (b, _)) in`: looking for the partner of a bracket needs a table of all.
        let mut i = open + 1;
        while self.tokens[i].kind.is_name()
            || matches!(
                self.tokens[i].kind,
                T::Comma | T::Underscore | T::LParen | T::RParen
            )
        {
            i += 1;
        }
        if self.tokens[i].kind == T::In && self.tokens[i - 1].kind == T::RParen {
            return None;
        }
        let close = self.pair(open)?;
        if self.tokens[close + 1].kind == T::In {
            return None;
        }
        let inside = &self.tokens[open + 1..close];
        if inside.iter().any(|t| t.kind == T::Semi) {
            return Some(self.c_for(start, open, close));
        }
        // `for (String s : names)`, from Java
        let words = inside.iter().take_while(|t| t.kind.is_word()).count();
        let is_java = words > 0 && inside.get(words).is_some_and(|t| t.kind == T::Colon);
        if !is_java
            && !inside
                .iter()
                .any(|t| t.kind == T::In || (t.kind == T::Ident && self.slice(t.span) == "of"))
        {
            return None;
        }
        let (first, last) = (self.tokens[open].span, self.tokens[close].span);
        let glued = self.prev.span.end == first.start;
        self.bump();
        let mut from = first.end;
        if is_java {
            from = self.nth_token(words - 1).span.start;
            for _ in 1..words {
                self.bump();
            }
        } else if matches!(self.tok.kind, T::Let | T::Var | T::Const) {
            from = self.nth_token(1).span.start;
            self.bump();
        }
        let mut edits = vec![self.edit(first.start, from, if glued { " " } else { "" })];
        let pattern = self.beside(Self::pattern);
        if self.at(T::Ident) && self.word() == "of" {
            edits.push(self.edit(self.tok.span.start, self.tok.span.end, "in"));
            self.bump();
        } else if is_java && self.at(T::Colon) {
            let glued = self.touching();
            let word = if glued { " in" } else { "in" };
            edits.push(self.edit(self.tok.span.start, self.tok.span.end, word));
            self.bump();
        } else {
            self.expect(T::In);
        }
        let mut iter = self.beside(|p| p.within(Ctx::PAREN, |p| p.expr_after("`in`")));
        if self.at(T::Ident) {
            iter = self.within(Ctx::PAREN, |p| p.words_of_ranges(iter));
        }
        edits.push(self.edit(last.start, last.end, ""));
        self.expect(T::RParen);
        self.report(
            Diagnostic::error(
                "syntax.for",
                first,
                "a loop is written `for x in xs { … }`, without parentheses",
            )
            .fix_edits(FixStatus::Certain, "write `for … in`", edits),
        );
        let body = self.beside(Self::block);
        Some(Stmt {
            span: self.span_from(start),
            kind: StmtKind::For {
                pattern,
                iter,
                key: None,
                body,
            },
        })
    }

    /// `for (let i = a; i < b; i++) {`
    #[cold]
    fn c_for(&mut self, start: u32, open: usize, close: usize) -> Stmt {
        let paren = self.tokens[open].span;
        let mut diagnostic = Diagnostic::error(
            "syntax.for",
            paren,
            "a counting loop is written `for i in a..<b { … }`",
        );
        self.bump();
        if matches!(self.tok.kind, T::Let | T::Var | T::Const)
            || (self.tok.kind.is_name() && self.nth(1).is_name())
        {
            self.bump();
        }
        let mut found = None;
        if self.tok.kind.is_name() && self.nth(1) == T::Eq {
            let name = self.ident();
            self.bump();
            let low = self.beside(|p| p.within(Ctx::PAREN, |p| p.binary(6)));
            if self.eat(T::Semi) && self.tok.kind.is_name() && self.word() == name.name.as_str() {
                self.bump();
                let exclusive = self.at(T::Lt);
                if exclusive || self.at(T::Le) {
                    self.bump();
                    let high = self.beside(|p| p.within(Ctx::PAREN, |p| p.binary(6)));
                    let step: String = self.tokens[self.pos..close]
                        .iter()
                        .map(|t| self.slice(t.span))
                        .collect();
                    let counts = step == format!(";{0}++", name.name)
                        || step == format!(";++{0}", name.name)
                        || step == format!(";{0}+=1", name.name);
                    if counts {
                        found = Some((name, low, exclusive, high));
                    }
                }
            }
        }
        // Whatever was read, go on after the closing parenthesis.
        while self.pos <= close {
            self.bump();
        }
        let missing = self.missing();
        let (pattern, iter) = match found {
            Some((name, low, exclusive, high)) => {
                let dots = if exclusive { "..<" } else { ".." };
                let text = format!(
                    "for {} in {}{dots}{}",
                    name.name,
                    self.slice(low.span),
                    self.slice(high.span)
                );
                let edit = self.edit(start, self.tokens[close].span.end, text.clone());
                diagnostic =
                    diagnostic.fix_edits(FixStatus::Certain, format!("write `{text}`"), vec![edit]);
                (
                    Pattern {
                        span: name.span,
                        kind: PatternKind::Name(name.name),
                    },
                    Expr {
                        span: low.span.to(high.span),
                        kind: ExprKind::Range {
                            exclusive,
                            start: Box::new(low),
                            end: Box::new(high),
                        },
                    },
                )
            }
            None => {
                let steps = &self.tokens[open..close];
                if steps
                    .iter()
                    .any(|t| matches!(t.kind, T::Minus | T::MinusEq))
                {
                    diagnostic = diagnostic.note(
                        "To count down, count up and use the distance from the end: `n - 1 - i`.",
                    );
                } else {
                    diagnostic = diagnostic.note("Other steps are written with `while`.");
                }
                (
                    Pattern {
                        span: missing,
                        kind: PatternKind::Error,
                    },
                    Expr {
                        span: missing,
                        kind: ExprKind::Error,
                    },
                )
            }
        };
        let from = self.pos;
        let known = self.diagnostics.len();
        self.report(diagnostic);
        let body = self.beside(Self::block);
        if let PatternKind::Name(name) = pattern.kind
            && self.is_changed(name.as_str(), from)
            && let Some(first) = self.diagnostics.get_mut(known)
        {
            // The loop there takes other steps than it says, and the one here can't.
            for fix in &mut first.fixes {
                fix.status = FixStatus::Likely;
            }
        }
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::For {
                pattern,
                iter,
                key: None,
                body,
            },
        }
    }

    /// Whether something between the token `from` and the current one assigns to a name.
    fn is_changed(&self, name: &str, from: usize) -> bool {
        self.tokens[from..=self.pos].windows(3).any(|w| {
            let is_assigned = matches!(
                w[1].kind,
                T::Eq | T::PlusEq | T::MinusEq | T::StarEq | T::SlashEq | T::PercentEq
            ) || matches!(w[1].kind, T::Plus | T::Minus)
                && w[2].kind == w[1].kind;
            is_assigned && self.slice(w[0].span) == name
        })
    }

    /// `for a, b in`, at `,`.
    #[cold]
    pub(in super::super) fn unparenthesized_pair(
        &mut self,
        first: Pattern,
        start: u32,
        form: &str,
    ) -> Pattern {
        let start = if first.span.is_empty() {
            first.span.start
        } else {
            start
        };
        let mut parts = vec![first];
        while self.eat(T::Comma) {
            if !self.starts_pattern() {
                break;
            }
            parts.push(self.beside(Self::pattern));
        }
        let end = self.prev.span.end;
        let edits = vec![self.edit(start, start, "("), self.edit(end, end, ")")];
        let span = mosaic_base::Span::new(self.file, start, end);
        self.report(
            Diagnostic::error(
                "syntax.pattern",
                span,
                format!("several names take parentheses: {form}"),
            )
            .fix_edits(FixStatus::Certain, "add parentheses", edits),
        );
        Pattern {
            span,
            kind: PatternKind::Tuple(parts),
        }
    }

    /// `for x of xs`, at `of`.
    #[cold]
    pub(in super::super) fn foreign_of(&mut self) {
        self.keyword_mistake(self.tok.span, "in");
        self.bump();
    }

    /// `rows: for …`, from Java, at the name.
    #[cold]
    pub(in super::super) fn loop_label(&mut self) {
        let span = self.tok.span;
        self.bump();
        self.bump();
        if !std::mem::replace(&mut self.recovery.labels, true) {
            self.report(no_labels(span));
        }
    }

    /// `break` or `continue`, at the word.
    pub(in super::super) fn leaves_loop(&mut self) {
        self.bump();
        if self.recovery.labels && self.at(T::Ident) && self.same_line() {
            self.bump();
        }
    }

    /// `a until b`, `a downTo b` and `a..b step c`, from Kotlin, at the word.
    #[cold]
    pub(in super::super) fn words_of_ranges(&mut self, mut range: Expr) -> Expr {
        while self.at(T::Ident) && self.same_line() {
            let word = self.tok.span;
            let is_down = self.word() == "downTo";
            if self.word() == "step" {
                self.bump();
                self.beside(|p| p.binary(RANGE + 1));
                let message = "a range takes every number, so it has no `step`";
                self.report(
                    Diagnostic::error("syntax.range", word, message)
                        .note("Every second number is `(0..<5).map(i => i * 2)`. Other steps are written with `while`."),
                );
                continue;
            }
            if !(is_down || self.word() == "until") {
                break;
            }
            self.bump();
            let last = self.beside(|p| p.binary(RANGE + 1));
            let [first, end] = [&range, &last].map(|e| self.operand(e, RANGE + 1));
            let (text, message) = match is_down {
                true => (
                    format!("({end}..{first}).reversed()"),
                    "a range that counts down is `(a..b).reversed()`",
                ),
                false => (
                    format!("{first}..<{end}"),
                    "a range is written `a..<b`, or `a..b` when it includes `b`",
                ),
            };
            let span = range.span.to(last.span);
            let title = format!("write `{text}`");
            self.report(Diagnostic::error("syntax.range", span, message).fix(
                FixStatus::Certain,
                title,
                span,
                text,
            ));
            range = Expr {
                span,
                kind: ExprKind::Range {
                    exclusive: !is_down,
                    start: Box::new(range),
                    end: Box::new(last),
                },
            };
        }
        range
    }

    /// How a value is written beside an operator: in parentheses if what is in it binds less than `least`.
    pub(super) fn operand(&self, expr: &Expr, least: u8) -> String {
        let text = self.slice(expr.span);
        let strength = match &expr.kind {
            ExprKind::Binary(op, ..) => op.precedence(),
            ExprKind::Is(..) => COMPARISON,
            ExprKind::Range { .. } => RANGE,
            ExprKind::Unary(..) | ExprKind::Await(_) | ExprKind::Spawn(_) => POSTFIX - 1,
            ExprKind::Raw(_)
            | ExprKind::Lambda(_)
            | ExprKind::If(_)
            | ExprKind::Match(_)
            | ExprKind::Quantifier(_)
            | ExprKind::Render(_) => 0,
            _ => POSTFIX,
        };
        match strength < least {
            true => format!("({text})"),
            false => text.into(),
        }
    }

    /// `range(n)` and `enumerate(xs)` after `in`, from Python.
    pub(in super::super) fn foreign_range(&mut self, iter: Expr) -> Expr {
        if self.at(T::Ident) {
            return self.head(|p| p.words_of_ranges(iter));
        }
        let ExprKind::Call(call) = &iter.kind else {
            return iter;
        };
        let ExprKind::Name(name) = call.callee.kind else {
            return iter;
        };
        let (Some(args), None) = (&call.args, &call.children) else {
            return iter;
        };
        let values: Vec<&Expr> = args
            .iter()
            .filter_map(|a| match &a.kind {
                crate::ast::ArgKind::Value {
                    name: None,
                    mode: crate::ast::ArgMode::Plain,
                    value,
                } => Some(value),
                _ => None,
            })
            .collect();
        if values.len() != args.len() {
            return iter;
        }
        if !matches!(name.as_str(), "range" | "enumerate") || self.is_own(name.as_str()) {
            return iter;
        }
        let (text, message, kind) = match (name.as_str(), values.as_slice()) {
            ("range", [_] | [_, _]) => {
                let zero = Expr {
                    span: call.callee.span.at_start(),
                    kind: ExprKind::Number(crate::ast::Number {
                        value: crate::ast::NumberValue::Int(0),
                        unit: None,
                    }),
                };
                let (low, high) = match values.as_slice() {
                    [low, high] => ((*low).clone(), (*high).clone()),
                    _ => (zero, values[0].clone()),
                };
                let low_text = if values.len() == 2 {
                    self.operand(&low, RANGE + 1)
                } else {
                    "0".into()
                };
                (
                    format!("{low_text}..<{}", self.operand(&high, RANGE + 1)),
                    "a range is written `a..<b`, or `a..b` when it includes `b`",
                    ExprKind::Range {
                        exclusive: true,
                        start: Box::new(low),
                        end: Box::new(high),
                    },
                )
            }
            ("enumerate", [list]) => {
                let list = (*list).clone();
                (
                    format!("{}.enumerated()", self.operand(&list, POSTFIX)),
                    "items with their positions are `xs.enumerated()`",
                    ExprKind::Call(Box::new(crate::ast::Call {
                        callee: Expr {
                            span: list.span,
                            kind: ExprKind::Member {
                                name: Ident {
                                    name: "enumerated".into(),
                                    span: list.span.at_end(),
                                },
                                object: Box::new(list),
                                optional: false,
                            },
                        },
                        type_args: Vec::new(),
                        args: Some(Vec::new()),
                        args_span: None,
                        children: None,
                    })),
                )
            }
            _ => return iter,
        };
        let span = iter.span;
        self.report(Diagnostic::error("syntax.range", span, message).fix(
            FixStatus::Certain,
            format!("write `{text}`"),
            span,
            text.clone(),
        ));
        Expr { span, kind }
    }
}
