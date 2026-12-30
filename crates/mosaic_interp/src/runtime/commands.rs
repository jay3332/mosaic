//! Which command a view has, for finding two with the same keys.

use std::rc::Rc;

use mosaic_abi::EventId;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CellId, CellKind, Expr, ExprKind, FuncBody, Program, Ty};
use mosaic_scene::NodeId;

use super::Runtime;
use crate::Value;
use crate::instance::Scope;

impl Runtime {
    /// The views of a window with a `command`, each with a number that all views with the same one have. A view for which it isn't known isn't
    /// there.
    pub(crate) fn commands_in(&self, window: u32) -> Vec<(NodeId, usize)> {
        let views = self.windows[window as usize].nodes.iter().flatten();
        views
            .filter_map(|view| {
                let handlers = view.handlers(EventId::HasShortcut);
                let (func, scope) = handlers.first()?;
                let FuncBody::Expr(body) = &self.program.funcs[*func].body else {
                    return None;
                };
                let cell = command_in(&self.program, body)?;
                Some((view.id, self.command_from(scope.as_ref()?, cell)?))
            })
            .collect()
    }

    /// Where the value of a cell with a command is kept. A command that a view has made from another one, as `Button` does, is that other one.
    fn command_from(&self, scope: &Rc<Scope>, cell: CellId) -> Option<usize> {
        let mut cell = cell;
        let cells = &self.program.comps[scope.plan.comp].cells;
        while let CellKind::Let(code) = &cells[cell].kind
            && cells[cell].name.is_empty()
        {
            match command_in(&self.program, &code.expr) {
                Some(from) => cell = from,
                None => break,
            }
        }
        match self.known_cell(scope, cell)? {
            Value::Struct(fields) => Some(fields.as_slice().as_ptr() as usize),
            _ => None,
        }
    }
}

/// The first cell with a command that some code reads.
fn command_in(program: &Program, code: &Expr) -> Option<CellId> {
    struct Find<'p>(&'p Program, Option<CellId>);
    impl Visitor for Find<'_> {
        fn expr(&mut self, e: &Expr) {
            if self.1.is_some() {
                return;
            }
            let types = &self.0.types;
            let ty = match types.get(e.ty) {
                Ty::Optional(inner) => types.get(*inner),
                ty => ty,
            };
            match (&e.kind, ty) {
                (ExprKind::Cell(cell), Ty::Struct(id, _))
                    if self.0.structs[*id].name == "Command" =>
                {
                    self.1 = Some(*cell);
                }
                _ => read::walk_expr(self, e),
            }
        }
    }
    let mut find = Find(program, None);
    find.expr(code);
    find.1
}
