//! Expressions with operators, lambdas and quantifiers.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::naming::Case;
use crate::ast::{
    BinaryOp, Block, Condition, ConditionPart, Expr, ExprKind, If, Lambda, Param, Quantifier, Stmt,
    StmtKind, UnaryOp,
};
use crate::token::TokenKind as T;

/// An operator between two operands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    Binary(BinaryOp),
    Range { exclusive: bool },
    Is,
}

const COMPARISON: u8 = 4;
const RANGE: u8 = 5;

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
        if self.starts_operand() {
            return self.expr();
        }
        self.expected(&format!("an expression after {after}"));
        self.missing_expr()
    }

    /// An expression at the current level.
    pub(super) fn expr_here(&mut self) -> Expr {
        match self.tok.kind {
            T::LParen if self.at_lambda() => return self.lambda(false),
            T::Async => return self.async_lambda(),
            T::Underscore if self.nth(1) == T::FatArrow => return self.lambda(false),
            T::Forall | T::Exists if self.nth(1).is_name() && !self.nth_token(1).newline_before => {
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
        starts_operand(self.tok.kind) && !(self.at(T::LBrace) && self.ctx.head)
    }

    // Lambdas.

    /// At `(`: true when it starts `(a, b: T) =>`.
    fn at_lambda(&self) -> bool {
        if self.ctx.guard {
            return false;
        }
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |t| t.kind);
        let mut i = self.pos + 1;
        loop {
            if kind(i) == T::RParen {
                return kind(i + 1) == T::FatArrow;
            }
            if !(kind(i).is_name() || kind(i) == T::Underscore) {
                return false;
            }
            i += 1;
            if kind(i) == T::Colon {
                match self.scan_type(i + 1, 0) {
                    Some(end) => i = end,
                    None => return false,
                }
            }
            match kind(i) {
                T::Comma => i += 1,
                T::RParen => {}
                _ => return false,
            }
        }
    }

    fn async_lambda(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let lambda = match self.tok.kind {
            T::LParen => self.at_lambda(),
            kind => (kind.is_name() || kind == T::Underscore) && self.nth(1) == T::FatArrow,
        };
        if lambda {
            let mut expr = self.lambda(true);
            expr.span.start = start;
            return expr;
        }
        self.expected("a function such as `() => …` after `async`");
        if self.starts_operand() && !self.at(T::Async) {
            return self.binary(0);
        }
        self.missing_expr()
    }

    fn lambda(&mut self, is_async: bool) -> Expr {
        let start = self.tok.span.start;
        let params = if self.at(T::LParen) {
            self.list("a parameter", |p| {
                let name = p.binding_name()?;
                let ty = p.eat(T::Colon).then(|| p.ty_after("`:`"));
                Some(Param {
                    is_out: false,
                    name,
                    ty,
                    default: None,
                })
            })
        } else {
            let name = self.ident();
            self.declare(name, Case::Snake, "parameter");
            vec![Param {
                is_out: false,
                name,
                ty: None,
                default: None,
            }]
        };
        self.expect(T::FatArrow);
        let body = self.lambda_body_deeper();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async,
                params,
                body,
            })),
        }
    }

    /// A parameter name or `_`.
    pub(super) fn binding_name(&mut self) -> Option<crate::ast::Ident> {
        if !(self.tok.kind.is_name() || self.at(T::Underscore)) {
            return None;
        }
        let name = self.ident();
        self.declare(name, Case::Snake, "parameter");
        Some(name)
    }

    pub(super) fn lambda_body_deeper(&mut self) -> Expr {
        match self.deeper(Self::lambda_body) {
            Some(body) => body,
            None => self.missing_expr(),
        }
    }

    /// What follows `=>` in a lambda: an expression, a block, or a statement, which becomes a block.
    pub(super) fn lambda_body(&mut self) -> Expr {
        if self.at(T::LBrace) {
            let block = self.block();
            return Expr {
                span: block.span,
                kind: ExprKind::Block(block),
            };
        }
        let stmt = self.arrow_stmt();
        match stmt.kind {
            StmtKind::Expr(expr) => expr,
            _ => Expr {
                span: stmt.span,
                kind: ExprKind::Block(Block {
                    span: stmt.span,
                    stmts: vec![stmt],
                }),
            },
        }
    }

    /// `(a + b) => …`, `((a, b)) => …`, `x -> …`: something that looks like a lambda but isn't one.
    #[cold]
    fn odd_lambda(&mut self, left: Expr) -> Expr {
        let arrow = self.tok.span;
        let start = left.span.start;
        let mut params = Vec::new();
        let plain = lambda_params(&left, &mut params);
        if self.at(T::Arrow) {
            if !plain {
                return left;
            }
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    arrow,
                    "functions are written with `=>`; `->` is for types",
                )
                .fix(FixStatus::Certain, "write `=>`", arrow, "=>"),
            );
        } else if matches!(left.kind, ExprKind::Paren(_) | ExprKind::Tuple(_)) {
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.lambda",
                    left.span,
                    "the parameters of a function must be names",
                )
                .note("Take a tuple apart in the body: `pair => { let (a, b) = pair … }`.")
            });
        } else if let ExprKind::Binary(op, ..) = left.kind {
            // `a ?? x => x`
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.lambda",
                    arrow,
                    format!(
                        "a function after `{}` needs parentheses around it",
                        op.text()
                    ),
                )
            });
        } else {
            self.expected("the end of the expression");
        }
        self.bump();
        let body = self.lambda_body_deeper();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async: false,
                params,
                body,
            })),
        }
    }

    // Quantifiers.

    /// `forall a, b in e where c { e }`
    fn quantifier(&mut self) -> Expr {
        let start = self.tok.span.start;
        let exists = self.at(T::Exists);
        self.bump();
        let mut names = Vec::new();
        loop {
            match self.binding_name() {
                Some(name) => names.push(name),
                None => {
                    self.expected("a name");
                    break;
                }
            }
            if !self.eat(T::Comma) {
                break;
            }
        }
        let domain = if self.expect(T::In) {
            self.beside(|p| p.head(|p| p.expr_after("`in`")))
        } else {
            self.missing_expr()
        };
        let filter = (self.at(T::Where))
            .then(|| self.bump())
            .map(|()| self.beside(|p| p.head(|p| p.expr_after("`where`"))));
        let body = if self.at(T::LBrace) {
            let open = self.pos;
            self.bump();
            let body = self.beside(|p| p.within(super::Ctx::PAREN, |p| p.expr_after("`{`")));
            self.close_brace(open);
            body
        } else {
            self.expected("`{` and what must hold");
            self.missing_expr()
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Quantifier(Box::new(Quantifier {
                exists,
                names,
                domain,
                filter,
                body,
            })),
        }
    }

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
    fn operator(&self) -> Option<(Op, u8, usize)> {
        let binary = |op: BinaryOp| Some((Op::Binary(op), op.precedence(), 1));
        match self.tok.kind {
            T::QuestionQuestion => binary(BinaryOp::Coalesce),
            T::PipePipe => binary(BinaryOp::Or),
            T::AmpAmp => binary(BinaryOp::And),
            T::EqEq => binary(BinaryOp::Eq),
            T::NotEq => binary(BinaryOp::Ne),
            T::Lt if self.tok.newline_before && self.at_jsx() => None,
            T::Lt => binary(BinaryOp::Lt),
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
            T::Plus => binary(BinaryOp::Add),
            T::Minus if self.tok.newline_before && !self.ctx.free => None,
            T::Minus => binary(BinaryOp::Sub),
            T::Star => binary(BinaryOp::Mul),
            T::Slash => binary(BinaryOp::Div),
            T::Percent => binary(BinaryOp::Rem),
            T::Ident if self.same_line() => match self.word() {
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

    /// Operators at least as strong as `least`.
    pub(super) fn binary(&mut self, least: u8) -> Expr {
        let outer = std::mem::replace(&mut self.height, 0);
        let mut left = self.unary();
        // The comparison or range already in `left`, which doesn't chain.
        let mut last = 0;
        while let Some((op, strength, len)) = self.operator() {
            if strength < least || self.odd_operator() {
                break;
            }
            let mut negated = None;
            if self.at(T::Ident) && self.word() == "not" {
                negated = Some(self.tok.span);
                self.bump();
            }
            if self.at(T::Ident) {
                self.word_operator(op);
            }
            if last == strength && matches!(strength, COMPARISON | RANGE) {
                self.chained(&left, op);
            }
            last = strength;
            for _ in 0..len {
                self.bump();
            }
            let start = left.span.start;
            let kind = match op {
                Op::Is => {
                    if self.at(T::Ident) && self.word() == "not" && !self.second_touches(T::Dot) {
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
                Op::Binary(op) => {
                    let right = self.right_operand(strength, op.text());
                    if !self.wrap() {
                        continue;
                    }
                    ExprKind::Binary(op, Box::new(left), Box::new(right))
                }
                Op::Range { exclusive } => {
                    let right = self.right_operand(strength, if exclusive { "..<" } else { ".." });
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

    /// `a not in b` and `a is not b`, from Python, where `word` is the `not`.
    #[cold]
    fn word_not_between(&mut self, word: mosaic_base::Span, expr: Expr) -> Expr {
        let span = expr.span;
        let end = self.text[word.end as usize..].trim_start().len();
        let next = (self.text.len() - end) as u32;
        let edits = vec![
            self.edit(span.start, span.start, "!("),
            self.edit(word.start, next.max(word.end), ""),
            self.edit(span.end, span.end, ")"),
        ];
        self.report(
            Diagnostic::error(
                "syntax.operator",
                word,
                "`not` is written `!` in front of the whole comparison",
            )
            .fix_edits(FixStatus::Certain, "write `!(…)`", edits),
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
            return self.binary(strength + 1);
        }
        self.expected(&format!("an expression after `{operator}`"));
        self.missing_expr()
    }

    /// Comparisons and ranges don't chain.
    #[cold]
    fn chained(&mut self, left: &Expr, op: Op) {
        let span = self.tok.span;
        if matches!(op, Op::Range { .. }) {
            self.report(Diagnostic::error(
                "syntax.chained",
                span,
                "a range has two ends; it can't be continued with another `..`",
            ));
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
        self.report(diagnostic);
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

    /// True at `??=`, `**`, `++` and the like, which statements report.
    fn odd_operator(&self) -> bool {
        match self.tok.kind {
            T::QuestionQuestion
            | T::PipePipe
            | T::AmpAmp
            | T::Pipe
            | T::Amp
            | T::Caret
            | T::Shl => self.second_touches(T::Eq),
            T::Plus | T::Minus if self.second_touches(self.tok.kind) => {
                let after = self.nth_token(2);
                after.newline_before || !starts_operand(after.kind)
            }
            _ => false,
        }
    }

    fn unary(&mut self) -> Expr {
        let start = self.tok.span.start;
        let make: fn(Box<Expr>) -> ExprKind = match self.tok.kind {
            T::Not => |e| ExprKind::Unary(UnaryOp::Not, e),
            T::Minus => |e| ExprKind::Unary(UnaryOp::Neg, e),
            T::Await => ExprKind::Await,
            T::Spawn => ExprKind::Spawn,
            T::Ident if self.at_word_not() => {
                self.word_not();
                |e| ExprKind::Unary(UnaryOp::Not, e)
            }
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

    /// `not x`, from Python.
    fn at_word_not(&self) -> bool {
        let next = self.nth_token(1);
        self.word() == "not"
            && !next.newline_before
            && next.span.start > self.tok.span.end
            && (next.kind.is_name()
                || matches!(
                    next.kind,
                    T::LParen | T::True | T::False | T::Not | T::Str | T::StrStart
                ))
    }

    #[cold]
    fn word_not(&mut self) {
        let span = self.tok.span;
        let edit = self.edit(span.start, self.nth_token(1).span.start, "!");
        self.report(
            Diagnostic::error("syntax.operator", span, "`not` is written `!`").fix_edits(
                FixStatus::Certain,
                "write `!`",
                vec![edit],
            ),
        );
    }

    // Conditions.

    /// The condition of `if` or `while`.
    pub(super) fn condition(&mut self, after: &str) -> Condition {
        let mut parts = Vec::with_capacity(1);
        let first = self.tok;
        let open = self.pos;
        self.head(|p| {
            loop {
                parts.push(p.beside(|p| p.condition_part(after)));
                if !p.eat(T::Comma) {
                    break;
                }
            }
        });
        if parts.len() == 1
            && first.kind == T::LParen
            && self.at(T::LBrace)
            && matches!(
                &parts[0],
                ConditionPart::Expr(Expr {
                    kind: ExprKind::Paren(_),
                    ..
                })
            )
        {
            self.redundant_parens(open, "a condition");
        }
        Condition { parts }
    }

    fn condition_part(&mut self, after: &str) -> ConditionPart {
        if self.at(T::Let) || self.at(T::Var) {
            self.bump();
            let pattern = if self.starts_pattern() {
                self.pattern()
            } else {
                self.expected("a name or pattern after `let`");
                self.missing_pattern()
            };
            // `if let x {`, from Swift and newer Rust.
            if self.at(T::LBrace) || self.at(T::Comma) {
                return self.short_let(pattern);
            }
            let value = if self.expect(T::Eq) {
                self.expr_after("`=`")
            } else {
                self.missing_expr()
            };
            return ConditionPart::Let(pattern, value);
        }
        let expr = self.expr_after(after);
        if self.at(T::Eq) && self.same_line() {
            // `if a = b {`
            let span = self.tok.span;
            self.report(
                Diagnostic::error(
                    "syntax.assignment",
                    span,
                    "`=` assigns; a condition compares with `==`",
                )
                .fix(FixStatus::Likely, "write `==`", span, "=="),
            );
            self.bump();
            let right = self.expr_after("`==`");
            let span = self.span_from(expr.span.start);
            return ConditionPart::Expr(Expr {
                span,
                kind: ExprKind::Binary(BinaryOp::Eq, Box::new(expr), Box::new(right)),
            });
        }
        ConditionPart::Expr(expr)
    }

    #[cold]
    fn short_let(&mut self, pattern: crate::ast::Pattern) -> ConditionPart {
        let Some(name) = Self::bound_name(&pattern) else {
            self.expected("`=` and a value");
            return ConditionPart::Let(pattern, self.missing_expr());
        };
        let text = format!(" = {name}");
        let at = pattern.span.at_end();
        self.report(
            Diagnostic::error(
                "syntax.expected",
                pattern.span,
                format!("`let {name}` needs a value to look into"),
            )
            .fix(
                FixStatus::Certain,
                format!("add `{}`", text.trim()),
                at,
                text,
            ),
        );
        let value = Expr {
            span: at,
            kind: ExprKind::Name(name),
        };
        ConditionPart::Let(pattern, value)
    }

    /// `if c { … } else { … }`, at `if`.
    pub(super) fn if_expr(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let cond = self.condition("`if`");
        let then = self.beside(Self::block);
        let or_else = if self.at(T::Else) {
            self.bump();
            if self.at(T::If) {
                Some(self.else_if())
            } else {
                Some(self.beside(Self::block))
            }
        } else if self.at_elif() {
            Some(self.elif())
        } else {
            None
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::If(Box::new(If {
                cond,
                then,
                or_else,
            })),
        }
    }

    /// The `if` of `else if`, as a block with one statement.
    pub(super) fn else_if(&mut self) -> Block {
        match self.deeper(Self::if_expr) {
            Some(expr) => Block {
                span: expr.span,
                stmts: vec![Stmt {
                    span: expr.span,
                    kind: StmtKind::Expr(expr),
                }],
            },
            None => self.missing_block(),
        }
    }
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

/// The names in `x`, `(x)`, `(a, b)` or `((a, b))` as parameters; false when there is anything else.
fn lambda_params(expr: &Expr, out: &mut Vec<Param>) -> bool {
    match &expr.kind {
        ExprKind::Name(name) => {
            out.push(Param {
                is_out: false,
                name: crate::ast::Ident {
                    name: *name,
                    span: expr.span,
                },
                ty: None,
                default: None,
            });
            true
        }
        ExprKind::Paren(inner) => lambda_params(inner, out),
        ExprKind::Tuple(parts) => parts.iter().all(|p| lambda_params(p, out)),
        _ => false,
    }
}
