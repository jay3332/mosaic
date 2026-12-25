//! What code of a component looks at, so that it runs again when that changes.
//!
//! [`mosaic_ir::effects`] knows which cells code reads. Views also have to know of the services whose functions it calls, and of the theme.

use std::collections::BTreeSet;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, Program,
    ServiceId, Stmt, StmtKind,
};

use crate::maps::HashSet;

/// What some code reads, directly and through everything that it calls.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Reads {
    /// Cells of the component. For a computed one, also those that it is computed from.
    pub cells: BitSet,
    /// Services of which it calls functions.
    pub services: BTreeSet<ServiceId>,
    /// Values of the theme.
    pub theme: bool,
    /// The width of the instance, for a condition of a style.
    pub width: bool,
}

impl Reads {
    /// Only the width.
    pub fn width() -> Self {
        Self {
            width: true,
            ..Self::default()
        }
    }
}

impl Reads {
    /// Both.
    pub fn add(&mut self, other: &Self) {
        self.cells.union_with(&other.cells);
        self.services.extend(&other.services);
        self.theme |= other.theme;
        self.width |= other.width;
    }
}

struct Scan<'p> {
    program: &'p Program,
    comp: Option<CompId>,
    found: Reads,
    funcs: HashSet<FuncId>,
}

/// What an expression of a component reads.
pub(crate) fn of(program: &Program, comp: CompId, expr: &Expr) -> Reads {
    let mut scan = Scan::new(program, comp);
    scan.expr(expr);
    scan.found
}

/// What a cell stands for: itself, and everything that its value is computed from.
pub(crate) fn of_cell(program: &Program, comp: CompId, cell: CellId) -> Reads {
    let mut scan = Scan::new(program, comp);
    scan.cell(cell);
    scan.found
}

/// What a function reads.
pub(crate) fn of_func(program: &Program, comp: CompId, func: FuncId) -> Reads {
    let mut scan = Scan::new(program, comp);
    scan.called(func);
    scan.found
}

/// The code that gives a property its value when nobody else does, if that value can change.
pub(crate) fn changing_default(
    program: &Program,
    comp: CompId,
    cell: CellId,
) -> Option<&mosaic_ir::Code> {
    let prop = program.comps[comp].props.iter().find(|p| p.cell == cell)?;
    prop.default
        .as_ref()
        .filter(|code| of(program, comp, &code.expr) != Reads::default())
}

impl<'p> Scan<'p> {
    fn new(program: &'p Program, comp: CompId) -> Self {
        Self {
            program,
            comp: Some(comp),
            found: Reads::default(),
            funcs: HashSet::default(),
        }
    }

    fn cell(&mut self, id: CellId) {
        let Some(comp) = self.comp else { return };
        if !self.found.cells.insert(id.index()) {
            return;
        }
        let program = self.program;
        let code = match &program.comps[comp].cells[id].kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            CellKind::Prop => program.comps[comp]
                .props
                .iter()
                .find(|p| p.cell == id)
                .and_then(|p| p.default.as_ref()),
            _ => None,
        };
        if let Some(code) = code {
            self.expr(&code.expr);
        }
    }

    fn called(&mut self, id: FuncId) {
        if !self.funcs.insert(id) {
            return;
        }
        let program = self.program;
        match &program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.called(program.kernels[*kernel].reference),
            _ => {}
        }
    }
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(cell) => self.cell(*cell),
            ExprKind::Token(_) => self.found.theme = true,
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.called(*func)
            }
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.found.services.insert(*service);
            }
            ExprKind::CheckRefined(id, _) => self.called(self.program.refined[*id].condition),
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
}
