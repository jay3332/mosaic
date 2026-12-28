//! Ranges, and `x in xs`.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    Expr, ExprKind, Iter, Pattern, PatternVar, Place, PlaceRoot, Stmt, StmtKind, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::call::after;
use super::flexible::needs_type;
use super::infer::is_inert;
use super::{Body, Part, Want};
use crate::decl::Structural;
use crate::text::char_as_text;

impl<'a> Body<'_, 'a> {
    /// The type that the items of a list, or what can be in something else, have by themselves.
    fn items_of(&mut self, s: &'a ast::Expr) -> Want {
        let place = self.type_alone(s)?;
        match *self.c.kind(self.c.underlying(place)) {
            Ty::List(item) | Ty::Set(item) | Ty::Map(item, _) => Some(item),
            _ => None,
        }
    }

    pub(super) fn contained_in(&mut self, x: &'a ast::Expr, s: &'a ast::Expr, span: Span) -> Expr {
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
        let mut parts = self.parts_begin();
        // Items such as `.name` take on the type of what is looked for, if that has one without them.
        let mut found = None;
        let mut want = None;
        let is_flexible =
            self.is_flexible(s) && !self.is_flexible(x) && (needs_type(s) || !needs_type(x));
        if is_flexible || self.lacks_type(s, None) && !self.lacks_type(x, None) {
            let value = self.ordered(&mut parts, x.span, |b| {
                b.first_right(
                    x.span,
                    &[&|b| b.value(x, None), &|b| {
                        // Or the other way round, if what is looked for has no type of its own.
                        let item = b.items_of(s);
                        b.value(x, item)
                    }],
                )
            });
            want = Some(if self.c.has_error(value.ty) {
                TypeTable::ERROR
            } else {
                self.c.list(value.ty)
            });
            found = Some(value);
        }
        let place = match (&found, want) {
            // `-2` in `small in [-2, 5]` isn't a `uint8`. By themselves, the items have a type that holds what is looked for.
            (Some(value), Some(own)) if own != TypeTable::ERROR => {
                let looked_for = value.ty;
                self.ordered(&mut parts, s.span, |b| {
                    b.first_right(
                        s.span,
                        &[&|b| b.value(s, Some(own)), &|b| {
                            let item = b.items_of(s);
                            let item = item.filter(|item| b.fits(looked_for, *item));
                            let place = item.map_or(own, |item| b.c.list(item));
                            b.value(s, Some(place))
                        }],
                    )
                })
            }
            _ => self.ordered(&mut parts, s.span, |b| b.value(s, want)),
        };
        let place = self.without_refinement(place);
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
                let marks = self.c.diagnostics.len();
                let value = found.unwrap_or_else(|| self.value(x, None));
                let later = self.c.diagnostics.split_off(marks);
                let shown = self.show(place.ty);
                let mut diagnostic = Diagnostic::error(
                    "type.operator",
                    s.span,
                    format!(
                        "`in` looks into a list, a set, the keys of a map or a range, and this is a `{shown}`"
                    ),
                );
                if place.ty == TypeTable::STR {
                    let part = self.c.text(x.span);
                    let part = match value.ty {
                        TypeTable::CHAR => char_as_text(part),
                        _ => part.to_owned(),
                    };
                    let new = format!("{}.contains({part})", self.as_object(s.span));
                    diagnostic = diagnostic.fix(FixStatus::Likely, "use `contains`", span, new);
                }
                self.report(diagnostic);
                self.c.diagnostics.extend(later);
                return failed;
            }
        };
        let value = match found {
            Some(value) => self.part_again(&mut parts, x.span, |b| b.convert(value, item, x.span)),
            None => self.ordered(&mut parts, x.span, |b| b.check(x, item)),
        };
        self.parts_end(&parts);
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
        let mut named = Vec::with_capacity(values.len());
        let mut left = values.into_iter();
        while let Some(value) = left.next() {
            // Each is used twice, or evaluated only sometimes. A variable can be read later if nothing in between can change it.
            let is_still = |v: &Expr| matches!(v.kind, ExprKind::Local(_)) || is_inert(v);
            let stays = match value.kind {
                ExprKind::Local(local) => {
                    !self.frame().locals[local].mutable || left.as_slice().iter().all(is_still)
                }
                _ => false,
            };
            named.push(match stays {
                true => value,
                false => self.name_value(value, &mut before),
            });
        }
        let [value, low, high] = &named[..] else {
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
        let mut order = self.parts_begin();
        let mut found: Vec<Option<Expr>> = Vec::new();
        let mut parts = Vec::new();
        for side in sides {
            if self.is_flexible(side) {
                found.push(None);
                continue;
            }
            let value = self.ordered(&mut order, side.span, |b| b.value(side, None));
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
            Some(value) => {
                self.part_again(&mut order, side.span, |b| b.convert(value, ty, side.span))
            }
            None => self.ordered(&mut order, side.span, |b| b.check(side, ty)),
        });
        let values = values.collect();
        self.parts_end(&order);
        (values, ty)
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
        let item = self.temporary(ty, span);
        let pattern = Pattern::Bind(PatternVar::Local(item));
        let iter = Iter::Range {
            start,
            end,
            exclusive,
        };
        let value = Expr::new(ExprKind::Local(item), ty, span);
        self.list_from((pattern, iter), value, span)
            .unwrap_or_else(|| self.error(span))
    }

    /// `{ var out: List<T> = []; for pattern in iter { out.push(value) }; out }`
    pub(super) fn list_from(
        &mut self,
        (pattern, iter): (Pattern, Iter),
        value: Expr,
        span: Span,
    ) -> Option<Expr> {
        let ty = value.ty;
        let list = self.c.list(ty);
        let push = self.c.func_named(list, "push")?;
        let out = self.temporary(list, span);
        self.frame().locals[out].mutable = true;
        let empty = Expr::new(ExprKind::List(Vec::new()), list, span);
        let place = Place {
            root: PlaceRoot::Local(out),
            path: Vec::new(),
            ty: list,
        };
        let add = Expr::new(
            ExprKind::CallMut(push, vec![ty], Box::new(place), vec![value]),
            TypeTable::VOID,
            span,
        );
        let stmt = |kind| Stmt { kind, span };
        let body = ExprKind::Block(vec![stmt(StmtKind::Expr(add))], None);
        let fill = StmtKind::For {
            pattern,
            iter,
            body: Expr::new(body, TypeTable::VOID, span),
        };
        let result = Expr::new(ExprKind::Local(out), list, span);
        let stmts = vec![stmt(StmtKind::Let(out, empty)), stmt(fill)];
        let block = ExprKind::Block(stmts, Some(Box::new(result)));
        Some(Expr::new(block, list, span))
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
        let reported = self.c.diagnostics.len();
        let (mut values, ty) = match item {
            Some(item) if both_flexible => self.joined(&[start, end], Some(item)),
            _ => self.together(&[start, end]),
        };
        let base = self.c.underlying(ty);
        let is_int = matches!(self.c.kind(base), Ty::Int(_));
        let is_wrong = values.iter().any(|v| matches!(v.kind, ExprKind::Error));
        let only_differs = || {
            let new = &self.c.diagnostics[reported..];
            new.iter().all(|d| d.code == "type.mismatch")
        };
        if ty == TypeTable::ERROR || is_wrong && (is_int || !only_differs()) {
            return None;
        }
        if is_wrong {
            // That one end isn't a `string` like the other doesn't matter where neither can be one.
            self.c.diagnostics.truncate(reported);
        }
        let end_value = values.pop()?;
        let start_value = values.pop()?;
        if !is_int {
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
        let start_value = self.without_refinement(start_value);
        Some((start_value, self.without_refinement(end_value), base))
    }
}
