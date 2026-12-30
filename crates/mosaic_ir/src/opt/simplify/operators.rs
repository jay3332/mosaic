//! Fields, text and operators.

use super::*;

impl Body<'_> {
    pub(super) fn field(&mut self, e: &mut Expr) {
        if let ExprKind::Field(a, i) = &mut e.kind {
            if let ExprKind::Local(id) = &a.kind
                && let Known::Parts(parts) = &self.known[id.index()]
            {
                e.kind = ExprKind::Local(parts[*i as usize]);
                self.replace_local(e);
                return;
            }
            self.expr(a);
            let i = *i as usize;
            if let ExprKind::Struct(parts) | ExprKind::Tuple(parts) = &mut a.kind {
                let others = |parts: &[Expr]| {
                    let mut others = parts.iter().enumerate().filter(|(j, _)| *j != i);
                    others.all(|(_, p)| self.cx.droppable(p))
                };
                if others(parts) {
                    *e = parts.swap_remove(i);
                    return;
                }
            }
            if let Some(value) = self.cx.fields.get(self.cx.program, a.ty, i as u32)
                && let Some(value) = to_expr(self.cx.program, value, e.ty, e.span)
            {
                // What the struct comes from may still stop the program.
                let mut before = Vec::new();
                if !self.droppable(a) {
                    before.push(Stmt {
                        span: a.span,
                        kind: StmtKind::Expr(take(a)),
                    });
                }
                *e = block(before, Some(value), e.ty, e.span);
                return;
            }
        }
        if !self.fold(e) {
            self.hoist(e);
        }
    }

    pub(super) fn text(&mut self, e: &mut Expr) {
        let ExprKind::Concat(parts) = &mut e.kind else {
            return;
        };
        let mut out: Vec<Expr> = Vec::with_capacity(parts.len());
        let mut add = |part: Expr| {
            if let ExprKind::Const(crate::Const::Str(b)) = &part.kind {
                if b.as_str().is_empty() {
                    return;
                }
                if let Some(ExprKind::Const(crate::Const::Str(a))) =
                    out.last_mut().map(|e| &mut e.kind)
                {
                    *a = Symbol::new(&format!("{a}{b}"));
                    return;
                }
            }
            out.push(part);
        };
        for part in parts.drain(..) {
            match part.kind {
                ExprKind::Concat(inner) => inner.into_iter().for_each(&mut add),
                _ => add(part),
            }
        }
        if out.len() == 1 {
            *e = out.remove(0);
        } else if out.is_empty() {
            e.kind = ExprKind::Const(crate::Const::Str("".into()));
        } else {
            *parts = out;
        }
    }

    /// Rules about operators that hold for every value, including NaN and negative zero, and that never leave out something that
    /// could stop the program.
    pub(super) fn operator(&self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Unary(UnaryOp::Not, a) if a.ty == TypeTable::BOOL => {
                let inner = take(a);
                *e = not(inner);
            }
            ExprKind::Convert(Conversion::ToString, a) if a.ty == TypeTable::STR => *e = take(a),
            ExprKind::Convert(c @ (Conversion::Refine | Conversion::Retag), a) => {
                if let ExprKind::Convert(d, b) = &mut a.kind
                    && c == d
                    && b.ty == e.ty
                {
                    *e = take(b);
                }
            }
            ExprKind::Convert(Conversion::Wrap, a) => e.kind = ExprKind::Some(Box::new(take(a))),
            ExprKind::Try { value, .. } => match &mut value.kind {
                ExprKind::Some(inner) => *e = take(inner),
                ExprKind::Variant(0, parts) if parts.len() == 1 => *e = parts.remove(0),
                _ => {}
            },
            ExprKind::Binary(op @ (BinaryOp::Gt | BinaryOp::Ge), a, b)
                if self.has_fewer(a, b, *op) && self.cx.droppable(a) =>
            {
                *e = boolean(false, e.span);
            }
            ExprKind::Binary(op, a, b) => {
                let types = &self.cx.program.types;
                let int = matches!(types.get(a.ty), Ty::Int(_));
                let is = |e: &Expr, n: i32| match &e.kind {
                    ExprKind::Const(crate::Const::Int(i)) => int && *i == i128::from(n),
                    ExprKind::Const(crate::Const::Float(f)) => {
                        !int && *f == f64::from(n) && f.is_sign_positive()
                    }
                    _ => false,
                };
                let (first, second) = match op {
                    BinaryOp::Add if int => (is(b, 0), is(a, 0)),
                    // `x - 0.0` keeps the sign of zero; `x + 0.0` doesn't.
                    BinaryOp::Sub => (is(b, 0), false),
                    BinaryOp::Mul => (is(b, 1), is(a, 1) && a.ty == b.ty),
                    BinaryOp::Div => (is(b, 1) && a.ty == e.ty && !self.is_dim(b.ty), false),
                    BinaryOp::BitOr | BinaryOp::BitXor => (is(b, 0), is(a, 0)),
                    BinaryOp::Shl | BinaryOp::Shr => (is(b, 0), false),
                    BinaryOp::Eq | BinaryOp::Ne if a.ty == TypeTable::BOOL => {
                        let keeps = *op == BinaryOp::Eq;
                        let (known, other) = match (as_bool(a), as_bool(b)) {
                            (Some(known), _) => (known, b),
                            (_, Some(known)) => (known, a),
                            _ => return,
                        };
                        let other = take(other);
                        *e = if known == keeps { other } else { not(other) };
                        return;
                    }
                    _ => return,
                };
                // Scaling a size in bytes rounds, even by one, only when it doesn't fit a double.
                if first && !(self.is_bytes(a.ty) && a.ty != b.ty) {
                    *e = take(a);
                } else if second {
                    *e = take(b);
                }
            }
            _ => {}
        }
    }

    /// Whether `rows.count > 200`, or the same with `>=`, never holds, because the list can't have as many.
    fn has_fewer(&self, count: &Expr, than: &Expr, op: BinaryOp) -> bool {
        let program = self.cx.program;
        let ExprKind::Call(func, _, values) = &count.kind else {
            return false;
        };
        let crate::FuncBody::Intrinsic(name) = &program.funcs[*func].body else {
            return false;
        };
        let (ExprKind::Const(crate::Const::Int(than)), [list]) = (&than.kind, &values[..]) else {
            return false;
        };
        if !name.as_str().eq_ignore_ascii_case("list.count") {
            return false;
        }
        let most = (self.cx.counts).most(program, self.cx.globals, self.cx.comp, list);
        let most = most.and_then(|most| i128::try_from(most).ok());
        most.is_some_and(|most| most < *than || most == *than && op == BinaryOp::Gt)
    }

    fn is_dim(&self, ty: TyId) -> bool {
        matches!(self.cx.program.types.get(ty), Ty::Dim(_))
    }

    fn is_bytes(&self, ty: TyId) -> bool {
        *self.cx.program.types.get(ty) == Ty::Dim(crate::Dim::Bytes)
    }
}

/// `!e`, without two in a row.
pub(super) fn not(mut e: Expr) -> Expr {
    match &mut e.kind {
        ExprKind::Unary(UnaryOp::Not, inner) => return take(inner),
        ExprKind::Binary(op @ BinaryOp::Eq, ..) => *op = BinaryOp::Ne,
        ExprKind::Binary(op @ BinaryOp::Ne, ..) => *op = BinaryOp::Eq,
        _ => {
            let span = e.span;
            return Expr::new(
                ExprKind::Unary(UnaryOp::Not, Box::new(e)),
                TypeTable::BOOL,
                span,
            );
        }
    }
    e
}
