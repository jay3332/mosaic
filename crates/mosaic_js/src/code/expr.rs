//! Expressions.

use mosaic_base::{Idx, Span};
use mosaic_ir::{
    Conversion, Expr, ExprKind, FuncBody, LocalId, Pattern, StmtKind, Ty, TyId, TypeTable,
};

use super::make::object;
use super::stmt::leaves;
use super::tasks::is_async_call;
use super::{Gen, Leave, Slot};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var};

/// What happens with a value that somebody asks for. It matters for collections, which know who may change them (section 6 of the README).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Want {
    /// It is only looked at, before anything can change it.
    Read,
    /// It is kept: in a variable, by somebody who gets it, or in an object that is made for it.
    Keep,
    /// It is put into something that exists already.
    Store,
}

/// Where the value of an expression goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dest {
    /// Nobody wants it.
    Discard,
    /// It is what the function gives.
    Return,
    /// A variable that was declared before.
    Set(Var),
}

/// Who else has a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Held {
    /// Nobody, and it never had an owner.
    New,
    /// Nobody, but it had one.
    Moved,
    /// Something that can be used again.
    Read,
}

impl<'p> Gen<'p> {
    /// Values of several expressions, which are evaluated in this order and used together afterwards.
    pub(super) fn values(&mut self, parts: &[(&'p Expr, Want)]) -> Vec<js::Expr> {
        self.values_after(Vec::new(), parts)
    }

    /// The same, with values that are there already in front of them.
    pub(super) fn values_after(
        &mut self,
        mut found: Vec<js::Expr>,
        parts: &[(&'p Expr, Want)],
    ) -> Vec<js::Expr> {
        for (i, (e, want)) in parts.iter().enumerate() {
            let later = parts[i + 1..].iter().map(|(e, _)| *e);
            let want = self.want_until(e, *want, later);
            let before = self.out.len();
            let value = self.value(e, want);
            self.hold(&mut found, before);
            found.push(value);
        }
        found
    }

    /// A value that is only looked at still has to be kept if something changes it before that.
    pub(super) fn want_until(
        &mut self,
        e: &'p Expr,
        want: Want,
        mut later: impl Iterator<Item = &'p Expr>,
    ) -> Want {
        if want == Want::Read && self.types.owns(e.ty) && later.any(|l| self.may_change(e, l)) {
            Want::Keep
        } else {
            want
        }
    }

    /// If there are new statements since `at`, values from before them are saved in front of them.
    pub(super) fn hold(&mut self, found: &mut [js::Expr], mut at: usize) {
        if self.out.len() == at {
            return;
        }
        for value in found {
            if !self.is_stable(value) {
                let var = self.var("t");
                let value = std::mem::replace(value, var.into());
                self.out.insert(at, Stmt::constant(var, value));
                at += 1;
            }
        }
    }

    /// Whether evaluating `later` may change, in place, the collection that `e` gives.
    pub(super) fn may_change(&mut self, e: &'p Expr, later: &'p Expr) -> bool {
        if matches!(later.kind, ExprKind::Const(_) | ExprKind::Local(_)) {
            return false;
        }
        let changes = self.changes(later);
        !changes.is_nothing() && self.is_from(e, &changes)
    }

    /// Whether a value is a part of something among the changes.
    pub(super) fn is_from(&self, e: &Expr, changes: &mosaic_ir::uses::Changes) -> bool {
        match &e.kind {
            // Parameters and what only looks at something else can be a part of anything.
            ExprKind::Local(id) => {
                changes.local(*id)
                    || !self.body.locals[id.index()].owns && (changes.everything || changes.waits)
            }
            ExprKind::Cell(id) => changes.cell(*id),
            ExprKind::Field(of, _)
            | ExprKind::Some(of)
            | ExprKind::Convert(Conversion::Refine | Conversion::Wrap, of) => {
                self.is_from(of, changes)
            }
            ExprKind::Call(id, _, args) => match &self.program.funcs[*id].body {
                FuncBody::Intrinsic(name) => {
                    self.intrinsic_held(name.as_str()) == Held::Read
                        && args.first().is_some_and(|of| self.is_from(of, changes))
                }
                _ => false,
            },
            ExprKind::CallMut(id, ..) => !self.is_take(*id),
            ExprKind::Block(_, Some(value)) => self.is_from(value, changes),
            ExprKind::Const(_)
            | ExprKind::None
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::List(_)
            | ExprKind::Map(_)
            | ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::CallValue(..) => false,
            _ => true,
        }
    }

    /// Whether a function takes a value out of its map.
    pub(super) fn is_take(&self, id: mosaic_ir::FuncId) -> bool {
        matches!(&self.program.funcs[id].body, FuncBody::Intrinsic(name) if name.as_str() == mosaic_ir::entries::TAKE)
    }

    /// Makes sure that nobody else can change a value, if that is needed.
    pub(super) fn own(&mut self, value: js::Expr, ty: TyId, held: Held, want: Want) -> js::Expr {
        let is_needed = match held {
            Held::New => false,
            Held::Moved => want == Want::Store,
            Held::Read => want != Want::Read,
        };
        if is_needed && self.types.owns(ty) {
            self.call("share", vec![value], Span::default())
        } else {
            value
        }
    }

    /// Who else has the value of a local when it is read here.
    pub(super) fn local_held(&self, e: &Expr, id: LocalId) -> Held {
        let is_last = self.body.uses.as_ref().is_some_and(|uses| uses.is_last(e));
        if is_last && self.body.locals[id.index()].owns {
            Held::Moved
        } else {
            Held::Read
        }
    }

    /// The value of an expression. Statements that it needs are generated before.
    pub(super) fn value(&mut self, e: &'p Expr, want: Want) -> js::Expr {
        if let Some(value) = self.end_of(e) {
            return value;
        }
        if let Some(value) = self.decided(e) {
            return js::Expr::Bool(value);
        }
        self.placed(e, |g| g.value_here(e, want))
    }

    /// The value of a condition that is always the same, if nobody would miss the condition.
    pub(super) fn decided(&self, e: &Expr) -> Option<bool> {
        if e.ty != TypeTable::BOOL
            || !matches!(
                e.kind,
                ExprKind::Binary(..) | ExprKind::Unary(..) | ExprKind::And(..) | ExprKind::Or(..)
            )
        {
            return None;
        }
        let value = self.facts.proofs.as_ref()?.truth(e)?;
        let mut does_nothing = true;
        mosaic_ir::visit::each_expr(e, &mut |e| {
            does_nothing &= self.facts.is_safe(e)
                && match &e.kind {
                    ExprKind::Call(id, ..) => match &self.program.funcs[*id].body {
                        FuncBody::Intrinsic(name) => {
                            mosaic_ir::intrinsics::info(name.as_str()).pure
                        }
                        _ => false,
                    },
                    ExprKind::Const(_)
                    | ExprKind::Local(_)
                    | ExprKind::Field(..)
                    | ExprKind::Unary(..)
                    | ExprKind::Binary(..)
                    | ExprKind::And(..)
                    | ExprKind::Or(..)
                    | ExprKind::Convert(..) => true,
                    _ => false,
                };
        });
        does_nothing.then_some(value)
    }

    #[allow(clippy::too_many_lines, reason = "a table")]
    fn value_here(&mut self, e: &'p Expr, want: Want) -> js::Expr {
        let at = self.at;
        match &e.kind {
            ExprKind::Const(c) => self.constant(c, e.ty),
            ExprKind::Local(id) => {
                let held = self.local_held(e, *id);
                let value = self.body.locals[id.index()].value.clone();
                self.own(value, e.ty, held, want)
            }
            ExprKind::Cell(id) => {
                let value = self.cell_value(*id);
                self.own(value, e.ty, Held::Read, want)
            }
            ExprKind::Global(id) => {
                let value = self.global(*id);
                self.own(value, e.ty, Held::Read, want)
            }
            ExprKind::Token(id) => {
                let value = self.token(*id);
                self.own(value, e.ty, Held::Read, want)
            }
            ExprKind::Unary(op, a) => self.unary(*op, e, a),
            ExprKind::Binary(op, a, b) => {
                let sides = self.values(&[(a, Want::Read), (b, Want::Read)]);
                let [left, right] = <[_; 2]>::try_from(sides).expect("two sides");
                let operation = super::ops::Operation {
                    op: *op,
                    left: a.ty,
                    right: b.ty,
                    is_safe: self.facts.is_safe(e),
                    a: self.facts.range(a),
                    b: self.facts.range(b),
                    at,
                };
                self.operate(&operation, left, right)
            }
            ExprKind::And(a, b) => self.shortcut(Binary::And, a, b),
            ExprKind::Or(a, b) => self.shortcut(Binary::Or, a, b),
            ExprKind::Convert(conversion, a) => {
                let want = match conversion {
                    Conversion::Refine => want,
                    Conversion::Wrap if self.types.is_wrapped(e.ty) => Want::Keep,
                    Conversion::Wrap => want,
                    _ => Want::Read,
                };
                let value = self.value(a, want);
                self.convert(*conversion, value, a.ty, e.ty)
            }
            ExprKind::Struct(fields) => {
                let parts: Vec<_> = fields.iter().map(|f| (f, Want::Keep)).collect();
                let values = self.values(&parts);
                self.struct_of(e.ty, values)
            }
            ExprKind::Field(of, i) => {
                if let Ty::Service(_, comp) = self.types.get(of.ty) {
                    let instance = self.value(of, Want::Read);
                    let value = self.cell_of(instance, *comp, *i);
                    return self.own(value, e.ty, Held::Read, want);
                }
                let object = self.value(of, Want::Read);
                let value = self.part(object, of.ty, *i);
                self.own(value, e.ty, Held::Read, want)
            }
            ExprKind::Tuple(parts) => {
                let parts: Vec<_> = parts.iter().map(|p| (p, Want::Keep)).collect();
                js::Expr::Array(self.values(&parts))
            }
            ExprKind::Variant(case, parts) => {
                let parts: Vec<_> = parts.iter().map(|p| (p, Want::Keep)).collect();
                let values = self.values(&parts);
                self.variant(e.ty, *case, values)
            }
            ExprKind::None => js::Expr::Undefined,
            ExprKind::Some(a) => {
                let is_wrapped = self.types.is_wrapped(e.ty);
                let value = self.value(a, if is_wrapped { Want::Keep } else { want });
                self.some(value, e.ty)
            }
            ExprKind::List(items) => {
                let parts: Vec<_> = items.iter().map(|item| (item, Want::Keep)).collect();
                let values = js::Expr::Array(self.values(&parts));
                match self.types.get(e.ty) {
                    Ty::Set(item) => self.set_of(values, *item),
                    _ => self.list_of(values, e.ty),
                }
            }
            ExprKind::Map(entries) => self.map(entries, e.ty),
            ExprKind::Concat(parts) => self.concat(parts),
            ExprKind::Call(..) | ExprKind::CallValue(..) | ExprKind::CallService(..)
                if is_async_call(self.program, e) =>
            {
                self.started(e)
            }
            ExprKind::Background(..) => self.started(e),
            // Nobody says so, and the work finds it out itself.
            ExprKind::Known(_) => js::Expr::Undefined,
            ExprKind::Call(id, _, args) => self.call_func(e, *id, args, want),
            ExprKind::CallMut(id, _, place, args) => {
                let (value, held) = self.call_mut(e, *id, place, args, true);
                self.own(value, e.ty, held, want)
            }
            ExprKind::CallValue(callee, args) => {
                let value = self.call_function_value(callee, args);
                self.own(value, e.ty, Held::Moved, want)
            }
            ExprKind::CallService(service, method, args) => {
                let value = self.call_service(*service, *method, args);
                self.own(value, e.ty, Held::Moved, want)
            }
            ExprKind::ServiceCell(service, cell) => {
                let value = self.service_cell(*service, *cell);
                self.own(value, e.ty, Held::Read, want)
            }
            ExprKind::Emit(event, args) => {
                let args: Vec<_> = args.iter().map(|arg| (arg, Want::Keep)).collect();
                let values = self.values(&args);
                self.emit(*event, values)
            }
            ExprKind::Reload(cell) => self.reload(*cell),
            ExprKind::Closure(id, captures) => self.closure(e, *id, captures),
            ExprKind::Block(stmts, value) => match value {
                Some(value) if stmts.is_empty() => self.value(value, want),
                _ => self.block_value(stmts, value.as_deref(), want),
            },
            ExprKind::If(cond, then, or_else) => {
                self.if_value(e, cond, then, or_else.as_deref(), want)
            }
            ExprKind::Match(..) => self.match_value(e, want),
            ExprKind::Is(value, pattern) => {
                let is_kept = super::pattern::binds(pattern) && self.types.owns(value.ty);
                let subject = self.subject(value, is_kept);
                let test = self.test(pattern, &subject, value.ty);
                self.own_taken(pattern, value);
                test.unwrap_or(js::Expr::Bool(true))
            }
            ExprKind::Try { value, wrap } => self.try_value(value, *wrap, e.ty, want),
            ExprKind::Await(task) => {
                let (value, held) = self.wait(task);
                self.own(value, e.ty, held, want)
            }
            ExprKind::Spawn(call) => self.started(call),
            ExprKind::Panic(message) => {
                let message = self.value(message, Want::Read);
                self.call("stop", vec![js::Expr::str("program.panic"), message], at)
            }
            ExprKind::CheckRefined(id, a) => {
                let refined = &self.program.refined[*id];
                let value = self.value(a, want);
                let value = self.stable("v", value);
                let test = self.meets(refined.condition, value.clone(), at);
                let some = self.some(value, e.ty);
                js::Expr::cond(test, some, js::Expr::Undefined)
            }
            ExprKind::Json(op, a) => {
                let value = self.value(a, Want::Read);
                match op {
                    mosaic_ir::JsonOp::Encode => self.encode(value, a.ty, None, None, at),
                    mosaic_ir::JsonOp::Decode => self.decode(value, e.ty, None, at),
                }
            }
            ExprKind::ViewBlock(_) | ExprKind::MakeView(_) => self.view_value(e),
            ExprKind::MakeService(comp, props) => self.make_service(*comp, props),
            ExprKind::Render(_) => self.render(e),
            ExprKind::Quantifier(q) => self.quantifier(q),
            ExprKind::CallTrait { .. }
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..)
            | ExprKind::Error => {
                unreachable!(
                    "a program that was checked and specialized has no {:?}",
                    e.kind
                )
            }
        }
    }

    /// Calls a function that is a value. An async one gives its steps.
    pub(super) fn call_function_value(&mut self, callee: &'p Expr, args: &'p [Expr]) -> js::Expr {
        let mut parts = vec![(callee, Want::Read)];
        parts.extend(args.iter().map(|arg| (arg, Want::Read)));
        let mut values = self.values(&parts);
        let args = values.split_off(1);
        let callee = values.pop().expect("the function");
        js::Expr::call(callee, args, self.at)
    }

    fn shortcut(&mut self, op: Binary, a: &'p Expr, b: &'p Expr) -> js::Expr {
        let left = self.value(a, Want::Read);
        let (mut stmts, right) = self.apart(|g| g.value(b, Want::Read));
        if !stmts.is_empty() && super::pattern::cond_binds(b) {
            // What follows uses the names that are declared there.
            self.hoist(&mut stmts);
        }
        if stmts.is_empty() {
            return js::Expr::binary(op, left, right);
        }
        let var = self.changing_var("t");
        self.out.push(Stmt::variable(var, Some(left)));
        let mut then = stmts;
        then.push(Stmt::expr(js::Expr::assign(var.into(), right)));
        let test = if op == Binary::And {
            js::Expr::from(var)
        } else {
            js::Expr::from(var).negated()
        };
        self.out.push(Stmt::new(Js::If(test, then, Vec::new())));
        var.into()
    }

    /// Puts the value of an expression somewhere.
    pub(super) fn into(&mut self, e: &'p Expr, dest: Dest) {
        match &e.kind {
            ExprKind::Block(stmts, value) if !self.is_settled(e) => {
                self.block(stmts, value.as_deref(), dest);
            }
            ExprKind::If(cond, then, None) if dest == Dest::Discard => {
                self.placed(e, |g| g.when(cond, |g| g.into(then, dest)));
            }
            ExprKind::If(cond, then, or_else) => {
                match (self.decided(cond), or_else) {
                    (Some(true), _) => return self.into(then, dest),
                    (Some(false), Some(or_else)) => return self.into(or_else, dest),
                    _ => {}
                }
                let test = self.value(cond, Want::Read);
                let (then, ()) = self.apart(|g| {
                    g.settle(cond);
                    g.into(then, dest);
                });
                let (or_else, ()) = self.apart(|g| match or_else {
                    Some(or_else) => g.into(or_else, dest),
                    None => g.put(js::Expr::Undefined, dest, None),
                });
                self.branch(test, then, or_else);
            }
            ExprKind::Match(value, arms) => self.choose(value, arms, dest),
            _ => {
                if dest == Dest::Discard {
                    self.discard(e);
                    return;
                }
                let value = if dest == Dest::Return {
                    self.returned(e)
                } else {
                    self.value(e, Want::Keep)
                };
                self.put(value, dest, Some(e));
            }
        }
    }

    /// The value that a function gives, for whom nobody inside is left.
    fn returned(&mut self, e: &'p Expr) -> js::Expr {
        if let ExprKind::Local(id) = e.kind
            && self.body.defers == 0
            && self.body.result == Leave::Value
            && self.body.locals[id.index()].owns
        {
            return self.body.locals[id.index()].value.clone();
        }
        self.value(e, Want::Keep)
    }

    /// `if (test) … else …`, without what does nothing.
    pub(super) fn branch(&mut self, test: js::Expr, then: Vec<Stmt>, or_else: Vec<Stmt>) {
        if then.is_empty() && or_else.is_empty() {
            self.out.push(Stmt::expr(test));
        } else if then.is_empty() {
            self.out
                .push(Stmt::new(Js::If(test.negated(), or_else, Vec::new())));
        } else {
            self.out.push(Stmt::new(Js::If(test, then, or_else)));
        }
    }

    /// Puts a value somewhere. `from` is where it comes from.
    pub(super) fn put(&mut self, value: js::Expr, dest: Dest, from: Option<&Expr>) {
        let at = from.map_or(Span::default(), |e| e.span);
        let is_never = from.is_some_and(|e| *self.types.get(e.ty) == Ty::Never);
        let kind = match dest {
            Dest::Discard => {
                if !matches!(value, js::Expr::Undefined) {
                    self.out.push(Stmt::expr(value));
                }
                return;
            }
            // Nothing comes back from there, so there is nothing to put anywhere.
            Dest::Set(_) | Dest::Return if is_never => {
                if !matches!(value, js::Expr::Undefined) {
                    self.out.push(Stmt::expr(value));
                }
                return;
            }
            Dest::Set(var) => Js::Expr(js::Expr::assign(var.into(), value)),
            Dest::Return => return self.leave(value, at),
        };
        self.out.push(Stmt { kind, at });
    }

    /// What `return` gives, with the changed `self` if there is one.
    pub(super) fn result(&mut self, value: js::Expr) -> Option<js::Expr> {
        match self.body.result {
            Leave::Value if matches!(value, js::Expr::Undefined) => None,
            Leave::Value => Some(value),
            Leave::Changed(this) => {
                if !matches!(value, js::Expr::Undefined) {
                    self.out.push(Stmt::expr(value));
                }
                Some(self.body.locals[this.index()].value.clone())
            }
            Leave::Both(this) => {
                let this = self.body.locals[this.index()].value.clone();
                Some(js::Expr::Array(vec![value, this]))
            }
            Leave::Break(..) => unreachable!("`leave` does that"),
        }
    }

    /// `return value`
    pub(super) fn leave(&mut self, value: js::Expr, at: Span) {
        let kind = if let Leave::Break(out, result) = self.body.result {
            let value = match result {
                Some(result) => js::Expr::assign(result.into(), value),
                None => value,
            };
            if !matches!(value, js::Expr::Undefined) {
                self.out.push(Stmt::expr(value));
            }
            Js::Break(Some(out))
        } else {
            Js::Return(self.result(value))
        };
        self.out.push(Stmt { kind, at });
    }

    /// Evaluates something whose value nobody wants.
    fn discard(&mut self, e: &'p Expr) {
        match &e.kind {
            ExprKind::Convert(_, a) | ExprKind::Some(a) => self.discard(a),
            ExprKind::Field(a, _) if !matches!(self.types.get(a.ty), Ty::Service(..)) => {
                self.discard(a);
            }
            ExprKind::Const(_) | ExprKind::Local(_) | ExprKind::None => {}
            // The code of `computed` can stop the program, also that of a service.
            ExprKind::Cell(cell) if !self.is_computed(*cell) && !self.is_of_service(*cell) => {}
            ExprKind::Is(..) | ExprKind::And(..) | ExprKind::Or(..) => {
                let value = self.value(e, Want::Read);
                self.out.push(Stmt::expr(value));
            }
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::List(parts)
            | ExprKind::Variant(_, parts) => {
                for part in parts {
                    self.discard(part);
                }
            }
            ExprKind::CallMut(id, _, place, args) if !self.program.funcs[*id].is_async => {
                let (value, _) = self.placed(e, |g| g.call_mut(e, *id, place, args, false));
                if !self.is_stable(&value) {
                    self.out.push(Stmt::expr(value));
                }
            }
            _ => {
                let value = self.value(e, Want::Read);
                let does_nothing = self.is_stable(&value);
                if !does_nothing {
                    self.out.push(Stmt {
                        kind: Js::Expr(value),
                        at: e.span,
                    });
                }
            }
        }
    }

    fn block_value(
        &mut self,
        stmts: &'p [mosaic_ir::Stmt],
        value: Option<&'p Expr>,
        want: Want,
    ) -> js::Expr {
        let has_defers = stmts.iter().any(|s| matches!(s.kind, StmtKind::Defer(_)));
        let Some(value) = value else {
            self.block(stmts, None, Dest::Discard);
            return js::Expr::Undefined;
        };
        if has_defers {
            if matches!(self.types.get(value.ty), Ty::Void | Ty::Never) {
                self.block(stmts, Some(value), Dest::Discard);
                return js::Expr::Undefined;
            }
            let var = self.changing_var("t");
            self.out.push(Stmt::variable(var, None));
            self.block(stmts, Some(value), Dest::Set(var));
            return var.into();
        }
        for stmt in stmts {
            self.stmt(stmt);
            if leaves(&self.out) {
                return js::Expr::Undefined;
            }
        }
        self.value(value, want)
    }

    fn if_value(
        &mut self,
        e: &'p Expr,
        cond: &'p Expr,
        then: &'p Expr,
        or_else: Option<&'p Expr>,
        want: Want,
    ) -> js::Expr {
        let is_simple = self.body.is_simple || !needs_statements(e);
        if !is_simple || or_else.is_none() {
            return self.value_by_statements(e);
        }
        let or_else = or_else.expect("it was looked at");
        if let Some(is_then) = self.decided(cond) {
            return self.value(if is_then { then } else { or_else }, want);
        }
        let outer = std::mem::replace(&mut self.body.is_simple, true);
        let test = self.value(cond, Want::Read);
        let (mut yes, then) = self.apart(|g| g.value(then, want));
        let (mut no, or_else) = self.apart(|g| g.value(or_else, want));
        self.body.is_simple = outer;
        if yes.is_empty() && no.is_empty() {
            return js::Expr::cond(test, then, or_else);
        }
        let var = self.changing_var("t");
        self.out.push(Stmt::variable(var, None));
        yes.push(Stmt::expr(js::Expr::assign(var.into(), then)));
        no.push(Stmt::expr(js::Expr::assign(var.into(), or_else)));
        self.out.push(Stmt::new(Js::If(test, yes, no)));
        var.into()
    }

    /// The value of something with branches, by a variable that each of them sets.
    pub(super) fn value_by_statements(&mut self, e: &'p Expr) -> js::Expr {
        if matches!(self.types.get(e.ty), Ty::Void | Ty::Never) {
            self.into(e, Dest::Discard);
            return js::Expr::Undefined;
        }
        let var = self.changing_var("t");
        self.out.push(Stmt::variable(var, None));
        self.into(e, Dest::Set(var));
        var.into()
    }

    /// `e?`
    fn try_value(&mut self, value: &'p Expr, wrap: Option<u32>, ty: TyId, want: Want) -> js::Expr {
        let is_optional = matches!(self.types.get(value.ty), Ty::Optional(_));
        if is_optional {
            let found = self.value(value, want);
            let found = self.stable("t", found);
            let is_none = js::Expr::binary(Binary::Eq, found.clone(), js::Expr::Undefined);
            let (leave, ()) = self.apart(|g| g.leave(js::Expr::Undefined, Span::default()));
            self.out.push(Stmt::new(Js::If(is_none, leave, Vec::new())));
            return self.inside(found, value.ty);
        }
        let found = self.value(value, Want::Read);
        let found = self.stable("r", found);
        let is_error = js::Expr::binary(Binary::Eq, found.clone().member("_tag"), js::Expr::int(1));
        let error = match wrap {
            // The other case is the same in every `Result`.
            None => found.clone(),
            Some(case) => {
                let inner = found.clone().member("_0");
                let outer = object(vec![("_tag", js::Expr::int(case.into())), ("_0", inner)]);
                object(vec![("_tag", js::Expr::int(1)), ("_0", outer)])
            }
        };
        let (then, ()) = self.apart(|g| g.leave(error, Span::default()));
        self.out.push(Stmt::new(Js::If(is_error, then, Vec::new())));
        if matches!(self.types.get(ty), Ty::Void) {
            return js::Expr::Undefined;
        }
        self.own(found.member("_0"), ty, Held::Read, want)
    }

    /// Names that a pattern in a condition has introduced and that change get variables, at the start of what the condition guards.
    pub(super) fn settle(&mut self, cond: &'p Expr) {
        match &cond.kind {
            ExprKind::Is(_, pattern) => self.settle_pattern(pattern),
            ExprKind::And(a, b) => {
                self.settle(a);
                self.settle(b);
            }
            _ => {}
        }
    }

    pub(super) fn settle_pattern(&mut self, pattern: &'p Pattern) {
        super::pattern::bound(pattern, &mut |id| {
            if self.is_changed(id) && !self.body.locals[id.index()].owns {
                let ty = self.body.decls[id.index()].ty;
                let value = self.body.locals[id.index()].value.clone();
                let value = self.own(value, ty, Held::Read, Want::Keep);
                let var = self.changing_var(self.local_name(id));
                self.out.push(Stmt::variable(var, Some(value)));
                self.body.locals[id.index()] = Slot {
                    value: var.into(),
                    owns: true,
                };
            }
        });
    }

    /// The instance whose code this is.
    pub(super) fn owner(&mut self) -> js::Expr {
        match &self.body.owner {
            Some(owner) => owner.clone(),
            None => self.of_runtime("top"),
        }
    }
}

/// Whether an expression probably needs statements of its own, so that one with branches had better be made of them too.
pub(super) fn needs_statements(e: &Expr) -> bool {
    let any = |parts: &[Expr]| parts.iter().any(needs_statements);
    match &e.kind {
        ExprKind::Const(_)
        | ExprKind::Local(_)
        | ExprKind::Cell(_)
        | ExprKind::Global(_)
        | ExprKind::Token(_)
        | ExprKind::None
        | ExprKind::ServiceCell(..)
        | ExprKind::Known(_)
        | ExprKind::Reload(_) => false,
        ExprKind::Unary(_, a)
        | ExprKind::Convert(_, a)
        | ExprKind::Field(a, _)
        | ExprKind::Some(a)
        | ExprKind::Panic(a)
        | ExprKind::Json(_, a)
        | ExprKind::Is(a, _)
        | ExprKind::Await(a)
        | ExprKind::Spawn(a) => needs_statements(a),
        ExprKind::Binary(_, a, b) | ExprKind::And(a, b) | ExprKind::Or(a, b) => {
            needs_statements(a) || needs_statements(b)
        }
        ExprKind::Struct(parts)
        | ExprKind::Tuple(parts)
        | ExprKind::Variant(_, parts)
        | ExprKind::List(parts)
        | ExprKind::Concat(parts)
        | ExprKind::Call(_, _, parts)
        | ExprKind::CallService(_, _, parts)
        | ExprKind::Emit(_, parts)
        | ExprKind::Closure(_, parts)
        | ExprKind::Background(_, parts) => any(parts),
        ExprKind::CallValue(f, args) => needs_statements(f) || any(args),
        ExprKind::Map(entries) => entries
            .iter()
            .any(|(k, v)| needs_statements(k) || needs_statements(v)),
        ExprKind::Block(stmts, value) => {
            !stmts.is_empty() || value.as_deref().is_none_or(needs_statements)
        }
        ExprKind::If(cond, then, or_else) => {
            needs_statements(cond)
                || needs_statements(then)
                || or_else.as_deref().is_none_or(needs_statements)
        }
        ExprKind::Match(value, arms) => {
            needs_statements(value)
                || arms.iter().any(|arm| {
                    arm.guard.as_ref().is_some_and(needs_statements) || needs_statements(&arm.body)
                })
        }
        _ => true,
    }
}
