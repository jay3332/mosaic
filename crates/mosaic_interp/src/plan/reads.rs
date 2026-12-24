//! What code reads, as far as it can be seen in the program.
//!
//! [`mosaic_ir::effects`] says which cells code reads through everything it calls. Here it also matters which of them stand in the code
//! itself or in functions that it calls, because a computed value that stays the same makes nothing out of date.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::{
    CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, Program,
    ServiceId, Stmt, StmtKind,
    visit::{Visitor, read},
};

use crate::compile::Source;

/// What some code reads.
#[derive(Clone, Default, Debug)]
pub(crate) struct Reads {
    /// Cells that are named in the code, or in functions that it calls.
    pub direct: Vec<CellId>,
    /// These, and what computed values among them read.
    pub all: BitSet,
    /// Services of which it calls functions.
    pub services: Vec<ServiceId>,
    /// It reads tokens.
    pub theme: bool,
    /// It needs the size of the instance. Lambdas don't count for this.
    pub size: bool,
    /// The scene can't check a condition about the width of the instance.
    pub width: bool,
}

/// What an expression reads that belongs to a component.
pub(crate) fn of(source: Source<'_>, comp: Option<CompId>, expr: &Expr) -> Reads {
    let mut scan = Scan::new(source, comp);
    scan.expr(expr);
    scan.finish()
}

/// What a function of a component reads.
pub(crate) fn of_func(source: Source<'_>, comp: CompId, func: FuncId) -> Reads {
    let mut scan = Scan::new(source, Some(comp));
    scan.called(func);
    scan.finish()
}

struct Scan<'p> {
    source: Source<'p>,
    comp: Option<CompId>,
    found: Reads,
    /// Functions that were looked at, and whether from inside a lambda.
    funcs: HashSet<(FuncId, bool, bool)>,
    cells: BitSet,
    /// How many computed values it is inside of.
    depth: u32,
    /// How many lambdas it is inside of.
    quiet: u32,
}

impl<'p> Scan<'p> {
    fn new(source: Source<'p>, comp: Option<CompId>) -> Self {
        Self {
            source,
            comp,
            found: Reads::default(),
            funcs: HashSet::new(),
            cells: BitSet::new(),
            depth: 0,
            quiet: 0,
        }
    }

    fn finish(mut self) -> Reads {
        self.found.direct.sort_unstable();
        self.found
    }

    fn cell(&mut self, id: CellId) {
        let Some(comp) = self.comp else { return };
        let program = self.source.program;
        let kind = &program.comps[comp].cells[id].kind;
        if self.depth == 0 && !self.found.direct.contains(&id) {
            self.found.direct.push(id);
        }
        self.found.all.insert(id.index());
        self.found.size |=
            self.quiet == 0 && matches!(kind, CellKind::SelfWidth | CellKind::SelfHeight);
        // Again if it was only seen in a lambda before.
        let mark = id.index() * 2 + usize::from(self.quiet > 0);
        if !self.cells.insert(mark) {
            return;
        }
        let code = match kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            CellKind::Prop => self.source.facts.changing_default(program, comp, id),
            _ => None,
        };
        if let Some(code) = code {
            self.depth += 1;
            self.expr(&code.expr);
            self.depth -= 1;
        }
    }

    fn called(&mut self, id: FuncId) {
        if !self.funcs.insert((id, self.quiet > 0, self.depth > 0)) {
            return;
        }
        let program = self.source.program;
        match &program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.called(program.kernels[*kernel].reference),
            _ => {}
        }
    }

    fn service(&mut self, service: ServiceId) {
        if !self.found.services.contains(&service) {
            self.found.services.push(service);
        }
    }
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(cell) => self.cell(*cell),
            ExprKind::Token(_) => self.found.theme = true,
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.called(*func),
            ExprKind::Closure(func, _) => {
                self.quiet += 1;
                self.called(*func);
                self.quiet -= 1;
            }
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.service(*service)
            }
            ExprKind::CheckRefined(id, _) => {
                self.called(self.source.program.refined[*id].condition)
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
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
            self.cell(*cell);
        }
        read::walk_stmt(self, s);
    }

    fn func(&mut self, _: &mosaic_ir::Func) {}
}

/// The cells of the component that code can write, directly or in functions that it calls. Unlike for [`mosaic_ir::Func::writes`], asking an
/// `async computed` to reload doesn't write it, since this changes nothing at once.
pub(super) fn writes(program: &Program, expr: &Expr) -> BitSet {
    let mut writes = Writes {
        program,
        funcs: HashSet::new(),
        found: BitSet::new(),
    };
    writes.expr(expr);
    writes.found
}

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

    fn func(&mut self, _: &mosaic_ir::Func) {}
}
