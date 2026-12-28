//! What can open files with a computed path, directly or through others.

use std::collections::HashSet;

use super::super::evaluate::Files;
use super::index::{Unit, each_mention, is_site};
use crate::{
    CellId, Expr, ExprKind, FuncId, GlobalId, LocalId, Pattern, PatternVar, PlaceRoot, Program,
    Stmt, StmtKind,
    visit::{Visitor, read},
};

/// The functions and constants that open files. Those in components count when anything in the component opens one, because a cell can hold a
/// function.
pub(in crate::opt) struct Reach<'a> {
    pub(super) program: &'a Program,
    pub(super) files: &'a dyn Files,
    pub(super) units: HashSet<Unit>,
}

/// The names from outside that an expression uses.
#[derive(Default)]
pub(in crate::opt) struct Used {
    pub locals: Vec<LocalId>,
    pub cells: Vec<CellId>,
}

impl Reach<'_> {
    /// Whether a function can open files by itself, whatever it is called with.
    pub fn opens(&self, func: FuncId) -> bool {
        self.units.contains(&Unit::Func(func)) || self.files.opens(func)
    }

    /// Whether the value of a constant can have a function in it that opens files.
    pub fn holds(&self, global: GlobalId) -> bool {
        self.units.contains(&Unit::Global(global))
    }

    /// The names that an expression uses. `None` if it opens files, or does something besides having a value.
    pub fn used(&self, e: &Expr) -> Option<Used> {
        let mut look = Look {
            reach: self,
            used: Used::default(),
            made: HashSet::new(),
            changed: Vec::new(),
            is_more: false,
        };
        look.expr(e);
        let Look {
            mut used,
            made,
            changed,
            is_more,
            ..
        } = look;
        let is_value = !is_more && changed.iter().all(|id| made.contains(id));
        used.locals.retain(|id| !made.contains(id));
        is_value.then_some(used)
    }
}

struct Look<'r> {
    reach: &'r Reach<'r>,
    used: Used,
    /// The locals that get their value in the expression itself.
    made: HashSet<LocalId>,
    /// The locals that it changes.
    changed: Vec<LocalId>,
    /// It does more than having a value.
    is_more: bool,
}

impl Visitor for Look<'_> {
    fn expr(&mut self, e: &Expr) {
        let reach = self.reach;
        self.is_more |= is_site(reach.files, e);
        each_mention(reach.program, e, &mut |func, _, _| {
            // A call with a path that is written out opens nothing.
            let is_call = matches!(e.kind, ExprKind::Call(..));
            self.is_more |=
                reach.units.contains(&Unit::Func(func)) || !is_call && reach.files.opens(func);
        });
        match &e.kind {
            ExprKind::Global(id) => self.is_more |= reach.holds(*id),
            ExprKind::Try { .. } => self.is_more = true,
            ExprKind::Quantifier(q) => self.made.extend(&q.names),
            _ => {}
        }
        if !self.is_more {
            read::walk_expr(self, e);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let(id, _) => {
                self.made.insert(*id);
            }
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => self.is_more = true,
            _ => {}
        }
        read::walk_stmt(self, stmt);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => {
                self.made.insert(*id);
            }
            Pattern::Bind(PatternVar::Cell(_)) => self.is_more = true,
            _ => {}
        }
        read::walk_pattern(self, pattern);
    }

    fn local(&mut self, id: &LocalId) {
        self.used.locals.push(*id);
    }

    fn cell(&mut self, id: &CellId) {
        self.used.cells.push(*id);
    }

    fn place(&mut self, place: &crate::Place) {
        match place.root {
            PlaceRoot::Local(id) => self.changed.push(id),
            PlaceRoot::Cell(_) => self.is_more = true,
        }
        read::walk_place(self, place);
    }
}
