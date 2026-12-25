//! Code for lanes of a kernel that is written as for single values: lanes have functions in place of operators, conditions and
//! conversions.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use super::ops::is_test;
use crate::decl::TypeDef;

const CHOOSE: &str = "`c.select(a, b)` has the value of `a` in each lane where `c` holds, and that of `b` in the others";

impl Body<'_, '_> {
    /// Whether this is a `Lanes<T>`.
    pub(super) fn is_lanes(&mut self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Opaque(_)) && self.show(ty).starts_with("Lanes<")
    }

    /// `.all(2)` for `2`, where the same value is needed in all lanes.
    pub(super) fn in_all_lanes(&mut self, lanes: TyId, value: &str) -> Option<String> {
        self.is_lanes(lanes).then(|| format!(".all({value})"))
    }

    /// Says what lanes have in place of an operator: `a.wrapping_mul(.all(2))` for `a * 2`.
    pub(super) fn with_lanes(
        &mut self,
        diagnostic: Diagnostic,
        op: ast::BinaryOp,
        (left, a): (&Expr, Span),
        (right, b): (&Expr, Span),
        span: Span,
    ) -> Option<Diagnostic> {
        if !self.is_lanes(left.ty) && !self.is_lanes(right.ty) {
            return None;
        }
        let names = match op {
            ast::BinaryOp::Add => ["add", "wrapping_add"],
            ast::BinaryOp::Sub => ["sub", "wrapping_sub"],
            ast::BinaryOp::Mul => ["mul", "wrapping_mul"],
            ast::BinaryOp::Div => ["div", ""],
            ast::BinaryOp::BitAnd => ["bit_and", ""],
            ast::BinaryOp::BitOr => ["bit_or", ""],
            ast::BinaryOp::BitXor => ["bit_xor", ""],
            ast::BinaryOp::Shl => ["shift_left", ""],
            ast::BinaryOp::Shr => ["shift_right", ""],
            _ => return Some(diagnostic.note("lanes have functions, and no operators")),
        };
        let name = names.into_iter().find(|name| {
            let name = Symbol::new(name);
            !self.c.value_members(left.ty, name, &self.env).is_empty()
        });
        let diagnostic = match name {
            Some(name) if name.starts_with("wrapping") => diagnostic.note(format!(
                "lanes have functions, and no operators, because each says what happens at the end of a type: `a.{name}(b)`"
            )),
            _ => diagnostic.note("lanes have functions, and no operators"),
        };
        let Some(name) = name else {
            return Some(diagnostic);
        };
        let other = self.c.text(b).to_owned();
        // How far bits are moved is one number.
        let is_one = self.is_lanes(right.ty) || name.starts_with("shift");
        let other = match is_one {
            true => other,
            false => format!(".all({other})"),
        };
        let place = self.c.text(a);
        let between = self.c.text(Span::new(a.file, a.end, b.start));
        let is_assigned = between.trim_start().starts_with(op.text()) && between.contains('=');
        let before = if is_assigned {
            format!("{place} = ")
        } else {
            String::new()
        };
        let new = format!("{before}{}.{name}({other})", self.as_object(a));
        Some(diagnostic.fix(FixStatus::Likely, format!("use `{name}`"), span, new))
    }

    /// Says what lanes have in place of `<`, `==`, `&&` and the like, in one error for all that is wrong with it since `reported`.
    pub(super) fn lanes_tested(
        &mut self,
        op: ast::BinaryOp,
        (a, b): (&ast::Expr, &ast::Expr),
        span: Span,
        reported: usize,
    ) -> Option<Expr> {
        use ast::BinaryOp as Op;
        if self.c.diagnostics.len() == reported
            || !is_test(op) && !matches!(op, Op::And | Op::Or)
            || op == Op::In
        {
            return None;
        }
        let left = self.type_at(a.span).unwrap_or(TypeTable::ERROR);
        let right = self.type_at(b.span).unwrap_or(TypeTable::ERROR);
        let lanes = [left, right].into_iter().find(|ty| self.is_lanes(*ty))?;
        let of = self.show(lanes);
        let found = self.c.diagnostics.split_off(reported);
        // With what the messages about the two sides say, because this one stands for them.
        let corrected = |this: &Self, side: &ast::Expr| {
            let mut known = this.in_lanes.iter().rev();
            known
                .find(|(at, _)| *at == side.span)
                .map(|(_, new)| new.clone())
        };
        let object = |this: &mut Self, side: &ast::Expr, ty| match this.is_lanes(ty) {
            true => corrected(this, side).unwrap_or_else(|| this.as_object(side.span)),
            false => format!("Lanes.all({})", this.c.text(side.span)),
        };
        let value = |this: &mut Self, side: &ast::Expr, ty| match this.is_lanes(ty) {
            true => corrected(this, side).unwrap_or_else(|| this.c.text(side.span).to_owned()),
            false => format!(".all({})", this.c.text(side.span)),
        };
        let (x, y) = (object(self, a, left), value(self, b, right));
        // `b < a`, for the operators that ask for the other order.
        let (y_first, x_after) = (object(self, b, right), value(self, a, left));
        let new = match op {
            Op::Eq => format!("{x}.equals({y})"),
            Op::Ne => format!("{x}.equals({y}).not()"),
            Op::Lt => format!("{x}.is_less({y})"),
            Op::Gt => format!("{y_first}.is_less({x_after})"),
            // Of two numbers without an order, neither is less.
            Op::Le if of.contains("float") => format!("{x}.is_less({y}).or({x}.equals({y}))"),
            Op::Ge if of.contains("float") => {
                format!("{y_first}.is_less({x_after}).or({x}.equals({y}))")
            }
            Op::Le => format!("{y_first}.is_less({x_after}).not()"),
            Op::Ge => format!("{x}.is_less({y}).not()"),
            Op::And => format!("{x}.and({y})"),
            _ => format!("{x}.or({y})"),
        };
        let is_about_it = |d: &Diagnostic| {
            [span, a.span, b.span].contains(&d.span)
                && matches!(
                    d.code,
                    "type.operator"
                        | "type.mismatch"
                        | "type.not_comparable"
                        | "type.not_equatable"
                )
        };
        self.c
            .diagnostics
            .extend(found.into_iter().filter(|d| !is_about_it(d)));
        self.no_operator(op.text(), &of, new, span);
        Some(self.tested_lanes(span))
    }

    /// `!c` for lanes. `false` if this isn't about them.
    pub(super) fn lanes_negated(&mut self, ty: TyId, operand: Span, span: Span) -> Option<Expr> {
        if !self.is_lanes(ty) {
            return None;
        }
        let of = self.show(ty);
        self.no_operator("!", &of, format!("{}.not()", self.as_object(operand)), span);
        Some(self.tested_lanes(span))
    }

    /// `-x` for lanes.
    pub(super) fn lanes_without_sign(
        &mut self,
        ty: TyId,
        operand: Span,
        span: Span,
    ) -> Option<Expr> {
        if !self.is_lanes(ty) {
            return None;
        }
        let of = self.show(ty);
        let new = match of.contains("float") {
            true => format!("{}.mul(.all(-1.0))", self.as_object(operand)),
            false => format!("Lanes.all(0).wrapping_sub({})", self.c.text(operand)),
        };
        self.no_operator("-", &of, new, span);
        Some(Expr::new(ExprKind::Error, ty, span))
    }

    fn no_operator(&mut self, sign: &str, of: &str, new: String, span: Span) {
        let message = format!("`{sign}` doesn't work on a `{of}`");
        self.in_lanes.push((span, new.clone()));
        self.report(
            Diagnostic::error("type.operator", span, message)
                .note("lanes have functions, and no operators")
                .fix(FixStatus::Likely, format!("write `{new}`"), span, new),
        );
    }

    /// What comes out of a test of lanes, after an error about it.
    fn tested_lanes(&mut self, span: Span) -> Expr {
        let ty = match self.c.lang.lanes {
            Some(lanes) => self
                .c
                .applied(TypeDef::Opaque(lanes), vec![TypeTable::BOOL]),
            None => TypeTable::ERROR,
        };
        Expr::new(ExprKind::Error, ty, span)
    }

    /// Reports lanes in place of a condition, once. `false` if this isn't about them.
    pub(super) fn lanes_as_condition(&mut self, value: &Expr, span: Span) -> bool {
        if !self.is_lanes(value.ty) {
            return false;
        }
        if !matches!(value.kind, ExprKind::Error) {
            let shown = self.show(value.ty);
            let message = format!("a condition is a `bool`, and this is a `{shown}`");
            self.report(Diagnostic::error("type.mismatch", span, message).note(CHOOSE));
            return true;
        }
        // The test alone, written for lanes, would be no condition either.
        let about = self.c.diagnostics.iter_mut().rev();
        if let Some(about) = about.into_iter().find(|d| d.span == span) {
            about.fixes.clear();
            about.notes.push(CHOOSE.into());
        }
        true
    }

    /// Reports `int(a)` for lanes, with the function that converts them.
    pub(super) fn lanes_converted(
        &mut self,
        value: &Expr,
        to: TyId,
        arg: Span,
        call: Span,
    ) -> Option<Expr> {
        if !self.is_lanes(value.ty) {
            return None;
        }
        let names: &[&str] = match self.c.kind(to) {
            Ty::Int(IntTy::I32) => &["to_int", "to_int_clamped"],
            Ty::Int(IntTy::I16) => &["to_int16", "to_int16_clamped"],
            Ty::Int(IntTy::U8) => &["to_uint8_clamped"],
            Ty::Float32 => &["to_float32"],
            _ => &[],
        };
        let has = |name: &&&str| {
            let name = Symbol::new(name);
            !self.c.value_members(value.ty, name, &self.env).is_empty()
        };
        let name = names.iter().find(has).copied();
        let (from, shown) = (self.show(value.ty), self.show(to));
        let message = format!("a `{from}` isn't one number, so it can't become a `{shown}`");
        let mut diagnostic = Diagnostic::error("type.conversion", call, message);
        if let Some(name) = name {
            let new = format!("{}.{name}()", self.as_object(arg));
            let title = format!("convert all lanes by `{name}`");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, call, new);
        }
        self.report(diagnostic);
        let ty = match self.c.lang.lanes {
            Some(lanes) => self.c.applied(TypeDef::Opaque(lanes), vec![to]),
            None => TypeTable::ERROR,
        };
        Some(Expr::new(ExprKind::Error, ty, call))
    }
}
