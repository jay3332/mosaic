//! Blocks and statements.

use super::walk::{Hug, Walker};
use crate::ast::{
    Arm, BinaryOp, Block, Condition, ConditionPart, Expr, ExprKind, If, Match, Stmt, StmtKind,
};
use crate::token::TokenKind as T;

/// A statement in braces stays on their line if it has no more columns than this.
const SHORT: u32 = 60;

/// An `if` with an `else` that isn't a value stays on one line if it has no more columns than this.
const SHORT_IF: u32 = 80;

impl<'a> Walker<'a> {
    /// `{ … }`. Returns the index of its group.
    pub fn block(&mut self, block: &'a Block) -> usize {
        let group = self.open();
        self.block_inside(block);
        self.doc.close(group);
        group
    }

    /// `{ … }`, which breaks when the current group does.
    fn block_inside(&mut self, block: &'a Block) {
        let braces = self.braces;
        self.braces(1, |w| {
            let start = w.doc.entries.len();
            w.stmts(&block.stmts);
            let short = block.stmts.len() < 2
                && w.braces == braces
                && w.doc.entries.len() > start
                && w.doc.width_since(start) <= SHORT;
            if !short {
                w.doc.force();
            }
        });
    }

    /// Braces around something, with `flat` spaces inside if it is on one line, or `{}`.
    pub fn braces(&mut self, flat: u8, inside: impl FnOnce(&mut Self)) {
        self.after_comment(T::LBrace);
        self.tok(T::LBrace);
        let context = self.enter(false);
        while self.next() == T::Semi {
            self.skip(T::Semi);
        }
        if self.next() != T::RBrace || self.has_comment() {
            self.doc.indent(1);
            inside(self);
            self.skip_semis();
            self.trail(flat);
            self.doc.dedent(1);
            self.line(flat);
            self.braces += 1;
        }
        self.context = context;
        self.tok(T::RBrace);
    }

    fn stmts(&mut self, stmts: &'a [Stmt]) {
        for (i, stmt) in stmts.iter().enumerate() {
            if i > 0 {
                self.end_stmt(&stmts[i - 1]);
            }
            self.line_between(1);
            self.annotations();
            self.stmt(stmt);
        }
    }

    /// Leaves out the `;` after a statement, unless what follows would continue it.
    pub fn end_stmt(&mut self, stmt: &Stmt) {
        if self.next() != T::Semi {
            return;
        }
        let ends_itself = match &stmt.kind {
            StmtKind::While(..) | StmtKind::For { .. } | StmtKind::Provide { .. } => true,
            StmtKind::Expr(value) => matches!(value.kind, ExprKind::If(_) | ExprKind::Match(_)),
            _ => false,
        };
        if !ends_itself {
            self.keep_semi();
        }
        self.skip_semis();
    }

    /// Adds a `;` if the source has one here, and a line break could not replace it.
    pub fn keep_semi(&mut self) {
        let mut n = 0;
        while self.nth(n) == T::Semi {
            n += 1;
        }
        if n > 0 && self.nth(n) == T::Dot {
            self.doc.text(";");
        }
    }

    pub fn stmt(&mut self, stmt: &'a Stmt) {
        match &stmt.kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::If(inner),
                ..
            }) => self.if_stmt(inner),
            StmtKind::Expr(value) => {
                self.expr(value);
            }
            StmtKind::Let {
                pattern,
                ty,
                value,
                or_else,
                ..
            } => {
                self.any();
                self.space();
                self.pattern(pattern);
                self.type_note(ty.as_ref());
                self.space();
                self.tok(T::Eq);
                self.value(value);
                if let Some(block) = or_else {
                    self.space();
                    self.tok(T::Else);
                    self.space();
                    self.block(block);
                }
            }
            StmtKind::Assign { target, op, value } => {
                self.expr(target);
                self.space();
                self.any();
                if *op == Some(BinaryOp::Shr) {
                    self.any();
                }
                self.value(value);
            }
            StmtKind::Return(value) => {
                self.tok(T::Return);
                if let Some(value) = value {
                    self.space();
                    self.expr(value);
                }
            }
            StmtKind::Break => self.tok(T::Break),
            StmtKind::Continue => self.tok(T::Continue),
            StmtKind::While(condition, body) => {
                let group = self.open();
                self.tok(T::While);
                self.space();
                self.condition(condition);
                self.space();
                self.block_inside(body);
                self.doc.close(group);
            }
            StmtKind::For {
                pattern,
                iter,
                key,
                body,
            } => {
                let group = self.open();
                let is_loop = self.next() == T::For;
                if is_loop {
                    self.tok(T::For);
                    self.space();
                    self.pattern(pattern);
                    self.space();
                    self.tok(T::In);
                    self.space();
                    self.expr_indented(iter, 2);
                }
                if let Some(key) = key {
                    if is_loop {
                        self.space();
                    }
                    self.tok(T::Key);
                    self.space();
                    self.expr_indented(key, 2);
                }
                self.space();
                self.block_inside(body);
                self.doc.close(group);
            }
            StmtKind::Provide { name, value, body } => {
                let group = self.open();
                self.tok(T::Provide);
                self.space();
                self.path(name.parts.len());
                self.space();
                self.tok(T::Eq);
                self.space();
                self.expr_indented(value, 2);
                self.space();
                self.block_inside(body);
                self.doc.close(group);
            }
            StmtKind::Defer(value) => {
                self.tok(T::Defer);
                self.space();
                self.body_or_expr(value);
            }
            StmtKind::Expect(value) => {
                self.tok(T::Expect);
                self.space();
                self.expr(value);
            }
            StmtKind::Go(_) => {
                self.tok(T::Go);
                self.space();
                self.any();
            }
        }
    }

    /// An expression, a block, or a statement without braces.
    fn body_or_expr(&mut self, value: &'a Expr) {
        match &value.kind {
            ExprKind::Block(block) if self.next() != T::LBrace => {
                if let [stmt] = &block.stmts[..] {
                    self.stmt(stmt);
                } else {
                    self.lost = true;
                }
            }
            _ => {
                self.expr(value);
            }
        }
    }

    /// What stands between `if` or `while` and the block.
    pub fn condition(&mut self, condition: &'a Condition) {
        let group = self.open();
        self.doc.indent(2);
        for (i, part) in condition.parts.iter().enumerate() {
            if i > 0 {
                self.comma();
                self.line(1);
            }
            match part {
                // Its group has the indentation already.
                ConditionPart::Expr(value) => {
                    self.expr_indented(value, 0);
                }
                ConditionPart::Let(pattern, value) => {
                    self.tok(T::Let);
                    self.space();
                    self.pattern(pattern);
                    self.space();
                    self.tok(T::Eq);
                    self.space();
                    self.expr_indented(value, 1);
                }
            }
        }
        self.doc.dedent(2);
        self.doc.close(group);
    }

    /// An `if` that is a statement, or a view. With `else` it is on one line only if that is easy to read.
    fn if_stmt(&mut self, inner: &'a If) {
        let group = self.open();
        self.if_expr(inner);
        let chained = self.doc.width_since(group) > SHORT_IF
            || matches!(&inner.or_else, Some(block) if is_if(block));
        if chained && inner.or_else.is_some() {
            self.doc.force();
        }
        self.doc.close(group);
    }

    /// `if a { … } else { … }`, whose blocks all break when the current group does. Returns the index of the first
    /// brace.
    pub fn if_expr(&mut self, inner: &'a If) -> usize {
        self.tok(T::If);
        self.space();
        self.condition(&inner.cond);
        self.space();
        let brace = self.doc.entries.len();
        self.block_inside(&inner.then);
        let Some(or_else) = &inner.or_else else {
            return brace;
        };
        if self.has_comment() && self.breaks_between(self.prev_end, self.comment_start) > 0 {
            // It is about what comes now.
            self.line(1);
        } else {
            self.space();
        }
        self.after_comment(T::Else);
        self.tok(T::Else);
        self.space();
        if self.next() == T::If
            && let [stmt] = &or_else.stmts[..]
            && let StmtKind::Expr(value) = &stmt.kind
            && let ExprKind::If(next) = &value.kind
        {
            self.if_expr(next);
        } else {
            self.block_inside(or_else);
        }
        brace
    }

    /// `match a { case b => c }`. Arms that are written on one line stay there if they fit.
    pub fn match_expr(&mut self, inner: &'a Match) -> Option<Hug> {
        let group = self.open();
        self.tok(T::Match);
        self.space();
        self.expr_indented(&inner.value, 2);
        self.space();
        let at = self.doc.entries.len();
        self.row(",", &inner.arms, Self::arm);
        self.doc.close(group);
        Some(Hug { at, block: false })
    }

    /// Braces around parts that stay on one line if they are written on one line and fit. Then `sign` stands between
    /// them.
    pub fn row<I>(
        &mut self,
        sign: &'static str,
        parts: &'a [I],
        mut part: impl FnMut(&mut Self, &'a I),
    ) {
        self.braces(1, |w| {
            if w.next_is_on_new_line() {
                w.doc.force();
            }
            for (i, item) in parts.iter().enumerate() {
                w.line_between(1);
                w.annotations();
                part(w, item);
                w.separate(sign, i + 1 < parts.len());
            }
        });
    }

    fn arm(&mut self, arm: &'a Arm) {
        self.tok(T::Case);
        self.space();
        self.pattern(&arm.pattern);
        if let Some(guard) = &arm.guard {
            self.space();
            self.tok(T::If);
            self.space();
            self.expr_indented(guard, 2);
        }
        self.arrow_or_block(&arm.body, arm.arrow);
    }

    /// ` = value`
    pub fn equals(&mut self, value: &'a Expr) {
        self.space();
        self.tok(T::Eq);
        self.value(value);
    }

    /// ` => value`
    pub fn arrow_value(&mut self, value: &'a Expr) {
        self.space();
        self.tok(T::FatArrow);
        self.value(value);
    }
}

/// True for the block that stands for `else if`, which has no braces of its own.
fn is_if(block: &Block) -> bool {
    matches!(&block.stmts[..], [Stmt { span, kind: StmtKind::Expr(value) }]
        if matches!(value.kind, ExprKind::If(_)) && span.start == block.span.start)
}
