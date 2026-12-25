//! What belongs to a `??`, which is worked out after all other operators: in `a ?? 0 > b ?? 0`, both of them take the comparison
//! apart, and `(a ?? 0) > (b ?? 0)` is meant.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_ir::{Expr, ExprKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op, ExprKind as Kind};

use super::ops::is_test;
use super::{Body, Want};
use crate::text::is_inside;

/// What `??` is told about its operands in one message.
const FIRST: &str = "replace `none` first";

/// A value that may be `none`, and the last one that takes its place, without the other operators around them.
#[derive(Clone, Copy)]
struct Group<'a> {
    first: &'a ast::Expr,
    last: &'a ast::Expr,
    /// The operands of `??` that they stand in.
    around: [&'a ast::Expr; 2],
}

/// The operands of all `??` in a row.
fn operands<'a>(e: &'a ast::Expr, into: &mut Vec<&'a ast::Expr>) {
    match &e.kind {
        Kind::Binary(Op::Coalesce, a, b) => {
            operands(a, into);
            operands(b, into);
        }
        _ => into.push(e),
    }
}

fn first_of(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        Kind::Binary(_, a, _) | Kind::Is(a, _) => first_of(a),
        _ => e,
    }
}

fn last_of(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        Kind::Binary(_, _, b) => last_of(b),
        _ => e,
    }
}

/// Whether a place is in one of the values that operators stand between, and isn't all of it.
fn is_in_value(e: &ast::Expr, place: Span) -> bool {
    match &e.kind {
        Kind::Binary(_, a, b) => is_in_value(a, place) || is_in_value(b, place),
        Kind::Is(a, _) => is_in_value(a, place),
        _ => e.span != place && is_inside(place, e.span),
    }
}

fn gives_bool(e: &ast::Expr) -> bool {
    match &e.kind {
        Kind::Binary(op, ..) => is_test(*op) || matches!(op, Op::And | Op::Or),
        Kind::Is(..) => true,
        _ => false,
    }
}

fn groups<'a>(operands: &[&'a ast::Expr]) -> Vec<Group<'a>> {
    let mut found = Vec::new();
    let mut from = operands[0];
    for (i, operand) in operands.iter().enumerate().skip(1) {
        let last = first_of(operand);
        let is_alone = last.span == operand.span;
        if !is_alone || i + 1 == operands.len() {
            found.push(Group {
                first: last_of(from),
                last,
                around: [from, operand],
            });
            from = operand;
        }
    }
    found
}

impl<'a> Body<'_, 'a> {
    /// `a ?? b`
    pub(super) fn coalesce(
        &mut self,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        let marks = self.c.diagnostics.len();
        let found = self.coalesce_after_test(a, b, span, want);
        let new = &self.c.diagnostics[marks..];
        let mut wrong = new.iter().filter(|d| d.is_error());
        let is_said = match (wrong.next(), wrong.next()) {
            (None, _) => return found,
            (Some(only), None) => only.fixes.iter().any(|fix| fix.title == FIRST),
            _ => false,
        };
        let mut all = Vec::new();
        operands(a, &mut all);
        operands(b, &mut all);
        let groups = groups(&all);
        if is_said && groups.len() == 1 || all.iter().all(|e| first_of(e).span == e.span) {
            return found;
        }
        let types: Option<Vec<TyId>> = groups.iter().map(|g| self.type_alone(g.first)).collect();
        let Some(types) = types else {
            return found;
        };
        let is_optional = |s: &Self, ty: TyId| matches!(s.c.kind(ty), Ty::Optional(_));
        let mut is_meant = false;
        for (group, ty) in groups.iter().zip(&types) {
            let [from, to] = group.around;
            // No operator but `??` takes a value that can be `none`, and the other value isn't a `bool` by chance.
            is_meant |= group.first.span != from.span && is_optional(self, *ty)
                || gives_bool(to) && self.c.below_optionals(*ty) != TypeTable::BOOL;
        }
        if !is_meant {
            return found;
        }
        // What was said about the operands is about the wrong ones.
        let mut others = self.c.diagnostics.split_off(marks);
        others.retain(|d| {
            let is_type = d.is_error() && d.code.starts_with("type.");
            !is_type || all.iter().any(|e| is_in_value(e, d.span))
        });
        self.c.diagnostics.append(&mut others);
        let mut edits = Vec::new();
        let mut place = None;
        for (group, ty) in groups.iter().zip(types) {
            if !is_optional(self, ty) {
                self.never_replaced(group, ty);
                continue;
            }
            place = place.or(Some(*group));
            for (span, text) in [
                (group.first.span.at_start(), "("),
                (group.last.span.at_end(), ")"),
            ] {
                let text = text.into();
                edits.push(Edit { span, text });
            }
        }
        if let Some(Group {
            first,
            last,
            around: [from, to],
        }) = place
        {
            let (code, at, what, only) = match last.span == to.span {
                false => ("type.mismatch", to, "the other value", last),
                true => (
                    "type.not_optional",
                    from,
                    "the value that may be `none`",
                    first,
                ),
            };
            let only = self.shorten(only.span);
            let message = format!("`??` takes all of this as {what}, and not only `{only}`");
            let diagnostic = Diagnostic::error(code, at.span, message);
            self.report(diagnostic.fix_edits(FixStatus::Likely, FIRST, edits));
        }
        let ty = match all.iter().any(|e| gives_bool(e)) {
            true => TypeTable::BOOL,
            false => TypeTable::ERROR,
        };
        Expr::new(ExprKind::Error, ty, span)
    }

    /// `u ?? 0 > 3`, where `u` is never `none`.
    fn never_replaced(&mut self, group: &Group<'a>, ty: TyId) {
        let shown = self.show(ty);
        let (first, last) = (group.first.span, group.last.span);
        let message =
            format!("this is a `{shown}`, which is never `none`, so `??` has nothing to replace");
        let other = Span::new(first.file, first.end, last.end);
        let diagnostic = Diagnostic::error("type.not_optional", first, message);
        self.report(diagnostic.fix(FixStatus::Likely, "remove the other value", other, ""));
    }
}
