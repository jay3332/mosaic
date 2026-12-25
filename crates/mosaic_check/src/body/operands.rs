//! What is said about an operator between types that it doesn't work on.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::Body;

/// What a percentage means beside a length.
pub(super) const PERCENT: &str = "a percentage is a part of something, so there is something it is multiplied with: `self.width * 50%`";

impl<'a> Body<'_, 'a> {
    /// An operator between types that it doesn't work on.
    pub(super) fn wrong_operands(
        &mut self,
        op: Op,
        left: &Expr,
        right: &Expr,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) {
        let (x, y) = (left.ty, right.ty);
        if let Some(diagnostic) = self
            .lost_fraction(left, y)
            .or_else(|| self.lost_fraction(right, x))
        {
            self.report(diagnostic);
            return;
        }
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
            format!(
                "`{sign}` doesn't work between {} and {}",
                named(a, &from),
                named(b, &to)
            )
        };
        let mut diagnostic = Diagnostic::error("type.operator", span, message);
        let sides = ((left, a.span), (right, b.span));
        if let Some(diagnostic) = self.with_lanes(diagnostic.clone(), op, sides.0, sides.1, span) {
            self.report(diagnostic);
            return;
        }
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
                        diagnostic = self.with_float(diagnostic, x, y, a.span);
                    }
                }
                (Ty::Float | Ty::Float32 | Ty::Dim(_), Ty::Int(int))
                    if *int == IntTy::I32 || int.bits() < 32 =>
                {
                    if matches!(kx, Ty::Dim(_)) {
                        diagnostic = self.dimension_note(diagnostic, x, b, y);
                    } else {
                        diagnostic = self.with_float(diagnostic, y, x, b.span);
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
                (Ty::Enum(id, _), _) if self.c.is_load(*id) => {
                    diagnostic = diagnostic.note(self.how_to_read(a.span));
                }
                (_, Ty::Enum(id, _)) if self.c.is_load(*id) => {
                    diagnostic = diagnostic.note(self.how_to_read(b.span));
                }
                _ if x == TypeTable::COLOR && y == TypeTable::RATIO => {
                    let how = "`.faded(50%)` makes a color see-through, and `.mix(other, 50%)` puts it together with another one";
                    diagnostic = diagnostic.note(how);
                }
                (_, Ty::Dim(_)) if matches!(op, Op::Div | Op::Rem) => {
                    diagnostic =
                        diagnostic.note(format!("only a `{to}` can be divided by a `{to}`"));
                }
                (Ty::Float | Ty::Float32, Ty::Dim(_)) => {
                    diagnostic = self.dimension_note(diagnostic, y, a, x);
                }
                _ => {}
            }
        }
        self.report(diagnostic);
    }

    /// The conversion of a whole number at `span` that stands beside a `float` or `float32`.
    fn with_float(&self, diagnostic: Diagnostic, whole: TyId, to: TyId, span: Span) -> Diagnostic {
        let Some(new) = self.as_float(whole, to, span) else {
            return diagnostic;
        };
        let (whole, name) = (self.show(whole), self.show(to));
        // `float(n).to_float32()` can lose digits.
        let status = match new.starts_with(&format!("{name}(")) {
            true => FixStatus::Certain,
            false => FixStatus::Likely,
        };
        diagnostic.fix(status, format!("make the `{whole}` a `{name}`"), span, new)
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
        if ty == TypeTable::RATIO {
            return diagnostic.note(PERCENT);
        }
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
    fn as_interpolation(&self, a: &ast::Expr, b: &ast::Expr, text_first: bool) -> Option<String> {
        let (literal, value) = if text_first { (a, b) } else { (b, a) };
        let ast::ExprKind::Str(_) = &literal.kind else {
            return None;
        };
        let literal = self.c.text(literal.span);
        let value = self.c.text(value.span);
        // `n += "a"` assigns, so a text in its place would be lost.
        let sign = self.c.text(Span::new(a.span.file, a.span.end, b.span.start));
        if value.contains(['"', '\n'])
            || literal.starts_with("\"\"\"")
            || sign.contains('=')
        {
            return None;
        }
        let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
        Some(if text_first {
            format!("\"{inner}${{{value}}}\"")
        } else {
            format!("\"${{{value}}}{inner}\"")
        })
    }
}
