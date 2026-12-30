//! Makes code simpler while going through it once from start to end: puts in what is known about locals, evaluates what is constant,
//! picks branches, and puts small functions in place of their calls.
//!
//! What it leaves unused is taken out by [`super::cleanup`].

use mosaic_base::{Idx, IndexVec, Span, Symbol};

use super::eval::Eval;
use super::facts::Uses;
use super::shape::{
    always_fits, as_bool, binds, block, boolean, each_operand, has_defer, has_only_operands,
    splice, take, void,
};
use super::tail::{never_goes_on, stmt_never_goes_on};
use super::value::{Value, from_expr, is_constant, is_scalar, to_expr};
use super::{Cx, inline::Inlined};
use crate::{
    Arm, BinaryOp, Conversion, Expr, ExprKind, FuncId, Iter, Local, LocalId, Pattern, Place,
    PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId, TypeTable, UnaryOp,
    visit::{VisitorMut, write},
};

mod branches;
mod operators;

use branches::{Fit, never_holds};

/// What is known about a local that never changes.
#[derive(Clone, Default)]
pub(super) enum Known {
    /// Nothing; its value may still be in [`Body::values`].
    #[default]
    Nothing,
    /// The same as another one that never changes either.
    Copy(LocalId),
    /// A constant that costs nothing to repeat.
    Scalar(Expr),
    /// A function value, with captures that cost nothing to repeat.
    Closure(FuncId, Vec<Expr>),
    /// A struct or tuple that was split into these locals.
    Parts(Vec<LocalId>),
}

/// A body being simplified.
pub(super) struct Body<'a> {
    pub cx: &'a Cx<'a>,
    pub locals: IndexVec<LocalId, Local>,
    /// Locals that keep their first value.
    pub fixed: Vec<bool>,
    /// Locals whose fields are read, but never the whole.
    pub projected: Vec<bool>,
    known: Vec<Known>,
    values: super::eval::Locals,
    /// How many inlined functions are around the place being looked at.
    pub depth: u32,
    /// How much inlining may still add.
    pub room: u32,
}

impl<'a> Body<'a> {
    /// Simplifies a body, or the expression of a code.
    pub fn run(cx: &'a Cx<'a>, locals: &mut IndexVec<LocalId, Local>, e: &mut Expr) {
        let mut body = Self {
            cx,
            locals: std::mem::take(locals),
            fixed: Vec::new(),
            projected: Vec::new(),
            known: Vec::new(),
            values: Vec::new(),
            depth: 0,
            room: cx.budget.growth + super::facts::size(e),
        };
        body.look_at(e, body.locals.len());
        body.expr(e);
        *locals = body.locals;
    }

    /// Adds what has to be known about `count` more locals, used in `e` by numbers from 0.
    pub fn look_at(&mut self, e: &Expr, count: usize) {
        let uses = Uses::of(self.cx.facts, count, e);
        self.fixed
            .extend(uses.locals.iter().map(|u| u.is_constant()));
        self.projected.extend(
            uses.locals
                .iter()
                .map(|u| u.reads > 0 && u.reads == u.parts),
        );
        self.known.resize(self.fixed.len(), Known::Nothing);
        self.values.resize(self.fixed.len(), None);
    }

    fn fresh(&mut self, name: Symbol, ty: TyId, span: Span) -> LocalId {
        self.fixed.push(true);
        self.projected.push(false);
        self.known.push(Known::Nothing);
        self.values.push(None);
        self.locals.push(Local {
            name,
            ty,
            mutable: false,
            span,
        })
    }

    // Statements

    /// Simplifies a statement and adds what is left of it to `out`.
    fn stmt(&mut self, s: Stmt, out: &mut Vec<Stmt>) {
        let span = s.span;
        let mut push = |kind| out.push(Stmt { kind, span });
        match s.kind {
            StmtKind::Let(id, mut value) => {
                self.expr(&mut value);
                self.bind(id, value, span, out);
            }
            StmtKind::LetPattern(pattern, mut value, or_else) => {
                self.expr(&mut value);
                splice(&mut value, out);
                if value.ty == TypeTable::NEVER {
                    out.push(Stmt {
                        kind: StmtKind::Expr(value),
                        span,
                    });
                    return;
                }
                self.make_plain(&mut value);
                if self.fit(&pattern, &value) == Fit::Yes {
                    self.take_apart(pattern, value, span, out);
                    return;
                }
                let or_else = or_else.map(|mut e| {
                    self.expr(&mut e);
                    e
                });
                out.push(Stmt {
                    kind: StmtKind::LetPattern(pattern, value, or_else),
                    span,
                });
            }
            StmtKind::Assign(mut place, mut value) => {
                self.place(&mut place);
                self.expr(&mut value);
                if !place.path.iter().any(|s| !matches!(s, PlaceStep::Field(_))) {
                    splice(&mut value, out);
                }
                out.push(Stmt {
                    kind: StmtKind::Assign(place, value),
                    span,
                });
            }
            StmtKind::AssignOp(op, mut place, mut value) => {
                self.place(&mut place);
                self.expr(&mut value);
                push(StmtKind::AssignOp(op, place, value));
            }
            StmtKind::Expr(mut e) => {
                self.expr(&mut e);
                splice(&mut e, out);
                if !self.droppable(&e) {
                    out.push(Stmt {
                        kind: StmtKind::Expr(e),
                        span,
                    });
                }
            }
            StmtKind::Return(value) => {
                let value = value.map(|mut e| {
                    self.expr(&mut e);
                    splice(&mut e, out);
                    e
                });
                out.push(Stmt {
                    kind: StmtKind::Return(value),
                    span,
                });
            }
            StmtKind::Break | StmtKind::Continue => push(s.kind),
            StmtKind::While(mut cond, mut body) => {
                self.expr(&mut cond);
                if as_bool(&cond) == Some(false) {
                    return;
                }
                if never_holds(&cond) {
                    push(StmtKind::Expr(cond));
                    return;
                }
                self.expr(&mut body);
                push(StmtKind::While(cond, body));
            }
            StmtKind::For {
                pattern,
                mut iter,
                mut body,
            } => {
                match &mut iter {
                    Iter::Value(value) => {
                        self.expr(value);
                        splice(value, out);
                        if is_empty(value) {
                            return;
                        }
                        if value.ty == TypeTable::NEVER {
                            out.push(Stmt {
                                kind: StmtKind::Expr(take(value)),
                                span,
                            });
                            return;
                        }
                    }
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    } => {
                        self.expr(start);
                        self.expr(end);
                        splice(start, out);
                        if self.is_inert(start) {
                            splice(end, out);
                        }
                        if start.ty == TypeTable::NEVER
                            || (self.is_inert(start) && end.ty == TypeTable::NEVER)
                        {
                            let never = if start.ty == TypeTable::NEVER {
                                start
                            } else {
                                end
                            };
                            out.push(Stmt {
                                kind: StmtKind::Expr(take(never)),
                                span,
                            });
                            return;
                        }
                        let constant = |e: &Expr| self.value(e);
                        if let (Some(Value::Int(a)), Some(Value::Int(b))) =
                            (constant(start), constant(end))
                            && (a > b || (a == b && *exclusive))
                        {
                            return;
                        }
                    }
                }
                self.expr(&mut body);
                out.push(Stmt {
                    kind: StmtKind::For {
                        pattern,
                        iter,
                        body,
                    },
                    span,
                });
            }
            StmtKind::Defer(mut e) => {
                self.expr(&mut e);
                push(StmtKind::Defer(e));
            }
            StmtKind::Expect(mut e) => {
                self.expected(&mut e);
                push(StmtKind::Expect(e));
            }
        }
    }

    /// The condition of an `expect`. What a failure shows depends on how it is written, so that stays the same, also in the parts of an `&&`.
    fn expected(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Local(_) | ExprKind::Field(..) => self.expr(e),
            ExprKind::And(a, b) => {
                self.expected(a);
                self.expected(b);
            }
            _ => write::walk_expr(self, e),
        }
    }

    /// Sets a local, remembering what can be known about it.
    pub fn bind(&mut self, id: LocalId, mut value: Expr, span: Span, out: &mut Vec<Stmt>) {
        splice(&mut value, out);
        if never_goes_on(&value) {
            out.push(Stmt {
                kind: StmtKind::Expr(value),
                span,
            });
            return;
        }
        let i = id.index();
        if self.fixed[i] {
            self.values[i] = self.value(&value);
            if is_scalar(&value) {
                self.known[i] = Known::Scalar(value.clone());
            }
            match &mut value.kind {
                ExprKind::Local(other) if self.fixed[other.index()] => {
                    self.known[i] = Known::Copy(*other);
                }
                ExprKind::Closure(func, captures) => {
                    for capture in captures.iter_mut() {
                        if !self.is_inert(capture) {
                            let local = self.fresh("".into(), capture.ty, capture.span);
                            let new = Expr::new(ExprKind::Local(local), capture.ty, capture.span);
                            let old = std::mem::replace(capture, new);
                            self.bind(local, old, span, out);
                            // What was found out about it is as good as itself.
                            self.expr(capture);
                        }
                    }
                    self.known[i] = Known::Closure(*func, captures.clone());
                }
                ExprKind::Struct(parts) | ExprKind::Tuple(parts) if self.projected[i] => {
                    let name = self.locals[id].name;
                    let parts = std::mem::take(parts);
                    let locals = parts.into_iter().map(|part| {
                        let local = self.fresh(name, part.ty, part.span);
                        self.bind(local, part, span, out);
                        local
                    });
                    self.known[i] = Known::Parts(locals.collect());
                    return;
                }
                _ => {}
            }
        }
        out.push(Stmt {
            kind: StmtKind::Let(id, value),
            span,
        });
    }

    /// Simplifies statements up to the first one that nothing follows. Says whether there is one.
    fn stmts(&mut self, stmts: Vec<Stmt>, out: &mut Vec<Stmt>) -> bool {
        for s in stmts {
            self.stmt(s, out);
            if out.last().is_some_and(stmt_never_goes_on) {
                return true;
            }
        }
        false
    }

    fn block(&mut self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let ExprKind::Block(stmts, value) = &mut e.kind else {
            return;
        };
        let (stmts, value) = (std::mem::take(stmts), value.take());
        let mut out = Vec::with_capacity(stmts.len());
        if self.stmts(stmts, &mut out) {
            let ty = if ty == TypeTable::VOID && value.is_none() {
                ty
            } else {
                TypeTable::NEVER
            };
            *e = Expr::new(ExprKind::Block(out, None), ty, span);
            return;
        }
        let value = value.map(|mut value| {
            self.expr(&mut value);
            *value
        });
        *e = self.finish(out, value, ty, span);
    }

    /// Puts a block together. One with a `defer` keeps its value apart from the statements.
    pub fn finish(&self, out: Vec<Stmt>, value: Option<Expr>, ty: TyId, span: Span) -> Expr {
        if has_defer(&out) {
            return Expr::new(ExprKind::Block(out, value.map(Box::new)), ty, span);
        }
        block(out, value, ty, span)
    }

    // Expressions

    fn replace_local(&self, e: &mut Expr) {
        let ExprKind::Local(id) = &e.kind else { return };
        match &self.known[id.index()] {
            Known::Copy(other) => e.kind = ExprKind::Local(*other),
            // The type stays, since a constant of a type that never has a value could stand in for any.
            Known::Scalar(value) => {
                let span = e.span;
                *e = value.clone();
                e.span = span;
            }
            _ => {}
        }
    }

    /// Whether this costs nothing, and gives the same wherever it is evaluated.
    pub fn is_inert(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(id) => self.fixed[id.index()],
            _ => is_scalar(e),
        }
    }

    pub fn droppable(&self, e: &Expr) -> bool {
        self.cx.droppable(e)
    }

    /// The value of an expression that is a constant, or stands for one.
    pub fn value(&self, e: &Expr) -> Option<Value> {
        match &e.kind {
            ExprKind::Local(id) => self.values[id.index()].clone(),
            ExprKind::Global(id) => self.cx.globals.get(id.index())?.clone(),
            ExprKind::Cell(id) => self.cx.cells.get(id.index())?.clone(),
            ExprKind::Closure(id, captures) => {
                let captures = captures.iter().map(|c| self.value(c));
                let captures: Option<Vec<Value>> = captures.collect();
                Some(Value::Func(*id, captures?.into(), Default::default()))
            }
            _ if is_constant(e) => from_expr(self.cx.program, e),
            _ => None,
        }
    }

    /// Replaces the expression by its value when all it depends on is known.
    fn fold(&mut self, e: &mut Expr) -> bool {
        let worth_it = match &e.kind {
            ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::Field(..)
            | ExprKind::Concat(_)
            | ExprKind::Call(..)
            | ExprKind::CallValue(..)
            | ExprKind::CheckRefined(..) => true,
            ExprKind::Convert(c, _) => !matches!(c, Conversion::Refine | Conversion::TextView),
            _ => false,
        };
        if !worth_it || !each_operand(e, |a| self.is_known(a)) {
            return false;
        }
        let mut eval = Eval::new(self.cx.program, self.cx.globals, self.cx.fuel());
        eval.cells = self.cx.cells;
        let before = eval.fuel;
        let value = eval.run(e, &mut self.values);
        self.cx.spent(before - eval.fuel);
        let Ok(value) = value else { return false };
        self.write_down(&value, e, self.cx.budget.value)
    }

    fn is_known(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(id) => self.values[id.index()].is_some(),
            ExprKind::Global(id) => self.cx.globals.get(id.index()).is_some_and(Option::is_some),
            ExprKind::Cell(id) => self.cx.cells.get(id.index()).is_some_and(Option::is_some),
            ExprKind::Closure(_, captures) => captures.iter().all(|c| self.is_known(c)),
            _ => is_constant(e),
        }
    }

    fn write_down(&self, value: &Value, e: &mut Expr, most: usize) -> bool {
        if value.size(most).is_none() {
            return false;
        }
        match to_expr(self.cx.program, value, e.ty, e.span) {
            Some(new) => {
                *e = new;
                true
            }
            None => false,
        }
    }

    /// Writes a known value of a local or constant down, so that patterns can look into it.
    fn make_plain(&self, e: &mut Expr) {
        if let ExprKind::Local(_) | ExprKind::Global(_) | ExprKind::Cell(_) = &e.kind
            && let Some(value) = self.value(e)
        {
            self.write_down(&value, e, 16);
        }
    }

    /// Moves statements in front of an expression out of its operands, as far as nothing is evaluated before them.
    fn hoist(&self, e: &mut Expr) {
        let mut out = Vec::new();
        let mut never = None;
        each_operand(e, |operand| {
            splice(operand, &mut out);
            if operand.ty == TypeTable::NEVER {
                never = Some(take(operand));
                return false;
            }
            self.is_inert(operand)
        });
        if never.is_some() {
            // Nothing came before it that matters, and nothing comes after it.
            *e = block(out, never, e.ty, e.span);
            return;
        }
        if !out.is_empty() {
            let (ty, span) = (e.ty, e.span);
            *e = block(out, Some(take(e)), ty, span);
        }
    }

    // Calls

    fn call(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        if self.fold(e) {
            return;
        }
        let (func, captures) = match &e.kind {
            ExprKind::Call(func, ..) => (*func, None),
            ExprKind::CallValue(callee, _) => match &callee.kind {
                ExprKind::Closure(func, captures) => (*func, Some(captures.clone())),
                ExprKind::Local(id) => match &self.known[id.index()] {
                    Known::Closure(func, captures) => (*func, Some(captures.clone())),
                    _ => return self.hoist(e),
                },
                _ => return self.hoist(e),
            },
            _ => return self.hoist(e),
        };
        let args: &[Expr] = match &e.kind {
            ExprKind::Call(_, _, args) | ExprKind::CallValue(_, args) => args,
            _ => &[],
        };
        if captures.is_none()
            && let Some(value) = self.always(func, args)
        {
            *e = Expr {
                span: e.span,
                ..value
            };
            return;
        }
        // A call on a value of a service implementation runs elsewhere.
        if args.len() > self.cx.program.funcs[func].params as usize {
            return self.hoist(e);
        }
        let Some(Inlined { locals, body }) = self.inlined(func, args, captures.is_some()) else {
            return self.hoist(e);
        };
        let args = match take(e) {
            Expr {
                kind: ExprKind::Call(_, _, args) | ExprKind::CallValue(_, args),
                ..
            } => args,
            other => {
                *e = other;
                return;
            }
        };
        let first = self.locals.len();
        let (ty, span) = (self.cx.program.funcs[func].ret, e.span);
        self.look_at(&body, locals.len());
        self.locals.raw.extend(locals.raw);
        let mut body = body;
        Shift(first as u32).expr(&mut body);
        let mut out = Vec::new();
        // The captures were evaluated when the function value was made, and are inert by now or evaluated first.
        let values = captures.unwrap_or_default().into_iter().chain(args);
        for (i, value) in values.enumerate() {
            let span = value.span;
            self.bind(LocalId::new(first + i), value, span, &mut out);
        }
        self.depth += 1;
        self.expr(&mut body);
        self.depth -= 1;
        *e = block(out, Some(body), ty, span);
    }

    /// The function that a function value is known to be.
    pub fn closure(&self, e: &Expr) -> Option<FuncId> {
        match &e.kind {
            ExprKind::Closure(func, _) => Some(*func),
            ExprKind::Local(id) => match &self.known[id.index()] {
                Known::Closure(func, _) => Some(*func),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Whether there is certainly nothing to go through.
fn is_empty(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::List(items) => items.is_empty(),
        ExprKind::Map(entries) => entries.is_empty(),
        ExprKind::Const(crate::Const::Str(s)) => s.as_str().is_empty(),
        _ => false,
    }
}

/// Adds a number to every local.
struct Shift(u32);

impl VisitorMut for Shift {
    fn local(&mut self, id: &mut LocalId) {
        id.0 += self.0;
    }
}

impl VisitorMut for Body<'_> {
    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Const(_) | ExprKind::None => {}
            ExprKind::Local(_) => self.replace_local(e),
            ExprKind::Global(id) => {
                if let Some(Some(value)) = self.cx.globals.get(id.index()) {
                    self.write_down(&value.clone(), e, 1);
                }
            }
            ExprKind::Cell(id) => {
                if let Some(Some(value)) = self.cx.cells.get(id.index()) {
                    self.write_down(&value.clone(), e, 1);
                }
            }
            ExprKind::Token(id) => {
                if let Some(Some(value)) = self.cx.tokens.get(id.index()) {
                    self.write_down(&value.clone(), e, self.cx.budget.value);
                }
            }
            ExprKind::Block(..) => self.block(e),
            ExprKind::If(..) => self.branch(e),
            ExprKind::Match(..) => self.cases(e),
            ExprKind::And(..) | ExprKind::Or(..) => self.logic(e),
            ExprKind::Call(..) | ExprKind::CallValue(..) => self.call(e),
            ExprKind::Field(..) => self.field(e),
            ExprKind::Is(..) => self.test(e),
            _ => {
                write::walk_expr(self, e);
                if let ExprKind::Concat(_) = &e.kind {
                    self.text(e);
                }
                // What surely stops has no items that could be asked about.
                if let ExprKind::Quantifier(q) = &mut e.kind
                    && q.domain.ty == TypeTable::NEVER
                {
                    *e = take(&mut q.domain);
                    return;
                }
                if !self.fold(e) {
                    self.operator(e);
                    if has_only_operands(e) {
                        self.hoist(e);
                    }
                }
            }
        }
    }

    /// Only comes here for statements outside of blocks, of which there are none.
    fn stmt(&mut self, s: &mut Stmt) {
        write::walk_stmt(self, s);
    }

    fn place(&mut self, place: &mut Place) {
        debug_assert!(match place.root {
            PlaceRoot::Local(id) => !self.fixed[id.index()],
            PlaceRoot::Cell(_) => true,
        });
        write::walk_place(self, place);
    }
}
