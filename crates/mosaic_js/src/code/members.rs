//! Instances: the cells and functions of a component as its code sees them, and services, by sections 2 and 8 of the runtime's README.
//!
//! The function that makes an instance is generated between [`Gen::open`] and [`Gen::close`]. In between, [`Gen::declare_cell`] introduces
//! cells, and functions that something uses are declared by [`Gen::declare_functions`]. Components with views are made in the same way.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::{BitSet, Idx, Span, Symbol};
use mosaic_ir::outside::FromOutside;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, CompKind, Component, ContextId, Expr, ExprKind, FuncBody,
    FuncId, LoadText, Program, ServiceId, Ty, TyId,
};

use super::calls::{cells_of, own_bits};
use super::expr::Held;
use super::view::plan::is_view;
use super::view::{Size, take_bit};
use super::{Body, Gen, Want};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var};

/// The cells that code can see. Copies are the same cells.
#[derive(Clone, Default)]
pub struct Cells(Option<Rc<Scope>>);

struct Scope {
    comp: CompId,
    owner: js::Expr,
    cells: RefCell<Vec<Entry>>,
    funcs: RefCell<HashMap<FuncId, Var>>,
    /// Functions that something uses and that aren't declared yet.
    waiting: RefCell<Vec<FuncId>>,
    /// The functions that whoever uses the component listens to its events with.
    events: RefCell<Vec<js::Expr>>,
    /// What whoever uses the component does with each element that becomes its root.
    dress: Cell<Option<Var>>,
    /// Views as values that aren't in a view themselves, which are generated when all cells are known.
    blocks: RefCell<Vec<(Var, mosaic_ir::BlockId)>>,
    /// Defaults of properties that have such views in them.
    late: RefCell<Vec<Stmt>>,
    /// The size of the instance, if anything asks for it.
    size: Cell<Option<Size>>,
    /// `watch`es that wait for the size.
    watches: RefCell<Vec<Var>>,
    /// The bits that say that the theme is another one.
    theme_bits: Cell<u32>,
    /// What follows the theme, and whether something needs it.
    theme: Cell<Option<Var>>,
    asks_theme: Cell<bool>,
    /// Services that the instance has asked for already.
    services: RefCell<HashMap<ServiceId, Var>>,
    /// The bits that stand for them.
    followed: RefCell<HashMap<ServiceId, u32>>,
}

#[derive(Clone)]
struct Entry {
    ty: TyId,
    /// How it is read.
    read: js::Expr,
    /// How code reads it that runs at any time, if that is something else, and where to note that it does.
    later: Option<(js::Expr, Rc<Cell<bool>>)>,
    /// How the instance is told that it has changed. 0 if nobody wants to know.
    bits: u32,
}

impl Cells {
    /// The component whose cells these are.
    pub fn comp(&self) -> Option<CompId> {
        self.0.as_ref().map(|scope| scope.comp)
    }

    fn scope(&self) -> &Scope {
        self.0
            .as_deref()
            .expect("only the code of an instance uses its cells")
    }

    /// The variable of a function that has been asked for.
    fn func(&self, id: FuncId) -> Option<Var> {
        self.0.as_ref()?.funcs.borrow().get(&id).copied()
    }

    /// An expression for the value of a cell.
    pub fn read(&self, id: CellId) -> js::Expr {
        self.scope().cells.borrow()[id.index()].read.clone()
    }

    /// The same for code that runs at any time, if `is_later`.
    pub(super) fn read_at(&self, id: CellId, is_later: bool) -> js::Expr {
        if is_later && let Some((read, is_used)) = &self.scope().cells.borrow()[id.index()].later {
            is_used.set(true);
            return read.clone();
        }
        self.read(id)
    }

    /// Says how code reads a cell that runs at any time.
    pub(super) fn bind_later(&self, id: CellId, read: js::Expr, is_used: Rc<Cell<bool>>) {
        self.scope().cells.borrow_mut()[id.index()].later = Some((read, is_used));
    }

    /// The function that somebody listens to an event of the component with.
    pub(super) fn event(&self, event: u32) -> js::Expr {
        self.scope().events.borrow()[event as usize].clone()
    }

    pub(super) fn add_event(&self, f: js::Expr) {
        self.scope().events.borrow_mut().push(f);
    }

    pub(super) fn dress(&self) -> Option<Var> {
        self.0.as_ref()?.dress.get()
    }

    pub(super) fn set_dress(&self, var: Var) {
        self.scope().dress.set(Some(var));
    }

    /// Notes a block that has to be generated with the views.
    pub(super) fn wait_for(&self, var: Var, block: mosaic_ir::BlockId) {
        self.scope().blocks.borrow_mut().push((var, block));
    }

    pub(super) fn waiting_blocks(&self) -> Vec<(Var, mosaic_ir::BlockId)> {
        std::mem::take(&mut self.scope().blocks.borrow_mut())
    }

    pub(super) fn set_size(&self, size: Size) {
        self.scope().size.set(Some(size));
    }

    pub(super) fn size(&self) -> Option<Size> {
        self.0.as_ref()?.size.get()
    }

    /// Notes a `watch` that takes the first size as the value to compare with.
    pub(super) fn add_watch(&self, var: Var) {
        self.scope().watches.borrow_mut().push(var);
    }

    pub(super) fn watches(&self) -> Vec<Var> {
        self.scope().watches.borrow().clone()
    }

    /// `var` follows the theme, and `bits` stand for it.
    pub(super) fn set_theme(&self, var: Var, bits: u32) {
        self.scope().theme.set(Some(var));
        self.scope().theme_bits.set(bits);
    }

    /// Notes that something depends on the theme.
    pub(super) fn ask_theme(&self) {
        if let Some(scope) = &self.0 {
            scope.asks_theme.set(true);
        }
    }

    /// The variable that follows the theme, and whether anybody wants to know.
    pub(super) fn theme(&self) -> Option<(Var, bool)> {
        let scope = self.scope();
        Some((scope.theme.get()?, scope.asks_theme.get()))
    }

    pub(super) fn add_late(&self, stmt: Stmt) {
        self.scope().late.borrow_mut().push(stmt);
    }

    pub(super) fn late(&self) -> Vec<Stmt> {
        std::mem::take(&mut self.scope().late.borrow_mut())
    }

    /// 0 if the theme can't change, or nobody wants to know.
    pub(super) fn theme_bits(&self) -> u32 {
        self.0.as_ref().map_or(0, |scope| scope.theme_bits.get())
    }

    /// Says how a cell is read from now on.
    pub fn bind(&self, id: CellId, read: js::Expr) {
        self.scope().cells.borrow_mut()[id.index()].read = read;
    }

    /// Says which bits stand for a cell.
    pub fn set_bits(&self, id: CellId, bits: u32) {
        self.scope().cells.borrow_mut()[id.index()].bits = bits;
    }

    pub(super) fn ty(&self, id: CellId) -> TyId {
        self.scope().cells.borrow()[id.index()].ty
    }

    /// The instance, and what stands for a cell in it, if somebody wants to know about its changes.
    pub(super) fn bits(&self, id: CellId) -> Option<(js::Expr, u32)> {
        let scope = self.scope();
        let bits = scope.cells.borrow()[id.index()].bits;
        (bits != 0).then(|| (scope.owner.clone(), bits))
    }
}

/// What is used of services and instances from outside.
pub(super) struct Facts {
    /// Functions of services that are called through the scope.
    called: HashSet<(ServiceId, u32)>,
    /// Cells of services that are read through the scope.
    read: HashSet<(ServiceId, u32)>,
    /// Functions and cells of instances that code holds in its hands.
    held_funcs: HashSet<FuncId>,
    held_cells: HashSet<(CompId, CellId)>,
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
                    self.1.called.extend(FromOutside::Push.find(self.0));
                }
                self.code(&attr.value);
            }
            fn expr(&mut self, e: &Expr) {
                match &e.kind {
                    ExprKind::CallService(service, i, _) => {
                        self.1.called.insert((*service, *i));
                    }
                    ExprKind::ServiceCell(service, i) => {
                        self.1.read.insert((*service, *i));
                    }
                    ExprKind::Call(id, _, args) if is_member_call(self.0, *id, args) => {
                        self.1.held_funcs.insert(*id);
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
            held_funcs: HashSet::new(),
            held_cells: HashSet::new(),
        };
        let mut search = Search(program, facts);
        walk::walk_program(&mut search, program);
        search.1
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
                let (stmts, value) = match self.history_of(comp) == Some(id) {
                    true => (Vec::new(), self.call("visited", Vec::new(), cell.span)),
                    false => self.apart(|g| g.code(Some(comp), code, Want::Keep)),
                };
                self.declare_functions();
                self.out.extend(stmts);
                let var = self.changing_var(name);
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
                args.extend(same);
                let load = self.call("load", args, cell.span);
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
            CellKind::Prop
            | CellKind::Item
            | CellKind::Bound
            | CellKind::Let(_)
            | CellKind::SlotParam
            | CellKind::SelfWidth
            | CellKind::SelfHeight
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
        let context = &self.program.contexts[id];
        let name = self.context_name(id);
        let found = js::Expr::Member(Box::new(owner.member("_scope")), name, false);
        let default = self.outside(|g| g.code(None, &context.default, Want::Keep));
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
        // Functions and views never count as changed.
        let is_compared = |id: &CellId| {
            let ty = self.program.comps[comp].cells[*id].ty;
            !matches!(self.types.get(ty), Ty::Func { .. }) && !is_view(self.program, ty)
        };
        let inputs: Vec<CellId> = text.inputs.iter().copied().filter(is_compared).collect();
        let (mut values, same) = self.inputs(&inputs);
        if let Some(size) = self.body.cells.size()
            && call.needs_size
        {
            values = js::Expr::cond(size.known.into(), values, self.of_runtime("unknown"));
        }
        (func, js::Func::giving(Vec::new(), values).into(), same)
    }

    /// The values of cells for a `watch` or `load`: one, or a list, and a function that compares them where `===` doesn't do.
    pub(super) fn inputs(&mut self, cells: &[CellId]) -> (js::Expr, Option<js::Expr>) {
        let mut values = Vec::with_capacity(cells.len());
        for id in cells {
            let (value, ty) = (self.body.cells.read(*id), self.body.cells.ty(*id));
            values.push((self.own(value, ty, Held::Read, Want::Keep), ty));
        }
        if values.len() == 1 {
            let (value, ty) = values.pop().expect("one");
            return (value, self.same(ty));
        }
        let [a, b] = [self.var("a"), self.var("b")];
        let mut tests = Vec::new();
        for (i, (_, ty)) in values.iter().enumerate() {
            let [x, y] = [a, b].map(|x| js::Expr::from(x).index(js::Expr::int(i as i64)));
            tests.push(Some(match self.same(*ty) {
                Some(same) => js::Expr::call(same, vec![x, y], Span::default()),
                None => js::Expr::binary(Binary::Eq, x, y),
            }));
        }
        let test = super::pattern::all(tests).unwrap_or(js::Expr::Bool(true));
        let same = js::Func::giving(vec![a, b], test).into();
        let values = values.into_iter().map(|(value, _)| value).collect();
        (js::Expr::Array(values), Some(same))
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
                (read.iter().map(CellId::new)).fold(self.bits_of_calls(code), |bits, id| {
                    bits | self.sources(comp, id, seen)
                })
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
        let defers = is_mount && has_defer(body);
        let mut waits = false;
        mosaic_ir::visit::each_expr(body, &mut |e| waits |= matches!(e.kind, ExprKind::Await(_)));
        self.parks = defers;
        let mut made = self.function(id, &[], Some(owner.clone()));
        if !waits && !defers {
            made.kind = js::tree::FuncKind::Arrow;
            return made.into();
        }
        if defers {
            park(&mut made.body, &self.of_runtime("parked"));
        }
        let steps = js::Expr::call(made.into(), Vec::new(), Span::default());
        let start = self.call("start", vec![owner, steps], func.span);
        js::Func::giving(Vec::new(), start).into()
    }

    // Services

    /// The function that makes a service: `(up, …properties) => instance`.
    pub(super) fn service_maker(&mut self, comp: CompId) -> Var {
        if let Some(var) = self.makers.get(&comp) {
            return *var;
        }
        let var = self.var(self.program.comps[comp].name.as_str());
        self.makers.insert(comp, var);
        self.todo.push_back(super::Todo::Service(comp));
        var
    }

    pub(super) fn service(&mut self, comp: CompId) -> js::Func {
        let program = self.program;
        let of = &program.comps[comp];
        assert!(matches!(of.kind, CompKind::Service), "only services");
        // What is used from outside.
        let (mut funcs, mut cells) = (Vec::new(), Vec::new());
        let mut is_followed = false;
        if let Some(of) = &of.implements {
            let service = of.service;
            is_followed = self.services.is_followed(service);
            let called = |i| self.members.called.contains(&(service, i));
            let read = |i| self.members.read.contains(&(service, i));
            funcs.extend(
                (0..)
                    .zip(&of.methods)
                    .filter(|(i, _)| called(*i))
                    .map(|(_, id)| *id),
            );
            cells.extend(
                (0..)
                    .zip(&of.cells)
                    .filter(|(i, _)| read(*i))
                    .map(|(_, id)| *id),
            );
        }
        for (id, func) in program.funcs.iter_enumerated() {
            let is_own = func.owner.is_some_and(|(owner, _)| owner == comp);
            if is_own && self.members.held_funcs.contains(&id) && !funcs.contains(&id) {
                funcs.push(id);
            }
        }
        for id in of.cells.indices() {
            if self.members.held_cells.contains(&(comp, id)) && !cells.contains(&id) {
                cells.push(id);
            }
        }
        self.instance(comp, &funcs, &cells, is_followed)
    }

    /// A function `(up, …properties) => instance` for a component without its views and the cells that views have. `funcs` and `cells` are what others
    /// use of it, as `o.$name(…)`.
    /// `is_followed` if somebody wants to know about its changes.
    pub fn instance(
        &mut self,
        comp: CompId,
        funcs: &[FuncId],
        cells: &[CellId],
        is_followed: bool,
    ) -> js::Func {
        let program = self.program;
        let of = &program.comps[comp];
        let up = self.var("up");
        let o = self.var("o");
        let outer = self.open(comp, o);
        let made = self.call("child", vec![up.into()], Span::default());
        self.out.push(Stmt::constant(o, made));
        let mut own = of.cells.iter().filter(|cell| cell.block.is_none());
        // Changes matter where somebody follows them, and for what the instance computes itself.
        let notices = is_followed
            || !of.watches.is_empty()
            || self.history_of(comp).is_some()
            || own.any(|cell| match &cell.kind {
                CellKind::Async { .. } => true,
                CellKind::Computed(code) => !is_cheap(&code.expr, 12),
                _ => false,
            });
        let mut next_bit = 1;
        if notices {
            for (id, bits) in of.cells.indices().zip(own_bits(of)) {
                self.body.cells.set_bits(id, bits);
                if bits >= next_bit {
                    next_bit = bits;
                    take_bit(&mut next_bit);
                }
            }
        }
        let mut params = vec![up];
        for prop in &of.props {
            let cell = &of.cells[prop.cell];
            let var = self.changing_var(cell.name.as_str());
            params.push(var);
            self.body.cells.bind(prop.cell, var.into());
            if let Some(default) = &prop.default
                && reads_cells(default)
            {
                let (mut stmts, value) = self.apart(|g| g.code(Some(comp), default, Want::Keep));
                stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
                let is_missing = js::Expr::binary(Binary::Eq, var.into(), js::Expr::Null);
                self.out
                    .push(Stmt::new(Js::If(is_missing, stmts, Vec::new())));
            }
        }
        if notices {
            self.follow_services(comp, &mut next_bit);
        } else {
            for service in &of.consumes {
                if self.services.is_noticed(*service) {
                    self.follow_service(comp, *service, 0, 0);
                }
            }
        }
        self.declare_cells(comp);
        if (of.cells.iter()).any(|cell| matches!(cell.kind, CellKind::Async { .. })) {
            let start = self.call("startLoads", vec![o.into()], Span::default());
            self.out.push(Stmt::expr(start));
        }
        let expose = |g: &mut Self, name: &str, value: js::Expr| {
            let member = js::Expr::from(o).named(Name::field(name));
            let set = js::Expr::assign(member, value);
            g.out.push(Stmt::expr(set));
        };
        for id in cells {
            let read = js::Func::giving(Vec::new(), self.body.cells.read(*id));
            expose(self, of.cells[*id].name.as_str(), read.into());
        }
        for id in funcs {
            let var = self.member_func(*id).expect("a function of the instance");
            self.declare_functions();
            let name = super::short_name(program.funcs[*id].name.as_str());
            expose(self, name, var.into());
        }
        self.declare_effects(comp);
        self.hear_of_journeys(comp);
        self.follow_history(comp);
        self.declare_functions();
        self.out.push(Stmt::new(Js::Return(Some(o.into()))));
        let stmts = self.close(outer);
        js::Func::arrow(params, stmts)
    }

    /// Lets the service that knows the time zone hear when it is another one. What else is called from outside, `router.push`, links call themselves.
    fn hear_of_journeys(&mut self, comp: CompId) {
        let program = self.program;
        let Some((service, method)) = FromOutside::Travelled.find(program) else {
            return;
        };
        let of = program.comps[comp].implements.as_ref();
        let Some(of) = of.filter(|of| of.service == service) else {
            return;
        };
        let func = self.member_func(of.methods[method as usize]);
        let func = func.expect("a function of the instance").into();
        self.declare_functions();
        let hear = self.call("followClocks", vec![func], Span::default());
        self.out.push(Stmt::expr(hear));
    }

    /// The places that were visited, if this is the router of a page. The browser has the same list, and the first place is that of the page.
    /// A router that the program has written itself only hears of links.
    fn history_of(&self, comp: CompId) -> Option<CellId> {
        let program = self.program;
        let (service, _) = FromOutside::Push.find(program)?;
        if self.options.entry != crate::Entry::App || self.defaults[service] != Some(comp) {
            return None;
        }
        let mut cells = program.comps[comp].cells.iter_enumerated();
        let is_it = |cell: &mosaic_ir::Cell| {
            matches!(cell.kind, CellKind::State(_)) && cell.name.as_str() == "history"
        };
        cells.find(|(_, cell)| is_it(cell)).map(|(id, _)| id)
    }

    fn follow_history(&mut self, comp: CompId) {
        let Some(cell) = self.history_of(comp) else {
            return;
        };
        let cells = self.cells();
        let list = cells.read(cell);
        let (owner, bits) = cells.bits(cell).expect("it is followed");
        let read = js::Func::giving(Vec::new(), list.clone());
        let new = self.var("list");
        let mark = vec![owner.clone(), js::Expr::int(bits.into())];
        let mark = self.call("mark", mark, Span::default());
        let write = vec![
            Stmt::expr(js::Expr::assign(list, new.into())),
            Stmt::expr(mark),
        ];
        let write = js::Func::arrow(vec![new], write);
        let args = vec![owner, read.into(), write.into()];
        let follow = self.call("followHistory", args, Span::default());
        self.out.push(Stmt::expr(follow));
    }

    /// A function that makes a service without giving it any properties: `up => instance`.
    pub fn default_maker(&mut self, comp: CompId) -> js::Expr {
        let maker = self.service_maker(comp);
        if self.program.comps[comp].props.is_empty() {
            return maker.into();
        }
        if let Some(var) = self.default_makers.get(&comp) {
            return (*var).into();
        }
        let var = self.var(self.program.comps[comp].name.as_str());
        self.default_makers.insert(comp, var);
        let up = self.var("up");
        let make = self.outside(|g| {
            let mut args = vec![up.into()];
            args.extend(g.properties(comp, &mut Vec::new()));
            let mut stmts = std::mem::take(&mut g.out);
            let made = js::Expr::call(maker.into(), args, g.at);
            stmts.push(Stmt::new(Js::Return(Some(made))));
            js::Func::arrow(vec![up], stmts)
        });
        self.constant_item(var, make.into());
        var.into()
    }

    /// The implementation of a service in the scope of the code.
    pub(super) fn service_of(&mut self, id: ServiceId) -> js::Expr {
        if let Some(scope) = &self.body.cells.0
            && let Some(var) = scope.services.borrow().get(&id)
        {
            return (*var).into();
        }
        let owner = self.owner();
        let mut args = vec![owner, js::Expr::Str(self.service_name(id).text)];
        if let Some(default) = self.defaults[id] {
            args.push(self.default_maker(default));
        }
        self.call("service", args, self.at)
    }

    /// Calls a function of the service in scope. An async one gives its steps.
    pub(super) fn call_service(
        &mut self,
        id: ServiceId,
        method: u32,
        args: &'p [Expr],
    ) -> js::Expr {
        let service = &self.program.services[id];
        if self.tasks.is_direct(id) {
            let default = self.defaults[id].expect("those have one");
            let of = self.program.comps[default].implements.as_ref();
            let func = of.expect("it implements the service").methods[method as usize];
            let parts = self.arguments(func, args);
            let values = self.values(&parts);
            return self.call_with(func, values, self.program.funcs[func].ret, self.at);
        }
        let parts: Vec<_> = args.iter().map(|arg| (arg, Want::Keep)).collect();
        let values = self.values(&parts);
        let instance = self.service_of(id);
        let name = super::short_name(
            self.program.funcs[service.methods[method as usize]]
                .name
                .as_str(),
        );
        js::Expr::call(instance.named(Name::field(name)), values, self.at)
    }

    /// Reads a cell of the service in scope.
    pub(super) fn service_cell(&mut self, id: ServiceId, cell: u32) -> js::Expr {
        let name = self.program.services[id].cells[cell as usize].0;
        let instance = self.service_of(id);
        js::Expr::call(
            instance.named(Name::field(name.as_str())),
            Vec::new(),
            Span::default(),
        )
    }

    /// Reads a cell of an instance that code holds in its hands.
    pub(super) fn cell_of(&self, instance: js::Expr, comp: CompId, cell: u32) -> js::Expr {
        let name = self.program.comps[comp].cells[CellId(cell)].name;
        js::Expr::call(
            instance.named(Name::field(name.as_str())),
            Vec::new(),
            Span::default(),
        )
    }

    /// Calls a function of an instance that code holds in its hands.
    pub(super) fn call_member(
        &self,
        instance: js::Expr,
        id: FuncId,
        args: Vec<js::Expr>,
    ) -> js::Expr {
        let name = super::short_name(self.program.funcs[id].name.as_str());
        js::Expr::call(instance.named(Name::field(name)), args, self.at)
    }

    /// `FakePayments(limit: 3)`
    pub(super) fn make_service(&mut self, comp: CompId, given: &'p [(CellId, Expr)]) -> js::Expr {
        let parts: Vec<_> = given.iter().map(|(_, e)| (e, Want::Keep)).collect();
        let values = self.values(&parts);
        let mut values: Vec<_> = given.iter().map(|(cell, _)| *cell).zip(values).collect();
        self.instance_with(comp, &mut values)
    }

    /// The same with the values of some properties.
    pub(super) fn instance_with(
        &mut self,
        comp: CompId,
        given: &mut Vec<(CellId, js::Expr)>,
    ) -> js::Expr {
        let maker = self.service_maker(comp);
        let mut args = vec![self.owner()];
        args.extend(self.properties(comp, given));
        js::Expr::call(maker.into(), args, self.at)
    }

    /// The values of all properties, from those that are given or their defaults. `null` is one that the instance computes itself.
    fn properties(&mut self, comp: CompId, given: &mut Vec<(CellId, js::Expr)>) -> Vec<js::Expr> {
        let program = self.program;
        let mut values = Vec::with_capacity(program.comps[comp].props.len());
        for prop in &program.comps[comp].props {
            let at = given.iter().position(|(cell, _)| *cell == prop.cell);
            values.push(match (at, &prop.default) {
                (Some(i), _) => given.swap_remove(i).1,
                (None, Some(default)) if !reads_cells(default) => {
                    self.code(None, default, Want::Keep)
                }
                _ => js::Expr::Null,
            });
        }
        values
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

/// Lets a block wait at its end for the removal of the instance, which runs its `defer`s.
fn park(body: &mut Vec<Stmt>, parked: &js::Expr) {
    let wait = Stmt::expr(js::Expr::Yield(Some(Box::new(parked.clone()))));
    if let Some(Js::Try(block)) = body.last_mut().map(|last| &mut last.kind)
        && block.finally.is_some()
    {
        park(&mut block.body, parked);
    } else {
        body.push(wait);
    }
}
