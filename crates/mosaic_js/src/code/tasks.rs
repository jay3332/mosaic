//! Async functions, which are generators, and tasks, by section 7 of the runtime's README.

use std::collections::{HashMap, HashSet};

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{Component, Expr, ExprKind, Func, FuncBody, FuncId, Program, ServiceId, Ty};

use super::background::test_clock;
use super::expr::Held;
use super::{Defaults, Gen, Want};
use crate::js;

/// What is found out about tasks before anything is generated.
pub(super) struct Facts {
    /// Functions outside of instances that have to know for which instance they run, because they start tasks or use services.
    owners: BitSet,
    /// Several tasks can go on in one turn, whose order counts then.
    several: bool,
    /// Function values are called that nobody waits for, so they have to know their instance.
    starts_values: bool,
    /// Functions of services that go to the runtime directly, because the program never has another implementation.
    direct: Direct,
}

/// Functions of services, by their places.
type Direct = HashSet<(ServiceId, u32)>;

/// Intrinsics that get the instance.
const FOR_AN_INSTANCE: &[&str] = &["first_of", "focus.back", "focus.to", "list.map_async"];

impl Facts {
    pub(super) fn of(program: &Program, defaults: &Defaults) -> Self {
        let mut search = Search {
            program,
            func: None,
            owners: BitSet::new(),
            calls: Vec::new(),
            several: false,
            starts_values: false,
            direct: direct(program, defaults),
        };
        walk::walk_program(&mut search, program);
        for (id, func) in program.funcs.iter_enumerated() {
            search.func = Some(id);
            walk::walk_func(&mut search, func);
        }
        let mut users: HashMap<usize, Vec<usize>> = HashMap::new();
        for (user, used) in &search.calls {
            users.entry(used.index()).or_default().push(user.index());
        }
        let mut next: Vec<usize> = search.owners.iter().collect();
        while let Some(used) = next.pop() {
            let users = users.get(&used).into_iter().flatten().copied();
            next.extend(users.filter(|user| search.owners.insert(*user)));
        }
        // Those of a component run in the function that makes the instance.
        for (id, func) in program.funcs.iter_enumerated() {
            if func.owner.is_some() {
                search.owners.remove(id.index());
            }
        }
        Self {
            owners: search.owners,
            several: search.several,
            starts_values: search.starts_values,
            direct: search.direct,
        }
    }

    /// Whether a function gets the instance as its first argument, `o`.
    pub(super) fn needs_owner(&self, id: FuncId) -> bool {
        self.owners.contains(id.index())
    }

    /// Whether an async function value of an instance has to say which one that is.
    pub(super) fn is_owned(&self, func: &Func) -> bool {
        self.starts_values && func.is_async && func.owner.is_some()
    }

    /// Whether calls of this function of a service need no instance of it.
    pub(super) fn is_direct(&self, id: ServiceId, method: u32) -> bool {
        self.direct.contains(&(id, method))
    }
}

/// Functions of services that nothing provides, if their own implementation has nothing to remember, like most of the platform. They are like
/// any others then. What the runtime does itself is so next to values too, as in `storage`.
fn direct(program: &Program, defaults: &Defaults) -> Direct {
    struct Provides(BitSet);
    impl Visitor for Provides {
        fn view(&mut self, block: mosaic_ir::BlockId, view: &mosaic_ir::View) {
            if let mosaic_ir::View::ProvideService { service, .. } = view {
                self.0.insert(service.index());
            }
            walk::walk_view(self, block, view);
        }
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Render(render) = &e.kind {
                for (service, _) in &render.services {
                    self.0.insert(service.index());
                }
            }
            walk::walk_expr(self, e);
        }
    }
    let mut provided = Provides(BitSet::new());
    walk::walk_program(&mut provided, program);
    let mut in_tests = provided.0.clone();
    for (service, _) in program.tests.iter().flat_map(|test| &test.services) {
        provided.0.insert(service.index());
        in_tests.insert(service.index());
    }
    for (service, _) in program.app.iter().flat_map(|app| &app.provides) {
        provided.0.insert(service.index());
    }
    let mut direct = Direct::new();
    for (id, default) in defaults.iter_enumerated() {
        // What a test gives in place of a service is also for the default services that use it.
        let is_replaced =
            provided.0.contains(id.index()) || uses_any(program, defaults, id, &in_tests);
        let Some(default) = default.filter(|_| !is_replaced) else {
            continue;
        };
        let of = &program.comps[default];
        let keeps_nothing = of.cells.is_empty() && of.watches.is_empty() && of.mounts.is_empty();
        // What a stand-in such as `TestClock` leaves to the runtime needs its state.
        let is_own = program.services[id].default == Some(default);
        let methods = of.implements.iter().flat_map(|of| &of.methods);
        for (method, func) in (0..).zip(methods) {
            let is_ours = matches!(program.funcs[*func].body, FuncBody::Intrinsic(_));
            if keeps_nothing || is_own && is_ours {
                direct.insert((id, method));
            }
        }
    }
    direct
}

/// Whether the default of a service uses one of these, also through others.
fn uses_any(program: &Program, defaults: &Defaults, id: ServiceId, these: &BitSet) -> bool {
    let mut next = vec![id];
    let mut seen = BitSet::new();
    while let Some(id) = next.pop() {
        if !seen.insert(id.index()) {
            continue;
        }
        let consumes = defaults[id].map(|comp| &program.comps[comp].consumes);
        for used in consumes.into_iter().flatten() {
            if these.contains(used.index()) {
                return true;
            }
            next.push(*used);
        }
    }
    false
}

struct Search<'p> {
    program: &'p Program,
    func: Option<FuncId>,
    owners: BitSet,
    /// Who calls or makes whom.
    calls: Vec<(FuncId, FuncId)>,
    several: bool,
    starts_values: bool,
    direct: Direct,
}

impl Search<'_> {
    fn needs(&mut self) {
        if let Some(func) = self.func {
            self.owners.insert(func.index());
        }
    }

    fn uses(&mut self, id: FuncId) {
        if let Some(func) = self.func {
            self.calls.push((func, id));
        }
        if let FuncBody::Kernel(kernel) = self.program.funcs[id].body {
            self.uses(self.program.kernels[kernel].reference);
        }
        if let FuncBody::Intrinsic(name) = &self.program.funcs[id].body {
            let name = mosaic_ir::intrinsics::normalized(name.as_str());
            self.several |= matches!(name.as_str(), "first_of" | "list.map_async");
            if FOR_AN_INSTANCE.contains(&name.as_str()) {
                self.needs();
            }
        }
    }

    /// The parts of a call whose task isn't stored.
    fn call(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(id, _, args) => {
                self.uses(*id);
                args.iter().for_each(|arg| self.expr(arg));
            }
            ExprKind::Background(id, captures) => {
                self.uses(*id);
                captures.iter().for_each(|capture| self.expr(capture));
                // The clock of a test says how long it takes.
                if test_clock(self.program).is_some() {
                    self.needs();
                }
            }
            _ => walk::walk_expr(self, e),
        }
        if let ExprKind::CallService(id, method, _) = &e.kind
            && !self.direct.contains(&(*id, *method))
        {
            self.needs();
        }
    }
}

/// Whether an expression calls an async function.
pub(super) fn is_async_call(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(id, ..) | ExprKind::CallMut(id, ..) => program.funcs[*id].is_async,
        ExprKind::CallValue(callee, _) => {
            let ty = super::types::base(program, callee.ty);
            matches!(program.types.get(ty), Ty::Func { is_async: true, .. })
        }
        ExprKind::CallService(service, method, _) => {
            let method = program.services[*service].methods[*method as usize];
            program.funcs[method].is_async
        }
        ExprKind::Background(..) => true,
        _ => false,
    }
}

impl Visitor for Search<'_> {
    fn component(&mut self, comp: &Component) {
        self.func = None;
        walk::walk_component(self, comp);
    }

    fn func(&mut self, _: &Func) {
        // They are visited with their numbers.
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Await(task) if is_async_call(self.program, task) => self.call(task),
            ExprKind::Await(task) => {
                self.several = true;
                self.needs();
                self.expr(task);
            }
            ExprKind::Spawn(call) => {
                self.needs();
                self.starts_values |= matches!(call.kind, ExprKind::CallValue(..));
                self.call(call);
            }
            _ if is_async_call(self.program, e) => {
                self.needs();
                self.starts_values |= matches!(e.kind, ExprKind::CallValue(..));
                self.call(e);
            }
            ExprKind::Call(..) | ExprKind::CallService(..) => self.call(e),
            ExprKind::ServiceCell(..) | ExprKind::MakeService(..) | ExprKind::Render(_) => {
                self.needs();
                walk::walk_expr(self, e);
            }
            ExprKind::CallMut(id, ..) | ExprKind::Closure(id, _) => {
                self.uses(*id);
                walk::walk_expr(self, e);
            }
            _ => walk::walk_expr(self, e),
        }
    }
}

impl<'p> Gen<'p> {
    /// The steps of a call of an async function, which haven't begun.
    pub(super) fn steps(&mut self, call: &'p Expr) -> js::Expr {
        self.placed(call, |g| match &call.kind {
            ExprKind::Call(id, _, args) => g.call_func(call, *id, args, Want::Keep),
            ExprKind::CallMut(id, _, place, args) => g.call_mut(call, *id, place, args, true).0,
            ExprKind::CallValue(callee, args) => g.call_function_value(callee, args),
            ExprKind::CallService(service, method, args) => g.call_service(*service, *method, args),
            ExprKind::Background(id, captures) => g.work(*id, captures),
            ExprKind::Block(stmts, Some(value)) => {
                stmts.iter().for_each(|stmt| g.stmt(stmt));
                g.steps(value)
            }
            other => unreachable!("only calls have steps, not {other:?}"),
        })
    }

    /// Runs a call that nobody waits for up to its first wait. The task belongs to the instance whose function it is: a service, or this one.
    pub(super) fn started(&mut self, call: &'p Expr) -> js::Expr {
        if let ExprKind::CallValue(callee, args) = &call.kind {
            return self.placed(call, |g| {
                let mut parts = vec![(&**callee, Want::Read)];
                parts.extend(args.iter().map(|arg| (arg, Want::Read)));
                let mut values = g.values(&parts);
                values.insert(0, g.owner());
                g.call("startValue", values, g.at)
            });
        }
        let steps = self.steps(call);
        let owner = match &call.kind {
            ExprKind::CallService(id, method, _) if self.tasks.is_direct(*id, *method) => {
                self.of_runtime("top")
            }
            ExprKind::CallService(id, ..) => self.service_of(*id),
            _ => self.owner(),
        };
        self.call("start", vec![owner, steps], self.at)
    }

    /// `await task`, and who has the value.
    pub(super) fn wait(&mut self, task: &'p Expr) -> (js::Expr, Held) {
        let at = self.at;
        let all = |e: js::Expr| js::Expr::YieldAll(Box::new(e));
        if is_async_call(self.program, task) {
            let steps = self.steps(task);
            let is_operation = match &task.kind {
                ExprKind::Call(id, ..) => {
                    !matches!(self.program.funcs[*id].body, FuncBody::Expr(_))
                }
                other => matches!(other, ExprKind::Background(..)),
            };
            // Of several tasks, one that has waited for a call goes on after the others.
            let steps = if self.tasks.several && !is_operation {
                self.call("call", vec![steps], at)
            } else {
                steps
            };
            return (all(steps), Held::Moved);
        }
        if let ExprKind::Tuple(parts) = &task.kind {
            let owner = self.owner();
            let mut tasks = Vec::with_capacity(parts.len());
            for part in parts {
                let before = self.out.len();
                let task = if is_async_call(self.program, part) {
                    let steps = self.steps(part);
                    self.call("begin", vec![owner.clone(), steps], part.span)
                } else {
                    self.value(part, Want::Read)
                };
                self.hold(&mut tasks, before);
                tasks.push(task);
            }
            return (
                all(self.call("all", vec![js::Expr::Array(tasks)], at)),
                Held::New,
            );
        }
        let of = if matches!(self.types.get(task.ty), Ty::Tuple(_)) {
            "all"
        } else {
            "join"
        };
        let task = self.value(task, Want::Read);
        (all(self.call(of, vec![task], at)), Held::Read)
    }
}
