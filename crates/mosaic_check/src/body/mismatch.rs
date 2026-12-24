//! What to say when a value has the wrong type.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Dim, Expr, IntTy, Ty, TyId, TypeTable};

use super::Body;
use super::call::unit_word;

impl<'a> Body<'_, 'a> {
    /// Reports that a value doesn't fit its place, with the call that converts it if there is one.
    pub(super) fn mismatch(&mut self, value: &Expr, to: TyId, span: Span) {
        if self.c.has_error(value.ty) || self.c.has_error(to) {
            return;
        }
        let (from, wanted) = (self.show(value.ty), self.show(to));
        if let Ty::Optional(inner) = *self.c.kind(value.ty)
            && self.fits(inner, to)
        {
            self.report(self.optional_mismatch(span, &from, &wanted));
            return;
        }
        if value.ty == TypeTable::VOID {
            self.report(Diagnostic::error(
                "type.void",
                span,
                format!("this has no value, and a `{wanted}` is expected"),
            ));
            return;
        }
        let diagnostic = Diagnostic::error(
            "type.mismatch",
            span,
            format!("this is a `{from}`, and a `{wanted}` is expected"),
        );
        let diagnostic = self.with_conversion(diagnostic, value.ty, to, span);
        self.report(diagnostic);
    }

    fn optional_mismatch(&self, span: Span, from: &str, wanted: &str) -> Diagnostic {
        Diagnostic::error(
            "type.optional",
            span,
            format!("this is a `{from}`, which can be `none`, and a `{wanted}` is expected"),
        )
        .note("`??` gives another value in that case, and `if let x = …` runs code only if there is one")
    }

    /// The source of an expression, in a form that a `.` can follow.
    fn as_object(&self, span: Span) -> String {
        let text = self.c.text(span);
        let simple = text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
            && !text.starts_with(|c: char| c.is_ascii_digit())
            || text.starts_with('(') && text.ends_with(')') && text.matches('(').count() == 1;
        // Calls and indexes bind as tightly as the `.` that follows.
        let postfix = !text.contains([' ', '\n', '"', '-', '!']) && text.ends_with([')', ']']);
        if simple || postfix { text.to_string() } else { format!("({text})") }
    }

    /// Adds how to convert between two types, if there is a usual way.
    fn with_conversion(
        &mut self,
        diagnostic: Diagnostic,
        from: TyId,
        to: TyId,
        span: Span,
    ) -> Diagnostic {
        let base = self.c.underlying(from);
        let target = self.c.below_optionals(to);
        let text = self.c.text(span).to_string();
        let object = self.as_object(span);
        let name = self.show(target);
        let replace = |diagnostic: Diagnostic, status, title: String, new: String| {
            diagnostic.fix(status, title, span, new)
        };
        match (self.c.kind(base).clone(), self.c.kind(target).clone()) {
            (Ty::Float | Ty::Float32, Ty::Int(IntTy::I32)) => replace(
                diagnostic.note("`round()`, `floor()`, `ceil()` and `truncate()` say how the fraction goes"),
                FixStatus::Likely,
                "Round to the nearest whole number".into(),
                format!("{object}.round()"),
            ),
            (Ty::Int(IntTy::U32), Ty::Float) => replace(
                diagnostic,
                FixStatus::Certain,
                "Convert it".into(),
                format!("float({text})"),
            ),
            (Ty::Int(_), Ty::Float) => replace(
                diagnostic.note("a `float` holds whole numbers up to 2^53 exactly"),
                FixStatus::Likely,
                "Take the nearest `float`".into(),
                format!("{object}.to_float()"),
            ),
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Int(_)) => {
                let through = if matches!(self.c.kind(base), Ty::Int(_)) {
                    text
                } else {
                    format!("{object}.round()")
                };
                diagnostic.note(format!(
                    "`{name}.from({through})` gives a `{name}?`, which is `none` for a number that doesn't fit"
                ))
            }
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Dim(dim)) => {
                self.number_to_dimension(diagnostic, dim, target, &text, &object, span)
            }
            (Ty::Dim(_), Ty::Float | Ty::Int(IntTy::I32)) => {
                let unit = unit_word(base);
                let number = format!("{object} / {unit}");
                let (title, new) = if target == TypeTable::FLOAT {
                    (format!("Divide by `{unit}`"), number)
                } else {
                    (format!("Divide by `{unit}`, and round"), format!("({number}).round()"))
                };
                replace(diagnostic, FixStatus::Likely, title, new)
            }
            (_, Ty::Str) if self.c.is_describable(base, &self.env) => {
                let plain = text.chars().all(|c| c.is_alphanumeric() || c == '_')
                    && text.starts_with(|c: char| c.is_lowercase());
                let new = if plain { format!("\"${text}\"") } else { format!("\"${{{text}}}\"") };
                if text.contains(['"', '\n']) {
                    return diagnostic.note("a value becomes a text inside of one: `\"${…}\"`");
                }
                replace(
                    diagnostic,
                    FixStatus::Certain,
                    "Put it into a text".into(),
                    new,
                )
            }
            (Ty::Str, Ty::Int(_) | Ty::Float) => diagnostic.note(format!(
                "`{name}.parse({text})` reads a number, and gives `none` for other texts"
            )),
            (Ty::List(a), Ty::List(b)) if self.fits(a, b) => {
                let item = self.show(b);
                match (self.c.kind(a), self.c.kind(b)) {
                    (Ty::Int(_), Ty::Float) => replace(
                        diagnostic.note("only a value itself is converted, not what is inside of it"),
                        FixStatus::Likely,
                        "Convert each item".into(),
                        format!("{object}.map(x => float(x))"),
                    ),
                    _ => diagnostic.note(format!(
                        "only a value itself is converted, not what is inside of it; `map` can make a list of `{item}`"
                    )),
                }
            }
            (Ty::List(a), Ty::Set(b)) if a == b => replace(
                diagnostic,
                FixStatus::Certain,
                "Make a set of it".into(),
                format!("Set.from({text})"),
            ),
            (Ty::Func { ret, params, .. }, _) if params.is_empty() && self.fits(ret, to) => {
                diagnostic.fix(FixStatus::Likely, "Call it", span.at_end(), "()")
            }
            (Ty::Func { is_async: a, params: p, ret: r }, Ty::Func { is_async: b, params: q, ret: s })
                if p == q && r == s && a != b =>
            {
                diagnostic.note(if b {
                    "an `async` lambda waits: `async x => …`"
                } else {
                    "whoever calls it doesn't wait for a result"
                })
            }
            _ => diagnostic,
        }
    }

    fn number_to_dimension(
        &mut self,
        diagnostic: Diagnostic,
        dim: Dim,
        target: TyId,
        text: &str,
        object: &str,
        span: Span,
    ) -> Diagnostic {
        let is_literal = text.starts_with(|c: char| c.is_ascii_digit())
            && text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '_'));
        let unit = unit_word(target).trim_start_matches('1');
        if is_literal {
            let status = if unit == "px" { FixStatus::Certain } else { FixStatus::Likely };
            return diagnostic.fix(
                status,
                format!("Give it the unit `{unit}`"),
                span.at_end(),
                unit,
            );
        }
        match dim {
            Dim::Px | Dim::Fr | Dim::Deg => {
                let name = self.show(target);
                diagnostic.fix(
                    FixStatus::Certain,
                    format!("Make it a `{name}`"),
                    span,
                    format!("{name}({text})"),
                )
            }
            _ => diagnostic
                .note(format!("a unit says what the number means: `{object} * 1{unit}`")),
        }
    }
}
