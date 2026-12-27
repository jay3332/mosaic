//! Effects and dependencies: what functions and codes read, write and use, directly or through anything they call.
//!
//! [`compute`] fills [`Func::reads`], [`Func::writes`], [`Func::needs`], [`Func::is_pure`] and every [`Code::deps`]. [`analyze`] gives
//! the same facts, and a few more, without changing the program.
//!
//! # Rules
//!
//! - Reading a `computed` or `let` cell reads the cell and everything its code reads. Other cells stand for themselves: an
//!   `async computed` cell changes when its result does, not when its inputs do.
//! - Making a closure counts as calling it, because whoever receives it may. In turn, calling a function value adds nothing, except when the
//!   function comes out of a cell and returns nothing: such a function can only be there for its effects. A function value with a
//!   result is taken to be pure where only pure code is allowed; the checker makes sure of that where the value is made.
//! - Only for [`Summary::acts`], making a function that returns nothing or is async doesn't count, and calling one always does.
//! - Handlers in views, and the views of a [`ExprKind::ViewBlock`], run on their own and count for nothing.
//! - A call of a service function reads the service's cells that its implementations read ([`Summary::service_reads`]), has effects when any
//!   implementation has, and needs the service, but not what the implementations need. A trait function stands for all its
//!   implementations.
//! - Foreign, intrinsic and interface functions keep the `needs` they declare; foreign ones also keep `is_pure`.
//! - Code that calls a function which a cell may have kept also reads the fact for that: see [`crate::answers`].

use std::collections::BTreeSet;

use mosaic_base::{BitSet, IndexVec};

use crate::{
    CellId, CellKind, Code, CompId, Component, Expr, ExprKind, Func, FuncBody, FuncId, Place,
    PlaceRoot, Program, ServiceId, StmtKind, Ty, TyId, TypeTable,
    answers::{self, Answers},
    intrinsics,
    visit::{Visitor, VisitorMut, read, write},
};

/// What running some code can do, directly or through anything it calls.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Summary {
    /// Cells of the component it reads.
    pub reads: BitSet,
    /// Cells of the component it may change.
    pub writes: BitSet,
    /// Services it uses.
    pub needs: BTreeSet<ServiceId>,
    /// Cells of services it reads, as positions in [`crate::Service::cells`]. Where the component has a [`CellKind::Service`] cell for one, that
    /// cell is in [`Self::reads`] too. A component whose views call a service function should have cells for these, or the views won't update.
    pub service_reads: BTreeSet<(ServiceId, u32)>,
    /// Has effects other than writing cells and printing: tells the parent, waits, starts a task, or calls something with effects.
    pub impure: bool,
    /// Writes to the console, which is allowed anywhere but must happen.
    pub prints: bool,
    /// Has an effect other than printing while it runs. Unlike [`Self::impure`] and [`Self::writes`], this leaves out what functions
    /// do that it only makes: `() => close()` as a value does nothing before someone calls it. Where only pure code can be, this is false.
    pub acts: bool,
}

impl Summary {
    /// Same result for the same arguments and cells, and nothing else happens.
    pub fn is_pure(&self) -> bool {
        !self.impure && !self.prints && self.writes.is_empty()
    }

    fn add(&mut self, other: &Self) {
        self.reads.union_with(&other.reads);
        self.writes.union_with(&other.writes);
        self.needs.extend(&other.needs);
        self.service_reads.extend(&other.service_reads);
        self.impure |= other.impure;
        self.prints |= other.prints;
        self.acts |= other.acts;
    }

    /// Adds what calling into another instance does as seen from here.
    fn add_foreign(&mut self, other: &Self) {
        self.impure |= other.impure || !other.writes.is_empty();
        self.prints |= other.prints;
        self.acts |= other.acts;
    }
}

/// The effects of every function and every `computed` and `let` cell of a program.
pub struct Effects {
    /// Functions, then the cells of each component. Cells of other kinds have empty summaries.
    nodes: Vec<Summary>,
    /// Where the cells of each component start among the nodes.
    cells: IndexVec<CompId, usize>,
    /// Only if a component has the fact.
    answers: Option<Answers>,
}

impl Effects {
    /// What calling a function does.
    pub fn func(&self, id: FuncId) -> &Summary {
        &self.nodes[id.0 as usize]
    }

    /// What evaluating a `computed` or `let` cell does. Nothing for other cells.
    pub(crate) fn cell(&self, comp: CompId, cell: CellId) -> &Summary {
        &self.nodes[self.cells[comp] + cell.0 as usize]
    }

    /// What is known about functions that cells keep, if code of the program depends on it.
    pub const fn answers(&self) -> Option<&Answers> {
        self.answers.as_ref()
    }

    /// What evaluating a code of `comp` does. Its dependencies are [`Summary::reads`].
    pub fn code(&self, program: &Program, comp: Option<CompId>, code: &Code) -> Summary {
        self.expr(program, comp, &code.expr)
    }

    /// What evaluating an expression in an instance of `comp` does.
    pub fn expr(&self, program: &Program, comp: Option<CompId>, expr: &Expr) -> Summary {
        let mut scan = Scan::new(program, comp, &self.cells);
        scan.expr(expr);
        let mut summary = scan.direct;
        for edge in &scan.edges {
            self.follow(program, &mut summary, *edge);
        }
        connect_service_cells(program, comp, &mut summary);
        if let (Some(answers), Some(comp)) = (&self.answers, comp) {
            let follows = answers.follows(program, comp, expr);
            read_fact(&program.comps[comp], &mut summary, follows);
        }
        summary
    }

    fn follow(&self, program: &Program, summary: &mut Summary, edge: Edge) {
        match edge {
            Edge::Same(node) => summary.add(&self.nodes[node]),
            Edge::Makes(node) => {
                let acts = summary.acts;
                summary.add(&self.nodes[node]);
                summary.acts = acts;
            }
            Edge::Foreign(node) => summary.add_foreign(&self.nodes[node]),
            Edge::Service(node) => {
                let called = &self.nodes[node];
                summary.add_foreign(called);
                summary.service_reads.extend(&called.service_reads);
            }
            Edge::Implementation(comp, node) => {
                let called = &self.nodes[node];
                summary.add_foreign(called);
                if let Some(implements) = &program.comps[comp].implements {
                    for (i, cell) in implements.cells.iter().enumerate() {
                        if called.reads.contains(cell.0 as usize) {
                            summary.service_reads.insert((implements.service, i as u32));
                        }
                    }
                }
            }
        }
    }
}

/// Fills in effects and dependencies everywhere in the program.
pub fn compute(program: &mut Program) {
    let effects = analyze(program);
    // Dependencies are collected in the order of the walk and filled in by an identical walk.
    let mut collect = Collect {
        effects: &effects,
        program,
        comp: None,
        next_comp: 0,
        deps: Vec::new(),
    };
    read::walk_program(&mut collect, program);
    let deps = collect.deps;
    write::walk_program(&mut Fill(deps.into_iter()), program);
    for (func, summary) in program.funcs.iter_mut().zip(effects.nodes) {
        func.is_pure = summary.is_pure();
        func.needs = summary.needs.into_iter().collect();
        func.reads = summary.reads;
        func.writes = summary.writes;
    }
}

/// The dependencies that every code of the program should have, in the order in which a [`Visitor`] sees the end of each code.
pub fn dependencies(program: &Program, effects: &Effects) -> Vec<BitSet> {
    let mut collect = Collect {
        effects,
        program,
        comp: None,
        next_comp: 0,
        deps: Vec::new(),
    };
    read::walk_program(&mut collect, program);
    collect.deps
}

struct Collect<'a> {
    effects: &'a Effects,
    program: &'a Program,
    comp: Option<CompId>,
    next_comp: u32,
    deps: Vec<BitSet>,
}

impl Visitor for Collect<'_> {
    fn component(&mut self, comp: &Component) {
        self.comp = Some(CompId(self.next_comp));
        self.next_comp += 1;
        read::walk_component(self, comp);
        self.comp = None;
    }
    fn func(&mut self, func: &Func) {
        self.comp = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.comp = None;
    }
    fn code(&mut self, code: &Code) {
        read::walk_code(self, code);
        let summary = self.effects.code(self.program, self.comp, code);
        // Outside of an instance there are no cells to depend on.
        let deps = if self.comp.is_some() {
            summary.reads
        } else {
            BitSet::new()
        };
        self.deps.push(deps);
    }
}

struct Fill(std::vec::IntoIter<BitSet>);

impl VisitorMut for Fill {
    fn code(&mut self, code: &mut Code) {
        write::walk_code(self, code);
        code.deps = self.0.next().unwrap_or_default();
    }
}

/// Works out the effects of every function and computed cell.
pub fn analyze(program: &Program) -> Effects {
    let mut size = program.funcs.len();
    let mut cells = IndexVec::new();
    for comp in &program.comps {
        cells.push(size);
        size += comp.cells.len();
    }

    let mut nodes = vec![Summary::default(); size];
    let mut edges: Vec<Vec<Edge>> = vec![Vec::new(); size];
    let mut owners: Vec<Option<CompId>> = vec![None; size];
    for (id, func) in program.funcs.iter_enumerated() {
        let node = id.0 as usize;
        let owner = func.owner.map(|(comp, _)| comp);
        owners[node] = owner;
        let mut scan = Scan::new(program, owner, &cells);
        match &func.body {
            FuncBody::Expr(e) => scan.expr(e),
            FuncBody::Kernel(kernel) => scan.call(program.kernels[*kernel].reference),
            FuncBody::Extern(..) => {
                scan.direct.needs.extend(&func.needs);
                scan.direct.impure = !func.is_pure;
                scan.direct.acts = !func.is_pure;
            }
            FuncBody::Intrinsic(name) => {
                scan.direct.needs.extend(&func.needs);
                scan.direct.prints = *name == "print";
                scan.direct.impure = !scan.direct.prints && !intrinsics::info(name.as_str()).pure;
                scan.direct.acts = scan.direct.impure;
            }
            FuncBody::None => scan.direct.needs.extend(&func.needs),
        }
        nodes[node] = scan.direct;
        edges[node] = scan.edges;
    }
    for (comp, decl) in program.comps.iter_enumerated() {
        for (id, cell) in decl.cells.iter_enumerated() {
            if let CellKind::Computed(code) | CellKind::Let(code) = &cell.kind {
                let node = cells[comp] + id.0 as usize;
                owners[node] = Some(comp);
                let mut scan = Scan::new(program, Some(comp), &cells);
                scan.expr(&code.expr);
                nodes[node] = scan.direct;
                edges[node] = scan.edges;
            }
        }
    }

    // An interface function does what its implementations do. If nobody implements it, its head says whether they may have
    // effects: one that only gives a value has none.
    for service in &program.services {
        for method in &service.methods {
            let func = &program.funcs[*method];
            let may_act = func.ret == TypeTable::VOID || func.is_async || !func.needs.is_empty();
            nodes[method.0 as usize].impure = may_act;
            nodes[method.0 as usize].acts = may_act;
        }
    }
    for (comp, decl) in program.comps.iter_enumerated() {
        let Some(implements) = &decl.implements else {
            continue;
        };
        let interface = &program.services[implements.service].methods;
        for (method, func) in interface.iter().zip(&implements.methods) {
            nodes[method.0 as usize].impure = false;
            nodes[method.0 as usize].acts = false;
            edges[method.0 as usize].push(Edge::Implementation(comp, func.0 as usize));
        }
    }
    for implementation in &program.impls {
        let interface = &program.traits[implementation.of].methods;
        for (method, func) in interface.iter().zip(&implementation.methods) {
            if method != func {
                edges[method.0 as usize].push(Edge::Same(func.0 as usize));
            }
        }
    }

    let mut effects = Effects {
        nodes,
        cells,
        answers: Answers::in_program(program),
    };
    for group in components(&edges, |edge| edge.target()) {
        // Within a cycle, effects flow around until nothing changes.
        loop {
            let mut changed = false;
            for node in &group {
                let mut summary = effects.nodes[*node].clone();
                for edge in &edges[*node] {
                    effects.follow(program, &mut summary, *edge);
                }
                connect_service_cells(program, owners[*node], &mut summary);
                if summary != effects.nodes[*node] {
                    effects.nodes[*node] = summary;
                    changed = true;
                }
            }
            if group.len() == 1 || !changed {
                break;
            }
        }
    }
    if let Some(answers) = &effects.answers {
        for (id, func) in program.funcs.iter_enumerated() {
            if let Some((comp, _)) = func.owner {
                let summary = &mut effects.nodes[id.0 as usize];
                read_fact(&program.comps[comp], summary, answers.follows_call(id));
            }
        }
    }
    effects
}

/// Settles whether the fact for functions that cells keep is among what some code reads. Code that only makes a function doesn't read it.
fn read_fact(comp: &Component, summary: &mut Summary, follows: bool) {
    if let Some(fact) = answers::fact_of(comp) {
        if follows {
            summary.reads.insert(fact.0 as usize);
        } else {
            summary.reads.remove(fact.0 as usize);
        }
    }
}

/// Adds the cells through which a component reads the service cells in `summary`.
fn connect_service_cells(program: &Program, comp: Option<CompId>, summary: &mut Summary) {
    let Some(comp) = comp else { return };
    if summary.service_reads.is_empty() {
        return;
    }
    for (id, cell) in program.comps[comp].cells.iter_enumerated() {
        if let CellKind::Service(service, index) = &cell.kind
            && summary.service_reads.contains(&(*service, *index))
        {
            summary.reads.insert(id.0 as usize);
        }
    }
}

/// How the effects of one piece of code become those of another.
#[derive(Clone, Copy)]
enum Edge {
    /// Runs in the same instance.
    Same(usize),
    /// Makes a function that may have effects, for someone to call.
    Makes(usize),
    /// Runs in another instance.
    Foreign(usize),
    /// Calls an interface function of a service.
    Service(usize),
    /// Is an interface function that this function of this component implements.
    Implementation(CompId, usize),
}

impl Edge {
    const fn target(self) -> usize {
        match self {
            Self::Same(n)
            | Self::Makes(n)
            | Self::Foreign(n)
            | Self::Service(n)
            | Self::Implementation(_, n) => n,
        }
    }
}

/// Collects what an expression does itself, and what it calls.
struct Scan<'a> {
    program: &'a Program,
    comp: Option<CompId>,
    /// Node of the component's first cell.
    first_cell: usize,
    direct: Summary,
    edges: Vec<Edge>,
}

impl<'a> Scan<'a> {
    fn new(program: &'a Program, comp: Option<CompId>, cells: &IndexVec<CompId, usize>) -> Self {
        Self {
            program,
            comp,
            first_cell: comp.map_or(0, |comp| cells[comp]),
            direct: Summary::default(),
            edges: Vec::new(),
        }
    }

    fn call(&mut self, func: FuncId) {
        let node = func.0 as usize;
        let edge = match self.program.funcs[func].owner {
            Some((comp, _)) if Some(comp) != self.comp => Edge::Foreign(node),
            _ => Edge::Same(node),
        };
        self.edges.push(edge);
    }

    fn read(&mut self, cell: CellId) {
        self.direct.reads.insert(cell.0 as usize);
        let Some(comp) = self.comp else { return };
        match self.program.comps[comp].cells.get(cell).map(|c| &c.kind) {
            Some(CellKind::Computed(_) | CellKind::Let(_)) => {
                self.edges
                    .push(Edge::Same(self.first_cell + cell.0 as usize));
            }
            Some(CellKind::Service(service, _)) => {
                self.direct.needs.insert(*service);
            }
            _ => {}
        }
    }

    fn act(&mut self) {
        self.direct.impure = true;
        self.direct.acts = true;
    }

    fn write(&mut self, place: &Place, also_reads: bool) {
        if let PlaceRoot::Cell(cell) = place.root {
            self.direct.writes.insert(cell.0 as usize);
            self.direct.acts = true;
            if also_reads || !place.path.is_empty() {
                self.read(cell);
            }
        }
    }

    /// Calling a value of this type can only be meant for its effects.
    fn acts(&self, ty: TyId) -> bool {
        acts(self.program, ty)
    }
}

/// Whether this is the type of an action: a function value that can have effects.
pub(crate) fn acts(program: &Program, ty: TyId) -> bool {
    match program.types.get(ty) {
        Ty::Func { is_async, ret, .. } => {
            *is_async || matches!(program.types.get(*ret), Ty::Void | Ty::Never)
        }
        _ => false,
    }
}

/// Whether values of this type are instances of a service implementation, whose fields are cells.
pub(crate) fn is_service(program: &Program, ty: TyId) -> bool {
    matches!(program.types.get(ty), Ty::Service(..))
}

/// Whether a function value is taken out of a cell.
fn from_cell(e: &Expr) -> bool {
    let mut found = false;
    crate::visit::each_expr(e, &mut |e| {
        found |= matches!(e.kind, ExprKind::Cell(_) | ExprKind::ServiceCell(..));
    });
    found
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(id) | ExprKind::Known(id) => self.read(*id),
            // A cell of another instance, which may be different the next time.
            ExprKind::Field(of, _) if is_service(self.program, of.ty) => {
                self.act();
            }
            // On a value of a service implementation: another instance, with cells of its own.
            ExprKind::Call(func, _, args)
                if args.len() > self.program.funcs[*func].params as usize =>
            {
                self.act();
            }
            ExprKind::Call(func, _, args) => {
                self.call(*func);
                // Not awaiting the call starts a task, and awaiting it waits.
                if self.program.funcs[*func].is_async {
                    self.act();
                }
                self.direct.impure |= args.iter().any(|a| self.acts(a.ty) && from_cell(a));
            }
            ExprKind::CallMut(func, _, place, args) => {
                self.call(*func);
                self.write(place, true);
                self.direct.impure |= args.iter().any(|a| self.acts(a.ty) && from_cell(a));
            }
            ExprKind::Closure(func, _) if self.acts(e.ty) => {
                self.edges.push(Edge::Makes(func.0 as usize));
            }
            ExprKind::Closure(func, _) => self.call(*func),
            // What the work does happens in another turn, but starting it isn't nothing.
            ExprKind::Background(func, _) => {
                self.call(*func);
                self.act();
            }
            ExprKind::CallValue(callee, _) => {
                let is_async = matches!(
                    self.program.types.get(callee.ty),
                    Ty::Func { is_async: true, .. }
                );
                self.direct.impure |= is_async || (self.acts(callee.ty) && from_cell(callee));
                self.direct.acts |= self.acts(callee.ty);
            }
            ExprKind::CallTrait { of, method, .. } => {
                if let Some(func) = self.program.traits[*of].methods.get(*method as usize) {
                    self.edges.push(Edge::Same(func.0 as usize));
                }
            }
            ExprKind::CallService(service, method, _) => {
                self.direct.needs.insert(*service);
                let methods = &self.program.services[*service].methods;
                if let Some(func) = methods.get(*method as usize) {
                    self.edges.push(Edge::Service(func.0 as usize));
                    if self.program.funcs[*func].is_async {
                        self.act();
                    }
                }
            }
            ExprKind::ServiceCell(service, index) => {
                self.direct.needs.insert(*service);
                self.direct.service_reads.insert((*service, *index));
            }
            ExprKind::CheckRefined(id, _) => self.call(self.program.refined[*id].condition),
            ExprKind::Reload(cell) => {
                self.direct.writes.insert(cell.0 as usize);
                self.direct.acts = true;
            }
            ExprKind::Emit(..) | ExprKind::Await(_) | ExprKind::Spawn(_) | ExprKind::Render(_) => {
                self.act()
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, s: &crate::Stmt) {
        match &s.kind {
            StmtKind::Assign(place, _) => self.write(place, false),
            StmtKind::AssignOp(_, place, _) => self.write(place, true),
            // A failed check is reported and the test goes on.
            StmtKind::Expect(_) => self.act(),
            _ => {}
        }
        read::walk_stmt(self, s);
    }
}

/// Strongly connected components of a graph, each after everything it leads to (Tarjan's algorithm, without recursion).
pub(crate) fn components<E>(edges: &[Vec<E>], target: impl Fn(&E) -> usize) -> Vec<Vec<usize>> {
    const UNSEEN: usize = usize::MAX;
    let mut number = vec![UNSEEN; edges.len()];
    let mut lowest = vec![0; edges.len()];
    let mut on_stack = vec![false; edges.len()];
    let mut stack = Vec::new();
    let mut count = 0;
    let mut out = Vec::new();
    // Nodes being visited, with the next edge to follow.
    let mut visiting: Vec<(usize, usize)> = Vec::new();
    for start in 0..edges.len() {
        if number[start] != UNSEEN {
            continue;
        }
        visiting.push((start, 0));
        while let Some((node, next)) = visiting.last_mut() {
            let node = *node;
            if *next == 0 {
                number[node] = count;
                lowest[node] = count;
                count += 1;
                stack.push(node);
                on_stack[node] = true;
            }
            if let Some(edge) = edges[node].get(*next) {
                *next += 1;
                let target = target(edge);
                if number[target] == UNSEEN {
                    visiting.push((target, 0));
                } else if on_stack[target] {
                    lowest[node] = lowest[node].min(number[target]);
                }
                continue;
            }
            visiting.pop();
            if let Some((parent, _)) = visiting.last() {
                lowest[*parent] = lowest[*parent].min(lowest[node]);
            }
            if lowest[node] == number[node] {
                let at = stack.iter().rposition(|n| *n == node).unwrap_or(0);
                let mut group = stack.split_off(at);
                for n in &group {
                    on_stack[*n] = false;
                }
                group.sort_unstable();
                out.push(group);
            }
        }
    }
    out
}
