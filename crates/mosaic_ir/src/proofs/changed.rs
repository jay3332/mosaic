//! What the rounds of a loop can change, seen without going through it.

use super::eval::Walker;
use super::value::Val;
use crate::{
    Expr, ExprKind, LocalId, PlaceRoot, Stmt, StmtKind,
    visit::{Visitor, read},
};

/// Variables that some code gives other values to.
#[derive(Default)]
pub(super) struct Changed {
    locals: Vec<LocalId>,
    /// Any of the cells.
    cells: bool,
}

impl Changed {
    pub fn is_nothing(&self) -> bool {
        self.locals.is_empty() && !self.cells
    }
}

struct Look<'a, 'p> {
    walker: &'a Walker<'p>,
    found: Changed,
}

impl Look<'_, '_> {
    fn root(&mut self, root: PlaceRoot) {
        match root {
            PlaceRoot::Local(id) => self.found.locals.push(id),
            PlaceRoot::Cell(_) => self.found.cells = true,
        }
    }

    /// Whether evaluating this, without its parts, can change cells.
    fn acts(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call(func, _, args) | ExprKind::CallMut(func, _, _, args) => {
                !self.walker.program().funcs[*func].is_pure
                    || args.iter().any(|a| self.walker.may_act(a))
            }
            ExprKind::Const(_)
            | ExprKind::Local(_)
            | ExprKind::Cell(_)
            | ExprKind::Known(_)
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::Field(..)
            | ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Is(..)
            | ExprKind::Convert(..)
            | ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::List(_)
            | ExprKind::Map(_)
            | ExprKind::Concat(_)
            | ExprKind::Closure(..)
            | ExprKind::None
            | ExprKind::Some(_)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Block(..)
            | ExprKind::Try { .. }
            | ExprKind::Panic(_)
            | ExprKind::CheckRefined(..) => false,
            _ => true,
        }
    }
}

impl Visitor for Look<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::CallMut(_, _, place, _) = &e.kind {
            self.root(place.root);
        }
        self.found.cells = self.found.cells || self.acts(e);
        read::walk_expr(self, e);
    }
    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
            self.root(place.root);
        }
        read::walk_stmt(self, s);
    }
}

impl Walker<'_> {
    /// What these parts of the body can change.
    pub fn changed_by<'x>(&self, parts: impl IntoIterator<Item = &'x Expr>) -> Changed {
        let mut look = Look {
            walker: self,
            found: Changed::default(),
        };
        parts.into_iter().for_each(|e| look.expr(e));
        look.found
    }

    /// From here on, all of these can have any value.
    pub fn forget(&mut self, changed: &Changed) {
        for id in &changed.locals {
            let var = self.var(*id);
            if self.state.vars[var as usize] != Val::Any {
                self.state.set(var, Val::Any);
            }
        }
        if changed.cells {
            self.forget_cells();
        }
    }
}
