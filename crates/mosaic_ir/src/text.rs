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

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx, IndexVec};

use crate::{
    CellId, CellKind, Code, CompId, Component, Expr, ExprKind, FuncBody, FuncId, LoadText, Place,
    PlaceRoot, Program, Sides, Stmt, StmtKind, StyleCond,
    visit::{Visitor, VisitorMut, read, write},
};

/// Whether an expression in `comp` names the size of its instance: a cell of the kind [`CellKind::SelfWidth`] or [`CellKind::SelfHeight`]. Names in
/// computed values, defaults and functions that it names count, also if a function isn't called but given away. Those in lambdas and handlers don't.
pub(crate) fn needs_size(program: &Program, comp: CompId, expr: &Expr) -> bool {
    let mut names = Names::new(program, comp, false);
    names.expr(expr);
    names.size
}

/// What the text of an `async computed` of `comp` says, from its call before anything is optimized.
fn load(program: &Program, comp: CompId, call: &Expr) -> LoadText {
    let Named { read, written } = named(program, comp, call);
    let (written, inputs): (Vec<usize>, Vec<usize>) =
        read.iter().partition(|cell| written.contains(*cell));
    LoadText {
        inputs: inputs.into_iter().map(CellId::new).collect(),
        written: written.into_iter().collect(),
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

/// The cells that a call names, and those that it can write.
pub(crate) struct Named {
    pub read: BitSet,
    pub written: BitSet,
}

pub(crate) fn named(program: &Program, comp: CompId, call: &Expr) -> Named {
    let mut names = Names::new(program, comp, true);
    names.expr(call);
    let mut writes = Writes {
        program,
        funcs: HashSet::new(),
        found: BitSet::new(),
    };
    writes.expr(call);
    Named {
        read: names.cells,
        written: writes.found,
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
        let comp = &program.comps[id];
        if comp.uses_size.is_some() {
            continue;
        }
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

/// Goes through what an expression names, with functions and computed values.
struct Names<'p> {
    program: &'p Program,
    comp: CompId,
    /// Whether the inputs of a call are wanted. Then lambdas count, and defaults of properties don't.
    for_inputs: bool,
    cells: BitSet,
    funcs: HashSet<FuncId>,
    size: bool,
}

impl<'p> Names<'p> {
    fn new(program: &'p Program, comp: CompId, for_inputs: bool) -> Self {
        Self {
            program,
            comp,
            for_inputs,
            cells: BitSet::new(),
            funcs: HashSet::new(),
            size: false,
        }
    }

    fn named(&mut self, id: CellId) {
        if !self.cells.insert(id.index()) {
            return;
        }
        let comp = &self.program.comps[self.comp];
        match &comp.cells[id].kind {
            CellKind::SelfWidth | CellKind::SelfHeight => self.size = true,
            CellKind::Computed(code) | CellKind::Let(code) => self.expr(&code.expr),
            // The property is an input itself, which changes when its default does.
            CellKind::Prop if !self.for_inputs => {
                let prop = comp.props.iter().find(|prop| prop.cell == id);
                if let Some(code) = prop.and_then(|prop| prop.default.as_ref()) {
                    self.expr(&code.expr);
                }
            }
            _ => {}
        }
    }

    /// Whether the component declares this function. If not, it is a lambda where it is a value.
    fn is_declared(&self, id: FuncId) -> bool {
        let mut funcs = self.program.comps[self.comp].funcs.iter();
        funcs.any(|(_, func)| *func == id)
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
            // With an instance of a service in front of the arguments, the function names cells of that one.
            ExprKind::Call(func, _, args)
                if args.len() > self.program.funcs[*func].params as usize => {}
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.called(*func),
            ExprKind::Closure(func, _) if self.for_inputs || self.is_declared(*func) => {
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
