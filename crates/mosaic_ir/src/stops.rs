//! Whether the condition of a refinement type could stop the program.
//!
//! It isn't true for a value with which it stops. Whoever asks for that has to catch the stop, which is slower than a plain call, and
//! can't take anything from what the condition did until then. Most conditions only compare, and need none of that.

use mosaic_base::{BitSet, Idx};

use crate::{
    BinaryOp, Const, Expr, ExprKind, FuncBody, FuncId, Program, Ty, TyId, UnaryOp, intrinsics,
    types_util::underlying,
    visit::{Visitor, read},
};

/// Whether running a condition could stop the program, as far as its code shows. `is_safe` says about an operation on integers or a call
/// of the library that it certainly doesn't, as [`Proofs::is_safe`](crate::proofs::Proofs::is_safe) does.
pub fn can_stop(program: &Program, condition: FuncId, is_safe: &dyn Fn(&Expr) -> bool) -> bool {
    let mut search = Search {
        program,
        is_safe,
        entered: BitSet::new(),
        left: BitSet::new(),
        globals: BitSet::new(),
        found: false,
    };
    search.func(condition);
    search.found
}

struct Search<'a> {
    program: &'a Program,
    is_safe: &'a dyn Fn(&Expr) -> bool,
    /// Functions that were looked into, and those of them of which nothing is left to look at.
    entered: BitSet,
    left: BitSet,
    globals: BitSet,
    found: bool,
}

impl Search<'_> {
    fn func(&mut self, id: FuncId) {
        let at = id.index();
        if !self.entered.insert(at) {
            // One that calls itself may do so too often.
            self.found |= !self.left.contains(at);
            return;
        }
        match &self.program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.func(self.program.kernels[*kernel].reference),
            _ => self.found = true,
        }
        self.left.insert(at);
    }

    fn stops(&mut self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Const(_)
            | ExprKind::Local(_)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Is(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Field(..)
            | ExprKind::Convert(..)
            | ExprKind::None
            | ExprKind::Some(_)
            | ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::List(_)
            | ExprKind::Unary(UnaryOp::Not, _) => false,
            ExprKind::Block(stmts, _) => !stmts.is_empty(),
            ExprKind::Global(id) => {
                if self.globals.insert(id.index()) {
                    self.expr(&self.program.globals[*id].value.expr);
                }
                false
            }
            ExprKind::Unary(UnaryOp::Neg, a) => !is_float(self.program, a.ty) && !(self.is_safe)(e),
            ExprKind::Binary(BinaryOp::Div | BinaryOp::Rem, _, by) if is_plain_divisor(by) => false,
            ExprKind::Binary(op, a, _) => {
                !never_stops(self.program, *op, a.ty) && !(self.is_safe)(e)
            }
            ExprKind::Call(id, ..) => match &self.program.funcs[*id].body {
                FuncBody::Intrinsic(name) => {
                    intrinsics::info(name.as_str()).stops && !(self.is_safe)(e)
                }
                _ => {
                    self.func(*id);
                    false
                }
            },
            _ => true,
        }
    }
}

impl Visitor for Search<'_> {
    fn expr(&mut self, e: &Expr) {
        if !self.found && self.stops(e) {
            self.found = true;
        }
        if !self.found {
            read::walk_expr(self, e);
        }
    }
}

/// An integer that every other one can be divided by.
fn is_plain_divisor(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Const(Const::Int(by)) if by != 0 && by != -1)
}

pub(crate) fn is_float(program: &Program, ty: TyId) -> bool {
    match program.types.get(underlying(program, ty)) {
        Ty::Float | Ty::Float32 => true,
        Ty::Dim(dim) => *dim != crate::Dim::Bytes,
        _ => false,
    }
}

/// Whether `a op b` with an `a` of this type never stops the program.
pub(crate) fn never_stops(program: &Program, op: BinaryOp, ty: TyId) -> bool {
    use BinaryOp::*;
    matches!(op, Eq | Ne | Lt | Le | Gt | Ge | BitAnd | BitOr | BitXor) || is_float(program, ty)
}
