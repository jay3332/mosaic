//! Blocks and statements.

use mosaic_base::{Diagnostic, FixStatus};

use super::naming::Case;
use super::recover::is_closer;
use super::{Ctx, Parser};
use crate::ast::{BinaryOp, Block, Expr, ExprKind, Stmt, StmtKind};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `{ … }`
    pub(super) fn block(&mut self) -> Block {
        if !self.at(T::LBrace) {
            if self.at(T::Colon) && self.same_line() {
                return self.colon_block();
            }
            self.expected("`{`");
            return self.missing_block();
        }
        let start = self.tok.span.start;
        let open = self.pos;
        let stmts = self.deeper(|p| {
            p.bump();
            p.stmts(open)
        });
        Block {
            span: self.span_from(start),
            stmts: stmts.unwrap_or_default(),
        }
    }

    /// Statements up to and including the `}` that closes the brace at `open`.
    pub(super) fn stmts(&mut self, open: usize) -> Vec<Stmt> {
        let outer = std::mem::replace(&mut self.ctx, Ctx::BLOCK);
        let block = std::mem::replace(&mut self.recovery.block, open);
        let mut stmts = Vec::new();
        while !self.block_ends(open) {
            if !self.eat(T::Semi) {
                stmts.extend(self.stmt_line());
            }
        }
        self.recovery.block = block;
        self.ctx = outer;
        stmts
    }

    /// One statement and the end of its line. Always makes progress unless a bracket closes here.
    pub(super) fn stmt_line(&mut self) -> Option<Stmt> {
        let before = self.pos;
        let mut stmt = self.beside(Self::stmt);
        if self.pos == before {
            self.expected("a statement");
            if !is_closer(self.tok.kind) {
                self.skip_one();
                self.skip_line();
            }
            return None;
        }
        if stmt.is_none() && self.after_stray_arg() {
            return None;
        }
        if self.at(T::LBrace)
            && !self.same_line()
            && let Some(view) = stmt.take_if(|s| self.brace_on_next_line(s))
        {
            stmt = Some(self.attach_next_line(view));
        }
        self.end_stmt();
        stmt
    }

    /// In a brace opened at `open`: consumes its `}`, or reports what ends it instead. Stray closing brackets are
    /// reported and passed over.
    pub(super) fn block_ends(&mut self, open: usize) -> bool {
        loop {
            if self.eat(T::RBrace) {
                return true;
            }
            let ends = if is_closer(self.tok.kind) {
                let stray = matches!(self.tok.kind, T::RParen | T::RBracket);
                if stray && self.pair(open).is_some() {
                    self.unexpected();
                    continue;
                }
                true
            } else {
                self.at_outer_item(open)
            };
            if ends {
                self.unclosed(open);
            }
            return ends;
        }
    }

    /// Reports the current token as out of place and passes over it.
    pub(super) fn unexpected(&mut self) {
        self.structural(|p| {
            let diagnostic = Diagnostic::error(
                "syntax.unexpected",
                p.tok.span,
                format!("{} doesn't belong here", p.found_text()),
            );
            if is_closer(p.tok.kind) {
                diagnostic.fix(FixStatus::Likely, "remove it", p.tok.span, "")
            } else {
                diagnostic
            }
        });
        self.bump();
        self.hush();
    }

    /// Checks that a statement is followed by the end of its line, `;` or something that may share the line.
    pub(super) fn end_stmt(&mut self) {
        if self.tok.newline_before || matches!(self.tok.kind, T::Semi | T::RBrace) {
            return;
        }
        if is_closer(self.tok.kind) || self.quiet() {
            return self.after_broken_stmt();
        }
        if matches!(self.prev.kind, T::RParen | T::RBrace | T::Str | T::StrEnd)
            && self.may_share_line()
        {
            return;
        }
        if self.at(T::Else) {
            return self.stray_else();
        }
        let starts = self.starts_operand() || self.tok.kind.is_word();
        let at = self.missing();
        self.structural(|p| {
            if p.prev.kind == T::Number && p.slice(p.prev.span).ends_with('%') {
                let percent = p.prev.span;
                return Diagnostic::error(
                    "syntax.expected",
                    p.tok.span,
                    format!("expected an operator, but {}", p.found()),
                )
                .note(
                    "`%` right after a number makes it a ratio; the remainder is written `10 % 3`.",
                )
                .fix(
                    FixStatus::Likely,
                    "write a remainder",
                    mosaic_base::Span::new(percent.file, percent.end - 1, percent.end),
                    " % ",
                );
            }
            let diagnostic = Diagnostic::error(
                "syntax.same_line",
                p.tok.span,
                format!("expected an operator or a new line, but {}", p.found()),
            );
            if starts {
                diagnostic.fix(FixStatus::Likely, "separate the statements", at, ";")
            } else {
                diagnostic
            }
        });
        if !starts {
            self.skip_line();
        }
    }

    /// True for tokens that may start a statement after `)`, `}` or a string on the same line.
    fn may_share_line(&self) -> bool {
        match self.tok.kind {
            T::Str | T::StrStart => true,
            T::Else | T::Is | T::In | T::Case => false,
            T::Provide | T::Expect | T::Go => self.nth(1).is_name(),
            kind if kind.is_keyword() => true,
            kind if kind.is_name() => self.word().starts_with(char::is_uppercase),
            T::Lt => self.at_jsx(),
            _ => false,
        }
    }

    /// After an error in a statement, the rest of its line says nothing new.
    fn after_broken_stmt(&mut self) {
        if !is_closer(self.tok.kind) {
            self.skip_line();
        }
    }

    /// True when a `{` that starts a line was meant for the statement before it.
    fn brace_on_next_line(&self, stmt: &Stmt) -> bool {
        let StmtKind::Expr(expr) = &stmt.kind else {
            return false;
        };
        let name = match &expr.kind {
            ExprKind::Name(_) => expr.span,
            ExprKind::Call(call) if call.children.is_none() => match &call.callee.kind {
                ExprKind::Name(_) => call.callee.span,
                ExprKind::Member { name, .. } => name.span,
                _ => return false,
            },
            _ => return false,
        };
        self.slice(name).starts_with(char::is_uppercase)
    }

    /// `Row(…)` with its `{` on the next line.
    #[cold]
    fn attach_next_line(&mut self, stmt: Stmt) -> Stmt {
        let brace = self.tok.span;
        let edit = self.edit(self.prev.span.end, brace.end, " {");
        self.report(
            Diagnostic::error(
                "syntax.brace_line",
                brace,
                "the `{` of a children block goes on the same line as the component",
            )
            .fix_edits(FixStatus::Certain, "move it up", vec![edit]),
        );
        let start = stmt.span.start;
        let StmtKind::Expr(expr) = stmt.kind else {
            return stmt;
        };
        let expr = self.attach_block(expr);
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Expr(expr),
        }
    }

    // Statements.

    /// One statement, or `None` when nothing could be read or it was reported and left out.
    pub(super) fn stmt(&mut self) -> Option<Stmt> {
        let start = self.tok.span.start;
        let next = self.nth(1);
        let next_same_line = !self.nth_token(1).newline_before;
        if (next == T::Colon || self.tok.kind.is_contextual()) && self.at_stray_arg() {
            return self.stray_arg();
        }
        if self.tok.kind.is_contextual() && self.at_loose_member() {
            self.member_in_block();
            return None;
        }
        let kind = match self.tok.kind {
            T::Let | T::Var => return Some(self.let_stmt()),
            T::Return => self.return_stmt(),
            T::If => StmtKind::Expr(self.if_expr()),
            T::Match => StmtKind::Expr(self.match_expr()),
            T::For => return Some(self.for_stmt()),
            T::While => {
                self.bump();
                let cond = self.condition("`while`");
                let body = self.beside(Self::block);
                StmtKind::While(cond, body)
            }
            T::Break => {
                self.bump();
                StmtKind::Break
            }
            T::Continue => {
                self.bump();
                StmtKind::Continue
            }
            T::Defer => {
                self.bump();
                StmtKind::Defer(if self.starts_operand() {
                    self.beside(Self::lambda_body_deeper)
                } else {
                    self.expr_after("`defer`")
                })
            }
            T::Provide if next.is_name() && next_same_line => return Some(self.provide_stmt()),
            T::Expect if self.at_prefix() => {
                self.bump();
                StmtKind::Expect(self.expr_here())
            }
            T::Expect if next == T::LParen => self.expect_call(),
            T::Go if next.is_name() && next_same_line => {
                self.bump();
                StmtKind::Go(self.ident())
            }
            T::Const => return Some(self.const_in_block()),
            T::Func if next.is_word() => return self.local_function(),
            T::Async if next == T::Func => return self.local_function(),
            T::Else => {
                self.stray_else();
                return None;
            }
            T::Case => {
                self.expected("a statement; `case` belongs in `match` or `enum`");
                self.skip_line();
                return None;
            }
            T::LBrace => return Some(self.bare_block()),
            T::Underscore if next == T::Eq => return Some(self.discard()),
            T::Ident => {
                if let Some(stmt) = self.foreign_stmt() {
                    return stmt;
                }
                return Some(self.expr_stmt());
            }
            _ if self.starts_item() => {
                self.misplaced_item();
                return None;
            }
            _ if self.starts_operand() => return Some(self.expr_stmt()),
            _ => return None,
        };
        Some(Stmt {
            span: self.span_from(start),
            kind,
        })
    }

    /// The statement after `=>`: like [`Self::stmt`], but `if` and `match` are operands there.
    pub(super) fn arrow_stmt(&mut self) -> Stmt {
        let statement = matches!(
            self.tok.kind,
            T::Let
                | T::Var
                | T::Return
                | T::For
                | T::While
                | T::Break
                | T::Continue
                | T::Defer
                | T::Go
                | T::Expect
        );
        if statement && let Some(stmt) = self.stmt() {
            return stmt;
        }
        if self.starts_operand() {
            return self.expr_stmt();
        }
        self.expected("a value or statement after `=>`");
        let expr = self.missing_expr();
        Stmt {
            span: expr.span,
            kind: StmtKind::Expr(expr),
        }
    }

    /// An expression or an assignment.
    fn expr_stmt(&mut self) -> Stmt {
        let start = self.tok.span.start;
        let expr = self.expr_here();
        let op = match self.tok.kind {
            T::Eq => None,
            T::PlusEq => Some(BinaryOp::Add),
            T::MinusEq => Some(BinaryOp::Sub),
            T::StarEq => Some(BinaryOp::Mul),
            T::SlashEq => Some(BinaryOp::Div),
            T::PercentEq => Some(BinaryOp::Rem),
            T::Colon
            | T::QuestionQuestion
            | T::PipePipe
            | T::AmpAmp
            | T::Pipe
            | T::Amp
            | T::Caret
            | T::Shl
            | T::Plus
            | T::Minus
                if self.same_line() =>
            {
                return self.odd_assignment(expr);
            }
            _ => {
                return Stmt {
                    span: expr.span,
                    kind: StmtKind::Expr(expr),
                };
            }
        };
        if !self.same_line() {
            return Stmt {
                span: expr.span,
                kind: StmtKind::Expr(expr),
            };
        }
        let sign = self.tok.kind.describe();
        self.bump();
        let value = self.beside(|p| {
            if p.starts_operand() {
                p.expr()
            } else {
                p.expr_after(sign)
            }
        });
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Assign {
                target: expr,
                op,
                value,
            },
        }
    }

    /// `let p: T = e else { … }`
    pub(super) fn let_stmt(&mut self) -> Stmt {
        let start = self.tok.span.start;
        let word = self.tok.kind.describe();
        let mut mutable = self.at(T::Var);
        self.bump();
        if self.at(T::Ident) && self.word() == "mut" && self.nth(1) != T::Eq {
            self.let_mut(start);
            mutable = true;
        }
        let pattern = if self.starts_pattern() && self.same_line() {
            self.beside(Self::pattern)
        } else if self.tok.kind.is_keyword() && self.same_line() {
            let name = self.reserved_name();
            crate::ast::Pattern {
                span: name.span,
                kind: crate::ast::PatternKind::Name(name.name),
            }
        } else {
            self.expected(&format!("a name after {word}"));
            self.missing_pattern()
        };
        if let Some(name) = Self::bound_name(&pattern) {
            let span = pattern.span;
            self.declare(crate::ast::Ident { name, span }, Case::Snake, "variable");
        }
        let ty = if self.at(T::Colon) && self.nth(1) != T::Eq {
            self.bump();
            Some(self.beside(|p| p.ty_after("`:`")))
        } else {
            if self.at(T::Colon) {
                self.walrus();
            }
            None
        };
        let value = if self.at(T::Eq) {
            self.bump();
            self.beside(|p| p.expr_after("`=`"))
        } else {
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.missing_value",
                    p.here(),
                    format!("{word} needs a value: `{} = …`", p.slice(pattern.span)),
                )
            });
            self.missing_expr()
        };
        let or_else = if self.at(T::Else) {
            self.bump();
            Some(self.beside(Self::block))
        } else {
            None
        };
        if self.at(T::Comma) && self.same_line() {
            self.second_let(word);
        }
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Let {
                mutable,
                pattern,
                ty,
                value,
                or_else,
            },
        }
    }

    fn return_stmt(&mut self) -> StmtKind {
        self.bump();
        if !(self.same_line() && self.starts_operand()) {
            return StmtKind::Return(None);
        }
        let open = self.pos;
        let value = self.beside(Self::expr);
        if matches!(value.kind, ExprKind::Paren(_)) {
            self.redundant_parens(open, "the value of `return`");
        }
        StmtKind::Return(Some(value))
    }

    /// `for p in e key k { … }`
    fn for_stmt(&mut self) -> Stmt {
        let start = self.tok.span.start;
        self.bump();
        if self.at(T::LParen)
            && let Some(stmt) = self.paren_for(start)
        {
            return stmt;
        }
        let first = self.tok.span.start;
        let mut pattern = if self.starts_pattern() {
            self.beside(Self::pattern)
        } else {
            self.expected("a name after `for`");
            self.missing_pattern()
        };
        if self.at(T::Comma) {
            pattern = self.unparenthesized_pair(pattern, first);
        }
        if self.at(T::Ident) && self.word() == "of" {
            self.foreign_of();
        } else {
            self.expect(T::In);
        }
        self.for_rest(start, pattern)
    }

    /// The part of `for` after `in`.
    pub(super) fn for_rest(&mut self, start: u32, pattern: crate::ast::Pattern) -> Stmt {
        let iter = self.beside(|p| p.head(|p| p.expr_after("`in`")));
        let iter = self.foreign_range(iter);
        let key = if self.at(T::Key) && self.starts_key() {
            self.bump();
            Some(self.beside(|p| p.head(|p| p.expr_after("`key`"))))
        } else {
            None
        };
        let body = self.beside(Self::block);
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::For {
                pattern,
                iter,
                key,
                body,
            },
        }
    }

    fn starts_key(&self) -> bool {
        self.same_line() || self.nth(1).is_name()
    }

    /// `provide c = e { … }`
    fn provide_stmt(&mut self) -> Stmt {
        let start = self.tok.span.start;
        self.bump();
        let name = self.path();
        let value = if self.expect(T::Eq) {
            self.beside(|p| p.head(|p| p.expr_after("`=`")))
        } else {
            self.missing_expr()
        };
        let body = self.beside(Self::block);
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Provide { name, value, body },
        }
    }

    /// `expect(e)`, a call in other test frameworks.
    #[cold]
    fn expect_call(&mut self) -> StmtKind {
        self.bump();
        let open = self.pos;
        let value = self.expr_here();
        if matches!(value.kind, ExprKind::Paren(_)) {
            self.redundant_parens(open, "the value of `expect`");
        }
        StmtKind::Expect(value)
    }

    /// `{ … }` as a statement of its own.
    #[cold]
    fn bare_block(&mut self) -> Stmt {
        let open = self.tok.span;
        self.structural(|_| {
            Diagnostic::error(
                "syntax.bare_block",
                open,
                "a block needs something in front of it, such as `if` or a component",
            )
        });
        let block = self.block();
        Stmt {
            span: block.span,
            kind: StmtKind::Expr(Expr {
                span: block.span,
                kind: ExprKind::Block(block),
            }),
        }
    }

    /// Warns about parentheses around everything between a keyword and what follows. `open` is the `(`.
    #[cold]
    pub(super) fn redundant_parens(&mut self, open: usize, around: &str) {
        let Some(close) = self.pair(open) else { return };
        let (first, last) = (self.tokens[open].span, self.tokens[close].span);
        // Inside, a line break or a children block may need the parentheses.
        let inner = &self.tokens[open + 1..close];
        if inner
            .iter()
            .any(|t| t.newline_before || t.kind == T::LBrace)
            || self.pos != close + 1
        {
            return;
        }
        let glued = open > 0 && self.tokens[open - 1].span.end == first.start;
        let edits = vec![
            self.edit(first.start, first.end, if glued { " " } else { "" }),
            self.edit(last.start, last.end, ""),
        ];
        self.report(
            Diagnostic::warning(
                "syntax.parens",
                first,
                format!("{around} needs no parentheses"),
            )
            .fix_edits(FixStatus::Certain, "remove them", edits),
        );
    }
}
