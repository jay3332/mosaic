//! Which cells a load reads.

use std::collections::BTreeSet;

use mosaic_ir::{
    CellId, CellKind, Code, Component, Expr, ExprKind, FuncBody, FuncId, Program, visit,
};

/// The cells that code reads.
pub(super) struct Reads {
    /// Whenever it runs, directly.
    pub surely: Vec<CellId>,
    /// On any way, also by functions and computed values.
    pub maybe: Vec<CellId>,
}

/// Finds out which cells of a component the call of an `async computed` reads. Reads after its first `await` don't make it start again, but
/// the interpreter counts them, so they are among those that may.
pub(super) fn reads_of(program: &Program, comp: &Component, code: &Code) -> Reads {
    let mut surely = BTreeSet::new();
    certain(&code.expr, &mut surely);
    let mut all = All {
        program,
        comp,
        funcs: Vec::new(),
        cells: BTreeSet::new(),
    };
    visit::read::Visitor::expr(&mut all, &code.expr);
    Reads {
        surely: surely.into_iter().collect(),
        maybe: all.cells.into_iter().collect(),
    }
}

/// Cells that are read before anything else is decided.
fn certain(e: &Expr, cells: &mut BTreeSet<CellId>) {
    let all = |es: &[Expr], cells: &mut BTreeSet<CellId>| {
        es.iter().for_each(|e| certain(e, cells));
    };
    match &e.kind {
        ExprKind::Cell(id) => {
            cells.insert(*id);
        }
        ExprKind::Await(inner) => certain(inner, cells),
        ExprKind::Call(_, _, args) | ExprKind::CallService(_, _, args) => all(args, cells),
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) | ExprKind::Concat(parts) => {
            all(parts, cells);
        }
        ExprKind::Unary(_, a) => certain(a, cells),
        ExprKind::Field(of, _) => certain(of, cells),
        _ => {}
    }
}

struct All<'p> {
    program: &'p Program,
    comp: &'p Component,
    funcs: Vec<FuncId>,
    cells: BTreeSet<CellId>,
}

impl visit::read::Visitor for All<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(id) if self.cells.insert(*id) => {
                if let CellKind::Computed(code) | CellKind::Let(code) = &self.comp.cells[*id].kind {
                    self.expr(&code.expr);
                }
            }
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _)
                if !self.funcs.contains(func) =>
            {
                self.funcs.push(*func);
                if let FuncBody::Expr(body) = &self.program.funcs[*func].body {
                    self.expr(body);
                }
            }
            _ => {}
        }
        visit::read::walk_expr(self, e);
    }
}
