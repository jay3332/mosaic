//! Budgets: `budget self.update_time <= 2ms on .mid_android`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, TypeTable};
use mosaic_syntax::ast::{self, Ident};

use super::super::Body;
use super::{MEASURES, PROFILES, Subject};
use crate::checker::Checker;
use crate::text::{list_of_names, similar};

impl Checker<'_> {
    /// The device after `on`. `None` after a report.
    pub(super) fn profile(&mut self, on: &ast::Expr) -> Option<Symbol> {
        let name = match &on.kind {
            ast::ExprKind::Error => return None,
            ast::ExprKind::Implied(name) => Some(name.name),
            ast::ExprKind::Name(name) => Some(*name),
            _ => None,
        };
        let is_known = name.is_some_and(|name| PROFILES.contains(&name.as_str()));
        if is_known && matches!(on.kind, ast::ExprKind::Implied(_)) {
            return name;
        }
        if name == Some(Symbol::EMPTY) {
            return None;
        }
        let diagnostic = Diagnostic::error(
            "budget.form",
            on.span,
            format!("there is no device profile `{}`", self.text(on.span)),
        );
        let meant = name.and_then(|name| match is_known {
            true => Some(name.as_str()),
            false => similar(name.as_str(), PROFILES),
        });
        self.report(match meant {
            Some(meant) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `.{meant}`"),
                on.span,
                format!(".{meant}"),
            ),
            None => diagnostic.note(format!(
                "there is {}; without `on`, the budget is for the device that measures",
                list_of_names(PROFILES.map(|p| format!(".{p}")).iter())
            )),
        });
        None
    }
}

impl<'a> Body<'_, 'a> {
    /// `self.update_time <= 2ms`
    pub(super) fn budget(&mut self, e: &'a ast::Expr) -> Expr {
        use ast::BinaryOp as Op;
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let first = match &inner.kind {
            ast::ExprKind::Binary(_, first, _) => first,
            _ => inner,
        };
        if let Some(measure) = measured(first) {
            self.facts_here(measure.span, Subject::Component);
        }
        let ast::ExprKind::Binary(op, a, b) = &inner.kind else {
            if matches!(inner.kind, ast::ExprKind::Error) {
                return self.error(e.span);
            }
            return self.no_budget(e.span, "a budget compares a measure with a limit");
        };
        let Some(measure) = measured(a) else {
            if measured(b).is_some() && matches!(op, Op::Gt | Op::Ge) {
                let (a, b) = (self.c.text(a.span), self.c.text(b.span));
                let sign = if *op == Op::Gt { "<" } else { "<=" };
                self.report(
                    Diagnostic::error(
                        "budget.form",
                        e.span,
                        "the measure of a budget stands first",
                    )
                    .fix(
                        FixStatus::Certain,
                        "turn it around",
                        inner.span,
                        format!("{b} {sign} {a}"),
                    ),
                );
                return self.error(e.span);
            }
            return self.no_budget(a.span, "a budget compares a measure with a limit");
        };
        let ty = match measure.name.as_str() {
            "update_time" => TypeTable::DURATION,
            "memory" => TypeTable::BYTES,
            text => {
                let diagnostic = Diagnostic::error(
                    "budget.form",
                    a.span,
                    format!("nothing measures `{}`", self.c.text(a.span)),
                );
                self.report(match similar(text, MEASURES) {
                    Some(better) => diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        measure.span,
                        better,
                    ),
                    None => {
                        diagnostic.note("the measures are `self.update_time` and `self.memory`")
                    }
                });
                return self.error(e.span);
            }
        };
        let kind = match op {
            Op::Le => mosaic_ir::BinaryOp::Le,
            Op::Lt => mosaic_ir::BinaryOp::Lt,
            _ => {
                let between = Span::new(e.span.file, a.span.end, b.span.start);
                self.report(
                    Diagnostic::error(
                        "budget.form",
                        between_sign(self.c, between),
                        "a budget is the most that something may take",
                    )
                    .fix(
                        FixStatus::Likely,
                        "use `<=`",
                        between_sign(self.c, between),
                        "<=",
                    ),
                );
                return self.error(e.span);
            }
        };
        let limit = self.check(b, ty);
        if limit.ty == TypeTable::ERROR {
            return limit;
        }
        if let Some(span) = changes(&limit) {
            self.report(
                Diagnostic::error(
                    "budget.form",
                    span,
                    "the limit of a budget is a constant, and this can change",
                )
                .note("write a number, or a `const`"),
            );
            return self.error(e.span);
        }
        let own = Expr::new(ExprKind::SpecSelf, TypeTable::VIEW_REF, a.span);
        let measure = ExprKind::SpecAttr(Box::new(own), measure.name);
        let measure = Expr::new(measure, ty, a.span);
        Expr::new(
            ExprKind::Binary(kind, Box::new(measure), Box::new(limit)),
            TypeTable::BOOL,
            e.span,
        )
    }

    fn no_budget(&mut self, span: Span, message: &str) -> Expr {
        self.report(
            Diagnostic::error("budget.form", span, message)
                .note("such as `budget self.update_time <= 2ms` or `budget self.memory <= 1mb`"),
        );
        self.error(span)
    }
}

/// The name after `self.`
fn measured(e: &ast::Expr) -> Option<Ident> {
    match &e.kind {
        ast::ExprKind::Paren(e) => measured(e),
        ast::ExprKind::Member { object, name, .. }
            if matches!(object.kind, ast::ExprKind::SelfValue) =>
        {
            Some(*name)
        }
        _ => None,
    }
}

/// The operator in the space between two operands.
fn between_sign(c: &Checker<'_>, span: Span) -> Span {
    let text = c.text(span);
    let start = text.len() - text.trim_start().len();
    let len = text.trim().len();
    let start = span.start + start as u32;
    Span::new(span.file, start, start + len as u32)
}

/// The first part of an expression whose value can change while the program runs.
fn changes(e: &Expr) -> Option<Span> {
    let mut found = None;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        let can_change = matches!(
            e.kind,
            ExprKind::Cell(_)
                | ExprKind::ServiceCell(..)
                | ExprKind::Token(_)
                | ExprKind::SpecAttr(..)
                | ExprKind::SpecCall(..)
                | ExprKind::Quantifier(_)
        );
        if can_change && found.is_none() {
            found = Some(e.span);
        }
    });
    found
}
