//! Expressions and statements.

use std::rc::Rc;

use mosaic_ir::{
    Arm,
    BinaryOp::{self, Eq, Ge, Gt, Le, Lt, Ne},
    Const, Expr, ExprKind, Pattern, PlaceRoot, Stmt, StmtKind, Ty, TypeTable, UnaryOp,
};
use mosaic_solver::{Formula, Term};

use super::{Frame, IssueKind, Machine, State, TOO_MANY_STEPS, Waits};
use crate::math::{is_false, is_true};
use crate::text::Text;
use crate::value::{Fragment, Function, Made, Time, Value};

impl Machine<'_> {
    /// Evaluates an expression.
    pub fn expr(&mut self, e: &Expr, frame: &mut Frame) -> Value {
        if is_false(&self.path) {
            return Value::Void;
        }
        if !self.step() {
            let at = std::mem::replace(&mut self.g.cx.at, e.span);
            self.outside_if(Formula::TRUE, TOO_MANY_STEPS);
            let value = self.any(TOO_MANY_STEPS, e.ty);
            self.g.cx.at = at;
            return value;
        }
        let outer = std::mem::replace(&mut self.g.cx.at, e.span);
        let value = if self.judging.is_some() && !passes_side_on(&e.kind) {
            let value = self.on_side(None, |m| m.expr_kind(e, frame));
            self.set_needs(0);
            value
        } else {
            self.expr_kind(e, frame)
        };
        let value = match value {
            Value::Bool(holds) => Value::Bool(self.short(holds)),
            other => other,
        };
        self.g.cx.at = outer;
        value
    }

    /// Evaluates a condition.
    pub fn condition(&mut self, e: &Expr, frame: &mut Frame) -> Formula {
        let value = self.expr(e, frame);
        if is_false(&self.path) {
            return Formula::FALSE;
        }
        self.truth(&value)
    }

    fn all(&mut self, es: &[Expr], frame: &mut Frame) -> Vec<Value> {
        es.iter().map(|e| self.expr(e, frame)).collect()
    }

    fn expr_kind(&mut self, e: &Expr, frame: &mut Frame) -> Value {
        // Only for this expression, not for its parts.
        let is_awaited = std::mem::take(&mut self.is_awaited);
        match &e.kind {
            ExprKind::Const(Const::Bytes(bytes)) if bytes.len() > MOST_BYTES => {
                self.any("a long file", e.ty)
            }
            ExprKind::Const(c) => constant(c).unwrap_or_else(|| {
                self.outside_if(Formula::TRUE, "a number that isn't finite");
                Value::Num(Term::zero())
            }),
            ExprKind::Local(id) => {
                let known = frame.locals.get(id.0 as usize).cloned().flatten();
                known.unwrap_or_else(|| self.any("a name without a value", e.ty))
            }
            ExprKind::Cell(id) => match frame.scope.clone() {
                Some(scope) => self.cell(&scope, *id),
                None => self.any("a cell outside of its component", e.ty),
            },
            ExprKind::Global(id) => self.global(*id),
            ExprKind::Token(id) => self.token_at(frame.scope.as_ref(), *id),
            ExprKind::Unary(op, a) => {
                let side = self.side().filter(|_| *op == UnaryOp::Not);
                let value = self.on_side(side.map(|s| !s), |m| m.expr(a, frame));
                self.unary(*op, a.ty, &value)
            }
            ExprKind::Binary(op, a, b) => {
                let both = |m: &mut Self| (m.expr(a, frame), m.expr(b, frame));
                let (x, y) = self.on_side(None, both);
                self.set_needs(0);
                if is_false(&self.path) {
                    return Value::Void;
                }
                let is_plain = {
                    let types = &self.program.types;
                    has_no_layout(types, a) && has_no_layout(types, b)
                };
                if !is_plain
                    && matches!(op, Lt | Le | Gt | Ge | Eq | Ne)
                    && let Some(holds) = self.judged_comparison(*op, a.ty, &x, &y)
                {
                    return Value::Bool(holds);
                }
                self.binary(*op, a.ty, b.ty, &x, &y)
            }
            ExprKind::And(a, b) => {
                let first = self.condition(a, frame);
                let needs = self.needs();
                self.set_needs(0);
                let value = self.branch(
                    &first,
                    frame,
                    |m, f| m.expr(b, f),
                    |_, _| Value::truth(false),
                );
                self.needs_of(self.side() == Some(false), needs, self.needs());
                Value::Bool(self.truth(&value))
            }
            ExprKind::Or(a, b) => {
                let first = self.condition(a, frame);
                let needs = self.needs();
                self.set_needs(0);
                let value = self.branch(
                    &first,
                    frame,
                    |_, _| Value::truth(true),
                    |m, f| m.expr(b, f),
                );
                self.needs_of(self.side() == Some(true), needs, self.needs());
                Value::Bool(self.truth(&value))
            }
            ExprKind::Convert(how, a) => {
                let value = self.expr(a, frame);
                self.convert(*how, a.ty, e.ty, value)
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                Value::parts(self.all(parts, frame))
            }
            ExprKind::Field(a, index) => {
                let value = self.expr(a, frame);
                self.part(&value, *index as usize, e.ty)
            }
            ExprKind::Variant(tag, parts) => Value::case(*tag, self.all(parts, frame)),
            ExprKind::None => Value::none(),
            ExprKind::Some(a) => Value::some(self.expr(a, frame)),
            ExprKind::List(items) => {
                let items = self.all(items, frame);
                match self.program.types.get(e.ty) {
                    Ty::Set(_) => self.set_of(items),
                    _ => Value::list(items),
                }
            }
            ExprKind::Map(entries) => {
                let mut map = Vec::new();
                for (key, value) in entries {
                    let (key, value) = (self.expr(key, frame), self.expr(value, frame));
                    map.push((key, value));
                }
                self.map_of(map, e.ty)
            }
            ExprKind::Concat(parts) => {
                let parts = self.all(parts, frame);
                let texts: Vec<Text> = parts.iter().map(|p| self.text(p)).collect();
                Value::Str(self.one_of_few(Text::joined(texts)))
            }
            ExprKind::Call(func, _, args) => {
                let args = self.on_side(None, |m| m.all(args, frame));
                if is_false(&self.path) {
                    return Value::Void;
                }
                let callee = &self.program.funcs[*func];
                if args.len() > callee.params as usize {
                    self.waits = Some(Waits::Service);
                    return self.call_on_service(callee, &args, e.ty);
                }
                let scope = frame.scope.clone();
                self.call_or_start(*func, &[], args, scope.as_ref(), is_awaited)
                    .0
            }
            ExprKind::CallMut(func, _, place, args) => {
                let steps = self.path_of(place, frame);
                let mut all = vec![Value::Void];
                all.extend(self.all(args, frame));
                if is_false(&self.path) {
                    return Value::Void;
                }
                all[0] = self.read_place(place, &steps, frame);
                let scope = frame.scope.clone();
                let (value, changed) =
                    self.call_or_start(*func, &[], all, scope.as_ref(), is_awaited);
                if let Some(changed) = changed {
                    self.write_place(place, &steps, changed, frame);
                }
                value
            }
            ExprKind::CallValue(callee, args) => {
                let callee = self.expr(callee, frame);
                let args = self.all(args, frame);
                if is_false(&self.path) {
                    return Value::Void;
                }
                self.is_awaited = is_awaited;
                self.call_value(&callee, args, e.ty)
            }
            ExprKind::CallTrait { .. } => self.any("a call that isn't resolved", e.ty),
            ExprKind::CallService(service, method, args) => {
                let args = self.all(args, frame);
                if is_false(&self.path) {
                    return Value::Void;
                }
                self.services_change();
                self.waits = Some(self.waits_for(*service, *method));
                let effects = self.effects.clone();
                let ret = match self.program.types.get(e.ty) {
                    // Its value is what the task gives.
                    Ty::Task(ret) => *ret,
                    _ => e.ty,
                };
                effects.call_service(self, (*service, *method), &args, ret)
            }
            ExprKind::ServiceCell(service, index) => self.service_cell(*service, *index),
            ExprKind::Emit(event, args) => {
                let args = self.all(args, frame);
                if is_false(&self.path) {
                    return Value::Void;
                }
                if let Some(scope) = frame.scope.clone() {
                    self.services_change();
                    let effects = self.effects.clone();
                    effects.emit(self, &scope, *event, &args);
                }
                Value::Void
            }
            ExprKind::Reload(cell) => {
                if let Some(scope) = frame.scope.clone() {
                    self.services_change();
                    let effects = self.effects.clone();
                    effects.reload(self, &scope, *cell);
                }
                Value::Void
            }
            ExprKind::Closure(func, captures) => {
                let captures = self.all(captures, frame);
                Value::Func(Rc::new(Function::Closure(
                    *func,
                    captures,
                    frame.scope.clone(),
                )))
            }
            ExprKind::Background(func, captures) => {
                let captures = self.all(captures, frame);
                if is_false(&self.path) {
                    return Value::Void;
                }
                // It has the values of now, so it gives the same as if it ran here. It stops for the same values, too, but only on arrival.
                let (path, issues) = (self.path.clone(), self.issues.len());
                let value = self.call_with(*func, &captures, Vec::new(), None).0;
                if self.follows {
                    self.path = path;
                    let all = self.issues.split_off(issues).into_iter();
                    let (stops, others): (Vec<_>, Vec<_>) =
                        all.partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
                    self.issues.extend(others);
                    self.wrong_works.extend(stops);
                }
                self.waits = Some(Waits::Work);
                value
            }
            // It is always right that nothing is known: the work computes the same itself.
            ExprKind::Known(_) => Value::none(),
            ExprKind::Block(stmts, value) => self.block(stmts, value.as_deref(), frame),
            ExprKind::If(cond, then, otherwise) => {
                let when = self.on_side(None, |m| m.condition(cond, frame));
                let mut needs = 0;
                let value = self.branch(
                    &when,
                    frame,
                    |m, f| {
                        let value = m.expr(then, f);
                        needs = m.needs();
                        value
                    },
                    |m, f| match otherwise {
                        Some(otherwise) => m.expr(otherwise, f),
                        None => Value::Void,
                    },
                );
                self.needs_of(false, needs, self.needs());
                value
            }
            ExprKind::Match(value, arms) => {
                let value = self.on_side(None, |m| m.expr(value, frame));
                self.arms(&value, arms, frame)
            }
            ExprKind::Is(value, pattern) => {
                let value = self.expr(value, frame);
                Value::Bool(self.matches(pattern, &value, frame))
            }
            ExprKind::Try { value, wrap } => self.try_value(value, *wrap, e, frame),
            ExprKind::Await(task) => self.await_task(task, e.ty, frame),
            ExprKind::Spawn(call) => {
                self.services_change();
                if self.follows {
                    self.expr(call, frame);
                }
                self.opaque()
            }
            ExprKind::Panic(message) => {
                let message = self.expr(message, frame);
                let text = self.text(&message);
                let what = text.as_const().unwrap_or("`panic`").to_owned();
                self.stop_if(Formula::TRUE, &what);
                self.path = Formula::FALSE;
                Value::Void
            }
            ExprKind::CheckRefined(id, a) => {
                let value = self.expr(a, frame);
                let condition = self.program.refined[*id].condition;
                let before = self.issues.len();
                let holds = self.call(condition, vec![value.clone()], None);
                let mut holds = self.truth(&holds);
                // Where the condition stops, it isn't true, and the program goes on.
                for issue in self.issues.split_off(before) {
                    match issue.kind {
                        IssueKind::Stop(_) => holds = holds & !issue.when,
                        IssueKind::Outside(_) => self.issues.push(issue),
                    }
                }
                Value::some_if(holds, value)
            }
            ExprKind::ViewBlock(block) => match frame.scope.clone() {
                Some(scope) => {
                    let comp = &self.program.comps[scope.instance().comp];
                    if comp.blocks[*block].params.is_empty() {
                        Value::View(Rc::new(Fragment::Block(*block, scope, Vec::new())))
                    } else {
                        Value::Func(Rc::new(Function::Block(*block, scope)))
                    }
                }
                None => self.any("a view outside of its component", e.ty),
            },
            ExprKind::MakeView(usage) => {
                let name = self.program.comps[usage.comp].name.as_str();
                Value::View(Rc::new(Fragment::Instance(Rc::new(Made {
                    name: self.scene.names.of(&**usage, name),
                    usage: (**usage).clone(),
                    locals: frame.locals.clone(),
                    scope: frame.scope.clone(),
                }))))
            }
            ExprKind::Quantifier(q) => Value::Bool(self.quantifier(q, frame)),
            ExprKind::SpecAttr(_, name)
                if matches!(name.as_str(), "states" | "transitions")
                    && self.more_facts.is_some() =>
            {
                // It doesn't matter what is on the screen now.
                self.fact_of(&Value::Time(Time::States), name.as_str(), e.ty)
            }
            ExprKind::SpecAttr(of, name) => {
                let of = self.expr(of, frame);
                self.fact_of(&of, name.as_str(), e.ty)
            }
            ExprKind::SpecCall(of, name, args) if name.as_str() == "reaches" => {
                let of = self.on_side(None, |m| m.expr(of, frame));
                self.set_needs(0);
                let more = self.more_facts.clone();
                let known = match (&of, &args[..], more) {
                    (Value::Time(state), [later], Some(more)) => {
                        more.reaches(self, *state, later, frame)
                    }
                    _ => None,
                };
                match known {
                    Some(holds) => Value::Bool(holds),
                    None => self.relation(&of, name.as_str(), &[], e.ty),
                }
            }
            ExprKind::SpecCall(of, name, args) => {
                let (of, args) = self.on_side(None, |m| (m.expr(of, frame), m.all(args, frame)));
                self.set_needs(0);
                self.relation(&of, name.as_str(), &args, e.ty)
            }
            ExprKind::SpecSelf => self.spec_self(frame),
            ExprKind::SpecStateIs(of, cell, pattern) => {
                let of = self.on_side(None, |m| m.expr(of, frame));
                let more = self.more_facts.clone();
                let value = match (&of, more) {
                    (Value::Time(state), Some(more)) => more.cell_in(self, *state, *cell),
                    _ => None,
                };
                match value {
                    Some(value) => Value::Bool(self.matches(pattern, &value, frame)),
                    None => {
                        let what = "a state that isn't looked at";
                        self.outside_if(Formula::TRUE, what);
                        self.any(what, e.ty)
                    }
                }
            }
            ExprKind::Render(_) => self.opaque(),
            ExprKind::MakeService(_, values) => {
                // The service may call the functions that it gets whenever it runs.
                for (_, value) in values {
                    self.expr(value, frame);
                    if self.has_functions(value.ty, 0) {
                        self.outside_if(Formula::TRUE, "a service that gets a function");
                    }
                }
                self.opaque()
            }
            ExprKind::Json(_, a) => {
                self.expr(a, frame);
                self.any("JSON", e.ty)
            }
            ExprKind::Error => self.any("code with an error", e.ty),
        }
    }

    /// Runs one of two ways, or both where it isn't known which.
    pub(super) fn branch(
        &mut self,
        when: &Formula,
        frame: &mut Frame,
        then: impl FnOnce(&mut Self, &mut Frame) -> Value,
        otherwise: impl FnOnce(&mut Self, &mut Frame) -> Value,
    ) -> Value {
        if is_true(when) {
            return then(self, frame);
        }
        if is_false(when) || is_false(&self.path) {
            return otherwise(self, frame);
        }
        let path = self.path.clone();
        let before = self.state(frame);
        let arrivals = self.arrivals;
        self.path = path.clone() & when;
        let in_a = self.path.clone();
        let a = then(self, frame);
        let after_a = self.state(frame);
        if self.arrivals != arrivals {
            // The present began on this way, so it is the one that was taken.
            return a;
        }
        let left_a = std::mem::replace(&mut self.path, path.clone() & !when);
        let in_b = self.path.clone();
        self.restore(frame, before);
        let b = otherwise(self, frame);
        let left_b = self.path.clone();
        if self.arrivals != arrivals || is_false(&left_a) && !is_false(&in_a) {
            // Only the second way goes on from here.
            return b;
        }
        if is_false(&left_b) && !is_false(&in_b) {
            self.path = left_a;
            self.restore(frame, after_a);
            return a;
        }
        let same = |x: &Formula, y: &Formula| crate::value::same_formula(x, y);
        self.path = if same(&left_a, &in_a) && same(&left_b, &in_b) {
            path
        } else {
            left_a | left_b
        };
        let after_b = self.state(frame);
        let joined = self.join_states(when, after_a, after_b);
        self.restore(frame, joined);
        self.join(when, a, b)
    }

    fn arms(&mut self, value: &Value, arms: &[Arm], frame: &mut Frame) -> Value {
        let Some((arm, rest)) = arms.split_first() else {
            // The checker has shown that this isn't reached.
            self.path = Formula::FALSE;
            return Value::Void;
        };
        let mut when = self.matches(&arm.pattern, value, frame);
        if rest.is_empty() && arm.guard.is_none() {
            when = Formula::TRUE;
        }
        if let Some(guard) = &arm.guard {
            let holds = self.branch(
                &when,
                frame,
                |m, f| Value::Bool(m.on_side(None, |m| m.condition(guard, f))),
                |_, _| Value::truth(false),
            );
            when = self.truth(&holds);
        }
        let mut needs = 0;
        let value = self.branch(
            &when,
            frame,
            |m, f| {
                let value = m.expr(&arm.body, f);
                needs = m.needs();
                value
            },
            |m, f| m.arms(value, rest, f),
        );
        self.needs_of(false, needs, self.needs());
        value
    }

    /// `e?`
    fn try_value(&mut self, value: &Expr, wrap: Option<u32>, e: &Expr, frame: &mut Frame) -> Value {
        let result = self.expr(value, frame);
        if is_false(&self.path) {
            return Value::Void;
        }
        let optional = matches!(self.program.types.get(value.ty), Ty::Optional(_));
        let cases = self.cases(&result);
        // `some(value)` is case 1 of an optional, and `ok(value)` is case 0 of a `Result`.
        let good = u32::from(optional);
        let mut fails = Formula::FALSE;
        let mut inside = None;
        let mut error = Value::Void;
        for case in cases.iter() {
            if case.tag == good {
                inside = case.parts.first().cloned();
            } else {
                fails = fails | &case.when;
                error = case.parts.first().cloned().unwrap_or(Value::Void);
            }
        }
        let early = if optional {
            Value::none()
        } else {
            let error = match wrap {
                Some(tag) => Value::case(tag, vec![error]),
                None => error,
            };
            Value::case(1, vec![error])
        };
        self.leave_if(&fails, early, frame);
        inside.unwrap_or_else(|| self.any("a value that isn't there", e.ty))
    }

    /// Returns from the function if the condition holds.
    fn leave_if(&mut self, when: &Formula, value: Value, frame: &mut Frame) {
        let leaves = self.path.clone() & when;
        if is_false(&leaves) {
            return;
        }
        let state = self.state(frame);
        frame.returned.push((leaves, value, state));
        self.path = self.path.clone() & !when;
    }

    fn block(&mut self, stmts: &[Stmt], value: Option<&Expr>, frame: &mut Frame) -> Value {
        let mut deferred: Vec<(&Expr, Formula)> = Vec::new();
        let outer = self.g.cx.at;
        let returned = frame.returned.len();
        let around = frame.loops.last();
        let left = around.map_or((0, 0), |l| (l.broken.len(), l.skipped.len()));
        for stmt in stmts {
            if is_false(&self.path) {
                break;
            }
            self.g.cx.at = stmt.span;
            if let StmtKind::Defer(e) = &stmt.kind {
                deferred.push((e, self.path.clone()));
            } else {
                self.on_side(None, |m| m.stmt(stmt, frame));
            }
        }
        self.g.cx.at = outer;
        let result = match value {
            Some(value) => self.expr(value, frame),
            None => Value::Void,
        };
        if !deferred.is_empty() {
            // They run however the block is left.
            for i in returned..frame.returned.len() {
                let (when, _, state) = frame.returned[i].clone();
                frame.returned[i].2 = self.leave_block(&deferred, &when, state, frame);
            }
            let ways = frame.loops.last().cloned().unwrap_or_default();
            for (i, (when, state)) in ways.broken.into_iter().enumerate().skip(left.0) {
                let state = self.leave_block(&deferred, &when, state, frame);
                frame.loops.last_mut().expect("there is one").broken[i].1 = state;
            }
            for (i, (when, state)) in ways.skipped.into_iter().enumerate().skip(left.1) {
                let state = self.leave_block(&deferred, &when, state, frame);
                frame.loops.last_mut().expect("there is one").skipped[i].1 = state;
            }
            for (e, _) in deferred.into_iter().rev() {
                self.on_side(None, |m| m.expr(e, frame));
            }
        }
        result
    }

    /// Runs what was deferred where a block is left early, and gives the state after that.
    fn leave_block(
        &mut self,
        deferred: &[(&Expr, Formula)],
        when: &Formula,
        state: State,
        frame: &mut Frame,
    ) -> State {
        let path = self.path.clone();
        let now = self.state(frame);
        self.restore(frame, state);
        for (e, reached) in deferred.iter().rev() {
            self.path = when.clone() & reached;
            let before = self.state(frame);
            let all = Formula::TRUE;
            self.expr(e, frame);
            let after = self.state(frame);
            // Only what was deferred before the block was left runs.
            let runs = if crate::value::same_formula(reached, when) {
                all
            } else {
                reached.clone()
            };
            let joined = self.join_states(&runs, after, before);
            self.restore(frame, joined);
        }
        let state = self.state(frame);
        self.restore(frame, now);
        self.path = path;
        state
    }

    pub(crate) fn stmt(&mut self, stmt: &Stmt, frame: &mut Frame) {
        match &stmt.kind {
            StmtKind::Let(id, e) => {
                let value = self.expr(e, frame);
                frame.set(*id, value);
            }
            StmtKind::LetPattern(pattern, e, otherwise) => {
                let value = self.expr(e, frame);
                let when = self.matches(pattern, &value, frame);
                if let Some(otherwise) = otherwise {
                    self.branch(
                        &when,
                        frame,
                        |_, _| Value::Void,
                        |m, f| m.expr(otherwise, f),
                    );
                }
            }
            StmtKind::Assign(place, e) => {
                let steps = self.path_of(place, frame);
                let value = self.expr(e, frame);
                if !is_false(&self.path) {
                    self.write_place(place, &steps, value, frame);
                }
            }
            StmtKind::AssignOp(op, place, e) => {
                let steps = self.path_of(place, frame);
                let old = self.read_place(place, &steps, frame);
                let value = self.expr(e, frame);
                if is_false(&self.path) {
                    return;
                }
                let new = if *op == BinaryOp::Add
                    && matches!(self.program.types.get(place.ty), Ty::Str | Ty::List(_))
                {
                    self.append(&old, &value)
                } else {
                    self.binary(*op, place.ty, e.ty, &old, &value)
                };
                self.write_place(place, &steps, new, frame);
            }
            StmtKind::Expr(e) | StmtKind::Expect(e) => {
                self.expr(e, frame);
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => self.expr(value, frame),
                    None => Value::Void,
                };
                self.leave_if(&Formula::TRUE, value, frame);
                self.path = Formula::FALSE;
            }
            StmtKind::Break | StmtKind::Continue => {
                let state = self.state(frame);
                let when = std::mem::replace(&mut self.path, Formula::FALSE);
                if let Some(around) = frame.loops.last_mut() {
                    if matches!(stmt.kind, StmtKind::Break) {
                        around.broken.push((when, state));
                    } else {
                        around.skipped.push((when, state));
                    }
                }
            }
            StmtKind::While(cond, body) => self.while_loop(cond, body, frame),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => self.for_loop(pattern, iter, body, frame),
            StmtKind::Defer(_) => unreachable!("collected by the block"),
        }
    }

    /// Binds the names of a pattern that always matches.
    pub(crate) fn bind(&mut self, pattern: &Pattern, value: &Value, frame: &mut Frame) {
        self.matches(pattern, value, frame);
    }

    /// The current value of a local or cell.
    pub(super) fn root_value(&mut self, root: PlaceRoot, frame: &mut Frame) -> Value {
        match root {
            PlaceRoot::Local(id) => frame
                .locals
                .get(id.0 as usize)
                .cloned()
                .flatten()
                .unwrap_or(Value::Void),
            PlaceRoot::Cell(id) => match frame.scope.clone() {
                Some(scope) => self.cell(&scope, id),
                None => Value::Void,
            },
        }
    }
}

/// The longest file in the program whose bytes are followed one by one.
const MOST_BYTES: usize = 1000;

/// The value of a constant. `None` for a number that isn't finite.
pub(crate) fn constant(c: &Const) -> Option<Value> {
    use mosaic_solver::Rational;
    Some(match c {
        Const::Bool(v) => Value::truth(*v),
        Const::Int(v) => Value::Num(whole(*v).into()),
        Const::Float(v) => Value::Num(Rational::from_f64(*v)?.into()),
        Const::Char(v) => Value::Num((*v as i64).into()),
        Const::Str(v) => Value::string(v.as_str()),
        Const::Color(v) => Value::Num(i64::from(*v).into()),
        Const::Void => Value::Void,
        Const::Bytes(v) => {
            Value::list(v.iter().map(|b| Value::Num(i64::from(*b).into())).collect())
        }
    })
}

/// An integer as a rational.
pub(crate) fn whole(v: i128) -> mosaic_solver::Rational {
    use mosaic_solver::Rational;
    match i64::try_from(v) {
        Ok(v) => v.into(),
        Err(_) => {
            let (high, low) = (v.div_euclid(1 << 62), v.rem_euclid(1 << 62));
            Rational::from(high as i64) * Rational::from(1i64 << 62) + Rational::from(low as i64)
        }
    }
}

/// Whether the parts of an expression matter to an assertion in the same way as the whole, or say themselves how they do.
fn passes_side_on(e: &ExprKind) -> bool {
    matches!(
        e,
        ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::Call(..)
            | ExprKind::Block(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Quantifier(..)
            | ExprKind::SpecCall(..)
    )
}

/// Whether a value is made of numbers, tokens and what the program keeps, so that no size of the layout takes part.
fn has_no_layout(types: &TypeTable, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::Global(_) | ExprKind::Token(_) | ExprKind::Cell(_) => true,
        ExprKind::Unary(_, a) | ExprKind::Convert(_, a) | ExprKind::Field(a, _) => {
            has_no_layout(types, a)
        }
        ExprKind::Binary(_, a, b) => has_no_layout(types, a) && has_no_layout(types, b),
        ExprKind::Call(_, _, values) => values.iter().all(|value| has_no_layout(types, value)),
        ExprKind::If(_, a, Some(b)) => has_no_layout(types, a) && has_no_layout(types, b),
        ExprKind::Block(before, Some(a)) => before.is_empty() && has_no_layout(types, a),
        // `t.to.width` is a state with this name.
        ExprKind::SpecAttr(of, _) => matches!(types.get(of.ty), Ty::StateRef(_)),
        _ => false,
    }
}
