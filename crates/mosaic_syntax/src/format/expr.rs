//! Expressions.

use super::doc::{AssignStyle, MAX_WIDTH};
use super::walk::{Hug, ListStyle, Walker};
use crate::ast::{
    Arg, ArgKind, ArgMode, BinaryOp, Block, Call, Expr, ExprKind, Handler, Ident, Lambda, Param,
    Quantifier, Render, StmtKind, Use,
};
use crate::token::TokenKind as T;

impl<'a> Walker<'a> {
    /// An expression. Returns the bracket that can be broken if everything else stays on one line.
    pub fn expr(&mut self, expr: &'a Expr) -> Option<Hug> {
        self.expr_indented(expr, 1)
    }

    /// `indent` is for the lines after the first of an expression with operators.
    pub fn expr_indented(&mut self, expr: &'a Expr, indent: u8) -> Option<Hug> {
        match &expr.kind {
            ExprKind::Name(_)
            | ExprKind::SelfValue
            | ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Char(_) => self.any(),
            ExprKind::Number(_) | ExprKind::Color(_) => self.lower(),
            ExprKind::Str(_) => return self.string(expr),
            ExprKind::Implied(_) => {
                self.tok(T::Dot);
                self.any();
            }
            ExprKind::Member { .. }
            | ExprKind::Index(..)
            | ExprKind::Call(_)
            | ExprKind::Try(_) => return self.postfix(expr, indent),
            ExprKind::List(items) => {
                let style = if !are_mostly_short(items) {
                    ListStyle::Lines
                } else if self.is_table(items) {
                    ListStyle::Table
                } else {
                    ListStyle::Fill
                };
                let group = self.list_with(T::LBracket, T::RBracket, items, style, |w, item| {
                    w.expr(item);
                });
                return (!items.is_empty()).then_some(Hug {
                    at: group,
                    block: false,
                });
            }
            ExprKind::Map(entries) => return self.map(entries),
            ExprKind::Tuple(parts) => {
                let at = self.list(T::LParen, T::RParen, parts, |w, part| {
                    w.expr(part);
                });
                return Some(Hug { at, block: false });
            }
            ExprKind::Paren(inner) => self.paren(inner),
            ExprKind::Raw(text) => {
                self.any();
                self.space();
                return self.expr(text);
            }
            ExprKind::Unary(_, operand) => {
                self.any();
                self.expr(operand);
            }
            ExprKind::Await(operand) | ExprKind::Spawn(operand) => {
                self.any();
                self.space();
                self.expr(operand);
            }
            ExprKind::Binary(..) => self.binary(expr, indent),
            ExprKind::Range { start, end, .. } => {
                self.expr(start);
                self.any();
                self.expr(end);
            }
            ExprKind::Is(value, pattern) => {
                self.expr(value);
                self.space();
                self.tok(T::Is);
                self.space();
                self.pattern(pattern);
            }
            ExprKind::Lambda(lambda) => return self.lambda(lambda),
            ExprKind::If(inner) => {
                let group = self.open();
                let at = self.if_expr(inner);
                self.doc.close(group);
                return Some(Hug { at, block: false });
            }
            ExprKind::Match(inner) => return self.match_expr(inner),
            ExprKind::Block(block) => {
                self.block(block);
            }
            ExprKind::Views(block) => {
                let at = self.block(block);
                return Some(Hug { at, block: true });
            }
            ExprKind::Quantifier(quantifier) => self.quantifier(quantifier),
            ExprKind::Render(render) => self.render(render),
            ExprKind::Error => self.lost = true,
        }
        None
    }

    /// The value after `=` or `=>`, which may go on the next line as a whole.
    pub fn value(&mut self, value: &'a Expr) {
        let style = match &value.kind {
            ExprKind::Call(call) if call.args.as_deref().is_some_and(is_row_of_data) => {
                AssignStyle::Row
            }
            _ => style_of(value),
        };
        self.value_as(style, value);
    }

    /// The value of a function after `=`. That is never a row of a table.
    pub fn func_value(&mut self, value: &'a Expr) {
        self.value_as(style_of(value), value);
    }

    fn value_as(&mut self, style: AssignStyle, value: &'a Expr) {
        let assign = self.assign(style);
        let hug = self.expr_indented(value, u8::from(style != AssignStyle::Parts));
        self.doc.assigned(assign, hug.map(|hug| hug.at));
    }

    /// True for short values that are written in at least two rows of equal length, except for the last one.
    fn is_table(&self, items: &[Expr]) -> bool {
        // A line break before the comma ends up after it.
        let row = |item: &Expr| {
            let rest = &self.tokens[self.at..];
            let at = self.at + rest.partition_point(|t| t.span.start < item.span.start);
            self.starts_row(at)
        };
        // Line breaks in a comment don't count.
        let end = items.last().map_or(0, |last| last.span.end);
        let comments = self.comments[self.comment..].iter();
        if comments
            .take_while(|c| c.span.start < end)
            .any(|c| self.breaks_between(c.span.start, c.span.end) > 0)
        {
            return false;
        }
        let Some(columns) = items[1..].iter().position(row).map(|i| i + 1) else {
            return false;
        };
        let mut width = 0;
        for (i, item) in items.iter().enumerate() {
            if i > 0 && row(item) != (i % columns == 0) {
                return false;
            }
            width = if i % columns == 0 { 0 } else { width + 2 };
            width += match &item.kind {
                ExprKind::Unary(_, inner) => inner.span.len() + 1,
                _ => item.span.len(),
            };
            if width > MAX_WIDTH * 3 / 4 {
                return false;
            }
        }
        columns > 1
    }

    fn map(&mut self, entries: &'a [(Expr, Expr)]) -> Option<Hug> {
        if entries.is_empty() {
            self.tok(T::LBracket);
            self.tok(T::Colon);
            self.trail(0);
            self.tok(T::RBracket);
            return None;
        }
        let at = self.list(T::LBracket, T::RBracket, entries, |w, (key, value)| {
            w.expr(key);
            w.tok(T::Colon);
            w.space();
            w.expr(value);
        });
        Some(Hug { at, block: false })
    }

    fn paren(&mut self, inner: &'a Expr) {
        self.tok(T::LParen);
        let joined = std::mem::replace(&mut self.context.joined, true);
        self.expr(inner);
        self.trail(1);
        self.context.joined = joined;
        self.tok(T::RParen);
    }

    /// Operators of the same rank. If they don't fit on a line, it breaks before each of them, but inside the
    /// parentheses of a calculation only where it is full.
    fn binary(&mut self, expr: &'a Expr, indent: u8) {
        let ExprKind::Binary(op, _, last) = &expr.kind else {
            return;
        };
        let rank = op.precedence();
        let base = self.stack.len();
        let mut first = expr;
        // A `-` at the start of a line would start a new statement.
        let joined = self.context.joined;
        let mut breaks_before = false;
        while let ExprKind::Binary(op, left, _) = &first.kind
            && op.precedence() == rank
        {
            breaks_before |= joined || *op != BinaryOp::Sub;
            self.stack.push(first);
            first = left;
        }
        let outer = self.context;
        self.context.calculation = rank >= BinaryOp::BitOr.precedence();
        let nested = outer.calculation && self.context.calculation;
        let product = rank == BinaryOp::Mul.precedence();
        let breaks = if product && (nested || is_sum_in_parens(last)) {
            Breaks::Never
        } else if nested {
            self.context.filled = true;
            Breaks::WhereFull
        } else {
            Breaks::Everywhere
        };
        let indent = match breaks {
            Breaks::Never => 0,
            Breaks::WhereFull => u8::from(!outer.filled),
            Breaks::Everywhere => indent,
        };
        let group = (!nested).then(|| self.open());
        self.expr(first);
        self.doc.indent(indent);
        while self.stack.len() > base {
            let Some(ExprKind::Binary(op, _, right)) = self.stack.pop().map(|e| &e.kind) else {
                break;
            };
            let glued = *op == BinaryOp::Sub && !joined;
            match breaks {
                Breaks::WhereFull if !glued => self.fill(),
                Breaks::Everywhere if !glued => self.line(1),
                _ => self.space(),
            }
            self.any();
            if *op == BinaryOp::Shr {
                self.any();
            }
            if glued && !breaks_before {
                self.line(1);
            } else {
                self.space();
            }
            self.expr(right);
        }
        self.doc.dedent(indent);
        if let Some(group) = group {
            self.doc.close(group);
        }
        self.context = outer;
    }

    // Suffixes.

    /// `a.b(c)[d]?` and so on. A chain of calls breaks before every `.`.
    fn postfix(&mut self, expr: &'a Expr, indent: u8) -> Option<Hug> {
        let base = self.stack.len();
        let mut first = expr;
        loop {
            let inner = match &first.kind {
                ExprKind::Member { object, .. } => object,
                ExprKind::Index(object, _) | ExprKind::Try(object) => object,
                ExprKind::Call(call) => &call.callee,
                _ => break,
            };
            self.stack.push(first);
            first = inner;
        }
        let Some(chain) = self.chain_start(first, base) else {
            self.expr(first);
            let mut hug = None;
            while self.stack.len() > base {
                hug = self.pop_suffix();
            }
            return hug;
        };
        let group = self.open();
        self.expr(first);
        while self.stack.len() > chain {
            self.pop_suffix();
        }
        self.doc.indent(indent);
        let mut hug = None;
        let mut after_call = true;
        while let Some(link) = self.stack[base..].last() {
            let member = matches!(link.kind, ExprKind::Member { .. });
            // `.0` can't start a line, because it looks like a number there.
            if !member || self.nth(1) != T::Number {
                if member && after_call {
                    self.line(0);
                }
                after_call = !member;
            }
            hug = self.pop_suffix();
        }
        self.doc.dedent(indent);
        self.doc.close(group);
        let hug = hug.filter(|hug| hug.block);
        if let Some(hug) = hug {
            self.doc.hug(group, hug.at);
        }
        hug
    }

    /// Where a chain of at least two calls starts: the length of the stack of suffixes there. What comes before
    /// is the subject of the chain, such as `self.items` or `Color.of(x)`.
    fn chain_start(&self, first: &Expr, base: usize) -> Option<usize> {
        let is_call = |at: usize| at > base && matches!(self.stack[at - 1].kind, ExprKind::Call(_));
        let is_member =
            |at: usize| at > base && matches!(self.stack[at - 1].kind, ExprKind::Member { .. });
        // Suffixes are on the stack in reverse, so the next one is before `at`.
        let mut at = self.stack.len();
        let mut subject_ends = match &first.kind {
            ExprKind::Name(_) => {
                !self.src.as_bytes()[first.span.start as usize].is_ascii_uppercase()
            }
            ExprKind::SelfValue | ExprKind::Implied(_) => false,
            _ => true,
        };
        while at > base {
            if !is_member(at) {
                // `f(x)`, `a[i]` or `a?`
                subject_ends |= is_call(at);
                at -= 1;
            } else if is_call(at - 1) {
                if subject_ends {
                    break;
                }
                subject_ends = true;
                at -= 2;
            } else if subject_ends && at < self.stack.len() && !is_member(at + 1) {
                // The member of a result: `f(x).a`
                break;
            } else {
                subject_ends = true;
                at -= 1;
            }
        }
        let calls = self.stack[base..at]
            .windows(2)
            .filter(|pair| {
                matches!(
                    (&pair[0].kind, &pair[1].kind),
                    (ExprKind::Call(_), ExprKind::Member { .. })
                )
            })
            .count();
        (calls > 1).then_some(at)
    }

    fn pop_suffix(&mut self) -> Option<Hug> {
        match &self.stack.pop()?.kind {
            ExprKind::Member { .. } => {
                self.any();
                self.any();
                None
            }
            ExprKind::Try(_) => {
                self.any();
                None
            }
            ExprKind::Index(_, index) => {
                self.tok(T::LBracket);
                let context = self.enter(true);
                self.expr(index);
                self.trail(1);
                self.context = context;
                self.tok(T::RBracket);
                None
            }
            ExprKind::Call(call) => self.call(call),
            _ => {
                self.lost = true;
                None
            }
        }
    }

    /// Everything after the name of what is called.
    fn call(&mut self, call: &'a Call) -> Option<Hug> {
        self.type_args(&call.type_args);
        let mut hug = None;
        if let Some(args) = &call.args {
            hug = self.args(args, call.children.is_none());
        }
        if let Some(children) = &call.children {
            self.space();
            let at = self.block(children);
            hug = Some(Hug { at, block: false });
        }
        hug
    }

    // Arguments.

    /// `(a, b: c, on d => e)`
    pub fn args(&mut self, args: &'a [Arg], may_hug: bool) -> Option<Hug> {
        let mut last = None;
        let mut comment = 0;
        let start = self.doc.mark();
        let group = self.list(T::LParen, T::RParen, args, |w, arg| {
            last = w.arg(arg);
            comment = w.comment;
        });
        if args.is_empty() {
            return None;
        }
        if is_row_of_data(args) && !self.doc.breaks_since(start) {
            self.doc.stiffen(group);
        }
        // Comments after the last argument need the line that it ends on.
        if let Some(hug) = last
            && may_hug
            && comment == self.comment
            && (hug.block || args.len() == 1)
        {
            self.doc.hug(group, hug.at);
            if hug.block {
                return Some(hug);
            }
        }
        Some(Hug {
            at: group,
            block: false,
        })
    }

    fn arg(&mut self, arg: &'a Arg) -> Option<Hug> {
        match &arg.kind {
            ArgKind::Value { name, mode, value } => {
                if name.is_some() {
                    self.any();
                    self.tok(T::Colon);
                    self.space();
                }
                if *mode != ArgMode::Plain {
                    self.any();
                    if *mode != ArgMode::Lent {
                        self.space();
                    }
                }
                self.expr(value)
            }
            ArgKind::On(handler) => self.handler(handler),
            ArgKind::Use(inner) => {
                self.use_style(inner);
                None
            }
            ArgKind::When(..) => {
                self.when_arg(&arg.kind);
                None
            }
        }
    }

    pub fn use_style(&mut self, inner: &'a Use) {
        self.tok(T::Use);
        self.space();
        self.path(inner.name.parts.len());
        if let Some(args) = &inner.args {
            self.args(args, true);
        }
    }

    /// `on click(x) => save()`, `on click { … }` or `on click`
    pub fn handler(&mut self, handler: &'a Handler) -> Option<Hug> {
        self.tok(T::On);
        self.space();
        self.any();
        if handler.passed_on {
            return None;
        }
        if self.only_passes_on(handler) {
            let end = handler.span.end;
            while !self.lost && self.next_start() < end {
                self.skip(self.next());
            }
            self.prev_end = end;
            return None;
        }
        if self.next() == T::LParen {
            self.list(T::LParen, T::RParen, &handler.params, Self::param);
        }
        if let Some(guard) = &handler.guard {
            self.space();
            self.tok(T::If);
            self.space();
            self.condition(&guard.cond);
        }
        self.arrow_or_block(&handler.body, handler.arrow)
    }

    /// `on open(e) => open(e)` means the same as `on open`, if `open` is an event of the component around.
    fn only_passes_on(&self, handler: &Handler) -> bool {
        let name = handler.event.name;
        let [stmt] = &handler.body.stmts[..] else {
            return false;
        };
        let StmtKind::Expr(Expr {
            kind: ExprKind::Call(call),
            ..
        }) = &stmt.kind
        else {
            return false;
        };
        let args = call.args.as_deref().unwrap_or_default();
        let is_same = |(arg, param): (&Arg, &Param)| match &arg.kind {
            ArgKind::Value {
                name: None,
                mode: ArgMode::Plain,
                value,
            } => matches!(value.kind, ExprKind::Name(name) if name == param.name.name),
            _ => false,
        };
        handler.arrow
            && handler.guard.is_none()
            && name != "key"
            && matches!(call.callee.kind, ExprKind::Name(called) if called == name)
            && self.events.contains(&name)
            && call.type_args.is_empty()
            && call.args.is_some()
            && call.children.is_none()
            && args.len() == handler.params.len()
            && args.iter().zip(&handler.params).all(is_same)
            && !self.has_comment_before(handler.span.end)
    }

    /// The body of a handler or an arm.
    pub fn arrow_or_block(&mut self, body: &'a Block, arrow: bool) -> Option<Hug> {
        self.space();
        if arrow {
            self.tok(T::FatArrow);
            self.arrow_body(body);
            None
        } else {
            // `=> { … }` means the same as `{ … }`.
            if self.next() == T::FatArrow {
                let between = self.next_start()..self.start_of(1);
                let mut comments = self.comments[self.comment..].iter();
                let next = comments.find(|c| c.span.start >= between.start);
                if next.is_some_and(|c| c.span.start < between.end) {
                    // It is about the body, and there it stands best after the `=>`.
                    self.tok(T::FatArrow);
                    self.space();
                } else {
                    self.skip(T::FatArrow);
                }
            }
            let at = self.block(body);
            Some(Hug { at, block: false })
        }
    }

    /// One statement after `=>`.
    fn arrow_body(&mut self, body: &'a Block) {
        let [stmt] = &body.stmts[..] else {
            self.lost = true;
            return;
        };
        if let StmtKind::Expr(value) = &stmt.kind {
            self.value(value);
        } else {
            let assign = self.assign(AssignStyle::Start);
            self.stmt(stmt);
            self.doc.assigned(assign, None);
        }
    }

    fn lambda(&mut self, lambda: &'a Lambda) -> Option<Hug> {
        if lambda.is_async {
            self.tok(T::Async);
            self.space();
        }
        let close = if self.nth(2) == T::Comma { 3 } else { 2 };
        if self.next() != T::LParen {
            self.any();
        } else if self.nth(close) == T::RParen
            && lambda.params.len() == 1
            && !self.has_comment_before(self.start_of(close))
        {
            // `(x) => y` is `x => y`.
            self.skip(T::LParen);
            self.any();
            if self.next() == T::Comma {
                self.skip(T::Comma);
            }
            self.skip(T::RParen);
        } else {
            self.list(T::LParen, T::RParen, &lambda.params, |w, param| {
                w.param(param);
            });
        }
        self.space();
        self.tok(T::FatArrow);
        match &lambda.body.kind {
            ExprKind::Block(block) if self.next() == T::LBrace => {
                self.space();
                let at = self.block(block);
                Some(Hug { at, block: true })
            }
            ExprKind::Block(block) => {
                self.arrow_body(block);
                None
            }
            // The body ends in braces, which can open on the line of the parameters.
            ExprKind::Match(_) | ExprKind::If(_) => self.lambda_with_braces(&lambda.body),
            ExprKind::Call(call) if call.children.is_some() => {
                self.lambda_with_braces(&lambda.body)
            }
            _ => {
                self.value(&lambda.body);
                None
            }
        }
    }

    fn lambda_with_braces(&mut self, body: &'a Expr) -> Option<Hug> {
        self.space();
        self.expr(body).map(|hug| Hug { block: true, ..hug })
    }

    // Other expressions.

    fn quantifier(&mut self, quantifier: &'a Quantifier) {
        let group = self.open();
        self.any();
        self.space();
        self.names(&quantifier.names);
        self.space();
        self.tok(T::In);
        self.space();
        self.expr_indented(&quantifier.domain, 2);
        if let Some(filter) = &quantifier.filter {
            self.space();
            self.tok(T::Where);
            self.space();
            self.expr_indented(filter, 2);
        }
        self.space();
        self.after_comment(T::LBrace);
        self.tok(T::LBrace);
        let context = self.enter(false);
        self.doc.indent(1);
        self.line(1);
        self.expr(&quantifier.body);
        self.trail(1);
        self.doc.dedent(1);
        self.line(1);
        self.context = context;
        self.tok(T::RBrace);
        self.doc.close(group);
    }

    /// `a, b, c`
    pub fn names(&mut self, names: &'a [Ident]) {
        for i in 0..names.len() {
            if i > 0 {
                self.comma();
                self.space();
            }
            self.any();
        }
    }

    fn render(&mut self, render: &'a Render) {
        self.tok(T::Render);
        self.space();
        self.expr(&render.view);
        let mut with = 0;
        while !self.lost {
            match self.next() {
                T::With if self.nth(1) == T::LBrace => {
                    // There can be more than one list, and the tree has them all in one.
                    let end = self.end_of_braces(1);
                    let count = render.with[with..]
                        .iter()
                        .take_while(|(name, _)| name.span.start < end)
                        .count();
                    self.space();
                    self.with(&render.with[with..with + count]);
                    with += count;
                }
                T::At if self.nth(1) == T::LParen => {
                    let Some(at) = &render.at else { break };
                    self.space();
                    self.tok(T::At);
                    self.space();
                    self.size(at);
                }
                _ => break,
            }
        }
    }

    /// `(640px, 384px)` after `at`. It has no place for a line to break, so that the arguments before it and the
    /// services after it break first.
    fn size(&mut self, size: &'a Expr) {
        // Those before the `(` are not in it.
        self.after_comment(T::LParen);
        let has_comment = self.has_comment_before(size.span.end);
        let parts = match &size.kind {
            ExprKind::Tuple(parts) if !has_comment && self.next() == T::LParen => parts,
            _ => {
                self.expr(size);
                return;
            }
        };
        self.tok(T::LParen);
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                self.tok(T::Comma);
                self.space();
            }
            self.expr(part);
        }
        if self.next() == T::Comma {
            self.skip(T::Comma);
        }
        self.tok(T::RParen);
    }

    /// `with { a: b, c }`
    pub fn with(&mut self, entries: &'a [(Ident, Option<Expr>)]) {
        self.tok(T::With);
        self.space();
        self.list(T::LBrace, T::RBrace, entries, |w, (_, value)| {
            w.any();
            if let Some(value) = value {
                w.tok(T::Colon);
                w.space();
                w.expr(value);
            }
        });
    }
}

/// Where a line can break before an operator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Breaks {
    Never,
    WhereFull,
    Everywhere,
}

/// True for `(a + b)`.
fn is_sum_in_parens(expr: &Expr) -> bool {
    let ExprKind::Paren(inner) = &expr.kind else {
        return false;
    };
    matches!(
        inner.kind,
        ExprKind::Binary(BinaryOp::Add | BinaryOp::Sub, ..)
    )
}

fn style_of(value: &Expr) -> AssignStyle {
    match &value.kind {
        ExprKind::Binary(..) => AssignStyle::Parts,
        ExprKind::Match(_) => AssignStyle::Braces,
        _ => AssignStyle::Start,
    }
}

/// True for `("name", "a long text")`: at most two literals, the last of them a long string. It stays on one line, and
/// the string can stick out, because breaking the line rarely makes such a string fit and hides the names.
fn is_row_of_data(args: &[Arg]) -> bool {
    let literal = |arg: &Arg| match &arg.kind {
        ArgKind::Value { mode, value, .. } if *mode == ArgMode::Plain => {
            is_literal(value).then(|| value.span.len())
        }
        _ => None,
    };
    let ends_in_text = |arg: &Arg| {
        let is_text = matches!(&arg.kind, ArgKind::Value { value, .. }
            if matches!(value.kind, ExprKind::Str(_) | ExprKind::Raw(_)));
        is_text && literal(arg).is_some_and(|len| len > 24)
    };
    args.len() < 3
        && args.last().is_some_and(ends_in_text)
        && args.iter().all(|arg| literal(arg).is_some())
}

fn is_literal(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Str(_) | ExprKind::Raw(_)) || is_short_literal(expr)
}

/// Whether the items of a list share lines: a few literals that are longer don't give each of the others its own line.
fn are_mostly_short(items: &[Expr]) -> bool {
    let short = items.iter().filter(|item| is_short_literal(item)).count();
    items.len() >= 4 && short * 2 > items.len() && items.iter().all(is_literal)
}

/// True for values of which many go on one line.
fn is_short_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Str(_) | ExprKind::Raw(_) => expr.span.len() <= 14,
        ExprKind::Number(_)
        | ExprKind::Char(_)
        | ExprKind::Color(_)
        | ExprKind::Bool(_)
        | ExprKind::None
        | ExprKind::Implied(_) => true,
        ExprKind::Unary(_, inner) => matches!(inner.kind, ExprKind::Number(_)),
        _ => false,
    }
}
