//! What runs by itself in a turn after its first code: watches, loads, tasks that waited for others, what appears and disappears.

use mosaic_abi::EventId;
use mosaic_ir::{CellId, CellKind, Component, Expr, FuncId, Ty, TyId};
use mosaic_solver::Formula;

use super::follow::{Act, Code as Any, Done, RootCode, finds, is_outside, is_quiet};
use super::turns::{Cause, Point, Turns};
use crate::boxes::NodeId;
use crate::exec::{IssueKind, Machine, Updated, Waits};
use crate::math::{Range, is_false};
use crate::scope::Scope;
use crate::value::Value;

/// How often watches and loads are looked at in one turn.
const MOST_ROUNDS: usize = 8;

/// Steps of the solver to see whether something is due.
const STEPS_OF_DUE: u64 = 20_000;

const INPUT: &str = "an `async computed` whose inputs can't be worked out yet";

/// How deep types are looked into.
const MOST_DEPTH: usize = 8;

/// What a component does by itself when cells change.
pub(super) struct Due {
    /// For each watch: the value it has seen last, and what the value was when that was looked at last.
    watched: Vec<(Value, Value)>,
    loads: Vec<Load>,
    /// How much could change what comes from outside when that was looked at last.
    others: usize,
    reloads: usize,
}

/// An `async computed`.
struct Load {
    cell: CellId,
    /// Its inputs, with the values that they had when it was started last.
    inputs: Vec<(CellId, Value)>,
}

impl Turns<'_> {
    /// What watches and loads remember, before any code has run.
    pub fn due(&mut self) -> Due {
        let comp = self.component();
        let scope = self.case.scope.clone();
        let mut due = Due {
            watched: Vec::new(),
            loads: Vec::new(),
            others: 0,
            reloads: 0,
        };
        for watch in &comp.watches {
            let value = self.m().code(&watch.value, Some(&scope));
            due.watched.push((value.clone(), value));
        }
        for (cell, inputs) in self.loads_of(comp) {
            let inputs = self.values_of(&inputs);
            due.loads.push(Load { cell, inputs });
        }
        due
    }

    /// The first turn of a component whose cells have their first values: watches remember what they see, and when the views are made, its
    /// loads start, one after the other.
    pub fn first(&mut self) {
        let scope = self.case.scope.clone();
        let mut due = self.due();
        // The views are made with the first values.
        let made = self.m().moment();
        self.m().updated = Updated::Then(made);
        for index in 0..due.loads.len() {
            let inputs: Vec<_> = due.loads[index].inputs.iter().map(|(id, _)| *id).collect();
            due.loads[index].inputs = self.values_of(&inputs);
            self.load(due.loads[index].cell, &scope);
        }
        self.settle(&mut due);
    }

    /// The `async computed` of a component with their inputs.
    fn loads_of(&mut self, comp: &Component) -> Vec<(CellId, Vec<CellId>)> {
        let mut loads = Vec::new();
        for (cell, decl) in comp.cells.iter_enumerated() {
            let CellKind::Async { call, text, .. } = &decl.kind else {
                continue;
            };
            let text = text.as_deref().cloned().unwrap_or_default();
            if call.needs_size {
                let what = "an `async computed` that needs the size of the component";
                self.outside_if(Formula::TRUE, what);
            }
            loads.push((cell, text.inputs));
        }
        loads
    }

    fn values_of(&mut self, cells: &[CellId]) -> Vec<(CellId, Value)> {
        let values = cells.iter().map(|id| (*id, self.input(*id)));
        values.collect()
    }

    fn input(&mut self, id: CellId) -> Value {
        let scope = self.case.scope.clone();
        self.maybe_put_off(INPUT, |m| m.cell(&scope, id))
    }

    /// Works out what may be put off. If it stops, it is looked at again later in the turn, when it can be something else, and nothing here
    /// follows that.
    fn maybe_put_off<T>(&mut self, what: &str, f: impl FnOnce(&mut Machine<'_>) -> T) -> T {
        let (value, issues) = self.m().isolated(f);
        let (stops, others): (Vec<_>, Vec<_>) =
            (issues.into_iter()).partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        self.m().raise(&others);
        let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
        self.outside_if(stops, what);
        value
    }

    /// Starts an `async computed`.
    fn load(&mut self, cell: CellId, scope: &Scope) {
        if let CellKind::Async { call, .. } = &self.component().cells[cell].kind {
            self.maybe_put_off(INPUT, |m| m.arguments(call, Some(scope)));
        }
        self.run(RootCode::Load(cell), Some(scope), Vec::new());
    }

    /// Runs what is due until nothing is.
    pub fn settle(&mut self, due: &mut Due) {
        let mut left = Formula::FALSE;
        for round in 0..=MOST_ROUNDS {
            let mut any = Vec::new();
            if round < 2 {
                self.join_tasks(round == 1);
            }
            any.push(self.watches(due, round == MOST_ROUNDS));
            any.push(self.loads(due, round == MOST_ROUNDS));
            if round == 0 {
                self.inside();
            }
            any.push(self.update(due, round));
            left = Formula::or(any);
            if is_false(&left) && round > 0 {
                return;
            }
        }
        self.outside_if(left, "watches that start again and again in one turn");
    }

    /// Tasks go on that waited for others.
    fn join_tasks(&mut self, is_last: bool) {
        let mut first = self.log().acts.len();
        let mut again = Vec::new();
        let mut index = 0;
        while index < self.log().points.len() {
            let Point { waits, span } = self.point(index);
            if waits == Waits::Tasks {
                let when = self.perhaps("whether a task has ended");
                self.only_if(&when.clone(), |t| {
                    let follow = t.follow.clone();
                    let path = t.m().path.clone();
                    follow.0.borrow_mut().acts.push(Done {
                        when: path,
                        act: Act::Join(index),
                        span,
                    });
                    let now = t.m().moment();
                    let arrived = follow.go_on(t.m(), index, now);
                    let arrived = arrived.unwrap_or(Formula::FALSE);
                    t.given = t.given.clone() & when.implies(arrived);
                });
            }
            let log = self.log();
            for done in &log.acts[first..] {
                // Nothing looks at those before this one again.
                if matches!(done.act, Act::Wait(p) if p <= index && log.points[p].waits == Waits::Tasks)
                {
                    again.push(done.when.clone());
                }
            }
            first = log.acts.len();
            drop(log);
            index += 1;
        }
        if is_last {
            let what = "a task that waits for others again and again";
            self.outside_if(Formula::or(again), what);
        }
    }

    /// Whether something can hold in this turn. If the solver doesn't know, it can.
    fn is_possible(&mut self, when: &Formula) -> bool {
        if is_false(when) {
            return false;
        }
        if matches!(when, Formula::Const(true)) {
            return true;
        }
        let goal = !(when.clone() & &self.given);
        let steps = self.m().limits.solver[0];
        let solver = &mut self.m().g.cx.solver;
        solver.set_step_limit(STEPS_OF_DUE);
        let is_impossible =
            solver.prove_near(&goal, STEPS_OF_DUE).is_some() || solver.prove(&goal).is_unsat();
        solver.set_step_limit(steps);
        !is_impossible
    }

    fn watches(&mut self, due: &mut Due, only_look: bool) -> Formula {
        let comp = self.component();
        let scope = self.case.scope.clone();
        let mut any = Vec::new();
        for (index, watch) in comp.watches.iter().enumerate() {
            let what = "a `watch` whose value can't be worked out yet";
            let now = self.maybe_put_off(what, |m| m.code(&watch.value, Some(&scope)));
            let (before, last) = due.watched[index].clone();
            if now.is_same(&last) {
                continue;
            }
            due.watched[index].1 = now.clone();
            let path = self.m().path.clone();
            let mut differs = self.differs(&now, &before, watch.value.expr.ty);
            if watch.value.needs_size {
                // It remembers nothing before the size is known.
                differs = differs & self.perhaps("whether the size is known");
            }
            let differs = path & differs;
            if !self.is_possible(&differs) {
                continue;
            }
            any.push(differs.clone());
            if only_look {
                continue;
            }
            if self.may_be_early(due) && self.reads_size(watch.func) {
                let what = "a `watch` that reads the size before it is known";
                self.outside_if(differs.clone(), what);
            }
            due.watched[index].0 = self.m().join(&differs, now, before);
            self.only_if(&differs, |t| {
                t.cancel(RootCode::Func(watch.func), &scope);
                t.run(RootCode::Func(watch.func), Some(&scope), Vec::new());
            });
        }
        Formula::or(any)
    }

    /// Whether a function reads the size of the component. Before the first layout that is the size of the window.
    fn reads_size(&self, func: FuncId) -> bool {
        let func = &self.case.machine.program.funcs[func];
        let is_size = |kind: &CellKind| matches!(kind, CellKind::SelfWidth | CellKind::SelfHeight);
        let mut cells = self.component().cells.iter().enumerate();
        cells.any(|(index, cell)| is_size(&cell.kind) && func.reads.contains(index))
    }

    /// Whether the turn can come before the first layout. Events and tasks that they start come later.
    fn may_be_early(&self, due: &Due) -> bool {
        match self.cause {
            Cause::Start | Cause::Answer | Cause::Outside => true,
            Cause::GoOn(_) => !due.loads.is_empty(),
            Cause::Event(..) | Cause::Mount | Cause::Appear => false,
        }
    }

    /// Tasks of some code end, because it starts again.
    fn cancel(&mut self, code: RootCode, scope: &Scope) {
        let program = self.case.machine.program;
        let root = self
            .follow
            .root_of(self.case.machine.program, code, Some(scope));
        let path = self.m().path.clone();
        let span = self.m().g.cx.at;
        self.follow.0.borrow_mut().acts.push(Done {
            when: path,
            act: Act::Cancel(root),
            span,
        });
        let defers = match code {
            RootCode::Func(func) => finds_defer(program, Any::Func(func)),
            RootCode::Load(cell) => match &self.component().cells[cell].kind {
                CellKind::Async { call, .. } => finds_defer(program, Any::Expr(&call.expr)),
                _ => false,
            },
        };
        if defers {
            self.outside_if(Formula::TRUE, "`defer` in a task that is cancelled");
        }
    }

    fn loads(&mut self, due: &mut Due, only_look: bool) -> Formula {
        let scope = self.case.scope.clone();
        let reloads = self.log().reloads[due.reloads..].to_vec();
        due.reloads += reloads.len();
        let mut any = Vec::new();
        for index in 0..due.loads.len() {
            let cell = due.loads[index].cell;
            let mut must = Vec::new();
            for (when, whose, which) in &reloads {
                if *which == cell && whose.instance().path.is_empty() {
                    must.push(when.clone());
                }
            }
            let mut inputs = Vec::new();
            for (id, before) in due.loads[index].inputs.clone() {
                let now = self.input(id);
                if !now.is_same(&before) {
                    let ty = self.component().cells[id].ty;
                    must.push(self.differs(&now, &before, ty));
                }
                inputs.push((id, now, before));
            }
            let when = self.m().path.clone() & Formula::or(must);
            if !self.is_possible(&when) {
                continue;
            }
            any.push(when.clone());
            if only_look {
                continue;
            }
            let inputs = inputs.into_iter();
            let inputs = inputs.map(|(id, now, before)| (id, self.m().join(&when, now, before)));
            due.loads[index].inputs = inputs.collect();
            // If it only computes, the run before may go on for a while. Nothing tells that from a new one until it arrives: see
            // [`Follow::loaded`](super::follow::Follow).
            self.only_if(&when, |t| {
                t.cancel(RootCode::Load(cell), &scope);
                t.m().set_cell(&scope, cell, Value::case(0, Vec::new()));
                t.load(cell, &scope);
            });
        }
        // What starting a load has set isn't a change of what they read, unless a load reads another one.
        Formula::or(any)
    }

    /// Whether a value counts as another one than before.
    fn differs(&mut self, now: &Value, before: &Value, ty: TyId) -> Formula {
        let mut differs = !self.m().equal(now, before);
        if self.m().has_floats(ty, 0) {
            // `0.0` and `-0.0` are equal, but not identical.
            differs = differs | self.perhaps("whether a number has changed its sign");
        }
        differs
    }

    /// What components inside do by themselves.
    fn inside(&mut self) {
        let program = self.case.machine.program;
        for index in 0..self.case.machine.scene.instances.len() {
            let shown = &self.case.machine.scene.instances[index];
            if shown.scope.instance().path.is_empty() {
                continue;
            }
            let (scope, there) = (shown.scope.clone(), shown.there.clone());
            let comp = &program.comps[scope.instance().comp];
            for watch in &comp.watches {
                if !is_quiet(program, Any::Func(watch.func)) {
                    self.outside_if(there.clone(), "a `watch` of a component inside");
                }
            }
            for (id, cell) in comp.cells.iter_enumerated() {
                let CellKind::Async { call, .. } = &cell.kind else {
                    continue;
                };
                if is_quiet(program, Any::Expr(strip_await(&call.expr))) {
                    continue;
                }
                let when = there.clone() & self.perhaps("whether a component inside loads");
                self.only_if(&when, |t| {
                    // Any state of it, and any properties.
                    let follow = t.follow.clone();
                    follow.forget_inside(t.m(), &scope);
                    t.run(RootCode::Load(id), Some(&scope), Vec::new());
                });
            }
        }
    }

    /// Views are updated: something disappears, and what comes from outside may be something else.
    fn update(&mut self, due: &mut Due, round: usize) -> Formula {
        let mut any = Vec::new();
        let now = self.m().moment();
        // What has disappeared keeps the names that it had, and the rest has new ones.
        self.m().updated = Updated::Sometime;
        let has_disappeared = self.disappear(round);
        self.m().updated = Updated::Then(now);
        any.push(has_disappeared);
        let others = {
            let log = self.log();
            Formula::or(log.others[due.others..].to_vec())
        };
        due.others = self.log().others.len();
        if !is_false(&others) {
            let when = others & self.perhaps("whether something outside changes in the same turn");
            self.renew_outside(&when);
            // It may have come before the views were updated, or after that.
            self.m().updated = Updated::Sometime;
            any.push(when);
        }
        Formula::or(any)
    }

    fn disappear(&mut self, round: usize) -> Formula {
        let mut any = Vec::new();
        for index in (0..self.case.machine.scene.nodes.len()).rev() {
            let m = &self.case.machine;
            let seen = &m.scene.nodes[index];
            let is_in_list = seen.path.contains('[');
            let own = seen.handlers.iter().filter(|h| h.0 == EventId::Disappear);
            let own: Vec<_> = own.map(|(_, f, scope)| (*f, scope.clone())).collect();
            if own.is_empty() {
                continue;
            }
            let there = m.g.there(NodeId(index as u32));
            let when = there & self.perhaps("whether something disappears");
            if is_in_list || round > 0 {
                let what = "what happens when several views disappear in a turn";
                self.outside_if(when, what);
                continue;
            }
            for (func, scope) in own {
                self.only_if(&when, |t| {
                    t.run(RootCode::Func(func), scope.as_ref(), Vec::new());
                });
            }
            any.push(when);
        }
        Formula::or(any)
    }

    /// What comes from outside gets other values, which still meet the conditions of the `spec`.
    pub fn renew_outside(&mut self, when: &Formula) {
        let follow = self.follow.clone();
        self.only_if(when, |t| {
            let cells = follow.0.borrow().cells.clone();
            for (scope, id) in cells {
                let m = t.m();
                let cell = &m.program.comps[scope.instance().comp].cells[id];
                if !scope.instance().path.is_empty() || !is_outside(&cell.kind) {
                    continue;
                }
                let value = match cell.kind {
                    CellKind::SelfWidth | CellKind::SelfHeight => {
                        let why = m.g.cx.note("the size that it gets later");
                        Value::Num(m.g.cx.loose_real(why, Range::from(0)))
                    }
                    _ => {
                        let path = follow.name(cell.name.as_str());
                        m.outside_value(&path, cell.ty)
                    }
                };
                m.set_cell(&scope, id, value);
            }
            t.m().services_change();
            let scope = t.case.scope.clone();
            for given in t.givens.clone() {
                let slack = crate::prove::slack_of_givens();
                let m = t.m();
                let (holds, issues) =
                    m.isolated(|m| m.judge_given(&slack, |m| m.code(&given, Some(&scope))));
                let stops = Formula::or(issues.into_iter().filter_map(|issue| {
                    matches!(issue.kind, IssueKind::Stop(_)).then_some(issue.when)
                }));
                let when = t.m().path.clone();
                t.given = t.given.clone() & when.implies(holds & !stops);
            }
        });
        self.changes_outside = self.changes_outside.clone() | when;
    }
}

fn strip_await(e: &Expr) -> &Expr {
    match &e.kind {
        mosaic_ir::ExprKind::Await(inner) => inner,
        _ => e,
    }
}

/// Whether code has a `defer`, itself or in what it calls.
fn finds_defer(program: &mosaic_ir::Program, code: Any<'_>) -> bool {
    finds(program, code, &|_, e| match &e.kind {
        mosaic_ir::ExprKind::Block(stmts, _) => stmts
            .iter()
            .any(|stmt| matches!(stmt.kind, mosaic_ir::StmtKind::Defer(_))),
        _ => false,
    })
}

impl Machine<'_> {
    /// Whether values of a type may have numbers with a sign for zero.
    fn has_floats(&self, ty: TyId, depth: usize) -> bool {
        let has = |ty: &TyId| self.has_floats(*ty, depth + 1);
        // Types of the program can have parameters. What they stand for here is written in the type of the value.
        let has_part = |ty: &TyId, args: &[TyId]| match self.program.types.get(*ty) {
            Ty::Param(index, _) => args.get(*index as usize).is_none_or(has),
            _ => has(ty),
        };
        if depth > MOST_DEPTH {
            return true;
        }
        match self.base(ty) {
            Ty::Bool | Ty::Int(_) | Ty::Str | Ty::Char | Ty::Color | Ty::Void | Ty::Never => false,
            Ty::Optional(item) | Ty::List(item) | Ty::Set(item) => has(item),
            Ty::Map(key, item) => has(key) || has(item),
            Ty::Tuple(parts) => parts.iter().any(has),
            Ty::Struct(id, args) => {
                let mut fields = self.program.structs[*id].fields.iter();
                fields.any(|field| has_part(&field.ty, args))
            }
            Ty::Enum(id, args) => {
                let cases = self.program.enums[*id].cases.iter();
                let mut parts = cases.flat_map(|case| &case.payload);
                parts.any(|(_, ty)| has_part(ty, args))
            }
            _ => true,
        }
    }
}
