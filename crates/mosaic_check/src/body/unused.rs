//! Statements that are only a value, which nothing uses.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_ir::{CellKind, Expr, ExprKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use crate::effects::{EffectKind, PendingUnused};

impl<'a> Body<'_, 'a> {
    /// Whether the left side of a comparison could be given a value.
    fn compares_place(&mut self, value: &Expr) -> bool {
        let ExprKind::Binary(_, place, _) = &value.kind else {
            return false;
        };
        let mut place = &**place;
        while let ExprKind::Field(inner, _) = &place.kind {
            place = inner;
        }
        match &place.kind {
            ExprKind::Local(id) => self.frame().locals[*id].mutable,
            ExprKind::Cell(id) => self.comp().is_some_and(|comp| {
                let cell = &self.c.program.comps[comp].cells[*id];
                matches!(cell.kind, CellKind::State(_))
            }),
            _ => false,
        }
    }

    /// Warns about a value that nothing uses, unless making it did something.
    pub(super) fn must_be_used(&mut self, e: &'a ast::Expr, value: &Expr, mark: usize) {
        self.work_is_unused(value);
        if matches!(
            value.ty,
            TypeTable::VOID | TypeTable::NEVER | TypeTable::ERROR
        ) || super::proof::has_errors(value)
        {
            return;
        }
        let lost = self.lost_error(e.span, value.ty, false);
        let mut calls = Vec::new();
        for effect in &self.frame().effects[mark..] {
            match effect.kind {
                EffectKind::Call(func) | EffectKind::Closure(func) => calls.push(func),
                EffectKind::Read(_) => {}
                _ => {
                    if let Some(lost) = lost {
                        self.report(lost);
                    }
                    return;
                }
            }
        }
        let is_func = matches!(self.c.kind(value.ty), Ty::Func { .. });
        let mut diagnostic = Diagnostic::warning(
            "statement.unused",
            e.span,
            match &e.kind {
                ast::ExprKind::Lambda(_) => "this makes a function, and nothing calls it",
                _ if is_func => "this names a function, and doesn't call it",
                _ => "nothing uses this value, and making it does nothing else",
            },
        );
        diagnostic = match &e.kind {
            ast::ExprKind::Binary(..) if self.test.is_some() && value.ty == TypeTable::BOOL => {
                diagnostic.fix(FixStatus::Likely, "expect it", e.span.at_start(), "expect ")
            }
            ast::ExprKind::Binary(ast::BinaryOp::Eq, a, b) if self.compares_place(value) => {
                let between = Span::new(e.span.file, a.span.end, b.span.start);
                let at = self.c.text(between).find("==").map_or(0, |at| at as u32);
                let sign = Span::new(e.span.file, between.start + at, between.start + at + 2);
                diagnostic.fix(FixStatus::Likely, "assign the value with `=`", sign, "=")
            }
            ast::ExprKind::Lambda(lambda) if lambda.params.is_empty() => {
                let before = Span::new(e.span.file, e.span.start, lambda.body.span.start);
                let title = "do it here, without a function";
                diagnostic.fix(FixStatus::Likely, title, before, "")
            }
            ast::ExprKind::Lambda(_) => diagnostic,
            _ => match self.c.kind(value.ty) {
                Ty::Func { params, .. } => {
                    let params = params.clone();
                    self.call_it(diagnostic, e.span, &params)
                }
                _ => diagnostic,
            },
        };
        if calls.is_empty() {
            self.report(diagnostic);
        } else {
            self.c.pending_unused.push(PendingUnused {
                calls,
                diagnostic,
                otherwise: lost,
            });
        }
    }

    /// What to say about a call that can fail, if nothing looks at its result.
    ///
    /// `starts` is for a call that only starts a task, with this result.
    pub(super) fn lost_error(&mut self, call: Span, ty: TyId, starts: bool) -> Option<Diagnostic> {
        let Ty::Enum(id, args) = self.c.kind(self.c.underlying(ty)) else {
            return None;
        };
        if Some(*id) != self.c.lang.result || args.get(1) == Some(&TypeTable::NEVER) {
            return None;
        }
        let shown = self.show(ty);
        let diagnostic = Diagnostic::warning(
            "statement.lost_error",
            call,
            format!("this gives a `{shown}`, and nothing looks at whether it has failed"),
        );
        if starts && !self.could_wait() {
            return Some(diagnostic.note(
                "`let _ = …` says that it doesn't matter, and an `async` function can wait and look",
            ));
        }
        let wait = if starts { "await " } else { "" };
        let edits = vec![
            Edit {
                span: call.at_start(),
                text: format!("if let .error(e) = {wait}"),
            },
            Edit {
                span: call.at_end(),
                text: " { … }".into(),
            },
        ];
        Some(
            diagnostic
                .note(format!("`let _ = {wait}…` says that it doesn't matter"))
                .fix_edits(FixStatus::Likely, "say what happens then", edits),
        )
    }

    /// Adds a fix that calls a function, if its arguments are evident: what the event brings, in a handler.
    fn call_it(&self, diagnostic: Diagnostic, func: Span, params: &[TyId]) -> Diagnostic {
        let mut edits = Vec::new();
        let mut args = String::new();
        if !params.is_empty() {
            let brings = self.frames.last().and_then(|f| f.handler.as_ref());
            let Some(brings) = brings.filter(|b| b.types.starts_with(params)) else {
                return diagnostic;
            };
            let Some(names) = brings.names.get(..params.len()) else {
                return diagnostic;
            };
            let names: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
            args = names.join(", ");
            if let Some(place) = brings.place {
                edits.push(Edit {
                    span: place,
                    text: format!("({args})"),
                });
            }
        }
        edits.push(Edit {
            span: func.at_end(),
            text: format!("({args})"),
        });
        diagnostic.fix_edits(FixStatus::Likely, "call it", edits)
    }
}
