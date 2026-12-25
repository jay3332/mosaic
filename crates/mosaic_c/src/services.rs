//! Services that need no instance: the platform's, such as `http` and `clock`. Their functions are functions of the runtime library or plain
//! functions around those. They become calls like any other, unless something in the program puts another implementation in their place.
//!
//! And which functions of components need the instance that they are written in.

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CompId, CompKind, Component, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot,
    Program, Provided, ServiceId, Ty, View,
};

/// Which services are only functions. See the [module](self).
pub struct Services {
    /// Components that keep nothing: all that an instance would be good for.
    plain: BitSet,
    /// Components that the program makes services of.
    made: BitSet,
    /// Functions that need their instance.
    instance: BitSet,
    /// Functions outside of components that look at values of the theme. They get what is around the code that calls them.
    themed: BitSet,
    /// Functions outside of components that start tasks, which belong to the instance that calls them, or that use services of which others can see
    /// another instance. They get the instance that calls them.
    placed: BitSet,
}

/// The services that not all of the program sees the same instance of.
struct Split {
    /// Each test has its own.
    all: bool,
    /// Those that a component gives to what it shows.
    some: BitSet,
}

impl Split {
    fn has(&self, service: ServiceId) -> bool {
        self.all || self.some.contains(service.index())
    }
}

impl Services {
    /// Looks at every component.
    pub fn of(program: &Program, tests: bool) -> Self {
        let mut found = Made(BitSet::new());
        read::walk_program(&mut found, program);
        let mut split = Split {
            all: tests,
            some: BitSet::new(),
        };
        program
            .comps
            .iter()
            .for_each(|comp| read::walk_component(&mut split, comp));
        let plain = program
            .comps
            .iter_enumerated()
            .filter(|(_, comp)| keeps_nothing(program, comp))
            .map(|(id, _)| id.index())
            .collect();
        let mut services = Self {
            plain,
            made: found.0,
            instance: BitSet::new(),
            themed: BitSet::new(),
            placed: BitSet::new(),
        };
        services.sort(program, &split);
        services
    }

    /// Whether a function gets the instance that it belongs to, or what is around the code that calls it.
    pub fn has_instance(&self, func: FuncId) -> bool {
        self.instance.contains(func.index()) || self.is_themed(func) || self.is_placed(func)
    }

    /// Whether a function belongs to no component, but needs the instance that calls it.
    pub fn is_placed(&self, func: FuncId) -> bool {
        self.placed.contains(func.index())
    }

    /// Whether a function belongs to no component, but looks at values of the theme.
    pub fn is_themed(&self, func: FuncId) -> bool {
        self.themed.contains(func.index())
    }

    /// Whether a component keeps nothing, and all it has are functions.
    pub fn is_plain(&self, comp: CompId) -> bool {
        self.plain.contains(comp.index())
    }

    /// The components that implement a service somewhere in the program, the default one first.
    pub fn implementations(&self, program: &Program, service: ServiceId) -> Vec<CompId> {
        let default = program.services[service].default;
        let others = self.made.iter().map(CompId::new).filter(|comp| {
            Some(*comp) != default
                && (program.comps[*comp].implements.as_ref()).is_some_and(|i| i.service == service)
        });
        default.into_iter().chain(others).collect()
    }

    /// Sorts the functions: those that use something of the instance they are written in, themselves or in what they call, and those outside of
    /// components that need the instance that calls them, or that look at the theme.
    fn sort(&mut self, program: &Program, split: &Split) {
        let mut calls: Vec<Vec<usize>> = vec![Vec::new(); program.funcs.len()];
        let mut lambdas = Vec::new();
        let [mut found, mut placed, mut themed] = [const { Vec::new() }; 3];
        for (id, f) in program.funcs.iter_enumerated() {
            let mut scan = Scan {
                program,
                services: self,
                split,
                uses: false,
                needs_user: false,
                sees_theme: false,
                is_awaited: false,
                calls: Vec::new(),
                lambdas: Vec::new(),
            };
            match &f.body {
                FuncBody::Expr(body) => scan.expr(body),
                FuncBody::Kernel(kernel) => scan.calls.push(program.kernels[*kernel].reference),
                FuncBody::Intrinsic(name) => scan.uses = works_on_instance(name.as_str()),
                _ => {}
            }
            for callee in &scan.calls {
                calls[callee.index()].push(id.index());
            }
            match f.owner {
                Some(_) if scan.uses || scan.sees_theme => found.push(id.index()),
                Some(_) => {}
                None if scan.needs_user => placed.push(id.index()),
                None if scan.sees_theme => themed.push(id.index()),
                None => {}
            }
            lambdas.extend(scan.lambdas);
        }
        let is_free = |func: usize| program.funcs[FuncId::new(func)].owner.is_none();
        let spread = |from: Vec<usize>, goes: &dyn Fn(usize) -> bool| {
            let (mut all, mut waiting) = (BitSet::new(), from);
            while let Some(func) = waiting.pop() {
                if all.insert(func) {
                    waiting.extend(calls[func].iter().copied().filter(|f| goes(*f)));
                }
            }
            all
        };
        let sees = spread(themed, &is_free);
        // A value of a function keeps the instance that made it, and finds the theme from there.
        placed.extend(
            lambdas
                .iter()
                .map(|func| func.index())
                .filter(|func| sees.contains(*func)),
        );
        self.placed = spread(placed, &is_free);
        self.themed = sees
            .iter()
            .filter(|func| !self.placed.contains(*func))
            .collect();
        let of_callers = self
            .placed
            .iter()
            .chain(self.themed.iter())
            .flat_map(|func| &calls[func]);
        found.extend(of_callers.copied().filter(|func| !is_free(*func)));
        self.instance = spread(found, &|func| !is_free(func));
    }

    /// The function behind a function of a service, when it is always the same one and needs no instance.
    pub fn function(&self, program: &Program, service: ServiceId, method: u32) -> Option<FuncId> {
        let default = program.services[service].default?;
        let of = |comp: CompId| {
            program.comps[comp]
                .implements
                .as_ref()
                .filter(|i| i.service == service)
        };
        let is_replaced = self
            .made
            .iter()
            .any(|comp| comp != default.index() && of(CompId::new(comp)).is_some());
        if is_replaced {
            return None;
        }
        let func = of(default)?.methods.get(method as usize).copied()?;
        let is_foreign = match &program.funcs[func].body {
            FuncBody::Intrinsic(name) => !works_on_instance(name.as_str()),
            FuncBody::Extern(..) => true,
            _ => false,
        };
        (is_foreign || self.plain.contains(default.index())).then_some(func)
    }
}

fn keeps_nothing(program: &Program, comp: &Component) -> bool {
    matches!(comp.kind, CompKind::Service)
        // Tasks end with the instance that starts them.
        && !comp.funcs.iter().any(|(_, func)| starts_tasks(program, *func))
        && comp.cells.is_empty()
        && comp.events.is_empty()
        && comp.consumes.is_empty()
        && comp.watches.is_empty()
        && comp.mounts.is_empty()
}

/// Library functions that work on the component that calls them.
const OF_INSTANCES: &[&str] = &["claim", "focus.to", "window.close", "window.set_title"];

fn works_on_instance(name: &str) -> bool {
    OF_INSTANCES.contains(&&*mosaic_ir::intrinsics::normalized(name)) || is_test_service(name)
}

/// Whether a library function is one of a clock or of random numbers for tests: a C function that gets the instance.
pub fn is_test_service(name: &str) -> bool {
    let name = &*mosaic_ir::intrinsics::normalized(name);
    ["testclock.", "testrandom."]
        .iter()
        .any(|t| name.starts_with(t))
}

/// Whether an expression calls an async function.
pub fn is_async_call(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(func, ..) => program.funcs[*func].is_async,
        ExprKind::CallService(service, method, _) => {
            program.funcs[program.services[*service].methods[*method as usize]].is_async
        }
        ExprKind::CallValue(callee, _) => {
            let mut ty = callee.ty;
            while let Ty::Refined(id) = program.types.get(ty) {
                ty = program.refined[*id].base;
            }
            matches!(program.types.get(ty), Ty::Func { is_async: true, .. })
        }
        _ => false,
    }
}

/// Goes through what an `await` waits for. `call` gets each call that it starts itself: the only one, or the parts of a tuple. Everything
/// else, such as the arguments, is left to `visitor`.
fn walk_awaited<V: Visitor>(visitor: &mut V, of: &Expr, call: &mut dyn FnMut(&mut V, &Expr)) {
    match &of.kind {
        ExprKind::Tuple(parts) => {
            for part in parts {
                walk_awaited(visitor, part, call);
            }
        }
        ExprKind::Block(stmts, Some(value)) => {
            for stmt in stmts {
                visitor.stmt(stmt);
            }
            walk_awaited(visitor, value, call);
        }
        _ => call(visitor, of),
    }
}

/// Whether a function starts calls that it doesn't wait for.
fn starts_tasks(program: &Program, func: FuncId) -> bool {
    struct Starts<'p>(&'p Program, bool);
    impl Visitor for Starts<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Await(of) => {
                    return walk_awaited(self, of, &mut |v, e| read::walk_expr(v, e));
                }
                ExprKind::Spawn(_) => self.1 = true,
                ExprKind::Closure(func, _) => self.1 |= starts_tasks(self.0, *func),
                _ => self.1 |= is_async_call(self.0, e),
            }
            read::walk_expr(self, e);
        }
    }
    let FuncBody::Expr(body) = &program.funcs[func].body else {
        return false;
    };
    let mut found = Starts(program, false);
    found.expr(body);
    found.1
}

/// What one function uses.
struct Scan<'p> {
    program: &'p Program,
    services: &'p Services,
    split: &'p Split,
    /// Something of the instance that the function is written in.
    uses: bool,
    /// Something of the instance that calls it, if it is written in none.
    needs_user: bool,
    sees_theme: bool,
    /// The next expression is what an `await` waits for.
    is_awaited: bool,
    calls: Vec<FuncId>,
    /// Functions that become values.
    lambdas: Vec<FuncId>,
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        // A task that nobody waits for belongs to the instance. A function that gives one to its caller gets it too, which does no harm.
        let is_awaited = std::mem::take(&mut self.is_awaited);
        let is_loose = !is_awaited && is_async_call(self.program, e);
        self.uses |= is_loose;
        self.needs_user |= is_loose;
        match &e.kind {
            ExprKind::Await(of) => {
                return walk_awaited(self, of, &mut |scan, call| {
                    scan.is_awaited = true;
                    scan.expr(call);
                });
            }
            ExprKind::Token(_) => self.sees_theme = true,
            ExprKind::Cell(_)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeService(..) => self.uses = true,
            ExprKind::Spawn(_) => (self.uses, self.needs_user) = (true, true),
            ExprKind::ServiceCell(service, _) => {
                self.uses = true;
                self.needs_user |= self.split.has(*service);
            }
            ExprKind::CallService(service, method, _) => {
                match self.services.function(self.program, *service, *method) {
                    Some(func) => self.call(func),
                    None => {
                        self.uses = true;
                        // `focus.to` looks for views of the component that calls, and `window.close` closes the window that it is in.
                        let name = self.program.services[*service].name;
                        let is_there = name == "focus" || name == "window";
                        self.needs_user |= is_there || self.split.has(*service);
                    }
                }
            }
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.call(*func),
            ExprKind::Closure(func, _) => {
                self.call(*func);
                self.lambdas.push(*func);
            }
            ExprKind::CheckRefined(id, _) => self.call(self.program.refined[*id].condition),
            _ => {}
        }
        read::walk_expr(self, e);
    }
    fn place(&mut self, place: &Place) {
        self.uses |= matches!(place.root, PlaceRoot::Cell(_));
        read::walk_place(self, place);
    }
}

impl Scan<'_> {
    fn call(&mut self, func: FuncId) {
        self.calls.push(func);
        self.uses |= matches!(&self.program.funcs[func].body, FuncBody::Intrinsic(name) if works_on_instance(name.as_str()));
    }
}

impl Visitor for Split {
    fn view(&mut self, block: BlockId, view: &View) {
        if let View::ProvideService { service, .. } = view {
            self.some.insert(service.index());
        }
        read::walk_view(self, block, view);
    }
}

struct Made(BitSet);

impl Visitor for Made {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::MakeService(comp, _) = &e.kind {
            self.0.insert(comp.index());
        }
        read::walk_expr(self, e);
    }
    fn provided(&mut self, provided: &Provided) {
        self.0.insert(provided.comp.index());
        read::walk_provided(self, provided);
    }
}
