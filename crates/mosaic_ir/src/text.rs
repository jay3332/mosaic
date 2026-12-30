//! What the text of a program decides, whatever runs.
//!
//! Four rules of the language look at names in the source and not at what happens: which code needs the size of its instance and so waits for
//! the first layout, which sides of its size an instance is told about, what the inputs of an `async computed` are, whose changes start it
//! again, and which `let`s of views are named by functions, so that they are computed even if nothing needs them. An optimizer that takes out a
//! branch that never runs would change all of them.
//!
//! So [`crate::mono`] writes the answers into the program before anything is optimized: [`Code::needs_size`], [`Component::uses_size`],
//! [`LoadText`] and [`Component::kept`]. Everything after that reads them there. [`crate::opt`] leaves them as they are, and
//! [`crate::validate`] checks that they cover what is still there.

use std::collections::{BTreeSet, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec, Symbol};

use crate::{
    Cell, CellId, CellKind, Code, CompId, Component, Expr, ExprKind, FuncBody, FuncId, LoadText,
    Place, PlaceRoot, Program, ServiceId, Sides, Stmt, StmtKind, StyleCond,
    visit::{Visitor, VisitorMut, read, write},
};

/// Whether an expression in `comp` names the size of its instance: a cell of the kind [`CellKind::SelfWidth`] or [`CellKind::SelfHeight`]. Names in
/// computed values, defaults, functions and lambdas that it names count, also if a function isn't called but given away. Those in handlers don't.
pub(crate) fn needs_size(program: &Program, comp: CompId, expr: &Expr) -> bool {
    let mut names = Names::new(program, comp, Goal::Size);
    names.expr(expr);
    names.size
}

/// What the text of an `async computed` of `comp` says, from its call before anything is optimized.
fn load(program: &Program, comp: CompId, call: &Expr) -> LoadText {
    let written = writes(program, call);
    let read = named(program, comp, call, &written).cells;
    let sources = with_sources(program, comp, &read);
    let (written, inputs): (Vec<usize>, Vec<usize>) =
        read.iter().partition(|cell| written.contains(*cell));
    LoadText {
        inputs: inputs.into_iter().map(CellId::new).collect(),
        written: written.into_iter().collect(),
        sources: sources
            .iter()
            .filter(|cell| !read.contains(*cell))
            .collect(),
        only_computes: only_computes(program, call),
    }
}

/// Whether a call does nothing but compute: it waits for works and nothing else, calls no service, writes no state and tells nobody.
fn only_computes(program: &Program, call: &Expr) -> bool {
    struct Look<'p> {
        program: &'p Program,
        funcs: HashSet<FuncId>,
        /// There is a work that it can wait for.
        works: bool,
        others: bool,
    }
    impl Look<'_> {
        fn called(&mut self, id: FuncId) {
            if !self.funcs.insert(id) {
                return;
            }
            let func = &self.program.funcs[id];
            match &func.body {
                FuncBody::Expr(body) => self.expr(body),
                FuncBody::Extern(..) => self.others |= func.is_async,
                FuncBody::Intrinsic(name) => {
                    let name = crate::intrinsics::normalized(name.as_str());
                    // `first`, `until` and `map_async` wait only for what they are given. `print` is for whoever develops the program.
                    let is_known = matches!(
                        name.as_str(),
                        "first_of" | "list.map_async" | "print" | "until_holds"
                    );
                    self.others |= !is_known && !crate::intrinsics::info(&name).pure;
                }
                FuncBody::Kernel(_) => {}
                FuncBody::None => self.others = true,
            }
        }
    }
    impl Visitor for Look<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Background(..) => self.works = true,
                ExprKind::Call(func, _, args) => {
                    // With an instance of a service in front of the arguments.
                    self.others |= args.len() > self.program.funcs[*func].params as usize;
                    self.called(*func);
                }
                ExprKind::CallMut(func, _, place, _) => {
                    self.others |= matches!(place.root, PlaceRoot::Cell(_));
                    self.called(*func);
                }
                ExprKind::Closure(func, _) => self.called(*func),
                ExprKind::CallService(..)
                | ExprKind::CallTrait { .. }
                | ExprKind::Emit(..)
                | ExprKind::Reload(_)
                | ExprKind::MakeService(..)
                | ExprKind::Render(_) => self.others = true,
                // Where a function value comes from that isn't made here, nobody knows what it does.
                ExprKind::CallValue(callee, _) if !matches!(callee.kind, ExprKind::Local(_)) => {
                    self.others |= crate::effects::acts(self.program, callee.ty);
                }
                ExprKind::Cell(_) | ExprKind::ServiceCell(..) => {
                    self.others |= crate::effects::acts(self.program, e.ty);
                }
                _ => {}
            }
            read::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &Stmt) {
            if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
                self.others |= matches!(place.root, PlaceRoot::Cell(_));
            }
            read::walk_stmt(self, s);
        }
    }
    let mut look = Look {
        program,
        funcs: HashSet::new(),
        works: false,
        others: false,
    };
    look.expr(call);
    look.works && !look.others
}

/// What the call of an `async computed` names.
pub(crate) struct Named {
    /// The cells of its component. A computed value is one, and what it is made from isn't, unless the call can write something of that. Then
    /// the cells that the computed value names are here in its place.
    pub cells: BitSet,
    /// Values of services that only functions outside of the component name, so that it has no cell for them.
    pub others: BTreeSet<(ServiceId, u32)>,
}

/// What a call names that can write these cells.
pub(crate) fn named(program: &Program, comp: CompId, call: &Expr, written: &BitSet) -> Named {
    let mut names = Names::new(program, comp, Goal::Inputs(written));
    names.expr(call);
    Named {
        cells: names.cells,
        others: names.others,
    }
}

/// The cells that a call can write.
pub(crate) fn writes(program: &Program, call: &Expr) -> BitSet {
    let mut writes = Writes {
        program,
        funcs: HashSet::new(),
        found: BitSet::new(),
    };
    writes.expr(call);
    writes.found
}

/// These cells, and all that the computed ones among them are made from.
pub(crate) fn with_sources(program: &Program, comp: CompId, cells: &BitSet) -> BitSet {
    let mut names = Names::new(program, comp, Goal::Sources);
    cells.iter().for_each(|cell| names.named(CellId::new(cell)));
    names.cells
}

/// Gives a component cells for the values of services that its `async computed` read in functions outside of it. It has them for those that its
/// own code names, and only what has a cell can be an input.
fn connect(program: &mut Program, id: CompId) {
    let mut others = BTreeSet::new();
    for cell in &program.comps[id].cells {
        if let CellKind::Async { call, .. } = &cell.kind {
            others.append(&mut named(program, id, &call.expr, &BitSet::new()).others);
        }
    }
    for (service, index) in others {
        let of = &program.services[service];
        let (name, ty) = of.cells[index as usize];
        let name = Symbol::new(&format!("{}.{name}", of.name));
        let comp = &mut program.comps[id];
        comp.cells.push(Cell {
            name,
            ty,
            kind: CellKind::Service(service, index),
            block: None,
            span: comp.span,
        });
    }
}

/// The sides of its size that a component names, in code and in the conditions of rules.
pub(crate) fn uses_size(comp: &Component) -> Sides {
    struct Find(bool);
    impl Visitor for Find {
        fn style_cond(&mut self, cond: &StyleCond) {
            self.0 |= matches!(cond, StyleCond::SelfWidth(..));
            read::walk_style_cond(self, cond);
        }
    }
    let mut rules = Find(false);
    rules.component(comp);
    // There is a cell exactly if there is a name.
    let mut cells = comp.cells.iter();
    Sides {
        width: rules.0 || cells.any(|cell| matches!(cell.kind, CellKind::SelfWidth)),
        height: (comp.cells.iter()).any(|cell| matches!(cell.kind, CellKind::SelfHeight)),
    }
}

/// For each component, the `let`s of its blocks that functions name: handlers, function values, and whatever else runs when something calls it.
/// Only those of the component itself can, and a `let` that is only named by another one isn't one of them.
pub(crate) fn kept(program: &Program) -> IndexVec<CompId, BitSet> {
    struct Find<'p> {
        cells: &'p IndexVec<CellId, crate::Cell>,
        found: &'p mut BitSet,
    }
    impl Visitor for Find<'_> {
        fn cell(&mut self, id: &CellId) {
            let cell = self.cells.get(*id);
            if cell.is_some_and(|cell| matches!(cell.kind, CellKind::Let(_))) {
                self.found.insert(id.index());
            }
        }
    }
    let mut found: IndexVec<CompId, BitSet> = program.comps.iter().map(|_| BitSet::new()).collect();
    for func in &program.funcs {
        let Some((comp, _)) = func.owner else {
            continue;
        };
        let mut find = Find {
            cells: &program.comps[comp].cells,
            found: &mut found[comp],
        };
        read::walk_func(&mut find, func);
    }
    found
}

/// Writes down what the text says about each component, where that isn't done yet. For programs that don't come from [`crate::mono`], which does
/// it for others.
pub fn record(program: &mut Program) {
    if program.comps.iter().all(|comp| comp.uses_size.is_some()) {
        return;
    }
    let mut kept = kept(program);
    for id in program.comps.indices() {
        if program.comps[id].uses_size.is_some() {
            continue;
        }
        connect(program, id);
        let comp = &program.comps[id];
        let uses = uses_size(comp);
        let mut found = Found {
            program,
            comp: id,
            is_sized: uses.any(),
            sized: Vec::new(),
            loads: Vec::new(),
        };
        found.component(comp);
        let mut note = Note {
            sized: found.sized.into_iter(),
            loads: found.loads.into_iter(),
        };
        let comp = &mut program.comps[id];
        comp.uses_size = Some(uses);
        comp.kept = std::mem::take(&mut kept[id]);
        note.component(comp);
    }
}

/// Finds out what the text says about the codes of a component and about its `async computed`, in the order of the program.
struct Found<'p> {
    program: &'p Program,
    comp: CompId,
    /// Whether it names its size at all.
    is_sized: bool,
    sized: Vec<bool>,
    loads: Vec<LoadText>,
}

impl Visitor for Found<'_> {
    fn code(&mut self, code: &Code) {
        (self.sized).push(self.is_sized && needs_size(self.program, self.comp, &code.expr));
        // A view that is a value has codes of its own.
        read::walk_code(self, code);
    }
    fn cell_decl(&mut self, cell: &crate::Cell) {
        if let CellKind::Async { call, .. } = &cell.kind {
            self.loads.push(load(self.program, self.comp, &call.expr));
        }
        read::walk_cell(self, cell);
    }
}

/// Writes it down in the same order.
struct Note {
    sized: std::vec::IntoIter<bool>,
    loads: std::vec::IntoIter<LoadText>,
}

impl VisitorMut for Note {
    fn code(&mut self, code: &mut Code) {
        code.needs_size = self.sized.next().unwrap_or_default();
        write::walk_code(self, code);
    }
    fn cell_decl(&mut self, cell: &mut crate::Cell) {
        if let CellKind::Async { text, .. } = &mut cell.kind {
            *text = self.loads.next().map(Box::new);
        }
        write::walk_cell(self, cell);
    }
}

/// What names are looked for.
#[derive(Clone, Copy)]
enum Goal<'p> {
    /// The size of the instance.
    Size,
    /// The inputs of a call that can write these cells.
    Inputs(&'p BitSet),
    /// Everything that values are made from.
    Sources,
}

/// Goes through what an expression names, with functions and computed values.
struct Names<'p> {
    program: &'p Program,
    comp: CompId,
    goal: Goal<'p>,
    cells: BitSet,
    others: BTreeSet<(ServiceId, u32)>,
    /// Cells and functions that were looked at.
    seen: BitSet,
    funcs: HashSet<FuncId>,
    size: bool,
}

impl<'p> Names<'p> {
    fn new(program: &'p Program, comp: CompId, goal: Goal<'p>) -> Self {
        Self {
            program,
            comp,
            goal,
            cells: BitSet::new(),
            others: BTreeSet::new(),
            seen: BitSet::new(),
            funcs: HashSet::new(),
            size: false,
        }
    }

    fn named(&mut self, id: CellId) {
        if !self.seen.insert(id.index()) {
            return;
        }
        let comp = &self.program.comps[self.comp];
        let code = match &comp.cells[id].kind {
            CellKind::SelfWidth | CellKind::SelfHeight => {
                self.size = true;
                None
            }
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            // Otherwise the property counts itself, which changes when its default does.
            CellKind::Prop if matches!(self.goal, Goal::Size) => {
                let prop = comp.props.iter().find(|prop| prop.cell == id);
                prop.and_then(|prop| prop.default.as_ref())
            }
            _ => None,
        };
        let is_replaced = match (self.goal, code) {
            (Goal::Inputs(written), Some(_)) => {
                let only = BitSet::from_iter([id.index()]);
                with_sources(self.program, self.comp, &only).intersects(written)
            }
            _ => false,
        };
        if !is_replaced {
            self.cells.insert(id.index());
        }
        if let Some(code) = code
            && (is_replaced || !matches!(self.goal, Goal::Inputs(_)))
        {
            self.expr(&code.expr);
        }
    }

    /// The value of a service, named in a function outside of the component. The cell that the component has for it stands for it.
    fn of_service(&mut self, service: ServiceId, index: u32) {
        let mut cells = self.program.comps[self.comp].cells.iter_enumerated();
        let own = cells.find(|(_, cell)| {
            matches!(cell.kind, CellKind::Service(of, at) if (of, at) == (service, index))
        });
        match own {
            Some((id, _)) => self.named(id),
            None => _ = self.others.insert((service, index)),
        }
    }

    fn called(&mut self, id: FuncId) {
        if !self.funcs.insert(id) {
            return;
        }
        match &self.program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.called(self.program.kernels[*kernel].reference),
            _ => {}
        }
    }
}

impl Visitor for Names<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(cell) => self.named(*cell),
            ExprKind::ServiceCell(service, index) => self.of_service(*service, *index),
            // With an instance of a service in front of the arguments, the function names cells of that one.
            ExprKind::Call(func, _, args)
                if args.len() > self.program.funcs[*func].params as usize => {}
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.called(*func);
            }
            // It reads everything at once.
            ExprKind::Background(func, _) => self.called(*func),
            ExprKind::CheckRefined(id, _) => self.called(self.program.refined[*id].condition),
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
        // What is only assigned as a whole isn't read.
        let place = match &s.kind {
            StmtKind::Assign(place, _) if !place.path.is_empty() => Some(place),
            StmtKind::AssignOp(_, place, _) => Some(place),
            _ => None,
        };
        if let Some(Place {
            root: PlaceRoot::Cell(cell),
            ..
        }) = place
        {
            self.named(*cell);
        }
        read::walk_stmt(self, s);
    }
}

/// The cells that code can write, directly or in functions that it names. Asking an `async computed` to reload doesn't write it, since this
/// changes nothing at once.
struct Writes<'p> {
    program: &'p Program,
    funcs: HashSet<FuncId>,
    found: BitSet,
}

impl Writes<'_> {
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Cell(cell) = place.root {
            self.found.insert(cell.index());
        }
    }
}

impl Visitor for Writes<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args)
                if args.len() > self.program.funcs[*func].params as usize => {}
            ExprKind::Call(func, ..)
            | ExprKind::CallMut(func, ..)
            | ExprKind::Closure(func, _)
            | ExprKind::Background(func, _) => {
                if self.funcs.insert(*func)
                    && let FuncBody::Expr(body) = &self.program.funcs[*func].body
                {
                    self.expr(body);
                }
            }
            _ => {}
        }
        if let ExprKind::CallMut(_, _, place, _) = &e.kind {
            self.place(place);
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
            self.place(place);
        }
        read::walk_stmt(self, s);
    }
}
