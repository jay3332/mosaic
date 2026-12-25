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
            T::Minus => return self.value_pattern(),
            kind if is_literal(kind) => return self.value_pattern(),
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
        let open = self.pos;
        Some(self.list("a pattern", |p| {
            if p.nothing_inside(open) {
                return None;
            }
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
            // The part with this name may be another one.
            .fix_edits(FixStatus::Likely, "remove the name", vec![edit]),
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
        // `null` and the like can be cases of an enum, which the checker knows.
        if self.at(T::Ident) && self.word() == "Some" && self.nth(1) == T::LParen {
            return self.some_pattern();
        }
        let mut parts = vec![self.ident()];
        while self.at(T::Dot) || self.at_double_colon() && self.double_colon() {
            if !self.eat(T::Dot) {
                break;
            }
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
        let last = self.pair(self.pos);
        let mut inner = self
            .list("a pattern", |p| p.starts_pattern().then(|| p.pattern()))
            .into_iter();
        let close = self.prev.span;
        let edits = if inner.len() != 1 {
            Vec::new()
        } else if last.is_some_and(|last| self.tokens[last].span == close) {
            vec![
                self.edit(name.start, open.end, ""),
                self.edit(close.start, close.end, ""),
            ]
        } else {
            vec![self.edit(name.start, name.end, "")]
        };
        self.without_some(name, edits);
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

    /// `[a, b]`: a tuple in JavaScript, and a list in many languages.
    #[cold]
    fn list_pattern(&mut self) -> Pattern {
        let start = self.tok.span;
        // A `let` or `for` takes a pair apart. What is tested is a list.
        let before = self.pos.checked_sub(2).map(|i| self.tokens[i].kind);
        let is_tested = match self.prev.kind {
            T::Case | T::Pipe | T::Is => true,
            T::Let => matches!(before, Some(T::If | T::While | T::Comma)),
            _ => false,
        };
        let known = self.diagnostics.len();
        let mut rest = None;
        let mut count = 0;
        let parts = self.list("a pattern", |p| {
            // The lexer has said something about `...` and left it out.
            let is_rest = p.eat(T::DotDot)
                || p.text[..p.tok.span.start as usize]
                    .trim_end()
                    .ends_with("...");
            if is_rest {
                rest.get_or_insert(count);
                if !p.starts_pattern() {
                    return Some(p.missing_pattern());
                }
            }
            count += 1;
            p.starts_pattern().then(|| p.pattern())
        });
        let end = self.prev.span;
        let span = start.to(end);
        let mut diagnostic = Diagnostic::error(
            "syntax.pattern",
            span,
            "a list can't be taken apart by a pattern",
        );
        if is_tested || rest.is_some() {
            let shown = self.items_by_get(&parts, rest);
            // What is written in it has no other form that would help.
            self.drop_lexed(span.start, span.end, Some("syntax.spread"));
            self.drop_since(known, |d| {
                d.span.start >= span.start && d.span.end <= span.end
            });
            diagnostic = diagnostic.note(shown);
        } else {
            diagnostic = diagnostic
                .note("A tuple is written with parentheses. An item of a list is `items.get(0)`, which is `none` if there is no such place.");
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

    /// How a program asks for what a pattern of a list says. `rest` is the number of parts before `..`.
    fn items_by_get(&self, parts: &[Pattern], rest: Option<usize>) -> String {
        let mut conditions = Vec::new();
        match (parts.len(), rest) {
            (0, _) => return "An empty list is `items.is_empty`.".into(),
            (count, None) => conditions.push(format!("items.count == {count}")),
            _ => {}
        }
        let mut is_whole = true;
        for (i, part) in parts.iter().enumerate().take(rest.unwrap_or(parts.len())) {
            match &part.kind {
                PatternKind::Any => {}
                PatternKind::Name(name) => {
                    conditions.push(format!("let {name} = items.get({i})"));
                }
                PatternKind::Literal(_) if part.span.len() < 20 => {
                    conditions.push(format!("items.get({i}) == {}", self.slice(part.span)));
                }
                _ => is_whole = false,
            }
        }
        if !is_whole || conditions.is_empty() || conditions.len() > 4 {
            conditions = vec!["let first = items.get(0)".into()];
        }
        let mut note = format!(
            "`get` gives an item, or `none` if there is no such place: `if {} {{ … }}`.",
            conditions.join(", ")
        );
        if let Some(rest) = rest {
            note.push_str(&format!(" The others are `items.drop({rest})`."));
        }
        note
    }

    /// `5`, `-5`, `"a"`, `1..5` or `'a'..'z'`
    fn value_pattern(&mut self) -> Pattern {
        let first = self.pattern_value();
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
        let end = if self.at(T::Minus) || is_literal(self.tok.kind) {
            self.pattern_value()
        } else if self.tok.kind.is_name() && self.same_line() {
            self.computed_end()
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

    /// `limit` in `0..limit`.
    #[cold]
    fn computed_end(&mut self) -> Expr {
        let ctx = super::Ctx {
            head: true,
            guard: true,
            ..super::Ctx::BLOCK
        };
        let start = self.tok.span.start;
        self.beside(|p| p.within(ctx, |p| p.binary(super::expr::RANGE + 1)));
        self.report(
            Diagnostic::error(
                "syntax.pattern",
                self.span_from(start),
                "both ends of a range in a pattern are written as numbers or characters",
            )
            .note("A guard can compare with any value: `case x if x in 0..limit`."),
        );
        self.missing_expr()
    }

    /// `> 5` in `case > 5`, from Swift and C#, which stands for any pattern.
    #[cold]
    pub(super) fn comparing_pattern(&mut self) -> Pattern {
        let sign = self.tok.span;
        let ctx = super::Ctx {
            head: true,
            guard: true,
            ..super::Ctx::BLOCK
        };
        self.bump();
        self.beside(|p| p.within(ctx, |p| p.binary(super::expr::RANGE)));
        let text = self.slice(self.span_from(sign.start));
        let better = format!("x if x {text}");
        self.report(
            Diagnostic::error(
                "syntax.pattern",
                sign,
                "a pattern doesn't compare; a guard behind it does",
            )
            .fix(
                FixStatus::Likely,
                format!("write `case {better}`"),
                sign.at_start(),
                "x if x ",
            ),
        );
        self.missing_pattern()
    }

    /// A literal or a negative number.
    fn pattern_value(&mut self) -> Expr {
        let span = self.tok.span;
        let kind = match self.tok.kind {
            T::Minus => {
                self.bump();
                if !self.at(T::Number) {
                    self.expected("a number");
                    return self.missing_expr();
                }
                let number = self.pattern_value();
                return Expr {
                    span: span.to(number.span),
                    kind: ExprKind::Unary(UnaryOp::Neg, Box::new(number)),
                };
            }
            T::Str | T::StrStart => {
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
                return string;
            }
            T::Number => ExprKind::Number(number_value(self.word())),
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::Color => ExprKind::Color(color_value(self.word())),
            T::Char => ExprKind::Char(self.char_value()),
            _ => ExprKind::None,
        };
        self.bump();
        Expr { span, kind }
    }

    /// The name bound by a pattern that is only a name.
    pub(super) fn bound_name(pattern: &Pattern) -> Option<Symbol> {
        match pattern.kind {
            PatternKind::Name(name) => Some(name),
            _ => None,
        }
    }
}

fn is_literal(kind: T) -> bool {
    matches!(
        kind,
        T::Number | T::Str | T::StrStart | T::Char | T::Color | T::True | T::False | T::None
    )
}
