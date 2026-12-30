//! Services that need no instance: the platform's, such as `http` and `clock`. Their functions are functions of the runtime library or plain
//! functions around those. They become calls like any other, unless something in the program puts another implementation in their place, or starts
//! one without waiting for it: that is a task of the service, which needs an instance then.
//!
//! And which functions of components need the instance that they are written in.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, Cell, CellKind, CompId, CompKind, Component, Expr, ExprKind, FuncBody, FuncId, Place,
    PlaceRoot, Program, Provided, ServiceId, Ty, View,
};

/// Which services are only functions. See the [module](self).
pub struct Services {
    /// Components that keep nothing: all that an instance would be good for.
    plain: BitSet,
    /// Components that the program makes services of.
    made: BitSet,
    /// Functions of services that are started somewhere without an `await`.
    loose: HashSet<(ServiceId, u32)>,
    /// Functions of services that are called somewhere.
    called: HashSet<(ServiceId, u32)>,
    /// Functions that need their instance.
    instance: BitSet,
    /// Functions outside of components that look at values of the theme. They get what is around the code that calls them.
    themed: BitSet,
    /// Functions outside of components that start tasks, which belong to the instance that calls them, or that use services of which others can see
    /// another instance. They get the instance that calls them.
    placed: BitSet,
    /// Whether such a function can look for what is around the instance.
    looks_around: bool,
    /// Services that components give to what they show.
    in_views: BitSet,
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
        let mut loose = Loose {
            program,
            is_awaited: false,
            found: HashSet::new(),
            called: HashSet::new(),
        };
        read::walk_program(&mut loose, program);
        let mut split = Split {
            all: tests,
            some: BitSet::new(),
        };
        program
            .comps
            .iter()
            .for_each(|comp| read::walk_component(&mut split, comp));
        let mut services = Self {
            plain: BitSet::new(),
            made: found.0,
            loose: loose.found,
            called: loose.called,
            instance: BitSet::new(),
            themed: BitSet::new(),
            placed: BitSet::new(),
            looks_around: tests,
            in_views: BitSet::new(),
        };
        services.plain = program
            .comps
            .iter_enumerated()
            .filter(|(_, comp)| {
                keeps_nothing(program, comp, tests)
                    && (comp.consumes.iter())
                        .all(|service| services.is_of_the_system(program, *service, tests))
            })
            .map(|(id, _)| id.index())
            .collect();
        services.sort(program, &split);
        services.in_views = split.some;
        services
    }

    /// Whether all functions of a service are always those of the runtime library, and none works on the instance that calls it. Whoever uses it
    /// needs no instance for that: `http` only asks `system` for the platform.
    fn is_of_the_system(&self, program: &Program, service: ServiceId, tests: bool) -> bool {
        let Some(default) = program.services[service].default else {
            return false;
        };
        let comp = &program.comps[default];
        keeps_nothing(program, comp, tests)
            && comp.consumes.is_empty()
            && (0..program.services[service].methods.len()).all(|method| {
                let func = self.function(program, service, method as u32);
                func.is_some_and(|func| {
                    matches!(&program.funcs[func].body, FuncBody::Intrinsic(name) if !works_on_instance(name.as_str()))
                })
            })
    }

    /// Whether a function gets the instance that it belongs to, or what is around the code that calls it.
    pub fn has_instance(&self, func: FuncId) -> bool {
        self.instance.contains(func.index()) || self.is_themed(func) || self.is_placed(func)
    }

    /// Whether code of the program calls this function of a service.
    pub fn is_called(&self, service: ServiceId, method: u32) -> bool {
        self.called.contains(&(service, method))
    }

    /// Whether a function belongs to no component, but needs the instance that calls it.
    pub fn is_placed(&self, func: FuncId) -> bool {
        self.placed.contains(func.index())
    }

    /// Whether a function belongs to no component, but looks at values of the theme.
    pub fn is_themed(&self, func: FuncId) -> bool {
        self.themed.contains(func.index())
    }

    /// Whether code can ask for what is around the instance that has called it, which may be gone by then.
    pub fn looks_around(&self) -> bool {
        self.looks_around
    }

    /// Whether a component gives a service to what it shows.
    pub fn is_in_views(&self, service: ServiceId) -> bool {
        self.in_views.contains(service.index())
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
        let asks_for_services = !self.placed.is_empty() && !split.some.is_empty();
        self.looks_around |= asks_for_services || self.placed.intersects(&sees);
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

    /// Whether a function of a service may be one of the library that is about the window of whoever calls it.
    pub fn asks_window(&self, program: &Program, service: ServiceId, method: u32) -> bool {
        let default = program.services[service].default;
        let implements = default.and_then(|comp| program.comps[comp].implements.as_ref());
        let func = implements.and_then(|i| i.methods.get(method as usize));
        func.is_some_and(|func| match &program.funcs[*func].body {
            FuncBody::Intrinsic(name) => {
                name.as_str().starts_with("window.") && works_on_instance(name.as_str())
            }
            _ => false,
        })
    }

    /// The function behind a function of a service, when it is always the same one and needs no instance.
    pub fn function(&self, program: &Program, service: ServiceId, method: u32) -> Option<FuncId> {
        if self.loose.contains(&(service, method)) {
            return None;
        }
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
            // `focus.to` works on the component that calls it, also where the service has an instance for its values.
            FuncBody::Intrinsic(name) => !is_test_service(name.as_str()),
            FuncBody::Extern(..) => true,
            _ => false,
        };
        (is_foreign || self.plain.contains(default.index())).then_some(func)
    }
}

/// Whether a service keeps nothing itself. What it uses of others is another question.
fn keeps_nothing(program: &Program, comp: &Component, tests: bool) -> bool {
    matches!(comp.kind, CompKind::Service)
        // Tasks end with the instance that starts them, and in tests, works ask the clock around it.
        && !comp.funcs.iter().any(|(_, func)| starts_tasks(program, *func, tests))
        && comp.cells.is_empty()
        && comp.events.is_empty()
        && comp.watches.is_empty()
        && comp.mounts.is_empty()
}

/// Library functions that work on the component that calls them.
const OF_INSTANCES: &[&str] = &[
    "claim",
    "focus.back",
    "focus.to",
    "window.announce",
    "window.close",
    "window.closing",
    "window.keep_awake",
    "window.menu_choice",
    "window.set_full_screen",
];

fn works_on_instance(name: &str) -> bool {
    OF_INSTANCES.contains(&&*mosaic_ir::intrinsics::normalized(name)) || is_test_service(name)
}

/// Whether a library function is one of a clock or of random numbers for tests: a C function that gets the instance.
pub fn is_test_service(name: &str) -> bool {
    let name = &*mosaic_ir::intrinsics::normalized(name);
    [
        "testclock.",
        "testgamepad.",
        "testhttp.",
        "testlocation.",
        "testnotifications.",
        "testrandom.",
        "testsocket.",
        "testspeech.",
    ]
    .iter()
    .any(|t| name.starts_with(t))
}

/// Whether an expression starts a work in the background, or is a tuple with one.
fn has_work(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(func, ..) => is_work(program, *func),
        ExprKind::Tuple(all) => all.iter().any(|e| has_work(program, e)),
        _ => false,
    }
}

fn is_work(program: &Program, func: FuncId) -> bool {
    matches!(&program.funcs[func].body, FuncBody::Intrinsic(name) if name.as_str() == crate::background::WORK)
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

/// Whether a function, or one that it makes a value of, starts calls that it doesn't wait for.
fn starts_tasks(program: &Program, func: FuncId, tests: bool) -> bool {
    struct Starts<'p> {
        program: &'p Program,
        tests: bool,
        found: bool,
        /// Those that were looked at or will be. Functions can give themselves to others.
        funcs: Vec<FuncId>,
    }
    impl Visitor for Starts<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Await(of) => {
                    self.found |= self.tests && has_work(self.program, of);
                    return match &of.kind {
                        ExprKind::Tuple(all) => all.iter().for_each(|e| read::walk_expr(self, e)),
                        _ => read::walk_expr(self, of),
                    };
                }
                ExprKind::Spawn(_) => self.found = true,
                ExprKind::Closure(func, _) if !self.funcs.contains(func) => self.funcs.push(*func),
                _ => self.found |= is_async_call(self.program, e),
            }
            read::walk_expr(self, e);
        }
    }
    let mut starts = Starts {
        program,
        tests,
        found: false,
        funcs: vec![func],
    };
    let mut at = 0;
    while let (false, Some(func)) = (starts.found, starts.funcs.get(at).copied()) {
        if let FuncBody::Expr(body) = &program.funcs[func].body {
            starts.expr(body);
        }
        at += 1;
    }
    starts.found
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
        let is_awaited =
            std::mem::replace(&mut self.is_awaited, matches!(e.kind, ExprKind::Await(_)));
        let is_loose = !is_awaited && is_async_call(self.program, e);
        self.uses |= is_loose;
        self.needs_user |= is_loose;
        match &e.kind {
            // `await (a(), b())` waits for all of them.
            ExprKind::Tuple(all) if is_awaited => {
                for e in all {
                    self.is_awaited = true;
                    self.expr(e);
                }
                self.is_awaited = false;
                return;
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
        if self.split.all && is_work(self.program, func) {
            (self.uses, self.needs_user) = (true, true);
        }
        self.uses |= matches!(&self.program.funcs[func].body, FuncBody::Intrinsic(name) if works_on_instance(name.as_str()));
    }
}

/// Looks for functions of services that are called, and for those that nobody waits for.
struct Loose<'p> {
    program: &'p Program,
    /// The next expression is what an `await` waits for.
    is_awaited: bool,
    found: HashSet<(ServiceId, u32)>,
    called: HashSet<(ServiceId, u32)>,
}

impl Visitor for Loose<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::CallService(service, method, _) = &e.kind {
            self.called.insert((*service, *method));
        }
        let is_awaited =
            std::mem::replace(&mut self.is_awaited, matches!(e.kind, ExprKind::Await(_)));
        match &e.kind {
            ExprKind::Tuple(all) if is_awaited => {
                for e in all {
                    self.is_awaited = true;
                    self.expr(e);
                }
                self.is_awaited = false;
                return;
            }
            ExprKind::CallService(service, method, _)
                if !is_awaited && is_async_call(self.program, e) =>
            {
                self.found.insert((*service, *method));
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
    /// The instance with an `async computed` waits for its call.
    fn cell_decl(&mut self, cell: &Cell) {
        self.is_awaited = matches!(cell.kind, CellKind::Async { .. });
        read::walk_cell(self, cell);
        self.is_awaited = false;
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

#[cfg(test)]
mod tests {
    use super::Services;
    use mosaic_base::Idx;
    use mosaic_check::{Project, check};
    use mosaic_ir::ServiceId;

    /// Whether each of these functions of services is called without an instance.
    fn are_functions(source: &str, asked: &[(&str, &str)]) -> Vec<bool> {
        let checked = check(&Project::single("test.mos", source));
        let wrong: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
        assert!(checked.is_ok(), "{wrong:?}");
        let program = checked.program;
        let services = Services::of(&program, false);
        let is_function = |(service, method): &(&str, &str)| {
            let at = program.services.iter().position(|s| s.name == *service);
            let id = ServiceId::new(at.expect(service));
            let has_name = |func| {
                program.funcs[func]
                    .name
                    .as_str()
                    .ends_with(&format!(".{method}"))
            };
            let number = program.services[id]
                .methods
                .iter()
                .position(|func| has_name(*func));
            let number = number.expect(method) as u32;
            services.function(&program, id, number).is_some()
        };
        asked.iter().map(is_function).collect()
    }

    /// Whoever starts a function of the system's without waiting for it can be gone before it ends. Then the task belongs to the service, which needs
    /// an instance for that. Nothing else does.
    #[test]
    fn tasks_of_a_service_of_the_system() {
        let source = "
component App {
  consume clipboard
  consume share
  consume files
  async computed text = files.read(\"a.txt\")
  async func copy() {
    await share.send(\"a text\")
    let task = spawn clipboard.read_text()
    print(await task ?? \"\")
  }
  Column(on click => copy()) { Text(\"copy\") }
}
";
        let asked = [
            ("share", "send"),
            ("files", "read"),
            ("clipboard", "read_text"),
            ("clipboard", "write_text"),
            ("clipboard", "write_picture"),
        ];
        assert_eq!(
            are_functions(source, &asked),
            [true, true, false, true, true]
        );
    }

    /// `http` is written in Mosaic and asks `system` for the platform. That needs no instance, so functions outside of components can send requests,
    /// unless the program has a `system` of its own.
    #[test]
    fn requests_need_no_component() {
        let source = "
async func load(url: string) -> int needs { http } {
  let sent = await http.send(Request(url))
  let answer = await http.get(url)
  return (sent.value?.status ?? 0) + (answer.value?.status ?? 0)
}
component Page { Text(\"a page\") }
service Pretend for system {
  func platform() -> string = \"ios\"
  func language() -> string = \"en\"
}\nimport std.http.{Request}
";
        let asked = [("http", "send"), ("http", "get")];
        assert_eq!(are_functions(source, &asked), [true, true]);
        let own = "app Example {\n  provide system = Pretend()\n  window Main { Page() }\n}\nimport std.ui.{Page}\n";
        assert_eq!(
            are_functions(&format!("{source}{own}"), &asked),
            [false, false]
        );
    }

    /// What a service keeps or does by itself is in an instance, also when all that it uses comes from the runtime library.
    #[test]
    fn a_service_that_keeps_something_has_an_instance() {
        let source = "
service plain {
  consume system
  func name() -> string = system.platform()
}
service with_state {
  consume system
  state count = 0
  func name() -> string = system.platform()
  func add() { count += 1 }
}
service with_computed {
  consume system
  computed long = system.platform().count
  func name() -> string = system.platform()
}
service with_watch {
  consume system
  watch system.platform() { print(\"another\") }
  func name() -> string = system.platform()
}
service with_mount {
  consume system
  mount { print(\"here\") }
  func name() -> string = system.platform()
}
";
        let asked = [
            ("plain", "name"),
            ("with_state", "name"),
            ("with_computed", "name"),
            ("with_watch", "name"),
            ("with_mount", "name"),
        ];
        let expected = [true, false, false, false, false];
        assert_eq!(are_functions(source, &asked), expected);
    }
}
