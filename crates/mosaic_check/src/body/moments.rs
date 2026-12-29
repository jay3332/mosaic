//! Arithmetic with moments: `clock.now() - started`, `now + 5min`.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{BinaryOp, Conversion, Expr, ExprKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast::BinaryOp as Op;

use super::Body;

impl Body<'_, '_> {
    /// The time between two moments, or the moment that is some time before or after one. Gives the operands back for
    /// everything else.
    pub(super) fn moments(
        &mut self,
        op: Op,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<Expr, Box<(Expr, Expr)>> {
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            _ => return Err(Box::new((left, right))),
        };
        let (moment, duration) = (left.ty, TypeTable::DURATION);
        let sum = |a: Expr, b: Expr| {
            let kind = ExprKind::Binary(ir, Box::new(a), Box::new(b));
            Expr::new(kind, TypeTable::FLOAT, span)
        };
        let retag = |e: Expr, ty: TyId| {
            let at = e.span;
            Expr::new(ExprKind::Convert(Conversion::Retag, Box::new(e)), ty, at)
        };
        // Both are stored in milliseconds.
        let number = |e: Expr| {
            let at = e.span;
            Expr::new(ExprKind::Field(Box::new(e), 0), TypeTable::FLOAT, at)
        };
        if !self.is_moment(moment) {
            return Err(Box::new((left, right)));
        }
        if op == Op::Sub && right.ty == moment {
            return Ok(retag(sum(number(left), number(right)), duration));
        }
        if right.ty == duration {
            let ms = sum(number(left), retag(right, TypeTable::FLOAT));
            return Ok(Expr::new(ExprKind::Struct(vec![ms]), moment, span));
        }
        Err(Box::new((left, right)))
    }

    pub(super) fn is_moment(&self, ty: TyId) -> bool {
        self.is_of_library(ty, "Instant")
    }

    pub(super) fn is_date(&self, ty: TyId) -> bool {
        self.is_of_library(ty, "Date")
    }

    fn is_of_library(&self, ty: TyId, name: &str) -> bool {
        let wanted = self.c.lang.structs.get(&Symbol::new(name));
        wanted.is_some_and(|id| matches!(self.c.kind(ty), Ty::Struct(of, _) if of == id))
    }
}
