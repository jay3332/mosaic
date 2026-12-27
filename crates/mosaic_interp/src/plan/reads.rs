//! What code reads, as far as it can be seen in the program.
//!
//! [`mosaic_ir::effects`] says which cells code reads through everything it calls. Here it also matters which of them stand in the code
//! itself or in functions that it calls, because a computed value that stays the same makes nothing out of date.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::{
    CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, ServiceId, Stmt,
    StmtKind,
    answers::fact_of,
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
    /// It waits for the size of the instance.
    pub waits: bool,
    /// The scene can't check a condition about the width of the instance.
    pub width: bool,
}

/// What an expression reads that belongs to a component.
pub(crate) fn of(source: Source<'_>, comp: Option<CompId>, expr: &Expr) -> Reads {
    let mut scan = Scan::new(source, comp);
    scan.expr(expr);
    if let (Some(comp), Some(answers)) = (comp, &source.facts.answers)
        && answers.follows(source.program, comp, expr)
    {
        scan.answers();
    }
    scan.finish()
}

/// What a function of a component reads.
pub(crate) fn of_func(source: Source<'_>, comp: CompId, func: FuncId) -> Reads {
    let mut scan = Scan::new(source, Some(comp));
    scan.called(func);
    if let Some(answers) = &source.facts.answers
        && answers.follows_call(func)
    {
        scan.answers();
    }
    scan.finish()
}

struct Scan<'p> {
    source: Source<'p>,
    comp: Option<CompId>,
    found: Reads,
    /// Functions that were looked at, and whether from inside a computed value.
    funcs: HashSet<(FuncId, bool)>,
    cells: BitSet,
    /// How many computed values it is inside of.
    depth: u32,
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
        }
    }

    /// It calls functions that a cell has kept.
    fn answers(&mut self) {
        let fact = (self.comp).and_then(|comp| fact_of(&self.source.program.comps[comp]));
        if let Some(fact) = fact {
            self.cell(fact);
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
        if !self.cells.insert(id.index()) {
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
        if !self.funcs.insert((id, self.depth > 0)) {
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
            ExprKind::Cell(cell) | ExprKind::Known(cell) => self.cell(*cell),
            ExprKind::Token(_) => self.found.theme = true,
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.called(*func),
            ExprKind::Closure(func, _) => self.called(*func),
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
