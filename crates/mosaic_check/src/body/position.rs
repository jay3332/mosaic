//! Positions in lists and texts: any whole number is one.

use mosaic_base::Span;
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, IntTy, Stmt, StmtKind, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::call::after;
use crate::decl::Sig;

impl<'a> Body<'_, 'a> {
    /// Checks a position, and gives it as an `int`. One that no `int` holds becomes the nearest `int`, which is outside of
    /// every list as well.
    pub(super) fn position(&mut self, e: &'a ast::Expr) -> Expr {
        let value = self.value(e, Some(TypeTable::INT));
        let value = self.without_refinement(value);
        let Ty::Int(from) = *self.c.kind(value.ty) else {
            return self.convert(value, TypeTable::INT, e.span);
        };
        let ((least, greatest), (low, high)) = (from.range(), IntTy::I32.range());
        if low <= least && greatest <= high {
            return self.convert(value, TypeTable::INT, e.span);
        }
        let span = e.span;
        let mut before: Vec<Stmt> = Vec::new();
        let value = self.name_value(value, &mut before);
        let ty = value.ty;
        let narrow = Conversion::IntToInt;
        let mut position = expr(
            ExprKind::Convert(narrow, Box::new(value.clone())),
            TypeTable::INT,
            span,
        );
        let ends = [
            (BinaryOp::Lt, low, least < low),
            (BinaryOp::Gt, high, high < greatest),
        ];
        for (op, end, is_possible) in ends {
            if !is_possible {
                continue;
            }
            let end = |ty| expr(ExprKind::Const(Const::Int(end)), ty, span);
            let is_outside = ExprKind::Binary(op, Box::new(value.clone()), Box::new(end(ty)));
            let choice = ExprKind::If(
                Box::new(expr(is_outside, TypeTable::BOOL, span)),
                Box::new(end(TypeTable::INT)),
                Some(Box::new(position)),
            );
            position = expr(choice, TypeTable::INT, span);
        }
        debug_assert!(before.iter().all(|s| matches!(s.kind, StmtKind::Let(..))));
        after(before, position)
    }

    /// Checks an argument whose parameter has the type `ty`.
    pub(super) fn check_argument(
        &mut self,
        sig: &Sig,
        param: usize,
        e: &'a ast::Expr,
        ty: TyId,
    ) -> Expr {
        if self.is_position(sig, param) {
            self.position(e)
        } else {
            self.check(e, ty)
        }
    }

    /// Whether a parameter is a position in a list or text: those of `get`, `slice`, `insert` and `remove`.
    fn is_position(&self, sig: &Sig, param: usize) -> bool {
        let of = &sig.params[param];
        let is_named = matches!(of.name.as_str(), "index" | "start" | "end" | "at");
        is_named
            && of.ty == TypeTable::INT
            && self.c.project.is_std(of.span.file)
            && sig
                .this
                .is_some_and(|ty| matches!(self.c.kind(ty), Ty::List(_) | Ty::Str))
    }
}

fn expr(kind: ExprKind, ty: TyId, span: Span) -> Expr {
    Expr::new(kind, ty, span)
}
