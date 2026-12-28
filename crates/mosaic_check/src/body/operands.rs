//! What is said about an operator between types that it doesn't work on.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Conversion, Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::Body;
use super::mismatch::as_angle;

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
        let sign_there = Span::new(span.file, a.span.end, b.span.start);
        if self
            .c
            .text(sign_there)
            .trim_start()
            .starts_with(&format!("{sign}="))
        {
            let diagnostic = self.wrong_change(diagnostic, op, (left, right), (a, b), span);
            self.report(diagnostic);
            return;
        }
        let sides = ((left, a.span), (right, b.span));
        if let Some(diagnostic) = self.with_lanes(diagnostic.clone(), op, sides.0, sides.1, span) {
            self.report(diagnostic);
            return;
        }
        if x == TypeTable::BOOL
            && y == TypeTable::BOOL
            && let Some(sign) = of_conditions(op)
        {
            let new = format!("{} {sign} {}", self.c.text(a.span), self.c.text(b.span));
            // It binds less than what stood there.
            let new = if self.stands_alone(span) {
                new
            } else {
                format!("({new})")
            };
            let title = format!("write `{sign}`");
            self.report(diagnostic.fix(FixStatus::Certain, title, span, new));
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
        // What a value that has no text can do says more.
        let has_no_text = [x, y]
            .into_iter()
            .any(|ty| !self.c.is_describable(ty, &self.env) && self.has_signs(ty));
        if is_text && op == Op::Add && below_x != TypeTable::ERROR && !has_no_text {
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
        } else if let Some(id) = self.vector(x).or_else(|| self.vector(y)) {
            diagnostic = self.about_vectors(diagnostic, op, id, [(x, a), (y, b)]);
        } else if let Some(own) =
            self.about_own_signs(diagnostic.clone(), op, [(x, a), (y, b)], span)
        {
            diagnostic = own;
        } else if let Some(side) = self.value_beside([(x, a.span, y), (y, b.span, x)]) {
            let new = format!("{}.value", self.as_object(side));
            // `count = count + 1` has the same mistake on its left side.
            let own = if side == a.span { x } else { y };
            diagnostic = match self.implied == Some(own) {
                true => diagnostic.note(format!("what is in it is its `value`, as in `{new}`")),
                false => diagnostic.fix(FixStatus::Likely, "use its `value`", side, new),
            };
        } else {
            match (&kx, &ky) {
                (Ty::List(_), Ty::List(_)) if op == Op::Add => {
                    // The items of a list that is written out become what the other one has.
                    let is_written = matches!(a.kind, ast::ExprKind::List(_));
                    let result = if is_written { y } else { x };
                    diagnostic = self.with_concat(diagnostic, result, [(x, a), (y, b)], span);
                }
                (Ty::List(item), _) if op == Op::Add && self.fits(y, *item) => {
                    let new = format!("{}.concat([{}])", self.object_of(a), self.c.text(b.span));
                    let title = "use `concat` with a list of one";
                    diagnostic = diagnostic.fix(FixStatus::Likely, title, span, new);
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
                        FixStatus::Likely,
                        format!("make both a `{name}`"),
                        side.span,
                        new,
                    );
                }
                (Ty::Int(_), Ty::Float | Ty::Dim(_)) | (Ty::Float | Ty::Dim(_), Ty::Int(_)) => {
                    diagnostic = diagnostic.note("`to_float()` gives the nearest `float`");
                }
                (Ty::Float, Ty::Float32) | (Ty::Float32, Ty::Float) => {
                    let side = if x == TypeTable::FLOAT { b } else { a };
                    let new = wrap(self, side, "float");
                    let title = "make both a `float`";
                    diagnostic = diagnostic.fix(FixStatus::Likely, title, side.span, new);
                }
                (Ty::Dim(_), Ty::Dim(_)) if x != y && [x, y].contains(&TypeTable::RATIO) => {
                    diagnostic = diagnostic.note(PERCENT);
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
                _ if self.loaded_type(x).is_some() => {
                    diagnostic = diagnostic.note(self.how_to_read(x, a.span));
                }
                _ if self.loaded_type(y).is_some() => {
                    diagnostic = diagnostic.note(self.how_to_read(y, b.span));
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

    /// Whether no operator stands beside an expression, so that one that binds less changes nothing around it.
    fn stands_alone(&self, span: Span) -> bool {
        let text = &self.c.project.sources.file(span.file).text;
        let (before, after) = (&text[..span.start as usize], &text[span.end as usize..]);
        let before = before.trim_end();
        let is_begun = before.ends_with(['(', '[', '{', ',', ':'])
            || before.ends_with(" =")
            || before.ends_with("=>")
            || before.ends_with(" return");
        let after = after.trim_start_matches(' ');
        is_begun && (after.is_empty() || after.starts_with([')', ']', '}', ',', ';', '\n']))
    }

    /// The same for `a += b`, where `a` has to stay a place: only `b` or the whole line can be written in another way.
    fn wrong_change(
        &mut self,
        diagnostic: Diagnostic,
        op: Op,
        (left, right): (&Expr, &Expr),
        (a, b): (&'a ast::Expr, &'a ast::Expr),
        span: Span,
    ) -> Diagnostic {
        let (x, y) = (left.ty, right.ty);
        if self.c.below_optionals(x) != x || self.c.below_optionals(y) != y {
            let side = if self.c.below_optionals(x) != x { a } else { b };
            return diagnostic
                .label(side.span, "this can be `none`")
                .note("`??` gives another value in that case, and `if let` tests it");
        }
        if let ExprKind::Convert(Conversion::Refine, of) = &left.kind
            && self.list_item(x).is_some()
        {
            // `push` and `append` are refused for it.
            return diagnostic.note(self.how_to_change(of.ty));
        }
        if self.is_growing(left)
            && let Some(fix) = self.start_as(left, y)
        {
            let mut diagnostic = diagnostic;
            diagnostic.fixes.push(fix);
            return diagnostic;
        }
        if let Some(id) = self.vector(x).or_else(|| self.vector(y)) {
            return self.about_vectors(diagnostic, op, id, [(x, a), (y, b)]);
        }
        if x != TypeTable::STR
            && let Some(own) = self.about_own_signs(diagnostic.clone(), op, [(x, a), (y, b)], span)
        {
            return own;
        }
        let place = self.c.text(a.span);
        let value = self.c.text(b.span);
        // What finds the place would run twice.
        let twice = !place.contains('(');
        if x == TypeTable::BOOL
            && y == TypeTable::BOOL
            && twice
            && let Some(sign) = of_conditions(op)
        {
            let value = match b.kind {
                ast::ExprKind::Binary(..) | ast::ExprKind::Is(..) => format!("({value})"),
                _ => value.to_owned(),
            };
            let new = format!("{place} = {place} {sign} {value}");
            let title = format!("write `{new}`");
            return diagnostic.fix(FixStatus::Likely, title, span, new);
        }
        match (self.c.kind(x).clone(), self.c.kind(y).clone()) {
            (Ty::Str, _) if op == Op::Add && !value.contains(['"', '\n']) => diagnostic.fix(
                FixStatus::Likely,
                "put it into a text",
                b.span,
                match b.kind {
                    ast::ExprKind::Number(_) => format!("\"{value}\""),
                    _ => format!("\"${{{value}}}\""),
                },
            ),
            (Ty::List(_), Ty::List(_)) if op == Op::Add && x == y => {
                self.with_append(diagnostic, x, a, b)
            }
            (Ty::List(item), _) if op == Op::Add && self.fits(y, item) => diagnostic.fix(
                FixStatus::Likely,
                "use `push`",
                span,
                format!("{place}.push({value})"),
            ),
            (Ty::Int(IntTy::I32), Ty::Float) => {
                let diagnostic =
                    diagnostic.note(format!("`{place}` is an `int`, which keeps no fraction"));
                match twice {
                    true => diagnostic.fix(
                        FixStatus::Likely,
                        "round what comes out",
                        span,
                        format!("{place} = (float({place}) {} {value}).round()", op.text()),
                    ),
                    false => diagnostic,
                }
            }
            (Ty::Float | Ty::Float32, Ty::Int(int)) if int == IntTy::I32 || int.bits() < 32 => {
                self.with_float(diagnostic, y, x, b.span)
            }
            (Ty::Dim(_), _) if !matches!(op, Op::Mul | Op::Div) => {
                self.dimension_note(diagnostic, x, b, y)
            }
            (Ty::Int(_), Ty::Int(_)) => {
                diagnostic.note("both sides must have the same integer type")
            }
            _ => diagnostic,
        }
    }

    /// The conversion of a whole number at `span` that stands beside a `float` or `float32`.
    pub(super) fn with_float(
        &self,
        diagnostic: Diagnostic,
        whole: TyId,
        to: TyId,
        span: Span,
    ) -> Diagnostic {
        let Some(new) = self.as_float(whole, to, span) else {
            return diagnostic;
        };
        let (whole, name) = (self.show(whole), self.show(to));
        let title = format!("make the `{whole}` a `{name}`");
        diagnostic.fix(FixStatus::Likely, title, span, new)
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
        if dimension == TypeTable::DEG && self.fits(ty, TypeTable::FLOAT) {
            return as_angle(diagnostic, other.span, text);
        }
        if matches!(dimension, TypeTable::PX | TypeTable::FR) && self.fits(ty, TypeTable::FLOAT) {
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
        let sign = self
            .c
            .text(Span::new(a.span.file, a.span.end, b.span.start));
        if value.contains(['"', '\n']) || literal.starts_with("\"\"\"") || sign.contains('=') {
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

/// What `|`, `&` and `^` are called between conditions.
fn of_conditions(op: Op) -> Option<&'static str> {
    match op {
        Op::BitOr => Some("||"),
        Op::BitAnd => Some("&&"),
        Op::BitXor => Some("!="),
        _ => None,
    }
}
