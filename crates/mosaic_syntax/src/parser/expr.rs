//! Expressions with operators.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::{MAX_DEPTH, Parser};
use crate::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::token::TokenKind as T;

/// An operator between two operands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Op {
    Binary(BinaryOp),
    Range { exclusive: bool },
    Is,
}

pub(super) const COMPARISON: u8 = 4;
pub(super) const RANGE: u8 = 5;

impl Parser<'_> {
    /// An expression one level deeper than the current one.
    pub(super) fn expr(&mut self) -> Expr {
        match self.deeper(Self::expr_here) {
            Some(expr) => expr,
            None => self.missing_expr(),
        }
    }

    /// An expression after `after`, or an error when nothing there can be one.
    pub(super) fn expr_after(&mut self, after: &str) -> Expr {
        if self.starts_operand() && !self.next_line_declares() {
            return self.expr();
        }
        self.expected(&format!("an expression after {after}"));
        self.missing_expr()
    }

    /// True at the start of a line such as `b = 1`, `b: int` or `property b: int`, which is no value for what the line
    /// before it lacks.
    #[inline]
    fn next_line_declares(&self) -> bool {
        self.tok.newline_before && self.tok.kind.is_name() && self.at_declaration()
    }

    #[cold]
    fn at_declaration(&self) -> bool {
        let next = self.nth_token(1);
        if next.newline_before {
            return false;
        }
        match self.tok.kind {
            _ if matches!(next.kind, T::Eq | T::Colon) => true,
            // Words that stand before a value.
            T::Ident | T::Raw | T::Bind | T::Render | T::Forall | T::Exists | T::SelfWord => false,
            T::Test => matches!(next.kind, T::Str | T::StrStart),
            // `if` and in the next line `app {`
            T::App if next.kind == T::LBrace => !self.ctx.head,
            // `state key a` is a list called `state`, and a key.
            _ => {
                next.kind.is_name()
                    && !matches!(next.kind, T::Key | T::Where | T::With | T::At | T::As)
            }
        }
    }

    /// An expression at the current level.
    pub(super) fn expr_here(&mut self) -> Expr {
        match self.tok.kind {
            T::LParen if self.at_lambda() => return self.lambda(false),
            T::Async => return self.async_lambda(),
            T::Underscore if self.nth(1) == T::FatArrow => return self.lambda(false),
            T::Forall | T::Exists
                if !self.nth_token(1).newline_before
                    && (matches!(self.nth(1), T::Ident | T::Underscore)
                        || self.at_pair_of_names()
                        // `for x in exists key x.id { … }` and `computed a = exists computed b = 1`: something
                        // called `exists`.
                        || self.nth(1).is_name() && matches!(self.nth(2), T::In | T::Comma)) =>
            {
                return self.quantifier();
            }
            kind if kind.is_name() && self.nth(1) == T::FatArrow && !self.ctx.guard => {
                return self.lambda(false);
            }
            _ => {}
        }
        let expr = self.binary(0);
        match self.tok.kind {
            T::Question if self.at_ternary() => self.ternary(expr),
            T::FatArrow | T::Arrow if !self.ctx.guard && self.same_line() => self.odd_lambda(expr),
            _ => expr,
        }
    }

    /// True for tokens that can start an operand.
    #[inline]
    pub(super) fn starts_operand(&self) -> bool {
        match self.tok.kind {
            T::LBrace => !self.ctx.head,
            T::Func => self.nth(1) == T::LParen,
            kind => starts_operand(kind),
        }
    }

    // Lambdas.

    /// Consumes the `}` of a brace opened at `open`, skipping what doesn't belong before it.
    pub(super) fn close_brace(&mut self, open: usize) {
        if self.eat(T::RBrace) {
            return;
        }
        if self.pair(open).is_none_or(|close| close < self.pos) {
            return self.unclosed(open);
        }
        self.expected("`}`");
        while !super::recover::is_closer(self.tok.kind) {
            self.skip_one();
        }
        self.hush();
        self.eat(T::RBrace);
    }

    // Operators.

    /// The operator at the current token with its strength and number of tokens.
    #[inline]
    pub(super) fn operator(&self) -> Option<(Op, u8, usize)> {
        let binary = |op: BinaryOp| Some((Op::Binary(op), op.precedence(), 1));
        match self.tok.kind {
            T::QuestionQuestion => binary(BinaryOp::Coalesce),
            // In Kotlin it binds tighter than comparisons, which `??` doesn't.
            T::Question if self.at_elvis() => Some((Op::Binary(BinaryOp::Coalesce), RANGE, 2)),
            T::PipePipe => binary(BinaryOp::Or),
            T::AmpAmp => binary(BinaryOp::And),
            T::EqEq => binary(BinaryOp::Eq),
            T::NotEq => binary(BinaryOp::Ne),
            // A tag on its own line or behind another one, whose `>` ends no other value.
            T::Lt if (self.tok.newline_before || self.prev.kind == T::Gt) && self.at_jsx() => None,
            // `a <> b`, but not `List<>()`
            T::Lt
                if self.second_touches(T::Gt) && (!self.touching() || self.nth(2) != T::LParen) =>
            {
                Some((Op::Binary(BinaryOp::Ne), COMPARISON, 2))
            }
            T::Lt => binary(BinaryOp::Lt),
            // `x >>>= 2`, from Java, belongs to the statement.
            T::Gt if self.second_touches(T::Gt) && self.third_touches(T::Ge) => None,
            T::Gt if self.second_touches(T::Gt) => {
                Some((Op::Binary(BinaryOp::Shr), BinaryOp::Shr.precedence(), 2))
            }
            T::Gt => binary(BinaryOp::Gt),
            T::Le => binary(BinaryOp::Le),
            T::Ge => binary(BinaryOp::Ge),
            T::In => binary(BinaryOp::In),
            T::Is => Some((Op::Is, COMPARISON, 1)),
            T::DotDot => Some((Op::Range { exclusive: false }, RANGE, 1)),
            T::DotDotLt => Some((Op::Range { exclusive: true }, RANGE, 1)),
            T::Pipe => binary(BinaryOp::BitOr),
            T::Caret => binary(BinaryOp::BitXor),
            T::Amp => binary(BinaryOp::BitAnd),
            T::Shl => binary(BinaryOp::Shl),
            // `++x` on a line of its own, from C, doesn't go on with the line before.
            T::Plus
                if self.tok.newline_before
                    && self.second_touches(T::Plus)
                    && self.nth_token(2).span.start == self.nth_token(1).span.end =>
            {
                None
            }
            T::Plus => binary(BinaryOp::Add),
            T::Minus if self.tok.newline_before && !self.ctx.free => None,
            T::Minus => binary(BinaryOp::Sub),
            T::Star => binary(BinaryOp::Mul),
            T::Slash => binary(BinaryOp::Div),
            T::Percent => binary(BinaryOp::Rem),
            // `a !in b` and `a !is b`, from Kotlin
            T::Not if self.same_line() && self.second_touches(T::In) => binary(BinaryOp::In),
            T::Not if self.same_line() && self.second_touches(T::Is) => {
                Some((Op::Is, COMPARISON, 1))
            }
            T::Ident if self.same_line() => match self.word() {
                // `a = 1  and = 2` are two tokens of a theme.
                "and" | "or" if matches!(self.nth(1), T::Eq | T::Colon) => None,
                "and" => binary(BinaryOp::And),
                "or" => binary(BinaryOp::Or),
                "not" if self.nth(1) == T::In => binary(BinaryOp::In),
                _ => None,
            },
            _ => None,
        }
    }

    /// True when the next token is `kind` and touches the current one.
    pub(super) fn second_touches(&self, kind: T) -> bool {
        let next = self.nth_token(1);
        next.kind == kind && next.span.start == self.tok.span.end
    }

    /// True when the next but one is `kind` and touches the next one.
    pub(super) fn third_touches(&self, kind: T) -> bool {
        let third = self.nth_token(2);
        third.kind == kind && third.span.start == self.nth_token(1).span.end
    }

    /// Operators at least as strong as `least`.
    pub(super) fn binary(&mut self, least: u8) -> Expr {
        let outer = std::mem::replace(&mut self.height, 0);
        let first = self.pos;
        let mut left = self.unary();
        // The comparison or range already in `left`, which doesn't chain.
        let mut last = 0;
        loop {
            let Some((op, strength, len)) = self.operator() else {
                // In Python all of `a + b` is the value in `a + b if c else d`.
                if (matches!(self.tok.kind, T::Ident | T::As) || self.at(T::If) && least == 0)
                    && self.same_line()
                    && self.foreign_suffix(&mut left)
                {
                    continue;
                }
                break;
            };
            if strength < least || self.odd_operator() {
                break;
            }
            if self.at(T::AmpAmp) && self.nth(1) == T::Let && self.ctx.head {
                self.and_let();
                break;
            }
            if left.span.is_empty() {
                // Nothing in front of the operator.
                left.span = self.tok.span.at_start();
            }
            let mut negated = None;
            if self.at(T::Not) || self.at(T::Ident) && self.word() == "not" {
                negated = Some(self.tok.span);
                self.bump();
            }
            if self.at(T::Lt) && len == 2 {
                self.sign_of_unequal();
            }
            if self.at(T::Gt) && len == 2 && self.third_touches(T::Gt) {
                self.shift_without_sign(">>");
            }
            if self.at(T::Ident) {
                self.word_operator(op);
            }
            let elvis = self.at(T::Question).then(|| self.elvis());
            if elvis.is_some() {
                last = 0;
            } else if last == strength && matches!(strength, COMPARISON | RANGE) {
                self.chained(first, &left, op);
            } else if last == COMPARISON && strength > last && matches!(left.kind, ExprKind::Is(..))
            {
                // `x is .a + 1`: the operator binds tighter, but a pattern takes no operators.
                self.computed_pattern();
            }
            if elvis.is_none() {
                last = strength;
            }
            for _ in 0..len {
                self.bump();
            }
            let start = left.span.start;
            let kind = match op {
                Op::Is => {
                    if self.at(T::Ident) && self.word() == "not" && !self.at_case_not() {
                        negated = Some(self.tok.span);
                        self.bump();
                    }
                    let pattern = if self.starts_pattern() {
                        self.beside(Self::pattern)
                    } else {
                        self.expected("a pattern after `is`");
                        self.missing_pattern()
                    };
                    if !self.wrap() {
                        continue;
                    }
                    ExprKind::Is(Box::new(left), pattern)
                }
                Op::Binary(BinaryOp::Coalesce)
                    if matches!(self.tok.kind, T::Return | T::Break | T::Continue) =>
                {
                    left = self.leaves_instead(left);
                    continue;
                }
                Op::Binary(op) => {
                    let right = self.right_operand(strength, op.text());
                    if let Some(at) = elvis {
                        self.around_elvis(at, least, left.span.to(right.span));
                    }
                    if !self.wrap() {
                        continue;
                    }
                    ExprKind::Binary(op, Box::new(left), Box::new(right))
                }
                Op::Range { exclusive } => {
                    let sign = if exclusive { "..<" } else { ".." };
                    let right = if self.at(T::RBracket) {
                        self.range_without_end(&left, sign)
                    } else {
                        self.right_operand(strength, sign)
                    };
                    if !self.wrap() {
                        continue;
                    }
                    ExprKind::Range {
                        exclusive,
                        start: Box::new(left),
                        end: Box::new(right),
                    }
                }
            };
            left = Expr {
                span: self.span_from(start),
                kind,
            };
            if let Some(word) = negated {
                left = self.word_not_between(word, left);
            }
        }
        self.height = outer.max(self.height);
        left
    }

    /// `a && let b = c` in a condition, from Rust, at `&&`, which becomes a comma.
    #[cold]
    fn and_let(&mut self) {
        let sign = self.tok.span;
        let end = self.prev.span.end;
        let between = &self.text[end as usize..sign.start as usize];
        // At the start of a line, the comma goes to the end of the one before.
        let edits = if between.trim_matches(' ').is_empty() {
            vec![self.edit(end, sign.end, ",")]
        } else {
            let next = self.nth_token(1).span.start;
            vec![self.edit(end, end, ","), self.edit(sign.start, next, "")]
        };
        self.report(
            Diagnostic::error(
                "syntax.operator",
                sign,
                "a comma joins conditions when one of them is a `let`",
            )
            .fix_edits(FixStatus::Certain, "write a comma", edits),
        );
        self.tok.kind = T::Comma;
    }

    /// `x is .a + 1`, at the `+`.
    #[cold]
    fn computed_pattern(&mut self) {
        self.structural(|p| {
            Diagnostic::error(
                "syntax.pattern",
                p.tok.span,
                "a pattern can't compute a value; compare with `==` instead of `is`",
            )
        });
    }

    /// `a <> b`, from SQL and Pascal, at the `<`.
    #[cold]
    fn sign_of_unequal(&mut self) {
        let sign = self.tok.span.to(self.nth_token(1).span);
        let message = "what isn't equal is compared with `!=`";
        self.report(Diagnostic::error("syntax.operator", sign, message).fix(
            FixStatus::Certain,
            "write `!=`",
            sign,
            "!=",
        ));
    }

    /// `a >>> b` and `a >>>= b`, from Java and JavaScript, at the first `>`, which goes. `better` is what is left.
    #[cold]
    pub(super) fn shift_without_sign(&mut self, better: &str) {
        let sign = self.tok.span.to(self.nth_token(2).span);
        self.report(
            Diagnostic::error(
                "syntax.operator",
                sign,
                format!("`{better}` is the only shift to the right"),
            )
            .note("It keeps the sign of a number. `x.to_bits() >> 3` fills with zeros from the left, and so does a type without a sign, such as `uint32`.")
            .fix(
                FixStatus::Likely,
                format!("write `{better}`"),
                sign,
                better,
            ),
        );
        self.bump();
    }

    /// `a not in b` and `a is not b`, from Python, where `word` is the `not`, and `a !in b`, from Kotlin.
    #[cold]
    fn word_not_between(&mut self, word: mosaic_base::Span, expr: Expr) -> Expr {
        let span = expr.span;
        let end = self.text[word.end as usize..].trim_start().len();
        // Nothing may follow, and then a line break is not part of this.
        let next = ((self.text.len() - end) as u32).min(span.end);
        let edits = vec![
            self.edit(span.start, span.start, "!("),
            self.edit(word.start, next.max(word.end), ""),
            self.edit(span.end, span.end, ")"),
        ];
        let message = match self.slice(word) {
            "!" => "`!` stands in front of the whole comparison",
            _ => "`not` is written `!` in front of the whole comparison",
        };
        self.report(
            Diagnostic::error("syntax.operator", word, message).fix_edits(
                FixStatus::Certain,
                "write `!(…)`",
                edits,
            ),
        );
        if !self.wrap() {
            return expr;
        }
        Expr {
            span,
            kind: ExprKind::Unary(UnaryOp::Not, Box::new(expr)),
        }
    }

    #[inline]
    fn right_operand(&mut self, strength: u8, operator: &str) -> Expr {
        if self.starts_operand() {
            // `a || b && c == d` goes three levels down. The node of the operator counts them on the way back, but by
            // then the stack is used.
            if self.depth >= MAX_DEPTH {
                self.too_deep();
                return self.missing_expr();
            }
            self.depth += 1;
            let right = self.binary(strength + 1);
            self.depth -= 1;
            return right;
        }
        self.expected(&format!("an expression after `{operator}`"));
        self.missing_expr()
    }

    /// Comparisons and ranges don't chain.
    #[cold]
    fn chained(&mut self, first: usize, left: &Expr, op: Op) {
        let span = self.tok.span;
        if matches!(op, Op::Range { .. }) {
            let message = "a range has two ends; it can't be continued with another `..`";
            self.grouped(first, Diagnostic::error("syntax.chained", span, message));
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.chained",
            span,
            "comparisons can't be chained; join them with `&&`",
        );
        if let ExprKind::Binary(_, _, middle) = &left.kind {
            let text = format!(" && {}", self.slice(middle.span));
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "compare twice",
                middle.span.at_end(),
                text,
            );
        }
        self.grouped(first, diagnostic);
    }

    /// `and`, `or`
    #[cold]
    fn word_operator(&mut self, op: Op) {
        let Op::Binary(op) = op else { return };
        let (span, word) = (self.tok.span, self.word());
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                format!("`{word}` is written `{}`", op.text()),
            )
            .fix(
                FixStatus::Certain,
                format!("write `{}`", op.text()),
                span,
                op.text(),
            ),
        );
    }

    /// At `?`: true for `a ?: b`, and not for the key of a map, where `[a()?: b]` is an entry.
    #[inline]
    pub(super) fn at_elvis(&self) -> bool {
        self.second_touches(T::Colon) && !self.ctx.key
    }

    /// `a ?: b`, from Kotlin and PHP. Gives the place of its message.
    #[cold]
    fn elvis(&mut self) -> usize {
        let sign = self.tok.span.to(self.nth_token(1).span);
        self.report(
            Diagnostic::error(
                "syntax.operator",
                sign,
                "what stands in for `none` follows `??`",
            )
            .fix(FixStatus::Certain, "write `??`", sign, "??"),
        );
        self.diagnostics.len() - 1
    }

    /// Puts what `?:` joins into parentheses if an operator stands beside it that is stronger than `??`. In PHP that
    /// one would be the stronger one there, too, so this isn't certain. `least` is what the expression around it asks for.
    #[cold]
    fn around_elvis(&mut self, at: usize, least: u8, all: Span) {
        let is_weaker = |strength: u8| (BinaryOp::Or.precedence()..=COMPARISON).contains(&strength);
        let before = least > 1 && is_weaker(least - 1);
        let after = self.operator();
        if !(before || after.is_some_and(|(_, strength, _)| is_weaker(strength))) {
            return;
        }
        let edits = [
            self.edit(all.start, all.start, "("),
            self.edit(all.end, all.end, ")"),
        ];
        let fixes = self.diagnostics.get_mut(at).map(|d| &mut d.fixes);
        if let Some(fix) = fixes.and_then(|fixes| fixes.first_mut()) {
            fix.status = FixStatus::Likely;
            fix.title = "write `(… ?? …)`".into();
            fix.edits.extend(edits);
        }
    }

    /// True at `??=`, `**`, `++` and the like, which statements report.
    fn odd_operator(&self) -> bool {
        match self.tok.kind {
            T::QuestionQuestion | T::PipePipe | T::AmpAmp => self.second_touches(T::Eq),
            T::Gt => self.second_touches(T::Ge),
            T::Plus | T::Minus if self.second_touches(self.tok.kind) => {
                // `a--` and the end of the line; `a --` leads to a negative number on the next line.
                let after = self.nth_token(2);
                (after.newline_before && self.touching()) || !starts_operand(after.kind)
            }
            _ => false,
        }
    }

    pub(super) fn unary(&mut self) -> Expr {
        let start = self.tok.span.start;
        let make: fn(Box<Expr>) -> ExprKind = match self.tok.kind {
            T::Not => |e| ExprKind::Unary(UnaryOp::Not, e),
            T::Minus => {
                if self.nth(1) == T::Number && matches!(self.nth(2), T::Dot | T::QuestionDot) {
                    self.negative_member();
                }
                |e| ExprKind::Unary(UnaryOp::Neg, e)
            }
            T::Await | T::Spawn => return self.awaited(),
            T::Ident if self.at_word_not() => return self.word_not(),
            _ => return self.postfix(),
        };
        let operator = self.tok.kind;
        self.bump();
        let operand = if self.starts_operand() {
            match self.deeper(Self::unary) {
                Some(operand) => operand,
                None => return self.missing_expr(),
            }
        } else {
            self.expected(&format!("an expression after {}", operator.describe()));
            self.missing_expr()
        };
        Expr {
            span: self.span_from(start),
            kind: make(Box::new(operand)),
        }
    }

    /// `await f()` or `spawn f()`. A `?` at the very end belongs to the result: `await f()?` is `(await f())?`.
    fn awaited(&mut self) -> Expr {
        let start = self.tok.span.start;
        let make = if self.at(T::Await) {
            ExprKind::Await
        } else {
            ExprKind::Spawn
        };
        let operator = self.tok.kind;
        self.bump();
        if matches!(self.tok.kind, T::Not | T::Minus) && self.starts_operand() {
            self.sign_after_await(start);
        }
        // The inner one of `await await f()?` has taken the `?` already.
        let nested = matches!(self.tok.kind, T::Await | T::Spawn);
        let mut operand = if self.starts_operand() {
            match self.deeper(Self::unary) {
                Some(operand) => operand,
                None => return self.missing_expr(),
            }
        } else {
            self.expected(&format!("an expression after {}", operator.describe()));
            self.missing_expr()
        };
        let mut tries = Vec::new();
        while !nested && matches!(operand.kind, ExprKind::Try(_)) {
            let end = operand.span.end;
            if let ExprKind::Try(inner) = operand.kind {
                tries.push(end);
                operand = *inner;
            }
        }
        let until = |end| Span::new(self.file, start, end);
        let mut expr = Expr {
            span: until(operand.span.end.max(start)),
            kind: make(Box::new(operand)),
        };
        for end in tries.into_iter().rev() {
            expr = Expr {
                span: until(end),
                kind: ExprKind::Try(Box::new(expr)),
            };
        }
        expr
    }

    /// `await !ready()`
    #[cold]
    fn sign_after_await(&mut self, start: u32) {
        let sign = self.tok.span;
        let text = self.word();
        let word = self.prev.kind.describe();
        let edits = vec![
            self.edit(start, start, text),
            self.edit(sign.start, sign.end, ""),
        ];
        self.report(
            Diagnostic::error(
                "syntax.operator",
                sign,
                format!("`{text}` goes in front of {word}"),
            )
            .fix_edits(
                FixStatus::Certain,
                format!("move `{text}` to the front"),
                edits,
            ),
        );
    }

    /// `-5.abs()`, which could mean two things.
    #[cold]
    fn negative_member(&mut self) {
        if !self.nth(3).is_word() && self.nth(3) != T::Number {
            return;
        }
        let number = self.nth_token(1).span;
        let sign = self.tok.span;
        let text = self.slice(sign.to(number));
        let edits = vec![
            self.edit(sign.start, sign.start, "("),
            self.edit(number.end, number.end, ")"),
        ];
        let digits = self.slice(number);
        let name = self.nth_word(3);
        self.report(
            Diagnostic::error(
                "syntax.negative",
                sign.to(number),
                format!("`{text}.{name}` needs parentheses to say what the `-` belongs to"),
            )
            .note(format!(
                "`({text}).{name}` is about the negative number, and `-({digits}.{name})` about the result."
            ))
            .fix_edits(FixStatus::Likely, format!("write `({text})`"), edits),
        );
    }

    /// `not x`, from Python.
    fn at_word_not(&self) -> bool {
        let next = self.nth_token(1);
        self.word() == "not"
            && !(next.kind == T::LParen && self.is_own("not"))
            && !next.newline_before
            && next.span.start > self.tok.span.end
            && (next.kind.is_name()
                || matches!(
                    next.kind,
                    T::LParen | T::True | T::False | T::Not | T::Str | T::StrStart
                ))
    }

    /// At `not` after `is`: true for `not.a`, and for a case of the file with this name.
    #[cold]
    fn at_case_not(&self) -> bool {
        let next = self.nth_token(1);
        let is_last = next.newline_before || !starts_operand(next.kind);
        self.second_touches(T::Dot) || is_last && self.is_own("not")
    }

    /// `not a` or `not a == b`, which is about the whole comparison there.
    #[cold]
    fn word_not(&mut self) -> Expr {
        let word = self.tok.span;
        self.bump();
        let from = self.tok.span.start;
        let operand = match self.deeper(|p| p.binary(COMPARISON)) {
            Some(operand) => operand,
            None => self.missing_expr(),
        };
        let span = self.span_from(word.start);
        let is_one = !matches!(
            operand.kind,
            ExprKind::Binary(..) | ExprKind::Is(..) | ExprKind::Range { .. }
        );
        let sign = if is_one { "!" } else { "!(" };
        let mut edits = vec![self.edit(word.start, from, sign)];
        if !is_one {
            edits.push(self.edit(span.end, span.end, ")"));
        }
        self.report(
            Diagnostic::error("syntax.operator", word, "`not` is written `!`").fix_edits(
                FixStatus::Certain,
                if is_one {
                    "write `!`"
                } else {
                    "write `!(…)`"
                },
                edits,
            ),
        );
        if !self.wrap() {
            return operand;
        }
        Expr {
            span,
            kind: ExprKind::Unary(UnaryOp::Not, Box::new(operand)),
        }
    }

    // Conditions.
}

/// True for tokens that can start an operand.
#[inline]
pub(super) fn starts_operand(kind: T) -> bool {
    kind.is_name()
        || matches!(
            kind,
            T::Underscore
                | T::Number
                | T::Char
                | T::Color
                | T::Str
                | T::StrStart
                | T::LParen
                | T::LBracket
                | T::LBrace
                | T::Dot
                | T::Not
                | T::Minus
                | T::True
                | T::False
                | T::None
                | T::If
                | T::Match
                | T::Async
                | T::Await
                | T::Spawn
                | T::Func
                | T::Lt
                | T::Pipe
                | T::PipePipe
                | T::Amp
                | T::Plus
                | T::Star
                | T::Dollar
                | T::AtSign
        )
}
