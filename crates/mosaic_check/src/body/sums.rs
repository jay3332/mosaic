//! `+` between lists, which have none: `concat` puts two of them together, and `append` adds one to a place.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Expr, Ty, TyId};
use mosaic_syntax::ast;

use super::{Body, Want};
use crate::text::is_inside;

/// One side of a sum, with the type that was found for it.
type Side<'a> = (TyId, &'a ast::Expr);

/// The items of a list that is written out.
fn items_of(e: &ast::Expr) -> Option<&[ast::Expr]> {
    match &e.kind {
        ast::ExprKind::List(items) => Some(items),
        ast::ExprKind::Paren(inner) => items_of(inner),
        _ => None,
    }
}

/// The list at the start of `[none].concat(a).concat(b)`, if it is written out.
fn first_list(e: &ast::Expr) -> Option<&ast::Expr> {
    let ast::ExprKind::Call(call) = &e.kind else {
        return items_of(e).map(|_| e);
    };
    match &call.callee.kind {
        ast::ExprKind::Member { object, name, .. } if name.name == "concat" => first_list(object),
        _ => None,
    }
}

impl<'a> Body<'_, 'a> {
    /// The first list of `[none].concat(all)`. Without a type by itself, it takes that of the result.
    pub(super) fn before_concat(
        &mut self,
        object: &'a ast::Expr,
        name: ast::Ident,
        want: Want,
    ) -> Option<Expr> {
        if name.name != "concat" {
            return None;
        }
        let first = first_list(object)?;
        let place = self.c.below_optionals(want?);
        let place = self.c.underlying(place);
        if self.list_item(place).is_none()
            || self.c.is_open(place)
            || self.c.has_error(place)
            || !self.lacks_type(first, None)
        {
            return None;
        }
        Some(self.value(object, Some(place)))
    }

    /// `[none] + all`, where nothing says which type `none` has: with a `+` between lists, that isn't what has to change. Says so
    /// instead of what was found after the first `reported`.
    pub(super) fn sum_with_unknown(
        &mut self,
        reported: usize,
        sides: [Side<'a>; 2],
        span: Span,
        want: Want,
    ) {
        let is_unknown = sides.map(|(ty, e)| self.c.has_error(ty) && items_of(e).is_some());
        let [unknown, others] = [true, false].map(|which| -> Vec<Side<'a>> {
            let sides = sides.into_iter().zip(is_unknown);
            sides
                .filter(|(_, is)| *is == which)
                .map(|(side, _)| side)
                .collect()
        });
        let found = &self.c.diagnostics[reported..];
        let is_only_that = found.iter().all(|d| {
            d.code == "type.unknown" && unknown.iter().any(|(_, e)| is_inside(d.span, e.span))
        });
        if found.is_empty() || !is_only_that {
            return;
        }
        let other = others.first().map(|(ty, _)| *ty);
        let other = other.filter(|ty| !self.c.has_error(*ty));
        if other.is_some_and(|ty| self.list_item(ty).is_none()) {
            return;
        }
        let [(x, a), (_, b)] = sides;
        let between = Span::new(span.file, a.span.end, b.span.start);
        let has_none = unknown.iter().flat_map(|(_, e)| items_of(e)).flatten();
        let has_none = has_none
            .into_iter()
            .any(|e| matches!(e.kind, ast::ExprKind::None));
        let wanted = want.filter(|ty| self.list_item(*ty).is_some());
        let is_change = self.c.text(between).trim_start().starts_with("+=");
        let wanted = if is_change { other } else { wanted };
        let result = wanted.or_else(|| {
            let other = other?;
            let item = self.list_item(other)?;
            let item = if has_none {
                self.c.optional(item)
            } else {
                item
            };
            Some(self.c.list(item))
        });
        self.c.diagnostics.truncate(reported);
        let shown = result.map_or("list".into(), |ty| format!("`{}`", self.show(ty)));
        let diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("`+` doesn't work on a {shown}"),
        );
        let diagnostic = match result {
            _ if is_change => self.with_append(diagnostic, x, a, b),
            Some(result) => {
                let has_place = wanted.is_some() && items_of(a).is_some_and(|all| !all.is_empty());
                let after = has_place.then(|| self.as_list(sides[1], result)).flatten();
                match after {
                    Some(after) => {
                        let new = format!("{}.concat({after})", self.c.text(a.span));
                        diagnostic.fix(FixStatus::Likely, "use `concat`", span, new)
                    }
                    None => self.with_concat(diagnostic, result, sides, span),
                }
            }
            None => diagnostic.note("`a.concat(b)` puts two lists together"),
        };
        self.report(diagnostic);
    }

    /// The type of the items, if this is the type of a list.
    pub(super) fn list_item(&self, ty: TyId) -> Option<TyId> {
        match self.c.kind(self.c.underlying(ty)) {
            Ty::List(item) => Some(*item),
            _ => None,
        }
    }

    /// How to write the sum of two lists that is a `result`.
    pub(super) fn with_concat(
        &mut self,
        diagnostic: Diagnostic,
        result: TyId,
        [first, second]: [Side<'a>; 2],
        span: Span,
    ) -> Diagnostic {
        for (empty, other) in [(first, second), (second, first)] {
            if items_of(empty.1).is_some_and(<[_]>::is_empty) && other.0 == result {
                let text = self.c.text(other.1.span).to_owned();
                let title = "leave out the empty list";
                return diagnostic.fix(FixStatus::Likely, title, span, text);
            }
        }
        let (Some(before), Some(after)) =
            (self.as_list(first, result), self.as_list(second, result))
        else {
            return diagnostic.note("`a.concat(b)` puts two lists of the same type together");
        };
        if let Some(before) = self.with_own_type(first, result) {
            let new = format!("{before}.concat({after})");
            return diagnostic.fix(FixStatus::Likely, "use `concat`", span, new);
        }
        let shown = self.show(result);
        diagnostic.note(format!(
            "`concat` does it, once the first list has a type: `let first: {shown} = {before}`, and then `first.concat({after})`"
        ))
    }

    /// The source of a list that is a `result` where one is expected.
    fn as_list(&mut self, (ty, e): Side<'a>, result: TyId) -> Option<String> {
        let text = self.c.text(e.span).to_owned();
        if ty == result || items_of(e).is_some() && self.is_right_as(e, result) {
            return Some(text);
        }
        // Each item is converted by itself.
        let (item, wanted) = (self.list_item(ty)?, self.list_item(result)?);
        self.fits(item, wanted)
            .then(|| format!("{}.map(x => x)", self.object_of(e)))
    }

    /// The source of a list that is a `result` where nothing is expected, in a form that a `.` can follow.
    fn with_own_type(&mut self, (ty, e): Side<'a>, result: TyId) -> Option<String> {
        if ty == result {
            return Some(self.object_of(e));
        }
        let items = items_of(e)?;
        let item = self.list_item(result)?;
        if !matches!(self.c.kind(item), Ty::Enum(..) | Ty::Struct(..)) {
            return None;
        }
        // `Status.open` for `.open`
        let shown = self.show(item);
        let texts = items.iter().map(|item| self.c.text(item.span));
        let texts = texts.map(|text| match text.starts_with('.') {
            true => format!("{shown}{text}"),
            false => text.to_owned(),
        });
        Some(format!("[{}]", texts.collect::<Vec<_>>().join(", ")))
    }

    /// How to add the items of a list to the place `a`, which is a list too.
    pub(super) fn with_append(
        &mut self,
        diagnostic: Diagnostic,
        ty: TyId,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
    ) -> Diagnostic {
        let (place, value) = (self.c.text(a.span), self.c.text(b.span));
        let whole = a.span.to(b.span);
        let (name, new) = match items_of(b) {
            Some([one]) => ("push", format!("{place}.push({})", self.c.text(one.span))),
            _ => ("append", format!("{place}.append({value})")),
        };
        if items_of(b).is_some() && !self.is_right_as(b, ty) {
            return diagnostic.note(format!(
                "`{place}.append(…)` adds the items of another list"
            ));
        }
        diagnostic.fix(FixStatus::Certain, format!("use `{name}`"), whole, new)
    }
}
