//! Instances: the cells and functions of a component as its code sees them, and services, by sections 2 and 8 of the runtime's README.
//!
//! The function that makes an instance is generated between [`Gen::open`] and [`Gen::close`]. In between, [`Gen::declare_cell`] introduces
//! cells, and functions that something uses are declared by [`Gen::declare_functions`]. Components with views are made in the same way.

mod cells;
mod services;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::{BitSet, Idx, Span, Symbol};
use mosaic_ir::outside::{FromOutside, place_of_message};
use mosaic_ir::stops::{args_can_stop, before_call, cell_can_stop, value_can_stop};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, Component, ContextId, Expr, ExprKind, FuncBody, FuncId,
    LoadText, Program, ServiceId, Ty, TyId,
};

use super::background::cells_of_test_clock;
use super::calls::cells_of;
use super::expr::Held;
use super::view::plan::is_view;
use super::view::take_bit;
use super::{Body, Gen, Want};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var};
pub use cells::Cells;
use cells::{Entry, Scope};

/// What is used of services and instances from outside.
pub(super) struct Facts {
    /// Functions of services that are called through the scope.
    called: HashSet<(ServiceId, u32)>,
    /// Cells of services that are read through the scope.
    read: HashSet<(ServiceId, u32)>,
    /// Functions and cells of instances that code holds in its hands, by component and in order.
    held_funcs: BTreeSet<(CompId, FuncId)>,
    held_cells: HashSet<(CompId, CellId)>,
    has_works: bool,
    /// Functions whose name in an instance is another one than their own. See [`names_of_copies`].
    names: HashMap<FuncId, String>,
    /// What links call.
    pub push: Option<(ServiceId, u32)>,
    /// What is called when the time zone is another one.
    travelled: Option<(ServiceId, u32)>,
}

impl Facts {
    pub(super) fn of(program: &Program) -> Self {
        struct Search<'p>(&'p Program, Facts);
        impl Visitor for Search<'_> {
            fn component(&mut self, comp: &Component) {
                for cell in &comp.cells {
                    if let CellKind::Service(service, i) = &cell.kind {
                        self.1.read.insert((*service, *i));
                    }
                }
                walk::walk_component(self, comp);
            }
            fn attr(&mut self, attr: &mosaic_ir::Attr) {
                // Links call it, whether the program does or not.
                if attr.prop == mosaic_abi::PropId::Href {
                    self.1.called.extend(self.1.push);
                }
                self.code(&attr.value);
            }
            fn expr(&mut self, e: &Expr) {
                match &e.kind {
                    ExprKind::CallService(service, i, _) => {
                        self.1.called.insert((*service, *i));
                        if place_of_message(self.0, e).is_some() {
                            let all = PLACE.iter();
                            (self.1.called).extend(all.filter_map(|what| what.find(self.0)));
                        }
                    }
                    ExprKind::ServiceCell(service, i) => {
                        self.1.read.insert((*service, *i));
                    }
                    ExprKind::Background(..) => self.1.has_works = true,
                    ExprKind::Call(id, ..) if opens(self.0, *id).is_some() => {
                        let all = opens(self.0, *id).into_iter().flatten();
                        self.1
                            .called
                            .extend(all.filter_map(|what| what.find(self.0)));
                    }
                    ExprKind::Call(id, _, args) if is_member_call(self.0, *id, args) => {
                        let owner = self.0.funcs[*id].owner;
                        self.1.held_funcs.extend(owner.map(|(comp, _)| (comp, *id)));
                    }
                    ExprKind::Field(of, i) => {
                        if let Ty::Service(_, comp) = self.0.types.get(of.ty) {
                            self.1.held_cells.insert((*comp, CellId(*i)));
                        }
                    }
                    _ => {}
                }
                walk::walk_expr(self, e);
            }
        }
        let facts = Self {
            called: HashSet::new(),
            read: HashSet::new(),
            held_funcs: BTreeSet::new(),
            held_cells: HashSet::new(),
            has_works: false,
            names: HashMap::new(),
            push: FromOutside::Push.find(program),
            travelled: FromOutside::Travelled.find(program),
        };
        let mut search = Search(program, facts);
        walk::walk_program(&mut search, program);
        if search.1.has_works {
            (search.1.held_cells).extend(cells_of_test_clock(program));
        }
        search.1.names = names_of_copies(program, &search.1.held_funcs);
        search.1
    }

    /// Notes that the browser calls these functions, whether the program does or not.
    pub(super) fn call(&mut self, program: &Program, whats: &[FromOutside]) {
        let found = whats.iter().filter_map(|what| what.find(program));
        self.called.extend(found);
    }

    /// What a function of an instance is called for others: `o.$name(…)`.
    pub(super) fn name_of(&self, program: &Program, id: FuncId) -> Name {
        let own = super::short_name(program.funcs[id].name.as_str());
        Name::field(self.names.get(&id).map_or(own, String::as_str))
    }
}

/// Names for the functions of a service or an instance that have the same one as another before them: a generic function has a copy for each type that it is
/// called with. They have a number, as in `recall$2`, which is no name of a program.
///
/// The functions of a service and of what implements it stand in the same order, so the same ones have the same names.
fn names_of_copies(
    program: &Program,
    held: &BTreeSet<(CompId, FuncId)>,
) -> HashMap<FuncId, String> {
    let mut names = HashMap::new();
    let mut give = |funcs: &mut dyn Iterator<Item = FuncId>| {
        let (mut counts, mut seen) = (HashMap::new(), HashSet::new());
        for id in funcs.filter(|id| seen.insert(*id)) {
            let name = super::short_name(program.funcs[id].name.as_str());
            let count = counts.entry(name).or_insert(0_u32);
            *count += 1;
            if *count > 1 {
                names.insert(id, format!("{name}${count}"));
            }
        }
    };
    for service in &program.services {
        give(&mut service.methods.iter().copied());
    }
    for (id, comp) in program.comps.iter_enumerated() {
        let methods = comp.implements.iter().flat_map(|of| &of.methods);
        let held = held.range((id, FuncId(0))..=(id, FuncId(u32::MAX)));
        give(&mut methods.copied().chain(held.map(|(_, func)| *func)));
    }
    names
}

/// What `view.open` and others in a test call in the program, the first one that it has.
pub(super) fn opens(program: &Program, id: FuncId) -> Option<&'static [FromOutside]> {
    let FuncBody::Intrinsic(name) = &program.funcs[id].body else {
        return None;
    };
    opened_by(&mosaic_ir::intrinsics::normalized(name.as_str()))
}

/// What tells the program that somebody wants to see a place in it.
pub(super) const PLACE: [FromOutside; 2] = [FromOutside::Arrive, FromOutside::Push];

/// The same for the name of the library function.
pub(super) fn opened_by(name: &str) -> Option<&'static [FromOutside]> {
    match name {
        "testview.open" | "testnotifications.lead" => Some(&PLACE),
        "testview.open_files" => Some(&[FromOutside::ArriveFiles]),
        _ => None,
    }
}

/// Whether a call has the instance as one more argument in front.
pub(super) fn is_member_call(program: &Program, id: FuncId, args: &[Expr]) -> bool {
    let func = &program.funcs[id];
    func.owner.is_some()
        && args.len() > func.params as usize
        && matches!(program.types.get(args[0].ty), Ty::Service(..))
}

/// The state of the generator around the function that makes an instance.
pub struct Outer<'p> {
    body: Body<'p>,
    out: Vec<Stmt>,
}

impl<'p> Gen<'p> {
    /// Starts the function that makes instances of a component. `owner` is the variable of the instance.
    pub fn open(&mut self, comp: CompId, owner: Var) -> Outer<'p> {
        let cells = self.program.comps[comp].cells.iter();
        let cells = cells.map(|cell| Entry {
            ty: cell.ty,
            read: js::Expr::Undefined,
            later: None,
            bits: 0,
        });
        let scope = Scope {
            comp,
            owner: owner.into(),
            cells: RefCell::new(cells.collect()),
            funcs: RefCell::default(),
            waiting: RefCell::default(),
            events: RefCell::default(),
            dress: Cell::default(),
            blocks: RefCell::default(),
            late: RefCell::default(),
            size: Cell::default(),
            watches: RefCell::default(),
            theme_bits: Cell::default(),
            theme: Cell::default(),
            asks_theme: Cell::default(),
            services: RefCell::default(),
            followed: RefCell::default(),
            lazy: RefCell::default(),
            seen: RefCell::default(),
        };
        let body = Body {
            owner: Some(owner.into()),
            cells: Cells(Some(Rc::new(scope))),
            ..Body::new()
        };
        Outer {
            body: std::mem::replace(&mut self.body, body),
            out: std::mem::take(&mut self.out),
        }
    }

    /// The cells of the instance whose code is being generated.
    pub fn cells(&self) -> Cells {
        self.body.cells.clone()
    }

    /// Ends the function and gives its statements.
    pub fn close(&mut self, outer: Outer<'p>) -> Vec<Stmt> {
        self.declare_functions();
        let body = std::mem::replace(&mut self.body, outer.body);
        let mut stmts = std::mem::replace(&mut self.out, outer.out);
        super::declare(&mut stmts, &body.first);
        stmts
    }

    /// The variable of a function of the instance.
    pub(super) fn member_func(&mut self, id: FuncId) -> Option<Var> {
        let (comp, _) = self.program.funcs[id].owner?;
        if self.body.cells.comp() != Some(comp) {
            return None;
        }
        if let Some(var) = self.body.cells.func(id) {
            return Some(var);
        }
        let name = super::short_name(self.program.funcs[id].name.as_str());
        let var = self.var(name);
        let scope = self.body.cells.scope();
        scope.funcs.borrow_mut().insert(id, var);
        scope.waiting.borrow_mut().push(id);
        Some(var)
    }

    /// Declares the functions of the instance that something has used by now, and those that they use.
    pub fn declare_functions(&mut self) {
        loop {
            let scope = self.body.cells.scope();
            let next = scope.waiting.borrow_mut().pop();
            let Some(id) = next else { break };
            let owner = Some(scope.owner.clone());
            let var = self.body.cells.func(id).expect("it was asked for");
            let (stmts, func) = self.apart(|g| match &g.program.funcs[id].body {
                FuncBody::Expr(_) => g.function(id, &[], owner),
                _ => g.wrapper(id),
            });
            self.out.extend(stmts);
            self.out.push(Stmt {
                kind: Stmt::constant(var, func.into()).kind,
                at: self.program.funcs[id].span,
            });
        }
    }

    /// Declares the cells of the instance: first what it gets from around it, which the others can use whatever their order is.
    pub fn declare_cells(&mut self, comp: CompId) {
        let program = self.program;
        let mut done = BitSet::new();
        // One load can use another one that comes after it, and its functions can start it again.
        let cells = self.cells();
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            if matches!(cell.kind, CellKind::Async { .. }) {
                cells.bind(
                    id,
                    js::Expr::from(self.var(cell.name.as_str())).member("_v"),
                );
            }
        }
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            if let CellKind::LastValue(of) = cell.kind
                && let js::Expr::Member(load, ..) = cells.read(of)
            {
                cells.bind(id, load.member("_last"));
            }
        }
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            let is_around = matches!(
                cell.kind,
                CellKind::Context(_) | CellKind::Service(..) | CellKind::Environment(_)
            );
            if cell.block.is_none() && is_around {
                done.insert(id.index());
                self.declare_cell(id);
            }
        }
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            if cell.block.is_none() {
                self.declare_after(id, &mut done, false);
            }
        }
    }

    /// Declares a cell after those that it reads: a `state` can begin with something that is computed further down. `is_now` if its value is needed at once.
    fn declare_after(&mut self, id: CellId, done: &mut BitSet, is_now: bool) {
        if done.contains(id.index()) {
            return;
        }
        let comp = self.body.cells.scope().comp;
        let cells = &self.program.comps[comp].cells;
        let (code, is_now) = match &cells[id].kind {
            CellKind::State(code) => (Some(code), true),
            CellKind::Computed(code) => (Some(code), is_now),
            CellKind::Async { call, .. } => (Some(call), false),
            CellKind::LastValue(of) if is_now => return self.declare_after(*of, done, false),
            _ => (None, false),
        };
        done.insert(id.index());
        if let Some(code) = code {
            let mut read = BitSet::new();
            self.reads(code, &mut read);
            for other in read.iter().map(CellId::new) {
                // Those start when all are there, in the order of the source.
                let is_load = matches!(
                    cells[other].kind,
                    CellKind::Async { .. } | CellKind::LastValue(_)
                );
                if cells[other].block.is_none() && (is_now || !is_load) {
                    self.declare_after(other, done, is_now);
                }
            }
        }
        self.declare_cell(id);
    }

    /// Declares a cell that is a member of the instance: `state`, `computed`, `async computed`, or something that comes from outside.
    /// Properties are parameters, and those about the size of the instance belong to its views.
    fn declare_cell(&mut self, id: CellId) {
        let comp = self.body.cells.scope().comp;
        let program = self.program;
        let cell = &program.comps[comp].cells[id];
        let cells = self.cells();
        let name = cell.name.as_str();
        match &cell.kind {
            CellKind::State(code) => {
                if self.facts.in_step.contains(&(comp, id)) {
                    let value = self.call("inStep", Vec::new(), cell.span);
                    let var = self.save(name, value);
                    cells.bind(id, var);
                    return;
                }
                let (stmts, value) = match self.history_of(comp) == Some(id) {
                    true => (Vec::new(), self.call("visited", Vec::new(), cell.span)),
                    false => self.apart(|g| g.code(Some(comp), code, Want::Keep)),
                };
                self.declare_functions();
                let var = self.changing_var(name);
                let (stmts, value) = match self.lasting(comp, id) {
                    Some(shape) => (
                        Vec::new(),
                        self.kept_state(name, cell.ty, &shape, var, stmts, value),
                    ),
                    None => (stmts, value),
                };
                self.out.extend(stmts);
                self.out.push(Stmt {
                    kind: Stmt::variable(var, Some(value)).kind,
                    at: cell.span,
                });
                cells.bind(id, var.into());
            }
            CellKind::Computed(code) => {
                let var = self.var(name);
                cells.bind(id, js::Expr::call(var.into(), Vec::new(), Span::default()));
                let (mut body, value) = self.apart(|g| g.code(Some(comp), code, Want::Read));
                self.declare_functions();
                let is_cheap = body.is_empty() && is_cheap(&code.expr, 12);
                body.push(Stmt::new(Js::Return(Some(value))));
                let func = js::Expr::from(js::Func::arrow(Vec::new(), body));
                let sources = self.sources(comp, id, &mut BitSet::new());
                let func = if is_cheap || sources == 0 {
                    func
                } else {
                    let owner = self.owner();
                    let bits = js::Expr::int(sources.into());
                    self.call("memo", vec![owner, bits, func], Span::default())
                };
                self.out.push(Stmt {
                    kind: Stmt::constant(var, func).kind,
                    at: cell.span,
                });
            }
            CellKind::Async {
                call,
                fallible,
                text,
            } => {
                let text = text.as_deref().expect("`mono` has written it down");
                let (func, inputs, same) = self.apart_code(comp, call, text);
                let owner = self.owner();
                let bit = js::Expr::int(cells.bits(id).map_or(0, |(_, bits)| bits).into());
                let mut args = vec![owner, bit, js::Expr::Bool(*fallible), inputs, func];
                let mut wraps = program.comps[comp].cells.iter().filter(|last| {
                    matches!(last.kind, CellKind::LastValue(of) if of == id)
                        && self.types.is_wrapped(last.ty)
                });
                let wraps = wraps.next().map(|_| js::Expr::Bool(true));
                let mut rest = [same, self.late(text), wraps];
                let count = rest.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
                let rest = rest[..count].iter_mut();
                args.extend(rest.map(|arg| arg.take().unwrap_or(js::Expr::Undefined)));
                let mut load = self.call("load", args, cell.span);
                if let Some(args) = self.args_apart(comp, call, text) {
                    load = self.call("withArgs", vec![load, args], cell.span);
                }
                self.declare_functions();
                let js::Expr::Member(var, ..) = cells.read(id) else {
                    unreachable!("it has a variable from the beginning");
                };
                let js::Expr::Var(var) = *var else {
                    unreachable!("nothing else has a `Load`");
                };
                self.out.push(Stmt {
                    kind: Stmt::constant(var, load).kind,
                    at: cell.span,
                });
            }
            CellKind::LastValue(_) => {}
            CellKind::Context(context) => {
                let owner = self.owner();
                let from = self.context(owner.clone(), *context);
                let bit = cells.bits(id).map_or(0, |(_, bits)| bits);
                let at = if bit == 0 {
                    self.save(name, from)
                } else {
                    let args = vec![owner, from, js::Expr::int(1), js::Expr::int(bit.into())];
                    let at = self.call("follow", args, Span::default());
                    self.save(name, at)
                };
                cells.bind(id, at.member("_v"));
            }
            CellKind::Service(service, _) => {
                let bit = cells.bits(id).map_or(0, |(_, bits)| bits);
                self.follow_service(comp, *service, 0, bit);
            }
            CellKind::Environment(fact) if *fact == "locale" => {
                let value = self.locale_cell(id, cell.ty, name);
                cells.bind(id, value);
            }
            CellKind::Environment(fact) if *fact == "fonts" => {
                let value = self.fonts_cell(id, name);
                cells.bind(id, value);
            }
            CellKind::Environment(fact) if *fact == "storage_problem" => {
                let value = self.storage_cell(id, name);
                cells.bind(id, value);
            }
            CellKind::Environment(fact) if *fact == "typing" => {
                let value = self.typing_cell(id, name);
                cells.bind(id, value);
            }
            CellKind::Prop
            | CellKind::Item
            | CellKind::Bound
            | CellKind::Let(_)
            | CellKind::SlotParam
            | CellKind::SelfWidth
            | CellKind::SelfHeight
            | CellKind::SelfIs(_)
            | CellKind::Environment(_) => {}
        }
    }

    /// Asks for the services that an instance uses, in the order in which they are made: those that it follows, because its code reads what they have,
    /// and those of which somebody can notice when they are made. Others are asked for where they are used.
    pub(super) fn follow_services(&mut self, comp: CompId, next_bit: &mut u32) {
        let of = &self.program.comps[comp];
        let used = self.services.in_component(of);
        for service in (of.consumes.iter()).chain(used.keys()) {
            let is_cell = |id: &CellId| matches!(of.cells[*id].kind, CellKind::Service(from, _) if from == *service);
            let known = (of.cells.indices().filter(is_cell))
                .find_map(|id| Some(self.body.cells.bits(id)?.1));
            match (used.get(service), known) {
                (mask, Some(bit)) => {
                    self.follow_service(comp, *service, mask.copied().unwrap_or(0), bit);
                }
                (Some(mask), None) => {
                    let bit = take_bit(next_bit);
                    self.follow_service(comp, *service, *mask, bit);
                }
                _ if self.services.is_noticed(*service) => {
                    self.follow_service(comp, *service, 0, 0);
                }
                _ => {}
            }
        }
    }

    /// Asks for a service that the instance reads, and follows it if somebody wants to know about changes: `mask` are the bits of what its functions
    /// read, and `bit` is what stands for all of it here. Then its cells can be read.
    fn follow_service(&mut self, comp: CompId, service: ServiceId, mask: u32, bit: u32) {
        let cells = self.cells();
        if cells.scope().services.borrow().contains_key(&service) {
            return;
        }
        let program = self.program;
        let mut mask = mask;
        let mut own = Vec::new();
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            let CellKind::Service(of, i) = cell.kind else {
                continue;
            };
            if of != service {
                continue;
            }
            own.push((id, i));
            if cells.bits(id).is_some() {
                mask |= self.services.cell(service, i);
                cells.set_bits(id, bit);
            }
        }
        cells.scope().followed.borrow_mut().insert(service, bit);
        let mut found = self.service_of(service);
        if bit != 0 {
            let owner = self.owner();
            let mask = js::Expr::int(i64::from(mask as i32));
            let args = vec![owner, found, mask, js::Expr::int(bit.into())];
            found = self.call("follow", args, Span::default());
        }
        let var = self.var(program.services[service].name.as_str());
        self.out.push(Stmt::constant(var, found));
        cells.scope().services.borrow_mut().insert(service, var);
        for (id, i) in own {
            let name = program.services[service].cells[i as usize].0;
            let read = js::Expr::from(var).named(Name::field(name.as_str()));
            cells.bind(id, js::Expr::call(read, Vec::new(), Span::default()));
        }
    }

    /// What a context is called in the `_scope` of an owner, and in calls such as `provide(owner, "name", …)`.
    pub fn context_name(&self, id: ContextId) -> Name {
        self.scope_name(id.index())
    }

    /// What a service is called there.
    pub fn service_name(&self, id: ServiceId) -> Name {
        self.scope_name(self.program.contexts.len() + id.index())
    }

    /// Contexts and services share one table. Two modules can have some with the same name.
    fn scope_name(&self, i: usize) -> Name {
        let text = if self.options.is_release() {
            Symbol::new(&js::names::short(i as u32))
        } else {
            self.facts.scope_names[i]
        };
        Name { text, ours: false }
    }

    /// The holder of a context's value for an owner.
    pub(super) fn context(&mut self, owner: js::Expr, id: ContextId) -> js::Expr {
        // Also where nothing in the program provides it.
        self.uses(crate::runtime::Part::SCOPE);
        let context = &self.program.contexts[id];
        let name = self.context_name(id);
        let found = js::Expr::Member(Box::new(owner.member("_scope")), name, false);
        let (mut stmts, mut default) =
            self.outside(|g| g.apart(|g| g.code(None, &context.default, Want::Keep)));
        if !stmts.is_empty() {
            stmts.push(Stmt::new(Js::Return(Some(default))));
            let compute = js::Func::arrow(Vec::new(), stmts).into();
            default = js::Expr::call(compute, Vec::new(), context.span);
        }
        let holder = js::Expr::Object(vec![js::tree::Prop::Named(Name::new("_v"), default)]);
        js::Expr::binary(Binary::Or, found, holder)
    }

    /// The function that calls an async function, one that gives the values that the call depends on, and how to compare those.
    fn apart_code(
        &mut self,
        comp: CompId,
        call: &'p Code,
        text: &LoadText,
    ) -> (js::Expr, js::Expr, Option<js::Expr>) {
        let (mut stmts, steps) =
            self.apart(|g| g.with_code(Some(comp), call, |g| g.steps(&call.expr)));
        stmts.push(Stmt::new(Js::Return(Some(steps))));
        let func = js::Func::arrow(Vec::new(), stmts).into();
        let (mut values, same) = self.inputs(comp, &text.inputs);
        if let Some(size) = self.body.cells.size()
            && call.needs_size
        {
            values = js::Expr::cond(size.known.into(), values, self.of_runtime("unknown"));
        }
        (func, js::Func::giving(Vec::new(), values).into(), same)
    }

    /// A function that evaluates the arguments of the call of an `async computed` and nothing else, if they could stop the program.
    fn args_apart(&mut self, comp: CompId, call: &'p Code, text: &LoadText) -> Option<js::Expr> {
        let is_safe = |e: &Expr| self.facts.is_safe(e);
        if !args_can_stop(self.program, comp, &call.expr, &text.inputs, &is_safe) {
            return None;
        }
        let (mut stmts, values) = self.apart(|g| {
            g.with_code(Some(comp), call, |g| {
                let (before, args) = before_call(&call.expr);
                before.into_iter().for_each(|stmt| g.stmt(stmt));
                let parts: Vec<_> = args.iter().map(|arg| (arg, Want::Read)).collect();
                g.values(&parts)
            })
        });
        stmts.push(Stmt::new(Js::Return(Some(js::Expr::Array(values)))));
        Some(js::Func::arrow(Vec::new(), stmts).into())
    }

    /// Notes that a `watch` may have to be put off, if this value could stop the program.
    pub(super) fn may_put_off(&mut self, comp: CompId, value: &Expr) {
        let is_safe = |e: &Expr| self.facts.is_safe(e);
        if value_can_stop(self.program, comp, value, &is_safe, &|_| false) {
            self.uses(crate::runtime::Part::OFF);
        }
    }

    /// The values of the inputs of an `async computed`: one, or a list, and a function that compares them where `===` doesn't do.
    fn inputs(&mut self, comp: CompId, cells: &[CellId]) -> (js::Expr, Option<js::Expr>) {
        let mut values = Vec::with_capacity(cells.len());
        for id in cells {
            let (value, ty) = (self.body.cells.read(*id), self.body.cells.ty(*id));
            // Functions and views never count as changed, only whether there is one.
            let is_compared =
                !matches!(self.types.get(ty), Ty::Func { .. }) && !is_view(self.program, ty);
            let can_stop = cell_can_stop(self.program, comp, *id, &|e| self.facts.is_safe(e));
            if !is_compared && !can_stop {
                continue;
            }
            let mut value = self.own(value, ty, Held::Read, Want::Keep);
            if can_stop {
                let read = js::Func::giving(Vec::new(), value).into();
                let tried = self.call("tried", vec![read], Span::default());
                value = js::Expr::call(tried, Vec::new(), Span::default());
            }
            if !is_compared {
                value = js::Expr::binary(Binary::Eq, value, self.of_runtime("noValue"));
            }
            values.push((value, is_compared.then_some((ty, can_stop))));
        }
        if values.len() == 1 {
            let (value, how) = values.pop().expect("one");
            return (value, self.same_input(how));
        }
        let [a, b] = [self.var("a"), self.var("b")];
        let mut tests = Vec::new();
        for (i, (_, how)) in values.iter().enumerate() {
            let [x, y] = [a, b].map(|x| js::Expr::from(x).index(js::Expr::int(i as i64)));
            tests.push(Some(match self.same_input(*how) {
                Some(same) => js::Expr::call(same, vec![x, y], Span::default()),
                None => js::Expr::binary(Binary::Eq, x, y),
            }));
        }
        let test = super::pattern::all(tests).unwrap_or(js::Expr::Bool(true));
        let same = js::Func::giving(vec![a, b], test).into();
        let values = values.into_iter().map(|(value, _)| value).collect();
        (js::Expr::Array(values), Some(same))
    }

    /// How to compare the values of an input of this type, which may have none, where `===` doesn't do.
    fn same_input(&mut self, how: Option<(TyId, bool)>) -> Option<js::Expr> {
        let (ty, can_stop) = how?;
        let same = self.same(ty)?;
        Some(match can_stop {
            true => self.call("orNone", vec![same], Span::default()),
            false => same,
        })
    }

    /// Cells that a code reads, also through functions, without going into computed ones.
    pub(super) fn reads(&self, code: &Code, into: &mut BitSet) {
        into.union_with(&cells_of(self.program, code));
    }

    /// The bits of the services in the instance whose functions a code calls.
    pub(super) fn bits_of_calls(&self, code: &Code) -> u32 {
        self.bits_of_services(self.services.in_expr(&code.expr))
    }

    /// The bits that stand for services in the instance.
    pub(super) fn bits_of_services(&self, found: BTreeMap<ServiceId, u32>) -> u32 {
        let Some(scope) = &self.body.cells.0 else {
            return 0;
        };
        let bits = scope.followed.borrow();
        found
            .keys()
            .fold(0, |all, id| all | bits.get(id).copied().unwrap_or(0))
    }

    /// The bits of the cells that a computed cell depends on in the end.
    pub fn sources(&self, comp: CompId, id: CellId, seen: &mut BitSet) -> u32 {
        if seen.contains(id.index()) {
            return 0;
        }
        seen.insert(id.index());
        match &self.program.comps[comp].cells[id].kind {
            CellKind::Computed(code) | CellKind::Let(code) => {
                let read = cells_of(self.program, code);
                let own = self.bits_of_calls(code) | self.bits_of_tokens(code, &|_| false);
                let read = read.iter().map(CellId::new);
                read.fold(own, |bits, id| bits | self.sources(comp, id, seen))
            }
            CellKind::LastValue(of) => self.sources(comp, *of, seen),
            _ => self.body.cells.bits(id).map_or(0, |(_, bits)| bits),
        }
    }

    /// `mount`s and `watch`es of the instance.
    pub fn declare_effects(&mut self, comp: CompId) {
        let program = self.program;
        let of = &program.comps[comp];
        for id in &of.mounts {
            let run = self.effect(*id, true);
            let owner = self.owner();
            let mount = self.call("mount", vec![owner, run], program.funcs[*id].span);
            self.out.push(Stmt::expr(mount));
        }
        for watch in &of.watches {
            self.may_put_off(comp, &watch.value.expr);
            let (mut stmts, value) = self.apart(|g| g.code(Some(comp), &watch.value, Want::Keep));
            stmts.push(Stmt::new(Js::Return(Some(value))));
            let read = js::Func::arrow(Vec::new(), stmts).into();
            let run = self.effect(watch.func, false);
            let mut args = vec![self.owner(), read, run];
            args.extend(self.same(watch.value.expr.ty));
            let watch = self.call("watch", args, program.funcs[watch.func].span);
            self.out.push(Stmt::expr(watch));
        }
    }

    /// A function that runs the block of a `mount` or `watch`, as a task if it waits. A `mount` with `defer`s stays until the instance is
    /// removed.
    pub(super) fn effect(&mut self, id: FuncId, is_mount: bool) -> js::Expr {
        let program = self.program;
        let func = &program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            unreachable!("a block");
        };
        let owner = self.owner();
        // Those of blocks in it, also of functions that the optimizer has put there, run where these end.
        let defers = match &body.kind {
            ExprKind::Block(stmts, _) if is_mount => {
                let is_defer =
                    |s: &&mosaic_ir::Stmt| matches!(s.kind, mosaic_ir::StmtKind::Defer(_));
                stmts.iter().filter(is_defer).count()
            }
            _ => 0,
        };
        let mut waits = false;
        mosaic_ir::visit::each_expr(body, &mut |e| waits |= matches!(e.kind, ExprKind::Await(_)));
        self.parks = defers > 0;
        let mut made = self.function(id, &[], Some(owner.clone()));
        if !waits && defers == 0 {
            made.kind = js::tree::FuncKind::Arrow;
            return made.into();
        }
        if defers > 0 {
            park(&mut made.body, defers, &self.of_runtime("parked"));
        }
        let steps = js::Expr::call(made.into(), Vec::new(), Span::default());
        let start = self.call("start", vec![owner, steps], func.span);
        js::Func::giving(Vec::new(), start).into()
    }

    /// Sends an event of the component to its user.
    pub(super) fn emit(&mut self, event: u32, args: Vec<js::Expr>) -> js::Expr {
        let handler = self.event_handler(event);
        let mut all = vec![self.owner(), handler];
        all.extend(args);
        self.call("emit", all, self.at)
    }

    /// `tracks.reload()`
    pub(super) fn reload(&mut self, cell: CellId) -> js::Expr {
        let js::Expr::Member(load, ..) = self.body.cells.read(cell) else {
            unreachable!("only an `async computed` is loaded again");
        };
        let owner = self.owner();
        self.call("reload", vec![owner, *load], self.at)
    }
}

/// Whether a default has to be computed in the instance, because it uses other cells or has views in it.
pub(super) fn reads_cells(code: &Code) -> bool {
    let mut found = has_views(code);
    mosaic_ir::visit::each_expr(&code.expr, &mut |e| {
        found |= matches!(e.kind, ExprKind::Cell(_));
    });
    found
}

/// Whether there are views in a value.
pub(super) fn has_views(code: &Code) -> bool {
    let mut found = false;
    mosaic_ir::visit::each_expr(&code.expr, &mut |e| {
        found |= matches!(e.kind, ExprKind::ViewBlock(_) | ExprKind::MakeView(_));
    });
    found
}

/// Whether computing something again costs about as much as remembering it.
pub(super) fn is_cheap(e: &Expr, most: u32) -> bool {
    let mut size = 0;
    let mut is_cheap = true;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        size += 1;
        is_cheap &= matches!(
            e.kind,
            ExprKind::Const(_)
                | ExprKind::Local(_)
                | ExprKind::Cell(_)
                | ExprKind::Global(_)
                | ExprKind::Unary(..)
                | ExprKind::Binary(..)
                | ExprKind::And(..)
                | ExprKind::Or(..)
                | ExprKind::Convert(..)
                | ExprKind::Field(..)
                | ExprKind::Is(..)
                | ExprKind::If(..)
                | ExprKind::None
                | ExprKind::Some(_)
        );
    });
    is_cheap && size <= most
}

/// Whether a block, or one in it, does something at its end.
pub(super) fn has_defer(body: &Expr) -> bool {
    struct Search(bool);
    impl Visitor for Search {
        fn stmt(&mut self, s: &mosaic_ir::Stmt) {
            self.0 |= matches!(s.kind, mosaic_ir::StmtKind::Defer(_));
            walk::walk_stmt(self, s);
        }
    }
    let mut search = Search(false);
    search.expr(body);
    search.0
}

/// Lets a block wait at its end for the removal of the instance, which runs its `defer`s. There are `defers` of them.
fn park(body: &mut Vec<Stmt>, defers: usize, parked: &js::Expr) {
    if defers > 0
        && let Some(Js::Try(block)) = body.last_mut().map(|last| &mut last.kind)
        && block.finally.is_some()
    {
        park(&mut block.body, defers - 1, parked);
    } else {
        body.push(Stmt::expr(js::Expr::Yield(Some(Box::new(parked.clone())))));
    }
}
