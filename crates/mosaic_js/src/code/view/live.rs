//! Which views can show a picture that moves: that of a player, or what the camera sees. A `<img>` can't, so these are made of other elements, and all others stay
//! as they are.
//!
//! What a picture goes through is followed in steps, as a whole: if code gets hold of such a picture, everything counts that it puts away and that has a picture in
//! it. That finds too many rather than too few.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::intrinsics::normalized;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, CompUse, Component, Expr, ExprKind, Func, FuncBody, FuncId,
    HandlerEvent, Node, Pattern, PatternVar, PlaceRoot, Program, Provided, ServiceId, Stmt,
    StmtKind, Ty, TyId, View,
};

use super::plan::address;

/// Where such pictures come from.
pub(in crate::code) const SOURCES: [&str; 2] = ["camera.sight", "tape.picture"];

/// Whether a function gives a picture that moves by itself.
pub(in crate::code) fn is_source(func: &Func) -> bool {
    matches!(&func.body, FuncBody::Intrinsic(name) if SOURCES.contains(&normalized(name.as_str()).as_str()))
}

/// The nodes of a program that can show one, by their [`address`].
pub(super) fn found(program: &Program) -> HashSet<usize> {
    let sources = program.funcs.iter_enumerated();
    let funcs: HashSet<FuncId> = (sources.filter(|(_, func)| is_source(func)))
        .map(|(id, _)| id)
        .collect();
    if funcs.is_empty() {
        return HashSet::new();
    }
    let mut holding = HashMap::new();
    for (ty, _) in program.types.iter() {
        holds(program, ty, &mut holding);
    }
    let mut look = Look {
        program,
        holding,
        funcs,
        given: HashSet::new(),
        cells: HashSet::new(),
        events: HashSet::new(),
        nodes: HashSet::new(),
        comp: None,
        is_hot: false,
        writes: false,
    };
    loop {
        let before = look.size();
        look.all();
        if look.size() == before {
            return look.nodes;
        }
    }
}

/// Whether a value of a type can have a picture in it.
fn holds(program: &Program, ty: TyId, known: &mut HashMap<TyId, bool>) -> bool {
    if let Some(known) = known.get(&ty) {
        return *known;
    }
    // One that has itself in it adds nothing.
    known.insert(ty, false);
    let inner: Vec<TyId> = match program.types.get(ty) {
        Ty::Opaque(id) => {
            let is_picture = program.opaques[*id].name.as_str() == "image";
            known.insert(ty, is_picture);
            return is_picture;
        }
        Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) | Ty::Task(ty) => vec![*ty],
        Ty::Func { ret, .. } => vec![*ret],
        Ty::Map(key, value) => vec![*key, *value],
        Ty::Tuple(parts) => parts.clone(),
        Ty::Struct(id, _) => (program.structs[*id].fields.iter())
            .map(|field| field.ty)
            .collect(),
        Ty::Enum(id, _) => {
            let cases = program.enums[*id].cases.iter();
            cases
                .flat_map(|case| case.payload.iter().map(|(_, ty)| *ty))
                .collect()
        }
        Ty::Refined(id) => vec![program.refined[*id].base],
        _ => Vec::new(),
    };
    let found = inner.into_iter().any(|ty| holds(program, ty, known));
    known.insert(ty, found);
    found
}

struct Look<'p> {
    program: &'p Program,
    holding: HashMap<TyId, bool>,
    /// Functions that give one.
    funcs: HashSet<FuncId>,
    /// Those that can get one.
    given: HashSet<FuncId>,
    cells: HashSet<(CompId, CellId)>,
    events: HashSet<(CompId, u32)>,
    nodes: HashSet<usize>,
    /// Whose cells the code names.
    comp: Option<CompId>,
    /// The code has one.
    is_hot: bool,
    /// Follows what it does with it.
    writes: bool,
}

impl Look<'_> {
    fn size(&self) -> usize {
        let (cells, events) = (self.cells.len(), self.events.len());
        self.funcs.len() + self.given.len() + cells + events + self.nodes.len()
    }

    fn holds(&self, ty: TyId) -> bool {
        self.holding.get(&ty).copied().unwrap_or(false)
    }

    fn all(&mut self) {
        let program = self.program;
        for (id, func) in program.funcs.iter_enumerated() {
            let FuncBody::Expr(body) = &func.body else {
                continue;
            };
            self.comp = func.owner.map(|(comp, _)| comp);
            if self.expression(body, self.given.contains(&id)) && self.holds(func.ret) {
                self.funcs.insert(id);
            }
        }
        for (id, comp) in program.comps.iter_enumerated() {
            self.comp = Some(id);
            for (cell, of) in comp.cells.iter_enumerated() {
                let is_hot = match &of.kind {
                    CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
                        self.code_has(code)
                    }
                    CellKind::Async { call, .. } => self.code_has(call),
                    CellKind::LastValue(cell) => self.cells.contains(&(id, *cell)),
                    CellKind::Service(service, n) => self.service_cell(*service, *n),
                    // Nobody follows these.
                    CellKind::Context(_) | CellKind::SlotParam => true,
                    _ => false,
                };
                self.put(id, cell, is_hot);
            }
            for prop in &comp.props {
                let is_hot = (prop.default.as_ref()).is_some_and(|code| self.code_has(code));
                self.put(id, prop.cell, is_hot);
            }
            for block in &comp.blocks {
                block.views.iter().for_each(|view| self.in_view(view));
            }
            walk::walk_component(&mut Uses(self), comp);
        }
        // Windows, routes and what the app provides.
        self.comp = None;
        walk::walk_program(&mut Uses(self), program);
    }

    /// Whether code has one, and what it does with it then.
    fn expression(&mut self, e: &Expr, is_given: bool) -> bool {
        (self.is_hot, self.writes) = (is_given, false);
        self.expr(e);
        if self.is_hot {
            self.writes = true;
            self.expr(e);
        }
        self.is_hot
    }

    fn code_has(&mut self, code: &Code) -> bool {
        self.expression(&code.expr, false)
    }

    fn put(&mut self, comp: CompId, cell: CellId, is_hot: bool) {
        if is_hot && self.holds(self.program.comps[comp].cells[cell].ty) {
            self.cells.insert((comp, cell));
        }
    }

    fn service_cell(&self, service: ServiceId, n: u32) -> bool {
        let comps = self.program.comps.iter_enumerated();
        let mut made = comps.filter_map(|(id, comp)| Some((id, comp.implements.as_ref()?)));
        made.any(|(id, of)| {
            of.service == service && self.cells.contains(&(id, of.cells[n as usize]))
        })
    }

    fn methods(&self, service: ServiceId, n: u32) -> Vec<FuncId> {
        let made = (self.program.comps.iter()).filter_map(|comp| comp.implements.as_ref());
        made.filter(|of| of.service == service)
            .map(|of| of.methods[n as usize])
            .collect()
    }

    /// Names in a pattern stand for parts of a value that has one.
    fn bind(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Bind(PatternVar::Cell(cell)) => {
                if let Some(comp) = self.comp {
                    self.put(comp, *cell, true);
                }
            }
            Pattern::Variant(_, parts) | Pattern::Tuple(parts) | Pattern::Or(parts) => {
                parts.iter().for_each(|part| self.bind(part));
            }
            Pattern::Some(inner) => self.bind(inner),
            _ => {}
        }
    }

    fn in_view(&mut self, view: &View) {
        match view {
            View::For { iter, pattern, .. } => {
                if self.code_has(iter) {
                    self.bind(pattern);
                }
            }
            View::Match { value, arms, .. } => {
                if self.code_has(value) {
                    arms.iter().for_each(|arm| self.bind(&arm.pattern));
                }
            }
            View::Node(node) => node.children.iter().for_each(|view| self.in_view(view)),
            _ => {}
        }
    }

    fn props(&mut self, comp: CompId, props: &[(CellId, Code)]) {
        for (cell, code) in props {
            let is_hot = self.code_has(code);
            self.put(comp, *cell, is_hot);
        }
    }
}

/// Goes through all views, whatever they are in.
struct Uses<'a, 'p>(&'a mut Look<'p>);

impl Visitor for Uses<'_, '_> {
    fn comp_use(&mut self, usage: &CompUse) {
        self.0.props(usage.comp, &usage.props);
        for handler in &usage.handlers {
            if let HandlerEvent::Comp(event) = handler.event
                && self.0.events.contains(&(usage.comp, event))
            {
                self.0.given.insert(handler.func);
            }
        }
        walk::walk_comp_use(self, usage);
    }
    fn provided(&mut self, provided: &Provided) {
        self.0.props(provided.comp, &provided.props);
        walk::walk_provided(self, provided);
    }
    fn node(&mut self, block: mosaic_ir::BlockId, node: &Node) {
        if node.kind == NodeKind::Image {
            let rules = node.rules.iter().flat_map(|rule| &rule.attrs);
            let mut given = (node.attrs.iter().chain(rules)).filter(|a| a.prop == PropId::Source);
            if given.any(|attr| self.0.code_has(&attr.value)) {
                self.0.nodes.insert(address(node));
            }
        }
        walk::walk_node(self, block, node);
    }
    // Each is gone through with its cells.
    fn component(&mut self, _: &Component) {}
}

/// Looks for one in code, and with [`Look::writes`] for everything that it goes to.
impl Visitor for Look<'_> {
    fn cell(&mut self, id: &CellId) {
        let is_it = self.comp.is_some_and(|c| self.cells.contains(&(c, *id)));
        self.is_hot |= is_it;
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.is_hot |= self.funcs.contains(id);
    }
    fn stmt(&mut self, stmt: &Stmt) {
        if self.writes
            && let StmtKind::Assign(place, _) = &stmt.kind
        {
            self.assigned(place.root);
        }
        walk::walk_stmt(self, stmt);
    }
    fn expr(&mut self, e: &Expr) {
        let holds = |look: &Self, args: &[Expr]| args.iter().any(|arg| look.holds(arg.ty));
        match &e.kind {
            ExprKind::ServiceCell(service, n) => self.is_hot |= self.service_cell(*service, *n),
            ExprKind::CallService(service, n, args) => {
                for method in self.methods(*service, *n) {
                    self.is_hot |= self.funcs.contains(&method);
                    if self.writes && holds(self, args) {
                        self.given.insert(method);
                    }
                }
            }
            ExprKind::Call(func, _, args)
            | ExprKind::Closure(func, args)
            | ExprKind::Background(func, args)
                if self.writes && holds(self, args) =>
            {
                self.given.insert(*func);
            }
            ExprKind::CallMut(func, _, place, args) if self.writes && holds(self, args) => {
                self.given.insert(*func);
                self.assigned(place.root);
            }
            ExprKind::Emit(event, args) if self.writes && holds(self, args) => {
                if let Some(comp) = self.comp {
                    self.events.insert((comp, *event));
                }
            }
            _ => {}
        }
        walk::walk_expr(self, e);
    }
}

impl Look<'_> {
    fn assigned(&mut self, root: PlaceRoot) {
        if let (PlaceRoot::Cell(cell), Some(comp)) = (root, self.comp) {
            self.put(comp, cell, true);
        }
    }
}
