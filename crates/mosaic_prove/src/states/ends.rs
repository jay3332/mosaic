//! Whether code surely ends.
//!
//! Elsewhere an answer holds for programs that get to the end. But a component [`reaches`](super::certain) a state only if everything comes that
//! it waits for, and a work in the background can take forever without anybody noticing.

use std::cell::RefCell;
use std::collections::BTreeMap;

use mosaic_base::Span;
use mosaic_ir::{
    BinaryOp, Expr, ExprKind, FuncBody, FuncId, LocalId, PlaceRoot, Program, Stmt, StmtKind, Ty,
    visit::read::{self, Visitor},
};

use super::follow::{Code, finds};

/// Where a work may go on forever, among all that some code starts: a loop, or a function that calls itself.
pub(super) fn endless(program: &Program, code: Code<'_>) -> Option<Span> {
    let works = RefCell::new(Vec::new());
    finds(program, code, &|_, e| {
        if let ExprKind::Background(func, _) = &e.kind {
            works.borrow_mut().push(*func);
        }
        false
    });
    let mut look = Look {
        program,
        is_open: BTreeMap::new(),
        found: None,
    };
    works
        .into_inner()
        .into_iter()
        .for_each(|func| look.func(func));
    look.found
}

struct Look<'p> {
    program: &'p Program,
    /// The functions that were seen, and whether they are being looked at now.
    is_open: BTreeMap<FuncId, bool>,
    found: Option<Span>,
}

impl Look<'_> {
    fn func(&mut self, func: FuncId) {
        match self.is_open.get(&func) {
            Some(true) => self.found = self.found.or(Some(self.program.funcs[func].span)),
            Some(false) => {}
            None => {
                self.is_open.insert(func, true);
                let program = self.program;
                if let FuncBody::Expr(body) = &program.funcs[func].body {
                    self.expr(body);
                }
                self.is_open.insert(func, false);
            }
        }
    }
}

impl Visitor for Look<'_> {
    fn expr(&mut self, e: &Expr) {
        if self.found.is_some() {
            return;
        }
        match &e.kind {
            // Who calls a lambda isn't known, but that it is there means that it was made here.
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.func(*func);
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::While(_, body) = &stmt.kind
            && !counts(self.program, body)
        {
            self.found = self.found.or(Some(stmt.span));
        }
        read::walk_stmt(self, stmt);
    }
}

/// Whether every round of a loop moves a whole number the same way. Then the loop ends: at the latest, the number doesn't fit any more.
fn counts(program: &Program, body: &Expr) -> bool {
    let ExprKind::Block(stmts, _) = &body.kind else {
        return false;
    };
    stmts.iter().any(|stmt| {
        // A round that is over before this doesn't count.
        let StmtKind::AssignOp(op @ (BinaryOp::Add | BinaryOp::Sub), place, by) = &stmt.kind else {
            return false;
        };
        let PlaceRoot::Local(id) = place.root else {
            return false;
        };
        let is_whole = matches!(program.types.get(place.ty), Ty::Int(_));
        let is_step = matches!(&by.kind, ExprKind::Const(mosaic_ir::Const::Int(n)) if *n > 0);
        let mut others = Others {
            id,
            op: *op,
            is_moved_back: false,
            leaves_early: false,
        };
        others.expr(body);
        place.path.is_empty()
            && is_whole
            && is_step
            && !others.is_moved_back
            && !others.leaves_early
    })
}

/// What else a round does with the number.
struct Others {
    id: LocalId,
    op: BinaryOp,
    is_moved_back: bool,
    /// There is a `continue`.
    leaves_early: bool,
}

impl Visitor for Others {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::CallMut(_, _, place, _) = &e.kind {
            self.is_moved_back |= place.root == PlaceRoot::Local(self.id);
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Continue => self.leaves_early = true,
            StmtKind::Assign(place, _) => {
                self.is_moved_back |= place.root == PlaceRoot::Local(self.id);
            }
            StmtKind::AssignOp(op, place, by) if place.root == PlaceRoot::Local(self.id) => {
                let is_step =
                    matches!(&by.kind, ExprKind::Const(mosaic_ir::Const::Int(n)) if *n >= 0);
                self.is_moved_back |= *op != self.op || !is_step;
            }
            _ => {}
        }
        read::walk_stmt(self, stmt);
    }
}
