//! Blocks and statements.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::naming::Case;
use super::recover::is_closer;
use super::{Ctx, Parser};
use crate::ast::{BinaryOp, Block, Expr, ExprKind, Path, Pattern, PatternKind, Stmt, StmtKind};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `{ … }`
    pub(super) fn block(&mut self) -> Block {
        if !self.at(T::LBrace) {
            // Not the `:=` in `for i := range xs`, nor `for i in 0:3 {`.
            let is_block = !self.second_touches(T::Eq)
                && !(self.nth(1) == T::Number && self.nth(2) == T::LBrace);
            let is_sign = self.at(T::Colon) || self.at_then();
            if is_sign && self.same_line() && self.nth(1) == T::LBrace {
                self.colon_before_brace();
                return self.block();
            }
            if self.at(T::Colon) && self.same_line() && is_block || self.at_bare_body() {
                return self.colon_block();
            }
            let before = self.missing();
            let first = self.pool::<Stmt>().len();
            self.no_brace("`{`", Self::stmt_line);
            let stmts = self.take_from(first);
            return Block {
                span: before.to(self.prev.span),
                stmts,
            };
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
        let start = self.pool::<Stmt>().len();
        while !self.block_ends(open) {
            if !self.eat(T::Semi) {
                self.stmt_line();
            }
        }
        self.recovery.block = block;
        self.ctx = outer;
        self.take_from(start)
    }

    /// One statement and the end of its line, added to the pool of statements. Always makes progress unless a bracket
    /// closes here.
    pub(super) fn stmt_line(&mut self) {
        let annotations = self.annotations();
        let before = self.pos;
        let read = self.beside(Self::stmt);
        self.annotated(annotations);
        if self.pos == before {
            self.expected("a statement");
            if !is_closer(self.tok.kind) {
                self.skip_one();
                self.skip_line();
            }
            return;
        }
        if !read && self.after_stray_arg() {
            return;
        }
        if read && self.at(T::LBrace) && !self.same_line() {
            self.brace_on_next_line();
        }
        self.end_stmt();
    }

    /// Like [`Self::stmt_line`], for a statement that is not in a block.
    pub(super) fn one_stmt(&mut self) -> Option<Stmt> {
        let start = self.pool::<Stmt>().len();
        self.stmt_line();
        self.take_from(start).pop()
    }

    // Statements pass through the frames of these functions only, so that the others stay small: they are on the stack
    // once for each level of nesting.

    /// Adds what `read` gives to the pool of statements. True, for the caller to return.
    #[inline(never)]
    pub(super) fn add(&mut self, read: fn(&mut Self) -> Stmt) -> bool {
        let stmt = read(self);
        self.pool().push(stmt);
        true
    }

    #[inline(never)]
    pub(super) fn add_kind(&mut self, read: fn(&mut Self) -> StmtKind) -> bool {
        let start = self.tok.span.start;
        let kind = read(self);
        let span = self.span_from(start);
        self.pool().push(Stmt { span, kind });
        true
    }

    /// Like [`Self::add`], for a statement that may stand for nothing.
    #[inline(never)]
    pub(super) fn add_some(&mut self, read: fn(&mut Self) -> Option<Stmt>) -> bool {
        let stmt = read(self);
        let read = stmt.is_some();
        self.pool().extend(stmt);
        read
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
        if self.at(T::Comma) && self.thousands() {
            return self.end_stmt();
        }
        if self
            .recovery
            .let_again
            .is_some_and(|(at, _)| at == self.pos)
        {
            return;
        }
        if is_closer(self.tok.kind) || self.quiet() {
            return self.after_broken_stmt();
        }
        if (matches!(self.prev.kind, T::RParen | T::RBrace | T::Str | T::StrEnd)
            || self.prev.kind == T::Gt && self.at(T::Lt))
            && self.may_share_line()
        {
            return;
        }
        if self.at(T::Else) {
            if !self.ctx.colon {
                self.stray_else();
            }
            return;
        }
        let starts = self.starts_operand() || self.tok.kind.is_word();
        let percent = self.prev.kind == T::Number && self.slice(self.prev.span).ends_with('%');
        if starts && !percent {
            return self.crowded_line();
        }
        if matches!(self.tok.kind, T::Comma | T::Colon) && self.recovery.is_in_list {
            return self.skip_line();
        }
        if self.at(T::Comma) && self.comma_after_stmt() {
            return self.odd_comma(self.recovery.block);
        }
        if self.at(T::Comma) && self.nth_token(1).newline_before && self.comma_again() {
            return self.skip_line();
        }
        self.structural(|p| {
            if percent {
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
                    Span::new(percent.file, percent.end - 1, percent.end),
                    " % ",
                );
            }
            Diagnostic::error(
                "syntax.same_line",
                p.tok.span,
                format!("expected an operator or a new line, but {}", p.found()),
            )
        });
        if !starts {
            self.skip_line();
        }
    }

    /// At the `,` after a statement: true when nothing but another statement can be meant to follow. After a value, or
    /// in front of one, it can also belong to a list or tuple without its brackets.
    #[cold]
    fn comma_after_stmt(&mut self) -> bool {
        let Some(last) = self.pool::<Stmt>().last() else {
            return false;
        };
        let start = last.span.start;
        let is_done = match &last.kind {
            StmtKind::Expr(value) => matches!(
                value.kind,
                ExprKind::Call(_) | ExprKind::If(_) | ExprKind::Match(_)
            ),
            StmtKind::Let { .. } | StmtKind::Return(_) => false,
            _ => true,
        };
        let next = self.nth_token(1);
        if !is_done || next.kind == T::RBrace {
            return is_done;
        }
        if next.newline_before && self.indent(next.span.start) != self.indent(start) {
            return false;
        }
        // Behind a `)` too many, it separates arguments.
        let line = self.tokens[self.pos + 2..].iter().take(256);
        let end = self.pos + 2 + line.take_while(|t| !t.newline_before).count();
        let is_paren = |kind| matches!(kind, T::RParen | T::RBracket);
        if (self.pos + 1..end).any(|i| is_paren(self.tokens[i].kind) && self.pair(i).is_none()) {
            return false;
        }
        self.is_more_than_value(self.pos + 1)
    }

    /// Whether the statement at token `at` starts with a word of its own, assigns something or calls something.
    fn is_more_than_value(&self, at: usize) -> bool {
        let mut depth = 0u32;
        for token in self.tokens[at..].iter().take(256) {
            match token.kind {
                T::Let
                | T::Var
                | T::Return
                | T::If
                | T::Match
                | T::For
                | T::While
                | T::Break
                | T::Continue
                | T::Defer
                    if depth == 0 =>
                {
                    return true;
                }
                T::LBracket => depth += 1,
                T::RBracket if depth > 0 => depth -= 1,
                _ if depth > 0 || token.kind == T::Dot || token.kind.is_word() => {}
                kind => {
                    return matches!(kind, T::LParen | T::LBrace) || kind.assigns();
                }
            }
        }
        false
    }

    /// At the `,` at the end of a line: true when the line before it ended with one, too. They are the rest of one list
    /// whose bracket is missing.
    #[cold]
    fn comma_again(&mut self) -> bool {
        let last = self.recovery.comma.replace(self.pos);
        let between = last.and_then(|last| self.tokens.get(last + 1..=self.pos));
        between.is_some_and(|line| line.iter().filter(|t| t.newline_before).count() == 1)
    }

    /// Two statements with nothing in between. The first such place in a line speaks for all of them.
    #[cold]
    fn crowded_line(&mut self) {
        let first = match self.recovery.crowded {
            Some((first, last))
                if self
                    .tokens
                    .get(last + 1..=self.pos)
                    .is_some_and(|between| between.iter().all(|t| !t.newline_before)) =>
            {
                first
            }
            _ => self.pos,
        };
        self.recovery.crowded = Some((first, self.pos));
        let diagnostic = Diagnostic::error(
            "syntax.same_line",
            self.tok.span,
            format!("expected an operator or a new line, but {}", self.found()),
        );
        if let Some(edits) = self.key_behind() {
            // The repair is about the rest of the line, too.
            self.recovery.crowded = None;
            let how = "put the view into the braces of a `key`";
            self.grouped(first, diagnostic.fix_edits(FixStatus::Likely, how, edits));
            return self.skip_line();
        }
        let diagnostic = diagnostic.fix(
            FixStatus::Likely,
            "separate the statements",
            self.missing(),
            ";",
        );
        self.grouped(first, diagnostic);
        self.hush();
    }

    /// At the `key` of `RoomView(room: room) key room.id`: what makes `key room.id { RoomView(room: room) }` of it.
    fn key_behind(&mut self) -> Option<Vec<Edit>> {
        if !(self.at(T::Key) && self.at_prefix()) {
            return None;
        }
        let end = self.prev.span.end;
        let view = self.pool::<Stmt>().last().map(|stmt| stmt.span)?;
        let rest = self.tokens[self.pos + 1..].iter();
        let ends = |kind: T| matches!(kind, T::Semi | T::RBrace | T::Comma | T::Eof);
        let last = rest
            .take_while(|t| !t.newline_before && !ends(t.kind))
            .last()?;
        let last = last.span.end;
        let key = Span::new(self.file, self.tok.span.start, last);
        let before = format!("{} {{ ", self.slice(key));
        (view.end == end).then(|| {
            vec![
                self.edit(view.start, view.start, before),
                self.edit(end, last, " }"),
            ]
        })
    }

    /// True for tokens that may start a statement after `)`, `}` or a string on the same line.
    pub(super) fn may_share_line(&self) -> bool {
        match self.tok.kind {
            T::Str | T::StrStart => true,
            T::Else | T::Is | T::In | T::Case => false,
            T::Provide | T::Go => self.nth(1).is_name() && !self.nth_token(1).newline_before,
            T::Key => self.at_prefix() && self.has_block_ahead(),
            // `expect()` calls something with this name.
            T::Expect => {
                self.nth(1) == T::LParen && (self.nth(2) != T::RParen || self.nth(3) == T::FatArrow)
                    || self.at_prefix()
            }
            kind if kind.is_keyword() => true,
            kind if kind.is_name() => self.word().starts_with(char::is_uppercase),
            T::Lt => self.at_jsx(),
            _ => false,
        }
    }

    /// Whether a `{` follows in the same line.
    fn has_block_ahead(&self) -> bool {
        let rest = self.tokens[self.pos + 1..].iter();
        rest.take_while(|t| !t.newline_before && !matches!(t.kind, T::Semi | T::RBrace | T::Eof))
            .any(|t| t.kind == T::LBrace)
    }

    /// After an error in a statement, the rest of its line says nothing new.
    fn after_broken_stmt(&mut self) {
        if !is_closer(self.tok.kind) {
            self.skip_line();
        }
    }

    /// Attaches a `{` that starts a line to the last statement if it was meant for it.
    #[cold]
    fn brace_on_next_line(&mut self) {
        let Some(Stmt {
            kind: StmtKind::Expr(expr),
            ..
        }) = self.pool::<Stmt>().last()
        else {
            return;
        };
        let name = match &expr.kind {
            ExprKind::Name(_) => expr.span,
            ExprKind::Call(call) if call.children.is_none() => match &call.callee.kind {
                ExprKind::Name(_) => call.callee.span,
                ExprKind::Member { name, .. } => name.span,
                _ => return,
            },
            _ => return,
        };
        if self.slice(name).starts_with(char::is_uppercase)
            && let Some(view) = self.pool::<Stmt>().pop()
        {
            let stmt = self.attach_next_line(view);
            self.pool().push(stmt);
        }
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

    /// Adds one statement to the pool. False when nothing could be read or it was reported and left out.
    pub(super) fn stmt(&mut self) -> bool {
        let next = self.nth(1);
        if (next == T::Colon || self.tok.kind.is_contextual()) && self.at_stray_arg() {
            if next == T::Colon && matches!(self.nth(2), T::For | T::While) {
                self.loop_label();
                return self.stmt();
            }
            return self.add_some(Self::stray_arg);
        }
        if self
            .recovery
            .let_again
            .is_some_and(|(at, _)| at == self.pos)
        {
            return self.add(Self::let_again);
        }
        if self.tok.kind.is_contextual() && self.at_loose_member() {
            self.member_in_block();
            return false;
        }
        match self.tok.kind {
            T::Let | T::Var => self.add(Self::let_stmt),
            T::Ident => self
                .foreign_stmt()
                .unwrap_or_else(|| self.add(Self::expr_stmt)),
            _ => self.keyword_stmt(next),
        }
    }

    /// A statement that doesn't start with a name.
    fn keyword_stmt(&mut self, next: T) -> bool {
        let next_same_line = !self.nth_token(1).newline_before;
        match self.tok.kind {
            T::Return => self.add_kind(Self::return_stmt),
            T::If => self.add_kind(|p| StmtKind::Expr(p.if_expr())),
            T::Match => self.add_kind(|p| StmtKind::Expr(p.match_expr())),
            T::For => self.add(Self::for_stmt),
            T::Async if matches!(next, T::Let | T::Var) => self.add(Self::async_let),
            T::While => self.add_kind(|p| {
                p.bump();
                let cond = p.condition("`while`");
                let body = p.beside(Self::block);
                StmtKind::While(cond, body)
            }),
            T::Break => self.add_kind(|p| {
                p.leaves_loop();
                StmtKind::Break
            }),
            T::Continue => self.add_kind(|p| {
                p.leaves_loop();
                StmtKind::Continue
            }),
            T::Defer => self.add_kind(|p| {
                p.bump();
                let statement = matches!(
                    p.tok.kind,
                    T::LBrace
                        | T::Let
                        | T::Var
                        | T::Return
                        | T::Break
                        | T::Continue
                        | T::While
                        | T::For
                        | T::Defer
                );
                StmtKind::Defer(if statement || p.starts_operand() {
                    p.beside(Self::lambda_body_deeper)
                } else {
                    p.expr_after("`defer`")
                })
            }),
            T::Provide if next.is_name() && next_same_line => self.add(Self::provide_stmt),
            T::Key if self.at_prefix() => self.add(Self::key_view),
            // A call of something called `expect`, unless it is `expect () => …`.
            T::Expect
                if next == T::LParen && self.nth(2) == T::RParen && self.nth(3) != T::FatArrow =>
            {
                self.add(Self::expr_stmt)
            }
            T::Expect if self.at_prefix() => self.add_kind(|p| {
                p.bump();
                StmtKind::Expect(p.expr_here())
            }),
            T::Expect if next == T::LParen && next_same_line => self.add_kind(Self::expect_call),
            T::Assert if self.at_prefix() && !self.is_own("assert") => self.add_kind(Self::assert),
            T::Assert
                if self.in_test
                    && next == T::LParen
                    && next_same_line
                    && !self.is_own("assert") =>
            {
                self.read_as(T::Expect);
                self.add_kind(Self::expect_call)
            }
            T::Go if next.is_name() && next_same_line => self.add_kind(|p| {
                p.bump();
                StmtKind::Go(p.ident())
            }),
            T::Const if self.at_const_func() => self.add_some(Self::local_function),
            T::Raw if self.at_prefix() && !self.at_raw_text() => {
                self.add_kind(|p| StmtKind::Expr(p.raw_branch()))
            }
            T::Const => self.add(Self::const_in_block),
            T::Func if next.is_word() => self.add_some(Self::local_function),
            T::Async if next == T::Func => self.add_some(Self::local_function),
            T::Else => {
                self.stray_else();
                false
            }
            T::Case => {
                self.expected("a statement; `case` belongs in `match` or `enum`");
                self.skip_line();
                false
            }
            T::LBrace => self.add(Self::bare_block),
            T::Underscore if next == T::Eq => self.add(Self::discard),
            _ if self.starts_item() => {
                self.misplaced_item();
                false
            }
            _ if self.starts_operand() => self.add(Self::expr_stmt),
            _ => false,
        }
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
        ) || self.at(T::Raw) && self.at_prefix();
        if statement
            && self.stmt()
            && let Some(stmt) = self.pool().pop()
        {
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

    /// `raw e`, the value of a branch. Whether the branch belongs to an argument is for the checker to say.
    fn raw_branch(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let value = self.expr_here();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Raw(Box::new(value)),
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
            T::AmpEq => Some(BinaryOp::BitAnd),
            T::PipeEq => Some(BinaryOp::BitOr),
            T::CaretEq => Some(BinaryOp::BitXor),
            T::ShlEq => Some(BinaryOp::Shl),
            // `>>=` is `>` and `>=`, which also end type arguments.
            T::Gt if self.second_touches(T::Ge) => Some(BinaryOp::Shr),
            T::Gt if self.second_touches(T::Gt) && self.third_touches(T::Ge) => {
                self.shift_without_sign(">>=");
                Some(BinaryOp::Shr)
            }
            T::Colon | T::QuestionQuestion | T::PipePipe | T::AmpAmp | T::Plus | T::Minus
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
        let sign = match op {
            Some(BinaryOp::Shr) => "`>>=`",
            _ => self.tok.kind.describe(),
        };
        if !assignable(&expr) && !self.quiet() {
            self.report(Diagnostic::error(
                "syntax.assignment",
                expr.span,
                "only a name, a member or an element can get a new value",
            ));
        }
        self.bump();
        if op == Some(BinaryOp::Shr) {
            self.bump();
        }
        let value = self.beside(|p| {
            if p.starts_operand() {
                p.expr()
            } else {
                p.expr_after(sign)
            }
        });
        if self.at(T::Eq) && self.same_line() {
            self.second_assignment(start, op, &expr, &value);
        }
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
        let is_alone = self.prev.kind == T::FatArrow;
        let mut mutable = self.at(T::Var);
        self.bump();
        if self.at(T::Ident) && self.word() == "mut" && !matches!(self.nth(1), T::Eq | T::Colon) {
            self.let_mut(start);
            mutable = true;
        }
        self.let_rest(start, word, mutable, is_alone)
    }

    /// `b = 2` in `let a = 1, b = 2`.
    #[cold]
    fn let_again(&mut self) -> Stmt {
        let start = self.tok.span.start;
        let mutable = self.recovery.let_again.is_some_and(|(_, mutable)| mutable);
        let word = if mutable { "`var`" } else { "`let`" };
        self.let_rest(start, word, mutable, false)
    }

    /// `p: T = e else { … }`. After `=>` it `is_alone`, and none can follow.
    fn let_rest(&mut self, start: u32, word: &str, mutable: bool, is_alone: bool) -> Stmt {
        // The name after a comma can stand in the next line.
        let here = self.same_line() || self.tok.span.start == start;
        let pattern = if self.starts_pattern() && here {
            let from = self.tok.span.start;
            let first = self.beside(Self::pattern);
            if self.at(T::Comma) && self.pair_follows() {
                let form = if mutable {
                    "`var (a, b) = …`"
                } else {
                    "`let (a, b) = …`"
                };
                self.unparenthesized_pair(first, from, form)
            } else {
                first
            }
        } else if self.at(T::LBrace)
            && here
            && let Some(stmt) = self.fields_apart(start, word, mutable)
        {
            return stmt;
        } else if self.tok.kind.is_keyword() && here {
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
                    "syntax.binding",
                    p.here(),
                    format!("{word} needs a value: `{} = …`", p.slice(pattern.span)),
                )
            });
            self.missing_expr()
        };
        let mut value = value;
        let or_else = if self.at(T::Else) {
            self.bump();
            Some(self.beside(Self::block))
        } else {
            self.else_leaves(&mut value)
        };
        // In `f(() => let a = 1, b: 2)` and `while x => let a = 1, b` the comma belongs to what is around, also after an
        // arm or the value of a theme.
        if self.at(T::Comma)
            && self.same_line()
            && !(self.ctx.free || self.ctx.head || is_alone)
            && !matches!(self.nth(1), T::Case | T::RBrace)
            && !self.thousands()
        {
            self.second_let(start, word, mutable);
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

    pub(super) fn return_stmt(&mut self) -> StmtKind {
        self.bump();
        if !(self.same_line() && self.starts_operand()) {
            return StmtKind::Return(None);
        }
        if self.at(T::LParen) && self.nth(1) == T::RParen && !self.at_lambda() {
            self.returns_nothing();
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
        if self.at(T::Await) && self.nth(1) == T::LParen {
            self.for_await();
        }
        if self.at(T::LParen)
            && let Some(stmt) = self.paren_for(start)
        {
            return stmt;
        }
        if self.at(T::Await) {
            self.for_await();
        }
        let pattern = self.for_names();
        self.for_rest(start, pattern)
    }

    /// The names after `for`, with the `in` behind them.
    pub(super) fn for_names(&mut self) -> crate::ast::Pattern {
        let first = self.tok.span.start;
        let mut pattern = if self.starts_pattern() {
            self.beside(Self::pattern)
        } else {
            self.expected("a name after `for`");
            self.missing_pattern()
        };
        if self.at(T::Comma) {
            pattern = self.unparenthesized_pair(pattern, first, "`for (a, b) in …`");
        }
        if self.at(T::Ident) && self.word() == "of" {
            self.foreign_of();
        } else {
            self.type_in_pattern(T::In);
            self.expect(T::In);
        }
        pattern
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
        self.same_line() || (self.nth(1) != T::LBrace && super::expr::starts_operand(self.nth(1)))
    }

    /// `key e { … }`
    fn key_view(&mut self) -> Stmt {
        let start = self.tok.span.start;
        self.bump();
        let key = self.head(|p| p.expr_after("`key`"));
        let items = Expr {
            span: self.span_from(start),
            kind: ExprKind::List(vec![key.clone()]),
        };
        let body = self.beside(Self::block);
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::For {
                pattern: Pattern {
                    span: key.span.at_start(),
                    kind: PatternKind::Any,
                },
                iter: items,
                key: Some(key),
                body,
            },
        }
    }

    /// `provide c = e { … }`
    fn provide_stmt(&mut self) -> Stmt {
        let start = self.tok.span.start;
        self.bump();
        let (name, value) = self.provided();
        let body = if self.at(T::Comma) && self.same_line_name(1) && !self.quiet() {
            self.second_provide()
        } else {
            self.beside(Self::block)
        };
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Provide { name, value, body },
        }
    }

    /// `name = value` of `provide`.
    fn provided(&mut self) -> (Path, Expr) {
        let name = self.path();
        let value = if self.expect(T::Eq) {
            self.beside(|p| p.head(|p| p.expr_after("`=`")))
        } else {
            self.missing_expr()
        };
        (name, value)
    }

    /// At the `,` of `provide a = 1, b = 2 { … }`, which is read as one inside the other.
    #[cold]
    fn second_provide(&mut self) -> Block {
        let comma = self.tok.span;
        let mut provided = Vec::new();
        let mut edits = Vec::new();
        let depth = self.depth;
        while self.at(T::Comma) && self.same_line_name(1) {
            if self.depth >= super::MAX_DEPTH {
                self.too_deep();
                break;
            }
            self.depth += 1;
            let start = self.tok.span;
            edits.push(self.edit(start.start, start.end, " { provide"));
            self.bump();
            let (name, value) = self.provided();
            provided.push((start.start, name, value));
        }
        let mut block = self.beside(Self::block);
        self.height += self.depth - depth;
        self.depth = depth;
        let end = self.prev.span.end;
        edits.push(self.edit(end, end, " }".repeat(provided.len())));
        self.report(
            Diagnostic::error("syntax.separator", comma, "each `provide` sets one context")
                .fix_edits(FixStatus::Certain, "put one inside the other", edits),
        );
        for (start, name, value) in provided.into_iter().rev() {
            let span = self.span_from(start);
            let kind = StmtKind::Provide {
                name,
                value,
                body: block,
            };
            block = Block {
                span,
                stmts: vec![Stmt { span, kind }],
            };
        }
        block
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
        // `{{{` is one mistake.
        if self.recovery.bare_block != Some(self.pos) {
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.bare_block",
                    open,
                    "a block needs something in front of it, such as `if` or a component",
                )
            });
        }
        self.recovery.bare_block = Some(self.pos + 1);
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
        // What is wrong inside could mean something else without them.
        let mut found = self.diagnostics.iter().rev().take(16);
        if found.any(|d| d.is_error() && d.span.start >= first.end && d.span.end <= last.start) {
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

/// Whether `expr` can stand before `=` as far as its form goes.
fn assignable(expr: &Expr) -> bool {
    !matches!(
        expr.kind,
        ExprKind::Binary(..)
            | ExprKind::Unary(..)
            | ExprKind::Is(..)
            | ExprKind::Range { .. }
            | ExprKind::Lambda(_)
            | ExprKind::Quantifier(_)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::Raw(_)
    )
}
