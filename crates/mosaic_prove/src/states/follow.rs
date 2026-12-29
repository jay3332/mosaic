//! Keeps a record of what code does besides computing.

use std::cell::RefCell;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, HandlerEvent, Program,
    ServiceId, TyId, visit,
};
use mosaic_solver::Formula;

use super::ends::endless;
use crate::exec::{Effects, Issue, IssueKind, Machine, Moment, Started, Updated, Waits};
use crate::math::is_false;
use crate::scope::Scope;
use crate::value::Value;

/// Code that runs as a task of its own, by number.
pub(super) type RootId = usize;

/// A place where a task waits, by number.
pub(super) type PointId = usize;

/// Code that runs as a task of its own.
#[derive(Clone, Debug)]
pub(super) struct Root {
    pub code: RootCode,
    pub scope: Option<Scope>,
    /// It belongs to a component inside. How many of its tasks wait isn't known, since they go away with it.
    pub is_inside: bool,
}

/// See [`Root`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RootCode {
    Func(FuncId),
    /// The call of an `async computed`.
    Load(CellId),
}

/// A place where a task waits.
#[derive(Clone, Debug)]
pub(super) struct Point {
    pub root: RootId,
    /// The functions that it is in, after that of the task, with where they are called.
    chain: Vec<(FuncId, Span)>,
    pub span: Span,
    pub waits: Waits,
    /// What it waits for, in words: `payments.charge`.
    pub what: String,
    /// The functions of services whose answers it waits for.
    pub methods: Vec<FuncId>,
    /// Where the work that it waits for may go on forever.
    pub endless: Option<Span>,
}

/// Something that code does.
#[derive(Clone, Debug)]
pub(super) enum Act {
    /// Calls a function of a service.
    Call(Call),
    /// Sends an event of the component to whoever uses it.
    Emit(Symbol),
    /// A task waits from here on.
    Wait(PointId),
    /// A task that waited for others goes on.
    Join(PointId),
    /// All tasks of this code end.
    Cancel(RootId),
}

/// A call of a function of a service.
#[derive(Clone, Debug)]
pub(super) struct Call {
    /// The function of the interface.
    pub method: FuncId,
    /// What it is called with, to compare it with calls in a run.
    #[cfg(test)]
    pub args: Vec<Value>,
    /// What it gives, if that is there at once.
    pub answer: Given,
    /// When it is there at once. `None` if nobody waits for it, or if it isn't async.
    pub at_once: Option<Formula>,
}

/// Something that comes from outside in a turn: the text that a person typed, or an answer.
#[derive(Clone, Debug)]
pub(super) struct Given {
    pub path: String,
    pub ty: TyId,
}

/// When something is done.
#[derive(Clone, Debug)]
pub(super) struct Done {
    pub when: Formula,
    pub act: Act,
    pub span: Span,
}

/// What runs.
#[derive(Clone, Debug)]
enum Phase {
    /// What matters.
    Now,
    /// A task up to a point. Then the cells are as they are now, in code that runs if this holds.
    Past(PointId, Moment, Formula),
}

/// What code did.
#[derive(Debug, Default)]
pub(super) struct Log {
    pub roots: Vec<Root>,
    pub points: Vec<Point>,
    pub acts: Vec<Done>,
    /// What came with the turn from outside.
    pub inputs: Vec<Given>,
    /// `async computed` that were told to load again.
    pub reloads: Vec<(Formula, Scope, CellId)>,
    /// When something ran that can change what comes from outside.
    pub others: Vec<Formula>,
    /// The code that runs now.
    root: Option<RootId>,
    phase: Option<Phase>,
    /// What functions read that name a `let` of a view, once the task has come to the point.
    updated: Updated,
    /// When the task had come to the point, and how much had gone wrong until then.
    arrived: Option<(Formula, usize)>,
    /// A task goes on that has waited.
    is_later: bool,
    /// When a value came in this turn that is out of date: see [`super::turns::Turn::late`].
    pub late: Option<Formula>,
    /// Names for what comes from outside in this turn.
    names: u32,
    /// Such as `~4`: which turn it is.
    pub prefix: String,
    /// Cells of the component and those inside, to be forgotten when time passes.
    pub cells: Vec<(Scope, CellId)>,
}

/// See [`Log`].
#[derive(Debug, Default)]
pub(super) struct Follow(pub RefCell<Log>);

impl Follow {
    fn is_now(&self) -> bool {
        matches!(self.0.borrow().phase, None | Some(Phase::Now))
    }

    fn log(&self, m: &mut Machine<'_>, act: Act) {
        m.acts += 1;
        if !is_false(&m.path) {
            self.0.borrow_mut().acts.push(Done {
                when: m.path.clone(),
                act,
                span: m.g.cx.at,
            });
        }
    }

    /// The number of some code.
    pub fn root_of(&self, program: &Program, code: RootCode, scope: Option<&Scope>) -> RootId {
        // A function of the component is the same one wherever it is called.
        let block = match code {
            RootCode::Func(func) => program.funcs[func].owner.map(|(_, block)| block),
            RootCode::Load(_) => None,
        };
        let scope = scope.map(|scope| match block {
            Some(_) => scope.home(block),
            None => scope.clone(),
        });
        let scope = scope.as_ref();
        let mut log = self.0.borrow_mut();
        let home = |scope: Option<&Scope>| scope.map(Scope::id);
        let known = log
            .roots
            .iter()
            .position(|root| root.code == code && home(root.scope.as_ref()) == home(scope));
        known.unwrap_or_else(|| {
            log.roots.push(Root {
                code,
                scope: scope.cloned(),
                is_inside: scope.is_some_and(|scope| !scope.instance().path.is_empty()),
            });
            log.roots.len() - 1
        })
    }

    /// A name for something that comes from outside in this turn.
    pub fn name(&self, what: &str) -> String {
        let mut log = self.0.borrow_mut();
        log.names += 1;
        format!("{}.{}.{what}", log.prefix, log.names)
    }

    /// Runs code as a task of its own: up to where it waits.
    pub fn run(
        &self,
        m: &mut Machine<'_>,
        root: RootId,
        captures: &[Value],
        args: Vec<Value>,
    ) -> Value {
        let outer = self.0.borrow_mut().root.replace(root);
        let Root { code, scope, .. } = self.0.borrow().roots[root].clone();
        let mut value = Value::Void;
        m.as_task(|m| {
            value = match code {
                RootCode::Func(func) => m.call_with(func, captures, args, scope.as_ref()).0,
                RootCode::Load(cell) => {
                    let scope = scope.as_ref().expect("a cell is in a component");
                    let program = m.program;
                    let cell = &program.comps[scope.instance().comp].cells[cell];
                    let CellKind::Async { call, .. } = &cell.kind else {
                        unreachable!("only these load");
                    };
                    m.load(call, scope)
                }
            };
            self.0.borrow_mut().root = Some(root);
            if let RootCode::Load(cell) = code {
                let scope = scope.as_ref().expect("a cell is in a component");
                self.loaded(m, scope, cell, &value);
            }
        });
        self.0.borrow_mut().root = outer;
        value
    }

    /// Runs a task from the point where it waits. `now` is what the cells are then. The result is when a task can wait there, if anything
    /// leads to the point.
    pub fn go_on(&self, m: &mut Machine<'_>, point: PointId, now: Moment) -> Option<Formula> {
        let root = self.0.borrow().points[point].root;
        let Root { code, .. } = self.0.borrow().roots[root].clone();
        let (path, issues) = (m.path.clone(), m.issues.len());
        {
            let mut log = self.0.borrow_mut();
            log.phase = Some(Phase::Past(point, now.clone(), m.path.clone()));
            log.arrived = None;
        }
        m.path = Formula::TRUE;
        let updated = std::mem::replace(&mut m.updated, Updated::Sometime);
        self.0.borrow_mut().updated = updated.clone();
        self.time_passes(m);
        let (captures, args) = match code {
            RootCode::Func(func) => {
                let func = &m.program.funcs[func];
                let count = (func.captures + func.params) as usize;
                let types: Vec<TyId> = func.locals.iter().map(|l| l.ty).take(count).collect();
                let any = |ty: &TyId| m.any("what a task was started with", *ty);
                let mut captures: Vec<Value> = types.iter().map(any).collect();
                let args = captures.split_off(func.captures as usize);
                (captures, args)
            }
            RootCode::Load(_) => (Vec::new(), Vec::new()),
        };
        // Until it arrives, nothing that it does counts. Afterwards it runs as any other task.
        let outer = std::mem::replace(&mut self.0.borrow_mut().is_later, true);
        self.run(m, root, &captures, args);
        let arrived = {
            let mut log = self.0.borrow_mut();
            log.is_later = outer;
            log.phase = Some(Phase::Now);
            log.arrived.take()
        };
        m.updated = updated;
        let Some((mut arrived, wrong)) = arrived else {
            m.path = path;
            m.go_to(&now);
            m.issues.truncate(issues);
            return None;
        };
        // What went wrong on the way there didn't, since the task is there. What the model doesn't follow still isn't followed.
        let (stops, outside): (Vec<_>, Vec<_>) = m
            .issues
            .drain(issues..wrong)
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        for issue in stops {
            arrived = arrived & m.doesnt_stop(&issue.when, &outside);
        }
        for mut issue in outside {
            issue.when = issue.when.clone() & &path;
            m.issues.push(issue);
        }
        m.path = path;
        Some(arrived)
    }

    /// What a task waits for: in words, and the functions of services among it.
    fn awaited(&self, m: &Machine<'_>, waits: Waits) -> (String, Vec<FuncId>) {
        let what = match waits {
            Waits::Time => "time",
            Waits::Tasks => "other tasks",
            Waits::Outside => "something outside",
            Waits::Work => "work in the background",
            Waits::Service => "a service",
        };
        if waits != Waits::Service {
            return (what.into(), Vec::new());
        }
        let log = self.0.borrow();
        let calls = log.acts.iter().rev().filter_map(|done| match &done.act {
            Act::Call(call) => Some(call.method),
            _ => None,
        });
        let calls = calls.filter(|method| m.program.funcs[*method].is_async);
        let mut methods: Vec<FuncId> = calls.take(m.awaited_calls).collect();
        methods.reverse();
        let mut names: Vec<String> = Vec::new();
        for method in &methods {
            let name = name_of_method(m.program, *method);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let what = match names[..] {
            [] => what.into(),
            _ => names.join(" and "),
        };
        (what, methods)
    }

    /// Where a work that some code starts may go on forever.
    fn endless(&self, program: &Program, root: RootId) -> Option<Span> {
        let Root { code, scope, .. } = self.0.borrow().roots[root].clone();
        let code = match code {
            RootCode::Func(func) => Code::Func(func),
            RootCode::Load(cell) => {
                let scope = scope.as_ref().expect("a cell is in a component");
                match &program.comps[scope.instance().comp].cells[cell].kind {
                    CellKind::Async { call, .. } => Code::Expr(&call.expr),
                    _ => return None,
                }
            }
        };
        endless(program, code)
    }

    /// Points are told apart by where they are written. Code that was made by something else than a person could have several at one place.
    fn look_at_positions(
        &self,
        m: &mut Machine<'_>,
        root: RootId,
        chain: &[(FuncId, Span)],
        home: Option<FuncId>,
        span: Span,
    ) {
        let program = m.program;
        let Root { code, scope, .. } = self.0.borrow().roots[root].clone();
        let first = match (&code, scope) {
            (RootCode::Func(func), _) => body_of(program, *func),
            (RootCode::Load(cell), Some(scope)) => {
                match &program.comps[scope.instance().comp].cells[*cell].kind {
                    CellKind::Async { call, .. } => Some(&call.expr),
                    _ => None,
                }
            }
            _ => None,
        };
        let is_wait = |e: &Expr| matches!(e.kind, ExprKind::Await(_));
        let last = home.map_or(first, |func| body_of(program, func));
        let mut is_clear = last.is_none_or(|code| count(code, span, &is_wait) < 2);
        let mut around = first;
        for (func, span) in chain {
            let calls = |e: &Expr| {
                matches!(
                    e.kind,
                    ExprKind::Call(..) | ExprKind::CallMut(..) | ExprKind::CallValue(..)
                )
            };
            is_clear &= around.is_none_or(|code| count(code, *span, &calls) < 2);
            around = body_of(program, *func);
        }
        if !is_clear {
            m.outside_if(
                Formula::TRUE,
                "several places where a task waits, written as one",
            );
        }
    }

    /// The call of an `async computed` has ended.
    fn loaded(&self, m: &mut Machine<'_>, scope: &Scope, cell: CellId, value: &Value) {
        if is_false(&m.path) {
            return;
        }
        let comp = &m.program.comps[scope.instance().comp];
        let CellKind::Async { fallible, text, .. } = &comp.cells[cell].kind else {
            unreachable!("only these load");
        };
        let ready = |value: Value| Value::case(2, vec![value]);
        let (state, last) = if *fallible {
            let (failed, error) = m.case_of(value, 1);
            let (_, good) = m.case_of(value, 0);
            let part = |parts: Vec<Value>| parts.into_iter().next().unwrap_or(Value::Void);
            let good = part(good);
            let state = m.join(
                &failed,
                Value::case(1, vec![part(error)]),
                ready(good.clone()),
            );
            (state, Some((!failed, good)))
        } else {
            (ready(value.clone()), Some((Formula::TRUE, value.clone())))
        };
        let mut lasts = comp.cells.iter_enumerated();
        let of_this = lasts.find(|(_, c)| matches!(c.kind, CellKind::LastValue(of) if of == cell));
        let only_computes = text.as_ref().is_some_and(|text| text.only_computes);
        let state = if only_computes && of_this.is_some() && self.0.borrow().is_later {
            // Its inputs may have changed since it was started. Then only the last value is new, and the next run begins.
            let why =
                m.g.cx
                    .note("whether a value from the background is out of date");
            let is_late = m.g.cx.loose_truth(why);
            let when = m.path.clone() & &is_late;
            let mut log = self.0.borrow_mut();
            log.reloads.push((when, scope.clone(), cell));
            log.late = Some(is_late.clone());
            m.join(&is_late, Value::case(0, Vec::new()), state)
        } else {
            state
        };
        m.set_cell(scope, cell, state);
        if let (Some((id, _)), Some((when, value))) = (of_this, last) {
            let before = m.cell(scope, id);
            let after = m.join(&when, Value::some(value), before);
            m.set_cell(scope, id, after);
        }
    }

    /// The cells of a component inside get any value: nobody keeps track of them.
    pub fn forget_inside(&self, m: &mut Machine<'_>, of: &Scope) {
        forget(m, &self.0.borrow().cells, &|scope| {
            std::rc::Rc::ptr_eq(scope.instance(), of.instance())
        });
    }
}

fn forget(m: &mut Machine<'_>, cells: &[(Scope, CellId)], which: &dyn Fn(&Scope) -> bool) {
    for (scope, id) in cells {
        if which(scope) {
            let ty = m.program.comps[scope.instance().comp].cells[*id].ty;
            let value = m.any("what may have changed meanwhile", ty);
            m.set_cell(scope, *id, value);
        }
    }
    m.services_change();
}

/// `payments.charge`
pub(super) fn name_of_method(program: &Program, method: FuncId) -> String {
    let name = program.funcs[method].name.as_str();
    let mut services = program.services.iter();
    let home = services.find(|service| service.methods.contains(&method));
    match home {
        Some(service) if !name.contains('.') => format!("{}.{name}", service.name),
        _ => name.to_owned(),
    }
}

/// Whether a cell has a value of its own, not one that is computed from others.
pub(super) fn is_own(kind: &CellKind) -> bool {
    !matches!(
        kind,
        CellKind::Computed(_) | CellKind::Let(_) | CellKind::Service(..)
    )
}

/// Whether what a cell says comes from outside of the component.
pub(super) fn is_outside(kind: &CellKind) -> bool {
    matches!(
        kind,
        CellKind::Prop
            | CellKind::Context(_)
            | CellKind::Environment(_)
            | CellKind::SelfWidth
            | CellKind::SelfHeight
            | CellKind::SelfIs(_)
    )
}

impl Effects for Follow {
    fn emit(&self, m: &mut Machine<'_>, scope: &Scope, event: u32, args: &[Value]) {
        if !self.is_now() {
            return;
        }
        m.acts += 1;
        let instance = scope.instance().clone();
        let name = m.program.comps[instance.comp].events[event as usize].name;
        if instance.path.is_empty() {
            self.log(m, Act::Emit(name));
            for arg in args {
                m.may_call(arg, 0);
            }
            self.other(m, name.as_str());
            return;
        }
        for (handler, around) in &instance.handlers {
            if handler.event == HandlerEvent::Comp(event) {
                let params = m.program.funcs[handler.func].params as usize;
                let args = args.iter().take(params).cloned().collect();
                self.start(
                    m,
                    Started {
                        func: handler.func,
                        captures: Vec::new(),
                        args,
                        scope: around.clone(),
                    },
                );
            }
        }
    }

    fn call_service(
        &self,
        m: &mut Machine<'_>,
        (service, method): (ServiceId, u32),
        args: &[Value],
        ret: TyId,
    ) -> Value {
        if !self.is_now() {
            return m.any("the result of a service", ret);
        }
        let id = m.program.services[service].methods[method as usize];
        let path = self.name("answer");
        self.log(
            m,
            Act::Call(Call {
                method: id,
                #[cfg(test)]
                args: args.to_vec(),
                answer: Given {
                    path: path.clone(),
                    ty: ret,
                },
                at_once: None,
            }),
        );
        for arg in args {
            m.may_call(arg, 0);
        }
        self.0.borrow_mut().others.push(m.path.clone());
        m.outside_value(&path, ret)
    }

    fn wait(&self, m: &mut Machine<'_>, waits: Waits, value: Value, ret: TyId) -> Value {
        let Some(root) = self.0.borrow().root else {
            // Code that isn't part of a task can't wait.
            return value;
        };
        // The function of the task itself is called from wherever.
        let is_func = matches!(self.0.borrow().roots[root].code, RootCode::Func(_));
        let chain = m.chain()[usize::from(is_func)..].to_vec();
        let span = m.g.cx.at;
        let point = {
            let is_this = |p: &Point| p.root == root && p.span == span && p.chain == chain;
            let known = self.0.borrow().points.iter().position(is_this);
            known.unwrap_or_else(|| {
                let home = chain.last().map(|(func, _)| *func);
                self.look_at_positions(m, root, &chain, home, span);
                let (what, methods) = self.awaited(m, waits);
                let endless = match waits {
                    Waits::Work => self.endless(m.program, root),
                    _ => None,
                };
                let mut log = self.0.borrow_mut();
                log.points.push(Point {
                    root,
                    chain,
                    span,
                    waits,
                    what,
                    methods,
                    endless,
                });
                log.points.len() - 1
            })
        };
        // The works that this waits for arrive here.
        let wrong = std::mem::take(&mut m.wrong_works);
        let phase = self.0.borrow().phase.clone();
        if let Some(Phase::Past(target, now, outer)) = phase {
            if point != target {
                m.issues.extend(wrong);
                self.time_passes(m);
                return m.any("what a task got before", ret);
            }
            let path = std::mem::replace(&mut m.path, outer);
            {
                let mut log = self.0.borrow_mut();
                log.arrived = Some((path, m.issues.len()));
                log.phase = Some(Phase::Now);
            }
            let path = m.path.clone();
            m.issues.extend(wrong.into_iter().map(|issue| Issue {
                when: issue.when & &path,
                ..issue
            }));
            m.arrive(&now);
            m.updated = self.0.borrow().updated.clone();
            return match waits {
                Waits::Tasks => m.any("what a task gives", ret),
                // What it was given can't have changed since.
                Waits::Work => value,
                _ => {
                    let path = self.name("answer");
                    let value = m.outside_value(&path, ret);
                    self.0.borrow_mut().inputs = vec![Given { path, ty: ret }];
                    value
                }
            };
        }
        if matches!(waits, Waits::Time | Waits::Outside | Waits::Work) {
            self.log(m, Act::Wait(point));
            m.cut();
            return Value::Void;
        }
        let at_once = match waits {
            Waits::Tasks => {
                let why = m.g.cx.note("whether a task has ended");
                m.g.cx.loose_truth(why)
            }
            _ => m.g.cx.boolean(&self.name("at once")),
        };
        if waits == Waits::Service {
            let mut log = self.0.borrow_mut();
            let calls = log
                .acts
                .iter_mut()
                .rev()
                .filter_map(|done| match &mut done.act {
                    Act::Call(call) => Some(call),
                    _ => None,
                });
            let calls = calls.filter(|call| m.program.funcs[call.method].is_async);
            let calls = calls.take(m.awaited_calls);
            calls.for_each(|call| call.at_once = Some(at_once.clone()));
        }
        let path = m.path.clone();
        m.path = path.clone() & !&at_once;
        self.log(m, Act::Wait(point));
        m.cut();
        m.path = path & at_once;
        value
    }

    fn start(&self, m: &mut Machine<'_>, started: Started) {
        if !self.is_now() {
            return;
        }
        m.acts += 1;
        let root = self.root_of(
            m.program,
            RootCode::Func(started.func),
            started.scope.as_ref(),
        );
        self.run(m, root, &started.captures, started.args);
    }

    fn escapes(&self, m: &mut Machine<'_>, func: FuncId, scope: Option<&Scope>) {
        if self.is_now() && can_matter(m.program, func, scope) {
            // It may be called at any time, any number of times, and with anything.
            m.outside_if(Formula::TRUE, "a function that is given away");
        }
    }

    fn is_past(&self) -> bool {
        !self.is_now()
    }

    fn time_passes(&self, m: &mut Machine<'_>) {
        forget(m, &self.0.borrow().cells, &|_| true);
    }

    fn reload(&self, m: &mut Machine<'_>, scope: &Scope, cell: CellId) {
        if self.is_now() {
            m.acts += 1;
            let when = m.path.clone();
            self.0
                .borrow_mut()
                .reloads
                .push((when, scope.clone(), cell));
        }
    }

    fn other(&self, m: &mut Machine<'_>, _: &str) {
        if self.is_now() {
            m.acts += 1;
            self.0.borrow_mut().others.push(m.path.clone());
        }
    }
}

fn body_of(program: &Program, func: FuncId) -> Option<&Expr> {
    match &program.funcs[func].body {
        FuncBody::Expr(body) => Some(body),
        _ => None,
    }
}

/// How many expressions of some kind are written at a place.
fn count(code: &Expr, span: Span, is_it: &dyn Fn(&Expr) -> bool) -> usize {
    struct Counter<'a>(Span, &'a dyn Fn(&Expr) -> bool, usize);
    impl visit::read::Visitor for Counter<'_> {
        fn expr(&mut self, e: &Expr) {
            self.2 += usize::from(e.span == self.0 && (self.1)(e));
            visit::read::walk_expr(self, e);
        }
    }
    let mut counter = Counter(span, is_it, 0);
    visit::read::Visitor::expr(&mut counter, code);
    counter.2
}

/// Code of a program.
#[derive(Clone, Copy)]
pub(super) enum Code<'p> {
    Func(FuncId),
    Expr(&'p Expr),
}

/// Whether nobody outside of a component can notice that code runs: it only computes, and changes cells of its own.
pub(super) fn is_quiet(program: &Program, code: Code<'_>) -> bool {
    !finds(program, code, &|program, e| match &e.kind {
        ExprKind::CallService(..)
        | ExprKind::Emit(..)
        | ExprKind::Reload(_)
        | ExprKind::Await(_)
        | ExprKind::Spawn(_)
        | ExprKind::Background(..)
        | ExprKind::MakeService(..)
        | ExprKind::CallValue(..) => true,
        ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => {
            let func = &program.funcs[*func];
            func.is_async
                || (!func.is_pure && matches!(func.body, FuncBody::Extern(..) | FuncBody::None))
        }
        _ => false,
    })
}

/// Whether it makes a difference for the component that is looked at that a function runs. If not, it only changes a component inside.
pub(super) fn can_matter(program: &Program, func: FuncId, scope: Option<&Scope>) -> bool {
    let is_own = scope.is_none_or(|scope| scope.instance().path.is_empty());
    (is_own && !program.funcs[func].writes.is_empty()) || !is_quiet(program, Code::Func(func))
}

/// Whether code, or a function that it can call or make, has an expression like this.
pub(super) fn finds(
    program: &Program,
    code: Code<'_>,
    is_it: &dyn Fn(&Program, &Expr) -> bool,
) -> bool {
    let mut finder = Finder {
        program,
        is_it,
        seen: Vec::new(),
        found: false,
    };
    match code {
        Code::Func(func) => finder.func(func),
        Code::Expr(expr) => visit::read::Visitor::expr(&mut finder, expr),
    }
    finder.found
}

struct Finder<'a> {
    program: &'a Program,
    is_it: &'a dyn Fn(&Program, &Expr) -> bool,
    seen: Vec<FuncId>,
    found: bool,
}

impl Finder<'_> {
    fn func(&mut self, id: FuncId) {
        if self.found || self.seen.contains(&id) {
            return;
        }
        self.seen.push(id);
        if let FuncBody::Expr(body) = &self.program.funcs[id].body {
            visit::read::Visitor::expr(self, body);
        }
    }
}

impl visit::read::Visitor for Finder<'_> {
    fn expr(&mut self, e: &Expr) {
        if self.found {
            return;
        }
        if (self.is_it)(self.program, e) {
            self.found = true;
            return;
        }
        match &e.kind {
            ExprKind::Call(func, ..)
            | ExprKind::CallMut(func, ..)
            | ExprKind::Closure(func, _)
            | ExprKind::Background(func, _) => {
                self.func(*func);
            }
            _ => {}
        }
        visit::read::walk_expr(self, e);
    }
}

/// The scopes of a component that is looked at and of the ones inside, with their cells that have a value of their own.
pub(super) fn cells_of(m: &Machine<'_>) -> Vec<(Scope, CellId)> {
    let mut all: Vec<(Scope, CellId)> = Vec::new();
    let mut add = |scope: &Scope| {
        let mut scope = Some(scope.clone());
        while let Some(at) = scope {
            let comp: CompId = at.instance().comp;
            let is_here = |block: Option<BlockId>| match at.0.parent {
                Some(_) => block == Some(at.0.block),
                None => block.is_none_or(|block| block == at.0.block),
            };
            if all.iter().any(|(known, _)| known.id() == at.id()) {
                break;
            }
            for (id, cell) in m.program.comps[comp].cells.iter_enumerated() {
                if is_here(cell.block) && is_own(&cell.kind) {
                    all.push((at.clone(), id));
                }
            }
            scope = at.0.parent.clone();
        }
    };
    for shown in &m.scene.instances {
        add(&shown.scope);
        for (_, around) in &shown.scope.instance().handlers {
            around.iter().for_each(&mut add);
        }
    }
    for seen in &m.scene.nodes {
        for (_, _, scope) in &seen.handlers {
            scope.iter().for_each(&mut add);
        }
    }
    all
}
