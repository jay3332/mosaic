//! Arithmetic with `Point`, `float2`, `float3` and `float4`, part by part: `(a + b) * 0.5`.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{BinaryOp, Expr, ExprKind, StructId, Ty, TyId, TypeTable, UnaryOp};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::Body;
use super::call::after;

/// The library's structs that operators work on.
const VECTORS: [&str; 4] = ["Point", "float2", "float3", "float4"];

impl<'a> Body<'_, 'a> {
    /// The struct of a type that is one of [`VECTORS`].
    pub(super) fn vector(&self, ty: TyId) -> Option<StructId> {
        let Ty::Struct(id, _) = *self.c.kind(ty) else {
            return None;
        };
        let known = &self.c.lang.structs;
        let mut vectors = VECTORS.iter();
        let is_one = vectors.any(|name| known.get(&Symbol::new(name)) == Some(&id));
        is_one.then_some(id)
    }

    /// Whether two of them can be multiplied with each other. A product of two positions would have another unit.
    fn is_multiplied(&self, id: StructId) -> bool {
        self.c.program.structs[id].name != "Point"
    }

    /// `a + b`, `a - b`, `a * b`, and `*` and `/` with a number. Gives the operands back for everything else.
    pub(super) fn vectors(
        &mut self,
        op: Op,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<Expr, Box<(Expr, Expr)>> {
        let (a, b) = (self.vector(left.ty), self.vector(right.ty));
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            Op::Mul => BinaryOp::Mul,
            Op::Div => BinaryOp::Div,
            _ => return Err(Box::new((left, right))),
        };
        let mut before = Vec::new();
        match (a, b) {
            (Some(id), Some(other)) if id == other => {
                let is_sum = matches!(op, Op::Add | Op::Sub);
                if !is_sum && !(op == Op::Mul && self.is_multiplied(id)) {
                    return Err(Box::new((left, right)));
                }
                let ty = left.ty;
                let left = self.name_value(left, &mut before);
                let right = self.name_value(right, &mut before);
                let make = |s: &Self, i| {
                    let (a, b) = (s.part(id, &left, i), s.part(id, &right, i));
                    let ty = a.ty;
                    Expr::new(ExprKind::Binary(ir, Box::new(a), Box::new(b)), ty, span)
                };
                let whole = self.of_parts(id, ty, span, make);
                Ok(after(before, whole))
            }
            (Some(id), None) if matches!(op, Op::Mul | Op::Div) => {
                let number = match self.try_convert(right, TypeTable::FLOAT) {
                    Ok(number) => number,
                    Err(right) => return Err(Box::new((left, right))),
                };
                let left = self.name_value(left, &mut before);
                let number = self.name_value(number, &mut before);
                Ok(after(before, self.scaled(ir, id, &left, &number, span)))
            }
            (None, Some(id)) if op == Op::Mul => {
                let number = match self.try_convert(left, TypeTable::FLOAT) {
                    Ok(number) => number,
                    Err(left) => return Err(Box::new((left, right))),
                };
                let number = self.name_value(number, &mut before);
                let right = self.name_value(right, &mut before);
                Ok(after(before, self.scaled(ir, id, &right, &number, span)))
            }
            _ => Err(Box::new((left, right))),
        }
    }

    /// `-a`
    pub(super) fn negative_vector(&mut self, id: StructId, value: Expr, span: Span) -> Expr {
        let ty = value.ty;
        let mut before = Vec::new();
        let value = self.name_value(value, &mut before);
        let whole = self.of_parts(id, ty, span, |s, i| {
            let part = s.part(id, &value, i);
            let ty = part.ty;
            Expr::new(ExprKind::Unary(UnaryOp::Neg, Box::new(part)), ty, span)
        });
        after(before, whole)
    }

    /// Every part with the same number.
    fn scaled(&self, ir: BinaryOp, id: StructId, value: &Expr, number: &Expr, span: Span) -> Expr {
        self.of_parts(id, value.ty, span, |s, i| {
            let part = s.part(id, value, i);
            let ty = part.ty;
            let kind = ExprKind::Binary(ir, Box::new(part), Box::new(number.clone()));
            Expr::new(kind, ty, span)
        })
    }

    fn of_parts(
        &self,
        id: StructId,
        ty: TyId,
        span: Span,
        part: impl Fn(&Self, usize) -> Expr,
    ) -> Expr {
        let count = self.c.program.structs[id].fields.len();
        let parts = (0..count).map(|i| part(self, i)).collect();
        Expr::new(ExprKind::Struct(parts), ty, span)
    }

    fn part(&self, id: StructId, value: &Expr, i: usize) -> Expr {
        let ty = self.c.program.structs[id].fields[i].ty;
        let kind = ExprKind::Field(Box::new(value.clone()), i as u32);
        Expr::new(kind, ty, value.span)
    }

    /// Says what works instead of an operator between two values of which one is a vector.
    pub(super) fn about_vectors(
        &self,
        diagnostic: Diagnostic,
        op: Op,
        id: StructId,
        sides: [(TyId, &ast::Expr); 2],
    ) -> Diagnostic {
        // An `int` becomes a `float` by itself.
        let factors = match op {
            Op::Mul => &sides[..],
            Op::Div => &sides[1..],
            _ => &[],
        };
        for (ty, side) in factors {
            if matches!(self.c.kind(*ty), Ty::Int(_)) {
                return self.with_float(diagnostic, *ty, TypeTable::FLOAT, side.span);
            }
        }
        let name = self.c.program.structs[id].name;
        let between = match self.is_multiplied(id) {
            true => "`+`, `-` and `*`",
            false => "`+` and `-`",
        };
        diagnostic.note(format!(
            "{between} work between two `{name}`, and `*` and `/` with a `float`"
        ))
    }
}
