//! `raw` in front of the value of a branch, as in `pad: if wide { raw 7px } else { space.sm }`.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_syntax::ast::{self, ExprKind, StmtKind};

use super::Body;

/// Why `raw` can't stand in front of an argument.
pub(super) const RAW_ELSEWHERE: &str =
    "`raw` is for the arguments of components, and this isn't one";

impl<'a> Body<'_, 'a> {
    /// Notes each `raw` in the branches of an argument of a view, where it means the same as in front of all of it.
    pub(super) fn raw_in_branches(&mut self, value: &ast::Expr) {
        each_raw(value, &mut |span| self.raws.push(span));
    }

    /// Reports a `raw` in a branch that isn't the value of an argument.
    pub(super) fn raw_belongs(&mut self, e: &'a ast::Expr, value: &'a ast::Expr) {
        if self.raws.contains(&e.span) {
            return;
        }
        let word = Span::new(e.span.file, e.span.start, value.span.start);
        self.report(
            Diagnostic::error(
                "syntax.mode",
                Span::new(e.span.file, e.span.start, e.span.start + 3),
                "`raw` is for what an argument of a component gets, and this value isn't given to one",
            )
            .note("it stands in front of the whole value of the argument or in front of that of a branch: `pad: if wide { raw 7px } else { space.sm }`")
            .fix(FixStatus::Likely, "leave it out", word, ""),
        );
    }
}

/// Whether a value has `raw` in one of its branches.
pub(super) fn has_raw(value: &ast::Expr) -> bool {
    let mut found = false;
    each_raw(value, &mut |_| found = true);
    found
}

/// The place of each `raw` that is what a branch of a value has.
fn each_raw(e: &ast::Expr, found: &mut dyn FnMut(Span)) {
    each_last(e, &mut |e| {
        if matches!(&e.kind, ExprKind::Raw(value) if !matches!(value.kind, ExprKind::Str(_))) {
            found(e.span);
        }
    });
}

/// What a value can be in the end: itself, or what its branches have, each with and without the brackets around it.
pub(super) fn each_last(e: &ast::Expr, found: &mut dyn FnMut(&ast::Expr)) {
    let mut last = |block: &ast::Block| {
        if let Some(StmtKind::Expr(e)) = block.stmts.last().map(|s| &s.kind) {
            each_last(e, found);
        }
    };
    match &e.kind {
        ExprKind::Paren(inner) => {
            found(e);
            each_last(inner, found);
        }
        ExprKind::If(i) => {
            last(&i.then);
            i.or_else.iter().for_each(last);
        }
        ExprKind::Match(m) => m.arms.iter().for_each(|arm| last(&arm.body)),
        ExprKind::Block(block) => last(block),
        _ => found(e),
    }
}
