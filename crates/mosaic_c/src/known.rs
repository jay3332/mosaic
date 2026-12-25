//! What is certain about the numbers of a program, for builds that want to know it.
//!
//! Finding proofs takes most of the time of a release build. A build for development goes without them, so that a change is there sooner.

use mosaic_ir::proofs::{Proofs, Range};
use mosaic_ir::{BinaryOp, Const, Expr, ExprKind, Program, Stmt, StmtKind, Ty, TyId, UnaryOp};

/// Answers like [`Proofs`], and that nothing is certain where nobody looked.
pub struct Known<'p> {
    program: &'p Program,
    proofs: Option<Proofs<'p>>,
}

impl<'p> Known<'p> {
    /// Looks at the whole program, or not at all.
    pub fn of(program: &'p Program, wanted: bool) -> Self {
        Self {
            program,
            proofs: wanted.then(|| Proofs::of(program)),
        }
    }

    /// Whether an operation that is checked can't stop the program. See [`Proofs::is_safe`].
    pub fn is_safe(&self, e: &Expr) -> bool {
        match (&self.proofs, &e.kind) {
            (Some(_), ExprKind::Binary(op, a, by))
                if is_impossible(*op, is_number(a), self.bits(a.ty), by) =>
            {
                false
            }
            (Some(_), ExprKind::Unary(UnaryOp::Neg, of)) if is_number(of) => false,
            (Some(proofs), _) => proofs.is_safe(e),
            (None, ExprKind::Binary(op, _, by)) => is_easy(*op, by),
            _ => false,
        }
    }

    /// How many bits an integer has.
    fn bits(&self, ty: TyId) -> u32 {
        match self.program.types.get(ty) {
            Ty::Int(int) => int.bits(),
            Ty::Refined(id) => self.bits(self.program.refined[*id].base),
            _ => 64,
        }
    }

    /// See [`Proofs::is_index_safe`].
    pub fn is_index_safe(&self, index: &Expr) -> bool {
        self.proofs.as_ref().is_some_and(|p| p.is_index_safe(index))
    }

    /// See [`Proofs::is_update_safe`].
    pub fn is_update_safe(&self, s: &Stmt) -> bool {
        match (&self.proofs, &s.kind) {
            (Some(_), StmtKind::AssignOp(op, place, by))
                if is_impossible(*op, false, self.bits(place.ty), by) =>
            {
                false
            }
            (Some(proofs), _) => proofs.is_update_safe(s),
            (None, StmtKind::AssignOp(op, _, by)) => is_easy(*op, by),
            _ => false,
        }
    }

    /// See [`Proofs::range`]. Also `None` when nothing is certain.
    pub fn range(&self, e: &Expr) -> Option<Range> {
        match (&self.proofs, &e.kind) {
            (Some(proofs), _) => proofs.range(e),
            (None, ExprKind::Const(Const::Int(n))) => Some(Range {
                least: *n,
                greatest: *n,
            }),
            _ => None,
        }
    }
}

fn is_number(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Const(_))
}

/// Whether the numbers that stand there show that an operation stops: two of them, because the optimizer has done what it can, or one that never
/// works. Everything is safe in a place that is never reached, but a C compiler warns of these there too.
fn is_impossible(op: BinaryOp, is_first_number: bool, bits: u32, by: &Expr) -> bool {
    let ExprKind::Const(Const::Int(n)) = by.kind else {
        return false;
    };
    match op {
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => is_first_number,
        BinaryOp::Div | BinaryOp::Rem => n == 0 || n == -1 && is_first_number,
        BinaryOp::Shl | BinaryOp::Shr => !(0..i128::from(bits)).contains(&n),
        _ => false,
    }
}

/// Dividing by a number that stands there can only fail for two of them.
fn is_easy(op: BinaryOp, by: &Expr) -> bool {
    matches!(op, BinaryOp::Div | BinaryOp::Rem)
        && matches!(by.kind, ExprKind::Const(Const::Int(n)) if n != 0 && n != -1)
}
