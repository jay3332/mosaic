//! What is certain about the numbers of a program, for builds that want to know it.
//!
//! Finding proofs takes most of the time of a release build. A build for development goes without them, so that a change is there sooner.

use mosaic_ir::proofs::{Proofs, Range};
use mosaic_ir::{BinaryOp, Const, Expr, ExprKind, Program, Stmt, StmtKind};

/// Answers like [`Proofs`], and that nothing is certain where nobody looked.
pub struct Known<'p>(Option<Proofs<'p>>);

impl<'p> Known<'p> {
    /// Looks at the whole program, or not at all.
    pub fn of(program: &'p Program, wanted: bool) -> Self {
        Self(wanted.then(|| Proofs::of(program)))
    }

    /// Whether an operation that is checked can't stop the program. See [`Proofs::is_safe`].
    pub fn is_safe(&self, e: &Expr) -> bool {
        match (&self.0, &e.kind) {
            (Some(proofs), _) => proofs.is_safe(e),
            (None, ExprKind::Binary(op, _, by)) => is_easy(*op, by),
            _ => false,
        }
    }

    /// See [`Proofs::is_index_safe`].
    pub fn is_index_safe(&self, index: &Expr) -> bool {
        self.0.as_ref().is_some_and(|p| p.is_index_safe(index))
    }

    /// See [`Proofs::is_update_safe`].
    pub fn is_update_safe(&self, s: &Stmt) -> bool {
        match (&self.0, &s.kind) {
            (Some(proofs), _) => proofs.is_update_safe(s),
            (None, StmtKind::AssignOp(op, _, by)) => is_easy(*op, by),
            _ => false,
        }
    }

    /// See [`Proofs::range`]. Also `None` when nothing is certain.
    pub fn range(&self, e: &Expr) -> Option<Range> {
        match (&self.0, &e.kind) {
            (Some(proofs), _) => proofs.range(e),
            (None, ExprKind::Const(Const::Int(n))) => Some(Range {
                least: *n,
                greatest: *n,
            }),
            _ => None,
        }
    }
}

/// Dividing by a number that stands there can only fail for two of them.
fn is_easy(op: BinaryOp, by: &Expr) -> bool {
    matches!(op, BinaryOp::Div | BinaryOp::Rem)
        && matches!(by.kind, ExprKind::Const(Const::Int(n)) if n != 0 && n != -1)
}
