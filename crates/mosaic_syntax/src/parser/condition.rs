//! Conditions and `if`.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use crate::ast::{BinaryOp, Block, Condition, ConditionPart, Expr, ExprKind, If, Stmt, StmtKind};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// The condition of `if` or `while`.
    pub(super) fn condition(&mut self, after: &str) -> Condition {
        let first = self.tok;
        let open = self.pos;
        let parts = self.head(|p| p.condition_parts(after));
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

    /// The condition of a handler, where `=>` starts what it does and never a lambda.
    pub(super) fn guard_condition(&mut self, after: &str) -> Condition {
        let ctx = super::Ctx {
            head: true,
            guard: true,
            ..super::Ctx::BLOCK
        };
        let parts = self.within(ctx, |p| p.condition_parts(after));
        Condition { parts }
    }

    fn condition_parts(&mut self, after: &str) -> Vec<ConditionPart> {
        let mut parts = Vec::with_capacity(1);
        loop {
            parts.push(self.beside(|p| p.condition_part(after)));
            if !self.eat(T::Comma) {
                return parts;
            }
        }
    }

    fn condition_part(&mut self, after: &str) -> ConditionPart {
        if self.at(T::Let) || self.at(T::Var) {
            if self.at(T::Var) {
                let span = self.tok.span;
                let error =
                    Diagnostic::error("syntax.keyword", span, "a condition gives names with `let`")
                        .note("To change the value, put it into a `var` in the body.")
                        .fix(FixStatus::Likely, "write `let`", span, "let");
                self.report(error);
            }
            self.bump();
            let pattern = if self.starts_pattern() {
                self.pattern()
            } else {
                self.expected("a name or pattern after `let`");
                self.missing_pattern()
            };
            if self.at(T::Colon) && self.second_touches(T::Eq) {
                self.walrus();
            }
            self.type_in_pattern(T::Eq);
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
