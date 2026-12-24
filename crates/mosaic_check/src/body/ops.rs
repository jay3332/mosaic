//! Operators.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    BinaryOp, Expr, ExprKind, IntTy, Iter, Pattern, PatternVar, Place, PlaceRoot, Stmt, StmtKind, Ty, TyId,
    TypeTable, UnaryOp,
};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::call::after;
use super::expr::dimension;
use super::infer::is_inert;
use super::{Body, Part, Want};
use crate::decl::Structural;
use crate::text::is_inside;

/// The left side of an operator: written, or already found, as in `t += e`.
struct Side<'a> {
    ast: &'a ast::Expr,
    found: Option<Expr>,
}

impl<'a> Body<'_, 'a> {
    pub(super) fn unary(
        &mut self,
        op: ast::UnaryOp,
        operand: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        match op {
            ast::UnaryOp::Neg => {
                if let ast::ExprKind::Number(number) = &operand.kind {
                    let value = self.number(number, true, span, want);
                    self.c.index.types.push((operand.span, value.ty));
                    return value;
                }
                let want = want.filter(|_| self.is_flexible(operand));
                let value = self.value(operand, want);
                let value = self.to_base(value);
                let ty = value.ty;
                match self.c.kind(ty) {
                    Ty::Error | Ty::Never => return value,
                    Ty::Int(int) if int.signed() => {}
                    Ty::Float | Ty::Float32 | Ty::Dim(_) => {}
                    _ => {
                        let shown = self.show(ty);
                        self.report(Diagnostic::error(
                            "type.operator",
                            span,
                            format!("a `{shown}` has no negative, so `-` doesn't work on it"),
                        ));
                        return self.error(span);
                    }
                }
                Expr::new(ExprKind::Unary(UnaryOp::Neg, Box::new(value)), ty, span)
            }
            ast::UnaryOp::Not => {
                let value = self.value(operand, None);
                let value = self.to_base(value);
                let ty = value.ty;
                match self.c.kind(ty) {
                    Ty::Error | Ty::Never => value,
                    Ty::Bool | Ty::Int(_) => {
                        Expr::new(ExprKind::Unary(UnaryOp::Not, Box::new(value)), ty, span)
                    }
                    _ => {
                        self.not_a_bool(ty, operand.span, "`!` works on a `bool`");
                        Expr::new(ExprKind::Error, TypeTable::BOOL, span)
                    }
                }
            }
        }
    }

    /// Something that isn't a `bool` where one is needed, with the test that is most likely meant.
    fn not_a_bool(&mut self, ty: TyId, span: Span, rule: &str) {
        if self.c.has_error(ty) {
            return;
        }
        let shown = self.show(ty);
        let text = self.c.text(span);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("{rule}, and this is a `{shown}`"),
        );
        if matches!(self.c.kind(ty), Ty::Optional(_)) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "test whether there is a value",
                span,
                format!("({text} != none)"),
            );
        }
        self.report(diagnostic);
    }

    /// A condition for `if`, `while`, a guard, `&&` and `||`.
    pub(super) fn condition(&mut self, e: &'a ast::Expr) -> Expr {
        let value = self.value(e, Some(TypeTable::BOOL));
        if self.fits(value.ty, TypeTable::BOOL) {
            return self.convert(value, TypeTable::BOOL, e.span);
        }
        let shown = self.show(value.ty);
        let text = self.c.text(e.span).to_string();
        let mut diagnostic = Diagnostic::error(
            "type.mismatch",
            e.span,
            format!("a condition is a `bool`, and this is a `{shown}`"),
        );
        let is_simple = text.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'));
        let test = match self.c.kind(value.ty) {
            Ty::Optional(_) => Some(("test whether there is a value", "!= none")),
            Ty::Int(_) => Some(("compare it with 0", "!= 0")),
            Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Str => {
                Some(("test whether it has something", ".count > 0"))
            }
            _ => None,
        };
        if let Some((title, test)) = test
            && is_simple
        {
            let space = if test.starts_with('.') { "" } else { " " };
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                title,
                e.span.at_end(),
                format!("{space}{test}"),
            );
        }
        self.report(diagnostic);
        Expr::new(ExprKind::Error, TypeTable::BOOL, e.span)
    }

    pub(super) fn binary(
        &mut self,
        op: Op,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        match op {
            Op::And | Op::Or => self.logic(op, a, b, span),
            Op::Coalesce => self.or_else(a, b, span, want),
            Op::In => self.contained_in(a, b, span),
            Op::Eq | Op::Ne => self.equality(op, a, b, span),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => self.comparison(op, a, b, span),
            _ => {
                let side = Side {
                    ast: a,
                    found: None,
                };
                self.arithmetic(op, side, b, span, want)
            }
        }
    }

    /// `a + b` for `a += b`, where `a` was found before.
    pub(super) fn binary_with(
        &mut self,
        op: Op,
        read: Expr,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) -> Expr {
        let side = Side {
            ast: a,
            found: Some(read),
        };
        self.arithmetic(op, side, b, span, None)
    }

    fn logic(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
        let left = self.condition(a);
        let before = self.flow.fork();
        self.assume(&left, op == Op::And);
        let right = self.condition(b);
        self.flow.back(before);
        let (left, right) = (Box::new(left), Box::new(right));
        let kind = if op == Op::And {
            ExprKind::And(left, right)
        } else {
            ExprKind::Or(left, right)
        };
        Expr::new(kind, TypeTable::BOOL, span)
    }

    // Arithmetic

    /// Finds both sides of an operator between numbers.
    fn numbers(&mut self, a: Side<'a>, b: &'a ast::Expr, want: Want) -> (Expr, Expr) {
        let a_flexible = a.found.is_none() && self.is_flexible(a.ast);
        let b_flexible = self.is_flexible(b);
        let left = |s: &mut Self, want: Want| match a.found.clone() {
            Some(found) => found,
            None => s.value(a.ast, want),
        };
        match (a_flexible, b_flexible) {
            (true, true) => {
                let want = want.map(|w| {
                    let below = self.c.below_optionals(w);
                    self.c.underlying(below)
                });
                let is_number = want.is_some_and(|w| self.is_number(w));
                let ty = Some(want.filter(|_| is_number).unwrap_or(TypeTable::INT));
                let left = left(self, ty);
                (left, self.value(b, ty))
            }
            (true, false) => {
                let right = self.value(b, None);
                let ty = self.type_beside(right.ty);
                (left(self, ty), right)
            }
            (false, true) => {
                let left = left(self, None);
                let ty = self.type_beside(left.ty);
                let right = self.value(b, ty);
                (left, right)
            }
            (false, false) => {
                // A `float` literal beside a `float32` is one too.
                if is_float_literal(b) {
                    let left = left(self, None);
                    let ty = self.c.underlying(left.ty);
                    let right = self.value(b, Some(ty).filter(|t| *t == TypeTable::FLOAT32));
                    return (left, right);
                }
                if a.found.is_none() && is_float_literal(a.ast) {
                    let right = self.value(b, None);
                    let ty = self.c.underlying(right.ty);
                    let ty = Some(ty).filter(|t| *t == TypeTable::FLOAT32);
                    return (left(self, ty), right);
                }
                let left = left(self, None);
                (left, self.value(b, None))
            }
        }
    }

    /// What integer literals become beside a value of a type.
    fn type_beside(&mut self, ty: TyId) -> Want {
        let base = self.c.underlying(ty);
        match self.c.kind(base) {
            Ty::Dim(_) => Some(TypeTable::FLOAT),
            Ty::Error => Some(TypeTable::ERROR),
            _ if self.is_number(base) => Some(base),
            _ => None,
        }
    }

    fn is_number(&self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Int(_) | Ty::Float | Ty::Float32)
    }

    fn arithmetic(
        &mut self,
        op: Op,
        a: Side<'a>,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        let a_ast = a.ast;
        if matches!(op, Op::Shl | Op::Shr) {
            return self.shift(op, a, b, span, want);
        }
        let (left, right) = self.numbers(a, b, want);
        let (left, right) = (self.to_base(left), self.to_base(right));
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return self.error(span);
        }
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            Op::Mul => BinaryOp::Mul,
            Op::Div => BinaryOp::Div,
            Op::Rem => BinaryOp::Rem,
            Op::BitAnd => BinaryOp::BitAnd,
            Op::BitOr => BinaryOp::BitOr,
            _ => BinaryOp::BitXor,
        };
        let (x, y) = (left.ty, right.ty);
        let make = |a: Expr, b: Expr, ty: TyId| {
            Expr::new(ExprKind::Binary(ir, Box::new(a), Box::new(b)), ty, span)
        };
        if matches!(op, Op::BitAnd | Op::BitOr | Op::BitXor) {
            if x == y && matches!(self.c.kind(x), Ty::Int(_)) {
                return make(left, right, x);
            }
            self.wrong_operands(op, &left, &right, a_ast, b, span);
            return self.error(span);
        }
        if x == y && self.is_number(x) {
            return make(left, right, x);
        }
        if x == TypeTable::STR && y == TypeTable::STR && op == Op::Add {
            let mut parts = match left.kind {
                ExprKind::Concat(parts) => parts,
                _ => vec![left],
            };
            parts.push(right);
            return Expr::new(ExprKind::Concat(parts), TypeTable::STR, span);
        }
        match self.dimensions(op, left, right, span) {
            Ok(value) => value,
            Err((left, right)) => {
                self.wrong_operands(op, &left, &right, a_ast, b, span);
                self.error(span)
            }
        }
    }

    /// Arithmetic with dimensions, in the order of the table of chapter 4.
    fn dimensions(
        &mut self,
        op: Op,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<Expr, (Expr, Expr)> {
        let (x, y) = (left.ty, right.ty);
        let a_dim = dimension(self.c.kind(x)).is_some();
        let b_dim = dimension(self.c.kind(y)).is_some();
        let ratio = TypeTable::RATIO;
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            Op::Mul => BinaryOp::Mul,
            Op::Div => BinaryOp::Div,
            _ => BinaryOp::Rem,
        };
        let make = |a: Expr, b: Expr, ty: TyId| {
            Expr::new(ExprKind::Binary(ir, Box::new(a), Box::new(b)), ty, span)
        };
        let is_sum = matches!(op, Op::Add | Op::Sub | Op::Rem);
        if is_sum && a_dim && x == y {
            return Ok(make(left, right, x));
        }
        // The number that a factor is.
        let factor = |s: &mut Self, value: Expr| s.try_convert(value, TypeTable::FLOAT);
        match op {
            Op::Mul | Op::Div if a_dim && (!b_dim || y == ratio) && !(op == Op::Div && x == y) => {
                match factor(self, right) {
                    Ok(right) => Ok(make(left, right, x)),
                    Err(right) => Err((left, right)),
                }
            }
            Op::Mul if b_dim && (!a_dim || x == ratio) => match factor(self, left) {
                Ok(left) => {
                    let ty = y;
                    // The dimension stands on the left in the intermediate representation, and is still evaluated second.
                    let mut before = Vec::new();
                    let left = if is_inert(&right) || is_inert(&left) {
                        left
                    } else {
                        self.name_value(left, &mut before)
                    };
                    Ok(after(before, make(right, left, ty)))
                }
                Err(left) => Err((left, right)),
            },
            Op::Div if a_dim && x == y => Ok(make(left, right, TypeTable::FLOAT)),
            _ if x == ratio && !b_dim || y == ratio && !a_dim => {
                let left = match factor(self, left) {
                    Ok(left) => left,
                    Err(left) => return Err((left, right)),
                };
                match factor(self, right) {
                    Ok(right) => Ok(make(left, right, TypeTable::FLOAT)),
                    Err(right) => Err((left, right)),
                }
            }
            _ => Err((left, right)),
        }
    }

    /// An operator with a side that never gives a value.
    fn never_both(&mut self, left: Expr, right: Expr, span: Span) -> Expr {
        let stmt = |value: Expr| Stmt {
            span: value.span,
            kind: StmtKind::Expr(value),
        };
        Expr::new(
            ExprKind::Block(vec![stmt(left), stmt(right)], None),
            TypeTable::NEVER,
            span,
        )
    }

    fn shift(&mut self, op: Op, a: Side<'a>, b: &'a ast::Expr, span: Span, want: Want) -> Expr {
        let left = match a.found {
            Some(found) => found,
            None => self.value(a.ast, want.filter(|_| self.is_flexible(a.ast))),
        };
        let left = self.to_base(left);
        let right = self.value(b, Some(TypeTable::INT));
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return self.error(span);
        }
        let ty = left.ty;
        if !matches!(self.c.kind(ty), Ty::Int(_)) || !self.fits(right.ty, TypeTable::INT) {
            self.wrong_operands(op, &left, &right, a.ast, b, span);
            return self.error(span);
        }
        let right = self.convert(right, TypeTable::INT, b.span);
        let ir = if op == Op::Shl { BinaryOp::Shl } else { BinaryOp::Shr };
        Expr::new(ExprKind::Binary(ir, Box::new(left), Box::new(right)), ty, span)
    }

    /// An operator between types that it doesn't work on.
    fn wrong_operands(
        &mut self,
        op: Op,
        left: &Expr,
        right: &Expr,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) {
        let (x, y) = (left.ty, right.ty);
        let (from, to) = (self.show(x), self.show(y));
        let sign = op.text();
        let message = if x == y {
            format!("`{sign}` doesn't work on a `{from}`")
        } else {
            // The type of a literal is only the one that was tried.
            let named = |e: &ast::Expr, ty: &str| match &e.kind {
                ast::ExprKind::Number(n) if n.unit.is_none() => "a number".to_string(),
                _ => format!("a `{ty}`"),
            };
            format!("`{sign}` doesn't work between {} and {}", named(a, &from), named(b, &to))
        };
        let mut diagnostic = Diagnostic::error("type.operator", span, message);
        let (kx, ky) = (self.c.kind(x).clone(), self.c.kind(y).clone());
        let below_x = self.c.below_optionals(x);
        let below_y = self.c.below_optionals(y);
        let wrap = |c: &Self, e: &ast::Expr, name: &str| {
            let text = c.c.text(e.span);
            let inner = text
                .strip_prefix('(')
                .and_then(|t| t.strip_suffix(')'))
                .filter(|_| matches!(e.kind, ast::ExprKind::Paren(_)))
                .unwrap_or(text);
            format!("{name}({inner})")
        };
        let is_text = x == TypeTable::STR || y == TypeTable::STR;
        if is_text && op == Op::Add && below_x != TypeTable::ERROR {
            let other = if x == TypeTable::STR { b } else { a };
            let value = self.c.text(other.span).to_string();
            diagnostic = diagnostic.note(format!(
                "other values go into a text with an interpolation: `\"…${{{value}}}\"`"
            ));
            if let Some(new) = self.as_interpolation(a, b, x == TypeTable::STR) {
                diagnostic = diagnostic.fix(FixStatus::Likely, "use an interpolation", span, new);
            }
        } else if below_x != x || below_y != y {
            let side = if below_x != x { a } else { b };
            diagnostic = diagnostic
                .label(side.span, "this can be `none`")
                .note("`??` gives another value in that case, and `if let` tests it");
        } else if self.is_growing(left)
            && let Some(fix) = self.start_as(left, y)
        {
            diagnostic.fixes.push(fix);
        } else if self.is_growing(right)
            && let Some(fix) = self.start_as(right, x)
        {
            diagnostic.fixes.push(fix);
        } else {
            match (&kx, &ky) {
                (Ty::List(_), Ty::List(_)) if op == Op::Add => {
                    let (l, r) = (self.c.text(a.span), self.c.text(b.span));
                    let new = format!("{l}.concat({r})");
                    diagnostic = diagnostic.fix(FixStatus::Likely, "use `concat`", span, new);
                }
                (Ty::Int(int), Ty::Float | Ty::Float32 | Ty::Dim(_))
                    if *int == IntTy::I32 || int.bits() < 32 =>
                {
                    if matches!(ky, Ty::Dim(_)) {
                        diagnostic = self.dimension_note(diagnostic, y, a, x);
                    } else {
                        let name = if matches!(ky, Ty::Float32) { "float32" } else { "float" };
                        let new = wrap(self, a, name);
                        diagnostic = diagnostic.fix(
                            FixStatus::Certain,
                            format!("make the `{from}` a `{name}`"),
                            a.span,
                            new,
                        );
                    }
                }
                (Ty::Float | Ty::Float32 | Ty::Dim(_), Ty::Int(int))
                    if *int == IntTy::I32 || int.bits() < 32 =>
                {
                    if matches!(kx, Ty::Dim(_)) {
                        diagnostic = self.dimension_note(diagnostic, x, b, y);
                    } else {
                        let name = if matches!(kx, Ty::Float32) { "float32" } else { "float" };
                        let new = wrap(self, b, name);
                        diagnostic = diagnostic.fix(
                            FixStatus::Certain,
                            format!("make the `{to}` a `{name}`"),
                            b.span,
                            new,
                        );
                    }
                }
                (Ty::Int(p), Ty::Int(q)) => {
                    let ((a_low, a_high), (b_low, b_high)) = (p.range(), q.range());
                    let (side, name) = if b_low <= a_low && a_high <= b_high {
                        (a, &to)
                    } else if a_low <= b_low && b_high <= a_high {
                        (b, &from)
                    } else {
                        self.report(diagnostic.note("both sides must have the same integer type"));
                        return;
                    };
                    let new = wrap(self, side, name);
                    diagnostic = diagnostic.fix(
                        FixStatus::Certain,
                        format!("make both a `{name}`"),
                        side.span,
                        new,
                    );
                }
                (Ty::Int(_), Ty::Float | Ty::Dim(_)) | (Ty::Float | Ty::Dim(_), Ty::Int(_)) => {
                    diagnostic = diagnostic.note("`to_float()` gives the nearest `float`");
                }
                (Ty::Dim(_), Ty::Dim(_)) => {
                    diagnostic = diagnostic.note(if x == y {
                        "a product of two of them would have another unit; multiply by a number"
                    } else {
                        "numbers with different units don't mix"
                    });
                }
                (Ty::Dim(_), Ty::Float | Ty::Float32) => {
                    diagnostic = self.dimension_note(diagnostic, x, b, y);
                }
                (_, Ty::Dim(_)) if matches!(op, Op::Div | Op::Rem) => {
                    diagnostic = diagnostic.note(format!("only a `{to}` can be divided by a `{to}`"));
                }
                (Ty::Float | Ty::Float32, Ty::Dim(_)) => {
                    diagnostic = self.dimension_note(diagnostic, y, a, x);
                }
                _ => {}
            }
        }
        self.report(diagnostic);
    }

    /// Whether a value is the variable that is being assigned to.
    fn is_growing(&self, value: &Expr) -> bool {
        matches!(value.kind, ExprKind::Local(local) if self.growing == Some(local))
    }

    /// A sum of a dimension and a number, which stands at `other` and has the type `ty`.
    fn dimension_note(
        &mut self,
        diagnostic: Diagnostic,
        dimension: TyId,
        other: &ast::Expr,
        ty: TyId,
    ) -> Diagnostic {
        let unit = super::call::unit_word(dimension).trim_start_matches('1');
        let name = self.show(dimension);
        if let ast::ExprKind::Number(_) = other.kind {
            return diagnostic.fix(
                FixStatus::Likely,
                format!("give the number the unit `{unit}`"),
                other.span.at_end(),
                unit,
            );
        }
        let text = self.c.text(other.span);
        if matches!(dimension, TypeTable::PX | TypeTable::FR | TypeTable::DEG)
            && self.fits(ty, TypeTable::FLOAT)
        {
            return diagnostic.fix(
                FixStatus::Likely,
                format!("make the number a `{name}`"),
                other.span,
                format!("{name}({text})"),
            );
        }
        diagnostic.note(format!("only another `{name}` can be added to a `{name}`"))
    }

    /// `"a" + b` as one text, where one side is a literal without a line break.
    fn as_interpolation(
        &self,
        a: &ast::Expr,
        b: &ast::Expr,
        text_first: bool,
    ) -> Option<String> {
        let (literal, value) = if text_first { (a, b) } else { (b, a) };
        let ast::ExprKind::Str(_) = &literal.kind else {
            return None;
        };
        let literal = self.c.text(literal.span);
        let value = self.c.text(value.span);
        if value.contains(['"', '\n']) || literal.starts_with("\"\"\"") {
            return None;
        }
        let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
        Some(if text_first {
            format!("\"{inner}${{{value}}}\"")
        } else {
            format!("\"${{{value}}}{inner}\"")
        })
    }

    // Comparing

    /// Both sides of a comparison, with a type in common, or `None` after a report.
    fn alike(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr) -> Option<(Expr, Expr)> {
        let (left, right) = match (self.is_flexible(a), self.is_flexible(b)) {
            (true, false) => {
                let right = self.value(b, None);
                let left = self.beside(a, right.ty);
                (left, right)
            }
            (false, true) => {
                let left = self.value(a, None);
                let right = self.beside(b, left.ty);
                (left, right)
            }
            (true, true) => {
                let (mut values, ty) = self.joined(&[a, b], None);
                if ty == TypeTable::ERROR {
                    return None;
                }
                let right = values.pop()?;
                return Some((values.pop()?, right));
            }
            (false, false) => {
                let left = self.value(a, None);
                let is_narrow = is_float_literal(b) && self.c.underlying(left.ty) == TypeTable::FLOAT32;
                let right = self.value(b, is_narrow.then_some(TypeTable::FLOAT32));
                (left, right)
            }
        };
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return None;
        }
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return Some((left, right));
        }
        let ratio = |s: &Self, ty: TyId| s.c.underlying(ty) == TypeTable::RATIO;
        let float = |s: &Self, ty: TyId| s.c.underlying(ty) == TypeTable::FLOAT;
        let joined = if ratio(self, left.ty) && float(self, right.ty)
            || float(self, left.ty) && ratio(self, right.ty)
        {
            Some(TypeTable::FLOAT)
        } else {
            self.join_two(left.ty, right.ty)
        };
        let Some(ty) = joined else {
            self.not_alike(op, &left, &right, a, b);
            return None;
        };
        let left = self.convert(left, ty, a.span);
        Some((left, self.convert(right, ty, b.span)))
    }

    /// A flexible side of a comparison, beside a value of a type.
    fn beside(&mut self, e: &'a ast::Expr, ty: TyId) -> Expr {
        if self.c.has_error(ty) {
            return self.value(e, Some(TypeTable::ERROR));
        }
        if super::expr::can_be_none(e) && !matches!(self.c.kind(ty), Ty::Optional(_)) {
            let shown = self.show(ty);
            self.report(Diagnostic::error(
                "type.not_optional",
                e.span,
                format!("the other side is a `{shown}`, which is never `none`"),
            ));
            return self.error(e.span);
        }
        // Integer literals beside a dimension stay numbers, so that the message is about the comparison.
        let base = self.c.underlying(ty);
        if matches!(e.kind, ast::ExprKind::Number(_)) && matches!(self.c.kind(base), Ty::Dim(_)) {
            let want = (base == TypeTable::RATIO).then_some(TypeTable::FLOAT);
            return self.value(e, want);
        }
        self.value(e, Some(ty))
    }

    fn not_alike(&mut self, op: Op, left: &Expr, right: &Expr, a: &ast::Expr, b: &ast::Expr) {
        let (x, y) = (self.show(left.ty), self.show(right.ty));
        let span = a.span.to(b.span);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("`{}` can't compare a `{x}` with a `{y}`", op.text()),
        );
        // One side converts to the other.
        for (value, ty, e, name) in [(left, right.ty, a, &y), (right, left.ty, b, &x)] {
            let is_number = matches!(self.c.kind(self.c.underlying(ty)), Ty::Int(_) | Ty::Float | Ty::Float32);
            if is_number && self.fits(value.ty, ty) {
                let text = self.c.text(e.span);
                diagnostic = diagnostic.fix(
                    FixStatus::Certain,
                    format!("make it a `{name}`"),
                    e.span,
                    format!("{name}({text})"),
                );
                break;
            }
            if let ast::ExprKind::Number(_) = e.kind
                && let Ty::Dim(_) = self.c.kind(self.c.underlying(ty))
            {
                let unit = super::call::unit_word(self.c.underlying(ty)).trim_start_matches('1');
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("give the number the unit `{unit}`"),
                    e.span.at_end(),
                    unit,
                );
                break;
            }
        }
        self.report(diagnostic);
    }

    fn equality(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
        // `x == none` works for every optional.
        for (value, none) in [(a, b), (b, a)] {
            if !is_none(none) || is_none(value) {
                continue;
            }
            let found = self.value(value, None);
            if self.c.has_error(found.ty) {
                return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
            }
            if !matches!(self.c.kind(found.ty), Ty::Optional(_) | Ty::Never) {
                let shown = self.show(found.ty);
                self.report(Diagnostic::error(
                    "type.not_optional",
                    value.span,
                    format!("this is a `{shown}`, which is never `none`"),
                ));
                return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
            }
            self.c.index.types.push((none.span, found.ty));
            let test = Expr::new(
                ExprKind::Is(Box::new(found), Box::new(Pattern::None)),
                TypeTable::BOOL,
                span,
            );
            return if op == Op::Eq { test } else { not(test) };
        }
        let Some((left, right)) = self.alike(op, a, b) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        if !self.c.has(left.ty, Structural::Equatable, &self.env) {
            let shown = self.show(left.ty);
            let mut diagnostic = Diagnostic::error(
                "type.not_equatable",
                span,
                format!("two values of type `{shown}` can't be compared with `{}`", op.text()),
            );
            if let Some(part) = self.c.culprit(left.ty, Structural::Equatable, &self.env) {
                diagnostic = diagnostic.note(format!("it holds a `{}`", self.show(part)));
            } else if let Ty::Param(_, name) = self.c.kind(left.ty) {
                diagnostic = diagnostic.note(format!("a bound says that it can: `{name}: Equatable`"));
            }
            self.report(diagnostic);
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        let ir = if op == Op::Eq { BinaryOp::Eq } else { BinaryOp::Ne };
        Expr::new(
            ExprKind::Binary(ir, Box::new(left), Box::new(right)),
            TypeTable::BOOL,
            span,
        )
    }

    fn comparison(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
        let Some((left, right)) = self.alike(op, a, b) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        if !self.must_be_comparable(left.ty, span) {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        self.compare(op, left, right, span)
    }

    fn must_be_comparable(&mut self, ty: TyId, span: Span) -> bool {
        if self.c.is_comparable(ty, &self.env) {
            return true;
        }
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "type.not_comparable",
            span,
            format!("values of type `{shown}` have no order, because it isn't `Comparable`"),
        );
        diagnostic = match self.c.kind(ty) {
            Ty::Param(_, name) => {
                diagnostic.note(format!("a bound says that they have: `{name}: Comparable`"))
            }
            Ty::Optional(_) => diagnostic.note("`??` or `if let` take care of `none` first"),
            Ty::Struct(..) | Ty::Enum(..) => diagnostic.note(format!(
                "`extend {shown}: Comparable {{ func compare(other: {shown}) -> Order … }}` gives them one"
            )),
            _ => diagnostic,
        };
        self.report(diagnostic);
        false
    }

    /// `<` and the others, for two values of the same type that has an order.
    pub(super) fn compare(&mut self, op: Op, left: Expr, right: Expr, span: Span) -> Expr {
        // A refinement type is ordered like its base.
        let (left, right) = (self.to_base(left), self.to_base(right));
        let ty = left.ty;
        let is_primitive = matches!(
            self.c.kind(ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char | Ty::Str | Ty::Bool
        );
        if is_primitive {
            let ir = match op {
                Op::Lt => BinaryOp::Lt,
                Op::Le => BinaryOp::Le,
                Op::Gt => BinaryOp::Gt,
                _ => BinaryOp::Ge,
            };
            return Expr::new(
                ExprKind::Binary(ir, Box::new(left), Box::new(right)),
                TypeTable::BOOL,
                span,
            );
        }
        let (Some(of), Some(order)) = (self.c.lang.comparable, self.c.lang.order) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        let func = self.c.program.traits[of].methods[0];
        self.effect(crate::effects::EffectKind::Call(func), span);
        let order_ty = self.c.ty(Ty::Enum(order, Vec::new()));
        let compared = Expr::new(
            ExprKind::CallTrait {
                of,
                args: Vec::new(),
                method: 0,
                self_ty: ty,
                type_args: Vec::new(),
                values: vec![left, right],
            },
            order_ty,
            span,
        );
        // `<=` is `!(… is .greater)`.
        let (case, holds) = match op {
            Op::Lt => ("less", true),
            Op::Gt => ("greater", true),
            Op::Le => ("greater", false),
            _ => ("less", false),
        };
        let cases = &self.c.program.enums[order].cases;
        let case = cases.iter().position(|c| c.name == case).unwrap_or(0) as u32;
        let test = Expr::new(
            ExprKind::Is(
                Box::new(compared),
                Box::new(Pattern::Variant(case, Vec::new())),
            ),
            TypeTable::BOOL,
            span,
        );
        if holds { test } else { not(test) }
    }

    // Membership

    fn contained_in(&mut self, x: &'a ast::Expr, s: &'a ast::Expr, span: Span) -> Expr {
        let failed = Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        let mut inner = s;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Range {
            exclusive,
            start,
            end,
        } = &inner.kind
        {
            return self.in_range(x, start, end, *exclusive, span);
        }
        // Items such as `.name` take on the type of what is looked for.
        let mut found = None;
        let mut want = None;
        if self.is_flexible(s) && !self.is_flexible(x) {
            let value = self.value(x, None);
            want = Some(if self.c.has_error(value.ty) {
                TypeTable::ERROR
            } else {
                self.c.list(value.ty)
            });
            found = Some(value);
        }
        let place = self.value(s, want);
        let place = self.to_base(place);
        let (item, needed) = match self.c.kind(place.ty) {
            Ty::Error => {
                if found.is_none() {
                    self.value(x, Some(TypeTable::ERROR));
                }
                return failed;
            }
            Ty::List(item) => (*item, Structural::Equatable),
            Ty::Set(item) | Ty::Map(item, _) => (*item, Structural::Hashable),
            _ => {
                let shown = self.show(place.ty);
                let mut diagnostic = Diagnostic::error(
                    "type.operator",
                    s.span,
                    format!("`in` looks into a list, a set, the keys of a map or a range, and this is a `{shown}`"),
                );
                if place.ty == TypeTable::STR {
                    let (part, text) = (self.c.text(x.span), self.c.text(s.span));
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        "use `contains`",
                        span,
                        format!("{text}.contains({part})"),
                    );
                }
                self.report(diagnostic);
                self.value(x, None);
                return failed;
            }
        };
        let value = match found {
            Some(value) => self.convert(value, item, x.span),
            None => self.check(x, item),
        };
        if self.c.has_error(value.ty) || self.c.has_error(place.ty) {
            return failed;
        }
        if !self.c.has(item, needed, &self.env) {
            let shown = self.show(item);
            self.report(Diagnostic::error(
                "type.not_equatable",
                span,
                format!("two values of type `{shown}` can't be compared, so nothing can be found"),
            ));
            return failed;
        }
        let Some(func) = self.c.func_named(place.ty, "contains") else {
            return failed;
        };
        // What is looked for is evaluated first.
        let mut before = Vec::new();
        let value = if is_inert(&place) {
            value
        } else {
            self.name_value(value, &mut before)
        };
        let type_args = match self.c.kind(place.ty) {
            Ty::Map(k, v) => vec![*k, *v],
            _ => vec![item],
        };
        self.mention(crate::checker::Mention::Func(func), span);
        let call = Expr::new(
            ExprKind::Call(func, type_args, vec![place, value]),
            TypeTable::BOOL,
            span,
        );
        after(before, call)
    }

    /// `x in a..b`: `x`, `a` and `b` once each, in this order.
    fn in_range(
        &mut self,
        x: &'a ast::Expr,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        exclusive: bool,
        span: Span,
    ) -> Expr {
        let failed = Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        let sides = [x, start, end];
        let (values, ty) = self.together(&sides);
        if ty == TypeTable::ERROR || values.iter().any(|v| self.c.has_error(v.ty)) {
            return failed;
        }
        if !self.must_be_comparable(ty, span) {
            return failed;
        }
        let mut before = Vec::new();
        let values: Vec<Expr> = values
            .into_iter()
            .map(|v| match v.kind {
                // Used twice, or evaluated only sometimes.
                ExprKind::Local(_) => v,
                _ => self.name_value(v, &mut before),
            })
            .collect();
        let [value, low, high] = &values[..] else {
            return failed;
        };
        let above = self.compare(Op::Le, low.clone(), value.clone(), span);
        let how = if exclusive { Op::Lt } else { Op::Le };
        let below = self.compare(how, value.clone(), high.clone(), span);
        let both = Expr::new(
            ExprKind::And(Box::new(above), Box::new(below)),
            TypeTable::BOOL,
            span,
        );
        after(before, both)
    }

    /// Several values with one type, where literals follow the others: also `1` beside a `float`, and a ratio.
    fn together(&mut self, sides: &[&'a ast::Expr]) -> (Vec<Expr>, TyId) {
        let mut found: Vec<Option<Expr>> = Vec::new();
        let mut parts = Vec::new();
        for side in sides {
            if self.is_flexible(side) {
                found.push(None);
                continue;
            }
            let value = self.value(side, None);
            parts.push(Part {
                ty: value.ty,
                span: side.span,
            });
            found.push(Some(value));
        }
        if parts.is_empty() {
            return self.joined(sides, None);
        }
        let ty = self.join(&parts);
        if ty == TypeTable::ERROR {
            return (Vec::new(), ty);
        }
        let values = sides.iter().zip(found).map(|(side, found)| match found {
            Some(value) => self.convert(value, ty, side.span),
            None => self.check(side, ty),
        });
        (values.collect(), ty)
    }

    /// `a..b` where a list is meant.
    pub(super) fn range_list(
        &mut self,
        exclusive: bool,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        let Some((start, end, ty)) = self.range_ends(start, end, span, want) else {
            return self.error(span);
        };
        let list = self.c.list(ty);
        // `{ var out: List<T> = []; for i in a..b { out.push(i) }; out }`
        let Some(push) = self.c.func_named(list, "push") else {
            return self.error(span);
        };
        let out = self.temporary(list, span);
        self.frame().locals[out].mutable = true;
        let item = self.temporary(ty, span);
        let empty = Expr::new(ExprKind::List(Vec::new()), list, span);
        let place = Place {
            root: PlaceRoot::Local(out),
            path: Vec::new(),
            ty: list,
        };
        let value = Expr::new(ExprKind::Local(item), ty, span);
        let add = Expr::new(
            ExprKind::CallMut(push, vec![ty], Box::new(place), vec![value]),
            TypeTable::VOID,
            span,
        );
        let stmt = |kind| Stmt { kind, span };
        let body = ExprKind::Block(vec![stmt(StmtKind::Expr(add))], None);
        let fill = StmtKind::For {
            pattern: Pattern::Bind(PatternVar::Local(item)),
            iter: Iter::Range {
                start,
                end,
                exclusive,
            },
            body: Expr::new(body, TypeTable::VOID, span),
        };
        let result = Expr::new(ExprKind::Local(out), list, span);
        let stmts = vec![stmt(StmtKind::Let(out, empty)), stmt(fill)];
        Expr::new(ExprKind::Block(stmts, Some(Box::new(result))), list, span)
    }

    /// Both ends of a range of integers.
    pub(super) fn range_ends(
        &mut self,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Option<(Expr, Expr, TyId)> {
        let item = want.and_then(|w| match self.c.kind(self.c.below_optionals(w)) {
            Ty::List(item) => Some(*item),
            _ => None,
        });
        let item = item.filter(|i| matches!(self.c.kind(*i), Ty::Int(_)));
        let both_flexible = self.is_flexible(start) && self.is_flexible(end);
        let (mut values, ty) = match item {
            Some(item) if both_flexible => self.joined(&[start, end], Some(item)),
            _ => self.together(&[start, end]),
        };
        if ty == TypeTable::ERROR {
            return None;
        }
        let end_value = values.pop()?;
        let start_value = values.pop()?;
        let base = self.c.underlying(ty);
        if !matches!(self.c.kind(base), Ty::Int(_)) {
            let shown = self.show(ty);
            self.report(
                Diagnostic::error(
                    "type.range",
                    span,
                    format!("a range of `{shown}` has no list of values, only one of integers has"),
                )
                .note("`x in a..b` tests whether a value is between two others"),
            );
            return None;
        }
        let start_value = self.to_base(start_value);
        Some((start_value, self.to_base(end_value), base))
    }

    // Indexes

    /// `a[i]`
    pub(super) fn index(&mut self, of: Expr, index: &'a ast::Expr, span: Span) -> Expr {
        let of = self.to_base(of);
        match *self.c.kind(of.ty) {
            Ty::List(item) => {
                let index = self.check(index, TypeTable::INT);
                let Some(func) = self.c.lang.list_at else {
                    return self.error(span);
                };
                Expr::new(ExprKind::Call(func, vec![item], vec![of, index]), item, span)
            }
            Ty::Map(k, v) => {
                let key = self.check(index, k);
                let ty = self.c.optional(v);
                let Some(func) = self.c.lang.map_get else {
                    return self.error(span);
                };
                Expr::new(ExprKind::Call(func, vec![k, v], vec![of, key]), ty, span)
            }
            Ty::Error | Ty::Never => {
                self.value(index, Some(TypeTable::ERROR));
                self.error(span)
            }
            Ty::Optional(_)
                if self.is_entry(&of) && self.assigning.is_some_and(|a| is_inside(span, a)) =>
            {
                self.value(index, None);
                self.change_in_entry(of.span, index.span);
                self.error(span)
            }
            _ => {
                self.value(index, None);
                let shown = self.show(of.ty);
                let mut diagnostic = Diagnostic::error(
                    "type.operator",
                    span,
                    format!("`[ ]` gives an item of a list or map, and this is a `{shown}`"),
                );
                diagnostic = match self.c.kind(of.ty) {
                    Ty::Str => diagnostic.note("`chars()` gives the characters, and `slice(a, b)` a part of the text"),
                    Ty::Optional(_) => diagnostic.note("`?.` or `if let` take care of `none` first"),
                    Ty::Tuple(_) => diagnostic.note("the parts of a tuple are `.0`, `.1` and so on"),
                    _ => diagnostic,
                };
                self.report(diagnostic);
                self.error(span)
            }
        }
    }
}

/// `!e`
pub(super) fn not(e: Expr) -> Expr {
    let span = e.span;
    Expr::new(
        ExprKind::Unary(UnaryOp::Not, Box::new(e)),
        TypeTable::BOOL,
        span,
    )
}

fn is_none(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::None => true,
        ast::ExprKind::Paren(inner) => is_none(inner),
        _ => false,
    }
}

/// `1.5`, `-1.5`, `(1.5)`
fn is_float_literal(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Number(n) => {
            n.unit.is_none() && matches!(n.value, ast::NumberValue::Float(_))
        }
        ast::ExprKind::Paren(e) | ast::ExprKind::Unary(ast::UnaryOp::Neg, e) => is_float_literal(e),
        _ => false,
    }
}
