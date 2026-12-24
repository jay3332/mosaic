//! What the text of a program decides, whatever runs.
//!
//! Two rules of the language look at names in the source and not at what happens: which code [needs the size](needs_size) of its instance, and so
//! waits for the first layout, and what the inputs of an `async computed` are, whose changes start it again. An optimizer that takes out a
//! branch that never runs would change both. So [`crate::mono`] writes down a [`LoadText`] for each `async computed`, and [`crate::opt`] makes
//! sure that [`needs_size`] gives the same afterwards: if nothing is left that names the size, it puts a statement in front that reads it and
//! does nothing with it.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};

use crate::{
    CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, LoadText, Place, PlaceRoot,
    Program, Stmt, StmtKind,
    visit::{Visitor, read},
};

/// The size of its own instance that an expression in `comp` names: a cell of the kind [`CellKind::SelfWidth`] or [`CellKind::SelfHeight`]. Names in
/// computed values, defaults and functions that it names count, those in lambdas and handlers don't.
pub fn needs_size(program: &Program, comp: CompId, expr: &Expr) -> Option<CellId> {
    let mut names = Names::new(program, comp, false);
    names.expr(expr);
    names.size
}

/// What the text of an `async computed` of `comp` says, from its call before anything is optimized.
pub fn load(program: &Program, comp: CompId, call: &Expr) -> LoadText {
    let mut names = Names::new(program, comp, true);
    names.expr(call);
    let mut writes = Writes {
        program,
        funcs: HashSet::new(),
        found: BitSet::new(),
    };
    writes.expr(call);
    LoadText {
        inputs: (names.cells.iter())
            .filter(|cell| !writes.found.contains(*cell))
            .map(CellId::new)
            .collect(),
        waits: needs_size(program, comp, call).is_some(),
    }
}

/// Writes down what the text says about each `async computed` where that isn't done yet.
pub(crate) fn record(program: &mut Program) {
    let mut found = Vec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        for (cell, decl) in comp.cells.iter_enumerated() {
            if let CellKind::Async {
                call, text: None, ..
            } = &decl.kind
            {
                found.push((id, cell, load(program, id, &call.expr)));
            }
        }
    }
    for (id, cell, load) in found {
        if let CellKind::Async { text, .. } = &mut program.comps[id].cells[cell].kind {
            *text = Some(Box::new(load));
        }
    }
}

/// Goes through what an expression names, with functions and computed values.
struct Names<'p> {
    program: &'p Program,
    comp: CompId,
    /// Whether lambdas count.
    lambdas: bool,
    cells: BitSet,
    funcs: HashSet<FuncId>,
    size: Option<CellId>,
}

impl<'p> Names<'p> {
    fn new(program: &'p Program, comp: CompId, lambdas: bool) -> Self {
        Self {
            program,
            comp,
            lambdas,
            cells: BitSet::new(),
            funcs: HashSet::new(),
            size: None,
        }
    }

    fn named(&mut self, id: CellId) {
        if !self.cells.insert(id.index()) {
            return;
        }
        let comp = &self.program.comps[self.comp];
        match &comp.cells[id].kind {
            CellKind::SelfWidth | CellKind::SelfHeight => self.size = self.size.or(Some(id)),
            CellKind::Computed(code) | CellKind::Let(code) => self.expr(&code.expr),
            CellKind::Prop => {
                let prop = comp.props.iter().find(|prop| prop.cell == id);
                if let Some(code) = prop.and_then(|prop| prop.default.as_ref()) {
                    self.expr(&code.expr);
                }
            }
            _ => {}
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
            // With an instance of a service in front of the arguments, the function names cells of that one.
            ExprKind::Call(func, _, args)
                if args.len() > self.program.funcs[*func].params as usize => {}
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.called(*func),
            ExprKind::Closure(func, _) if self.lambdas => self.called(*func),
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
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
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
