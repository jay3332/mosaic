//! Services that need no instance: the platform's, such as `http` and `clock`. Their functions are functions of the runtime library or plain
//! functions around those. They become calls like any other, unless something in the program puts another implementation in their place.
//!
//! And which functions of components need the instance that they are written in.

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, CompKind, Component, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, Program,
    Provided, ServiceId, Ty,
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
}

impl Services {
    /// Looks at every component.
    pub fn of(program: &Program) -> Self {
        let mut found = Made(BitSet::new());
        read::walk_program(&mut found, program);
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
        };
        (services.instance, services.themed) = services.with_instance(program);
        services
    }

    /// Whether a function gets the instance that it belongs to, or what is around the code that calls it.
    pub fn has_instance(&self, func: FuncId) -> bool {
        self.instance.contains(func.index()) || self.is_themed(func)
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

    /// The functions that use something of the instance they are written in, themselves or in what they call, and those outside of components that
    /// look at the theme.
    fn with_instance(&self, program: &Program) -> (BitSet, BitSet) {
        let (mut found, mut themed) = (BitSet::new(), BitSet::new());
        let mut from: Vec<Vec<usize>> = vec![Vec::new(); program.funcs.len()];
        let mut waiting = Vec::new();
        for (id, f) in program.funcs.iter_enumerated() {
            let mut scan = Scan {
                program,
                services: self,
                uses: false,
                sees_theme: false,
                is_awaited: false,
                calls: Vec::new(),
            };
            match &f.body {
                FuncBody::Expr(body) => scan.expr(body),
                FuncBody::Kernel(kernel) => scan.calls.push(program.kernels[*kernel].reference),
                FuncBody::Intrinsic(name) => scan.uses = works_on_instance(name.as_str()),
                _ => {}
            }
            for callee in scan.calls {
                from[callee.index()].push(id.index());
            }
            if scan.sees_theme || scan.uses && f.owner.is_some() {
                waiting.push(id.index());
            }
        }
        while let Some(func) = waiting.pop() {
            let has_owner = |f: usize| program.funcs[FuncId::new(f)].owner.is_some();
            let is_themed = !has_owner(func);
            let to = if is_themed { &mut themed } else { &mut found };
            if to.insert(func) {
                let callers = from[func].iter().copied();
                waiting.extend(callers.filter(|f| is_themed || has_owner(*f)));
            }
        }
        (found, themed)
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
const OF_INSTANCES: &[&str] = &["claim", "focus.to"];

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

/// Whether a function starts calls that it doesn't wait for.
fn starts_tasks(program: &Program, func: FuncId) -> bool {
    struct Starts<'p>(&'p Program, bool);
    impl Visitor for Starts<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Await(of) => return read::walk_expr(self, of),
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
    uses: bool,
    sees_theme: bool,
    /// The next expression is what an `await` waits for.
    is_awaited: bool,
    calls: Vec<FuncId>,
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        // A task that nobody waits for belongs to the instance. A function that gives one to its caller gets it too, which does no harm.
        let is_awaited =
            std::mem::replace(&mut self.is_awaited, matches!(e.kind, ExprKind::Await(_)));
        self.uses |= !is_awaited && is_async_call(self.program, e);
        match &e.kind {
            ExprKind::Token(_) => self.sees_theme = true,
            ExprKind::Cell(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeService(..)
            | ExprKind::Spawn(_) => self.uses = true,
            ExprKind::CallService(service, method, _) => {
                match self.services.function(self.program, *service, *method) {
                    Some(func) => self.call(func),
                    None => self.uses = true,
                }
            }
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.call(*func)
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
