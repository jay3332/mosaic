//! Makes code simpler while going through it once from start to end: puts in what is known about locals, evaluates what is constant,
//! picks branches, and puts small functions in place of their calls.
//!
//! What it leaves unused is taken out by [`super::cleanup`].

use mosaic_base::{Idx, IndexVec, Span, Symbol};

use super::eval::Eval;
use super::facts::Uses;
use super::shape::{
    always_fits, as_bool, binds, block, boolean, has_defer, has_only_operands, operands, splice, take, void,
};
use super::tail::{never_goes_on, stmt_never_goes_on};
use super::value::{Value, from_expr, is_constant, is_scalar, to_expr};
use super::{Cx, inline::Inlined};
use crate::{
    Arm, BinaryOp, Conversion, Expr, ExprKind, FuncId, Iter, Local, LocalId, Pattern, Place, PlaceRoot,
    PlaceStep, Stmt, StmtKind, Ty, TyId, TypeTable, UnaryOp,
    visit::{VisitorMut, write},
};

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
        self.fixed.extend(uses.locals.iter().map(|u| u.is_constant()));
        self.projected
            .extend(uses.locals.iter().map(|u| u.reads > 0 && u.reads == u.parts));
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
                        let constant = |e: &Expr| self.value(e);
                        if let (Some(Value::Int(a)), Some(Value::Int(b))) = (constant(start), constant(end))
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
                // A failure shows both sides of a comparison, so that has to stay one.
                match &mut e.kind {
                    ExprKind::Binary(_, a, b) => {
                        self.expr(a);
                        self.expr(b);
                    }
                    _ => self.expr(&mut e),
                }
                push(StmtKind::Expect(e));
            }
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
            match &mut value.kind {
                _ if is_scalar(&value) => self.known[i] = Known::Scalar(value.clone()),
                ExprKind::Local(other) if self.fixed[other.index()] => {
                    self.known[i] = Known::Copy(*other);
                }
                ExprKind::Closure(func, captures) => {
                    for capture in captures.iter_mut() {
                        if !self.is_inert(capture) {
                            let local = self.fresh(Symbol::default(), capture.ty, capture.span);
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
            let ty = if ty == TypeTable::VOID && value.is_none() { ty } else { TypeTable::NEVER };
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
        self.cx.facts.droppable(self.cx.program, e)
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
                Some(Value::Func(*id, captures?.into()))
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
        if !worth_it || !operands(e).iter().all(|a| self.is_known(a)) {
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
        for operand in operands(e) {
            splice(operand, &mut out);
            if !self.is_inert(operand) {
                break;
            }
        }
        if !out.is_empty() {
            let (ty, span) = (e.ty, e.span);
            *e = block(out, Some(take(e)), ty, span);
        }
    }

    fn logic(&mut self, e: &mut Expr) {
        let (ExprKind::And(a, b) | ExprKind::Or(a, b)) = &mut e.kind else {
            return;
        };
        // What is the result of `a` when `b` doesn't count.
        let decides = matches!(e.kind, ExprKind::Or(..));
        let (ExprKind::And(a, b) | ExprKind::Or(a, b)) = &mut e.kind else {
            return;
        };
        self.expr(a);
        match as_bool(a) {
            Some(known) if known == decides => {
                *e = take(a);
                return;
            }
            Some(_) => {
                self.expr(b);
                *e = take(b);
                return;
            }
            None => self.expr(b),
        }
        match as_bool(b) {
            Some(known) if known != decides => *e = take(a),
            Some(_) if self.droppable(a) => *e = take(b),
            _ => self.hoist(e),
        }
    }

    /// Simplifies a condition, and moves what it always does first to `out`.
    fn condition(&mut self, cond: &mut Expr, out: &mut Vec<Stmt>) {
        splice(cond, out);
        match &mut cond.kind {
            ExprKind::And(a, b) => {
                self.condition(a, out);
                if as_bool(a) == Some(true) {
                    // What `a` binds may say more about `b`.
                    self.expr(b);
                    *cond = take(b);
                    self.condition(cond, out);
                }
            }
            ExprKind::Is(value, pattern) if binds(pattern) => {
                self.make_plain(value);
                if self.fit(pattern, value) == Fit::Yes {
                    let (value, span) = (take(value), cond.span);
                    let pattern = std::mem::replace(&mut **pattern, Pattern::Any);
                    self.take_apart(pattern, value, span, out);
                    *cond = boolean(true, span);
                }
            }
            _ => {}
        }
    }

    fn branch(&mut self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let ExprKind::If(cond, then, or_else) = &mut e.kind else {
            return;
        };
        let mut before = Vec::new();
        self.expr(cond);
        self.condition(cond, &mut before);
        if let ExprKind::Unary(UnaryOp::Not, inner) = &mut cond.kind
            && let Some(or_else) = or_else
        {
            **cond = take(inner);
            std::mem::swap(then, or_else);
        }
        if let Some(known) = as_bool(cond) {
            let taken = if known { Some(take(then)) } else { or_else.take().map(|e| *e) };
            let mut taken = taken.unwrap_or_else(|| void(span));
            self.expr(&mut taken);
            *e = block(before, Some(taken), ty, span);
            return;
        }
        // A test of something that is made right here in one of two ways.
        if let ExprKind::Is(value, pattern) = &mut cond.kind
            && matches!(value.kind, ExprKind::If(..))
        {
            let mut other = or_else.take().unwrap_or_else(|| Box::new(void(span)));
            let arms = vec![
                Arm { pattern: std::mem::replace(&mut **pattern, Pattern::Any), guard: None, body: take(then) },
                Arm { pattern: Pattern::Any, guard: None, body: take(&mut other) },
            ];
            let mut value = take(value);
            let mut arms: Vec<Option<Arm>> = arms.into_iter().map(Some).collect();
            if self.each_leaf_fits(&value, &arms) {
                self.push_into(&mut value, &mut arms, ty);
                *e = value;
                self.expr(e);
                let e_ = take(e);
                *e = block(before, Some(e_), ty, span);
                return;
            }
            let mut arms = arms.into_iter().flatten();
            let (Some(first), Some(second)) = (arms.next(), arms.next()) else {
                return;
            };
            **cond = Expr::new(ExprKind::Is(Box::new(value), Box::new(first.pattern)), TypeTable::BOOL, cond.span);
            **then = first.body;
            *or_else = Some(Box::new(second.body));
        }
        self.expr(then);
        if let Some(e) = or_else {
            self.expr(e);
            if ty == TypeTable::VOID && matches!(e.kind, ExprKind::Const(_)) {
                *or_else = None;
            }
        }
        let same = match (as_bool(then), or_else.as_deref().and_then(as_bool)) {
            (Some(true), Some(false)) => Some(take(cond)),
            (Some(false), Some(true)) => Some(not(take(cond))),
            _ => {
                let empty = or_else.is_none() && matches!(then.kind, ExprKind::Const(_));
                let equal = or_else.as_ref().is_some_and(|o| same_scalar(self, then, o));
                ((empty || equal) && self.droppable(cond)).then(|| take(then))
            }
        };
        let new = same.unwrap_or_else(|| take(e));
        *e = block(before, Some(new), ty, span);
    }

    fn cases(&mut self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let ExprKind::Match(value, arms) = &mut e.kind else {
            return;
        };
        let mut before = Vec::new();
        self.expr(value);
        splice(value, &mut before);
        self.make_plain(value);
        if matches!(value.kind, ExprKind::If(..)) {
            let mut taken: Vec<Option<Arm>> = arms.drain(..).map(Some).collect();
            if self.each_leaf_fits(value, &taken) {
                let mut new = take(value);
                self.push_into(&mut new, &mut taken, ty);
                self.expr(&mut new);
                *e = block(before, Some(new), ty, span);
                return;
            }
            arms.extend(taken.into_iter().flatten());
        }
        let mut left = Vec::with_capacity(arms.len());
        for mut arm in arms.drain(..) {
            let fit = self.fit(&arm.pattern, value);
            if fit == Fit::No {
                continue;
            }
            if fit == Fit::Yes && arm.guard.is_none() && left.is_empty() {
                self.take_apart(arm.pattern, take(value), span, &mut before);
                self.expr(&mut arm.body);
                *e = block(before, Some(arm.body), ty, span);
                return;
            }
            if let Some(guard) = &mut arm.guard {
                self.expr(guard);
                match as_bool(guard) {
                    Some(true) => arm.guard = None,
                    Some(false) => continue,
                    None => {}
                }
            }
            self.expr(&mut arm.body);
            let last = arm.guard.is_none() && (fit == Fit::Yes || always_fits(&arm.pattern));
            left.push(arm);
            if last {
                break;
            }
        }
        *arms = left;
        *e = block(before, Some(take(e)), ty, span);
    }

    /// Simplifies `value is pattern`.
    fn test(&mut self, e: &mut Expr) {
        let span = e.span;
        let ExprKind::Is(value, pattern) = &mut e.kind else {
            return;
        };
        self.expr(value);
        let named = binds(pattern);
        // Names keep the value they were given; writing it down twice would only cost.
        if !named {
            self.make_plain(value);
        }
        let fit = self.fit(pattern, value);
        let known = fit == Fit::No || (fit == Fit::Yes && !named);
        if known && self.droppable(value) {
            *e = boolean(fit == Fit::Yes, span);
            return;
        }
        if !named && matches!(value.kind, ExprKind::If(..)) {
            let arm = |pattern, known| {
                Some(Arm {
                    pattern,
                    guard: None,
                    body: boolean(known, span),
                })
            };
            let mut arms = [arm((**pattern).clone(), true), arm(Pattern::Any, false)];
            if self.each_leaf_fits(value, &arms) {
                let mut new = take(value);
                self.push_into(&mut new, &mut arms, TypeTable::BOOL);
                self.expr(&mut new);
                *e = new;
                return;
            }
        }
        self.hoist(e);
    }

    /// Whether every value that this chain of `if`s can give is known to belong to an arm of its own, or to one that can be repeated.
    fn each_leaf_fits(&self, value: &Expr, arms: &[Option<Arm>]) -> bool {
        fn go(body: &Body<'_>, value: &Expr, arms: &[Option<Arm>], used: &mut Vec<usize>) -> bool {
            match &value.kind {
                _ if value.ty == TypeTable::NEVER => true,
                ExprKind::If(_, then, Some(or_else)) => {
                    go(body, then, arms, used) && go(body, or_else, arms, used)
                }
                ExprKind::Block(stmts, Some(value)) if !has_defer(stmts) => {
                    go(body, value, arms, used)
                }
                _ => match body.arm_for(value, arms) {
                    Some(i) => {
                        let again = used.contains(&i);
                        used.push(i);
                        !again || arms[i].as_ref().is_some_and(|a| !binds(&a.pattern) && is_scalar(&a.body))
                    }
                    None => false,
                },
            }
        }
        go(self, value, arms, &mut Vec::new())
    }

    /// The arm that is certain to be the first that takes this value.
    fn arm_for(&self, value: &Expr, arms: &[Option<Arm>]) -> Option<usize> {
        for (i, arm) in arms.iter().enumerate() {
            // One that was used up can't be asked, but then this value was asked about before too.
            let arm = arm.as_ref()?;
            match self.fit(&arm.pattern, value) {
                Fit::No => {}
                Fit::Yes if arm.guard.is_none() => return Some(i),
                _ => return None,
            }
        }
        None
    }

    /// Puts the arms in place of the values they belong to, after [`Self::each_leaf_fits`] has said yes.
    fn push_into(&mut self, value: &mut Expr, arms: &mut [Option<Arm>], ty: TyId) {
        // Which arm each value takes has to be known before the first one is moved.
        fn choose(body: &Body<'_>, value: &Expr, arms: &[Option<Arm>], out: &mut Vec<usize>) {
            match &value.kind {
                _ if value.ty == TypeTable::NEVER => {}
                ExprKind::If(_, then, Some(or_else)) => {
                    choose(body, then, arms, out);
                    choose(body, or_else, arms, out);
                }
                ExprKind::Block(_, Some(value)) => choose(body, value, arms, out),
                _ => out.extend(body.arm_for(value, arms)),
            }
        }
        fn put(body: &mut Body<'_>, value: &mut Expr, arms: &mut [Option<Arm>], chosen: &mut std::vec::IntoIter<usize>, ty: TyId) {
            if value.ty == TypeTable::NEVER {
                return;
            }
            match &mut value.kind {
                ExprKind::If(_, then, Some(or_else)) => {
                    put(body, then, arms, chosen, ty);
                    put(body, or_else, arms, chosen, ty);
                    value.ty = ty;
                }
                ExprKind::Block(_, Some(inner)) => {
                    put(body, inner, arms, chosen, ty);
                    value.ty = ty;
                }
                _ => {
                    let Some(slot) = chosen.next().map(|i| &mut arms[i]) else { return };
                    let repeated = slot.as_ref().is_some_and(|a| is_scalar(&a.body));
                    let arm = if repeated { slot.clone() } else { slot.take() };
                    let Some(arm) = arm else { return };
                    let span = value.span;
                    let mut out = Vec::new();
                    body.take_apart(arm.pattern, take(value), span, &mut out);
                    *value = block(out, Some(arm.body), ty, span);
                }
            }
        }
        let mut chosen = Vec::new();
        choose(self, value, arms, &mut chosen);
        put(self, value, arms, &mut chosen.into_iter(), ty);
    }

    // Patterns

    /// Whether a value is certain to match, or not to.
    pub fn fit(&self, p: &Pattern, v: &Expr) -> Fit {
        let all = |ps: &[Pattern], vs: &[Expr]| {
            let mut fit = Fit::Yes;
            for (p, v) in ps.iter().zip(vs) {
                match self.fit(p, v) {
                    Fit::No => return Fit::No,
                    Fit::Maybe => fit = Fit::Maybe,
                    Fit::Yes => {}
                }
            }
            fit
        };
        match (p, &v.kind) {
            (Pattern::Any, _) => Fit::Yes,
            (Pattern::Bind(var), _) => match var {
                crate::PatternVar::Local(_) => Fit::Yes,
                crate::PatternVar::Cell(_) => Fit::Maybe,
            },
            (Pattern::Or(ps), _) => {
                for p in ps {
                    match self.fit(p, v) {
                        Fit::No => {}
                        other => return other,
                    }
                }
                Fit::No
            }
            (Pattern::Const(_) | Pattern::Range(..), _) => {
                let Some(value) = self.value(v) else {
                    return Fit::Maybe;
                };
                let mut eval = Eval::new(self.cx.program, self.cx.globals, 100);
                match eval.pattern(p, &value, &mut Vec::new()) {
                    Ok(true) => Fit::Yes,
                    Ok(false) => Fit::No,
                    Err(_) => Fit::Maybe,
                }
            }
            (Pattern::Variant(case, ps), ExprKind::Variant(actual, vs)) => {
                if case == actual { all(ps, vs) } else { Fit::No }
            }
            (Pattern::None, ExprKind::None) => Fit::Yes,
            (Pattern::None, ExprKind::Some(_) | ExprKind::Convert(Conversion::Wrap, _))
            | (Pattern::Some(_), ExprKind::None) => Fit::No,
            (Pattern::Some(p), ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v)) => self.fit(p, v),
            (Pattern::Tuple(ps), ExprKind::Tuple(vs)) => all(ps, vs),
            _ => Fit::Maybe,
        }
    }

    /// Sets the names in a pattern that is certain to match, evaluating the value just as before.
    fn take_apart(&mut self, p: Pattern, v: Expr, span: Span, out: &mut Vec<Stmt>) {
        match (p, v.kind) {
            (Pattern::Bind(crate::PatternVar::Local(id)), kind) => {
                self.bind(id, Expr { kind, ..v }, span, out);
            }
            (Pattern::Variant(_, ps), ExprKind::Variant(_, vs))
            | (Pattern::Tuple(ps), ExprKind::Tuple(vs)) => {
                for (p, v) in ps.into_iter().zip(vs) {
                    self.take_apart(p, v, span, out);
                }
            }
            (Pattern::Some(p), ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v)) => {
                self.take_apart(*p, *v, span, out);
            }
            (Pattern::Or(ps), kind) => {
                let v = Expr { kind, ..v };
                if let Some(p) = ps.into_iter().find(|p| self.fit(p, &v) == Fit::Yes) {
                    self.take_apart(p, v, span, out);
                }
            }
            (_, kind) => {
                let mut v = Expr { kind, ..v };
                splice(&mut v, out);
                if !self.droppable(&v) {
                    out.push(Stmt {
                        kind: StmtKind::Expr(v),
                        span,
                    });
                }
            }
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
        let Some(Inlined { locals, body }) = self.inlined(func, args, captures.is_some()) else {
            return self.hoist(e);
        };
        let args = match take(e) {
            Expr { kind: ExprKind::Call(_, _, args) | ExprKind::CallValue(_, args), .. } => args,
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

    // Everything else

    fn field(&mut self, e: &mut Expr) {
        if let ExprKind::Field(a, i) = &mut e.kind {
            if let ExprKind::Local(id) = &a.kind
                && let Known::Parts(parts) = &self.known[id.index()]
            {
                e.kind = ExprKind::Local(parts[*i as usize]);
                self.replace_local(e);
                return;
            }
            self.expr(a);
            let i = *i as usize;
            if let ExprKind::Struct(parts) | ExprKind::Tuple(parts) = &mut a.kind {
                let others = |parts: &[Expr]| {
                    let mut others = parts.iter().enumerate().filter(|(j, _)| *j != i);
                    others.all(|(_, p)| self.cx.facts.droppable(self.cx.program, p))
                };
                if others(parts) {
                    *e = parts.swap_remove(i);
                    return;
                }
            }
        }
        if !self.fold(e) {
            self.hoist(e);
        }
    }

    fn text(&mut self, e: &mut Expr) {
        let ExprKind::Concat(parts) = &mut e.kind else {
            return;
        };
        let mut out: Vec<Expr> = Vec::with_capacity(parts.len());
        let mut add = |part: Expr| {
            if let ExprKind::Const(crate::Const::Str(b)) = &part.kind {
                if b.as_str().is_empty() {
                    return;
                }
                if let Some(ExprKind::Const(crate::Const::Str(a))) = out.last_mut().map(|e| &mut e.kind) {
                    *a = Symbol::new(&format!("{a}{b}"));
                    return;
                }
            }
            out.push(part);
        };
        for part in parts.drain(..) {
            match part.kind {
                ExprKind::Concat(inner) => inner.into_iter().for_each(&mut add),
                _ => add(part),
            }
        }
        if out.len() == 1 {
            *e = out.remove(0);
        } else if out.is_empty() {
            e.kind = ExprKind::Const(crate::Const::Str("".into()));
        } else {
            *parts = out;
        }
    }

    /// Rules about operators that hold for every value, including NaN and negative zero, and that never leave out something that
    /// could stop the program.
    fn operator(&self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Unary(UnaryOp::Not, a) if a.ty == TypeTable::BOOL => {
                let inner = take(a);
                *e = not(inner);
            }
            ExprKind::Convert(Conversion::ToString, a) if a.ty == TypeTable::STR => *e = take(a),
            ExprKind::Convert(c @ (Conversion::Refine | Conversion::Retag), a) => {
                if let ExprKind::Convert(d, b) = &mut a.kind
                    && c == d
                    && b.ty == e.ty
                {
                    *e = take(b);
                }
            }
            ExprKind::Convert(Conversion::Wrap, a) => e.kind = ExprKind::Some(Box::new(take(a))),
            ExprKind::Try { value, .. } => match &mut value.kind {
                ExprKind::Some(inner) => *e = take(inner),
                ExprKind::Variant(0, parts) if parts.len() == 1 => *e = parts.remove(0),
                _ => {}
            },
            ExprKind::Binary(op, a, b) => {
                let types = &self.cx.program.types;
                let int = matches!(types.get(a.ty), Ty::Int(_));
                let is = |e: &Expr, n: i32| match &e.kind {
                    ExprKind::Const(crate::Const::Int(i)) => int && *i == i128::from(n),
                    ExprKind::Const(crate::Const::Float(f)) => !int && *f == f64::from(n) && f.is_sign_positive(),
                    _ => false,
                };
                let (first, second) = match op {
                    BinaryOp::Add if int => (is(b, 0), is(a, 0)),
                    // `x - 0.0` keeps the sign of zero; `x + 0.0` doesn't.
                    BinaryOp::Sub => (is(b, 0), false),
                    BinaryOp::Mul => (is(b, 1), is(a, 1) && a.ty == b.ty),
                    BinaryOp::Div => (is(b, 1) && a.ty == e.ty && !self.is_dim(b.ty), false),
                    BinaryOp::BitOr | BinaryOp::BitXor => (is(b, 0), is(a, 0)),
                    BinaryOp::Shl | BinaryOp::Shr => (is(b, 0), false),
                    BinaryOp::Eq | BinaryOp::Ne if a.ty == TypeTable::BOOL => {
                        let keeps = *op == BinaryOp::Eq;
                        let (known, other) = match (as_bool(a), as_bool(b)) {
                            (Some(known), _) => (known, b),
                            (_, Some(known)) => (known, a),
                            _ => return,
                        };
                        let other = take(other);
                        *e = if known == keeps { other } else { not(other) };
                        return;
                    }
                    _ => return,
                };
                // Scaling a size in bytes rounds, even by one, only when it doesn't fit a double.
                if first && !(self.is_bytes(a.ty) && a.ty != b.ty) {
                    *e = take(a);
                } else if second {
                    *e = take(b);
                }
            }
            _ => {}
        }
    }

    fn is_dim(&self, ty: TyId) -> bool {
        matches!(self.cx.program.types.get(ty), Ty::Dim(_))
    }

    fn is_bytes(&self, ty: TyId) -> bool {
        *self.cx.program.types.get(ty) == Ty::Dim(crate::Dim::Bytes)
    }
}

/// Whether two results are the same constant.
fn same_scalar(body: &Body<'_>, a: &Expr, b: &Expr) -> bool {
    let bits = |e: &Expr| match &e.kind {
        ExprKind::Const(crate::Const::Float(f)) => Some(f.to_bits()),
        _ => None,
    };
    is_scalar(a)
        && is_scalar(b)
        && a.ty == b.ty
        && bits(a) == bits(b)
        && (bits(a).is_some()
            || match (body.value(a), body.value(b)) {
                (Some(a), Some(b)) => a.equals(&b) == Some(true),
                _ => false,
            })
}

/// `!e`, without two in a row.
fn not(mut e: Expr) -> Expr {
    match &mut e.kind {
        ExprKind::Unary(UnaryOp::Not, inner) => return take(inner),
        ExprKind::Binary(op @ BinaryOp::Eq, ..) => *op = BinaryOp::Ne,
        ExprKind::Binary(op @ BinaryOp::Ne, ..) => *op = BinaryOp::Eq,
        _ => {
            let span = e.span;
            return Expr::new(ExprKind::Unary(UnaryOp::Not, Box::new(e)), TypeTable::BOOL, span);
        }
    }
    e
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

/// Whether a value matches a pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Fit {
    Yes,
    No,
    Maybe,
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
