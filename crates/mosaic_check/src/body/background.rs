//! `in_background(() => …)`: what the call itself has to look like. What the work may do and read is known when all code has been checked, and
//! belongs to [`crate::background`].

use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Expr, ExprKind, FuncId, TyId, TypeTable};
use mosaic_syntax::ast;

use super::call::after;
use super::infer::{Callee, Defaults, Given};
use super::{Body, Direct, Want};
use crate::again::keep;
use crate::background::Work;
use crate::decl::Sig;

/// What has to happen before a work begins.
const WAIT_BEFORE: &str = "wait for it before, and use its value in the lambda";

impl<'a> Body<'_, 'a> {
    /// The call. It gives a task, as the call of an `async` function does.
    pub(super) fn in_background(
        &mut self,
        func: FuncId,
        sig: Arc<Sig>,
        mut known: Vec<Option<TyId>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let span = given.span;
        let work = given.args.first().and_then(|arg| match &arg.kind {
            ast::ArgKind::Value { value, .. } => Some(without_parens(value)),
            _ => None,
        });
        let is_lambda = work.is_some_and(|e| matches!(e.kind, ast::ExprKind::Lambda(_)));
        // The result is just what the lambda gives. So where an `int?` is expected, that can be `none`, and where a type with a condition is
        // expected, the condition is shown in the lambda. Other functions only take the type below from there.
        known.resize(sig.generics.len(), None);
        if is_lambda
            && let ([slot @ None], Some(want)) = (&mut known[..], want)
            && self.c.underlying(self.c.below_optionals(want)) != want
            && !self.c.is_open(want)
        {
            *slot = Some(want);
        }
        let is_inside = self.frames.iter().any(|frame| frame.is_work);
        let callee = Callee {
            sig,
            known,
            this: None,
            defaults: Defaults::Func(func, 0),
            // What the lambda does is no effect of this code. What it may do is looked at in its own way.
            direct: Direct::No,
        };
        let passed = self.c.passed.len();
        self.starts_work = true;
        // A function that has a name gives what it gives, and the result is converted after the wait.
        let called = self.call_with(&callee, given, want.filter(|_| is_lambda));
        self.starts_work = false;
        self.called(func, given);
        let value = called.values.into_iter().next();
        let (Some(work), Some(value)) = (work, value) else {
            return self.error(span);
        };
        if self.c.has_error(value.ty) || matches!(value.kind, ExprKind::Error) {
            return self.error(span);
        }
        let ExprKind::Closure(id, captures) = value.kind else {
            self.not_a_work(work);
            return self.error(span);
        };
        keep(&mut self.c.passed, passed, |p| p.func != id);
        if is_inside {
            self.work_in_work(work, given);
            return self.error(span);
        }
        self.c.works.push(Work {
            func: id,
            call: given.name,
            given: work.span,
            within: self.func,
            comp: self.comp(),
            is_unused: false,
        });
        let expr = Expr::new(ExprKind::Background(id, captures), called.ret, span);
        self.start_task(after(called.before, expr), given)
    }

    /// `in_background(work)` for a function value.
    fn not_a_work(&mut self, work: &'a ast::Expr) {
        let text = self.c.text(work.span);
        let what = if text.contains('\n') {
            "of this one".to_string()
        } else {
            format!("of `{text}`")
        };
        self.report(
            Diagnostic::error(
                "background.lambda",
                work.span,
                format!(
                    "`in_background` needs a lambda that is written here, or the name of a function: {what}, nobody knows what it reads"
                ),
            )
            .note("write `in_background(() => …)` where the values are"),
        );
    }

    /// Nothing uses the value of an expression. If a work gives it, that is reported when it is known what else the work does.
    pub(super) fn work_is_unused(&mut self, mut value: &Expr) {
        while let ExprKind::Await(inner) | ExprKind::Spawn(inner) = &value.kind {
            value = inner;
        }
        if let ExprKind::Background(func, _) = &value.kind
            && let Some(work) = self.c.works.iter_mut().rfind(|work| work.func == *func)
        {
            work.is_unused = true;
        }
    }

    /// `let f = in_background`
    pub(super) fn in_background_as_value(&mut self, span: Span) -> Expr {
        self.report(
            Diagnostic::error(
                "background.lambda",
                span,
                "`in_background` can only be called, with a lambda that is written there or the name of a function",
            )
            .note("write an `async` function that calls it, and use that one as a value"),
        );
        self.error(span)
    }

    /// `in_background` in a lambda that runs in the background.
    fn work_in_work(&mut self, work: &'a ast::Expr, given: Given<'a>) {
        let mut diagnostic = Diagnostic::error(
            "background.effect",
            given.name,
            "this already runs in the background",
        );
        let instead = match &work.kind {
            ast::ExprKind::Lambda(l) => match without_parens(&l.body).kind {
                ast::ExprKind::Block(_) => None,
                ast::ExprKind::Call(_)
                | ast::ExprKind::Name(_)
                | ast::ExprKind::Member { .. }
                | ast::ExprKind::Index(..) => Some(self.c.text(l.body.span).to_string()),
                _ => Some(format!("({})", self.c.text(without_parens(&l.body).span))),
            },
            ast::ExprKind::Name(_) | ast::ExprKind::Member { .. } => {
                Some(format!("{}()", self.c.text(work.span)))
            }
            _ => None,
        };
        if let Some(instead) = instead {
            let word = self.word_before(given.span, "await");
            let whole = word.map_or(given.span, |word| word.to(given.span));
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                "do it here, without `in_background`",
                whole,
                instead,
            );
        }
        self.report(diagnostic);
    }

    /// `await` or `spawn` in a lambda that runs in the background.
    pub(super) fn no_wait_in_work(
        &mut self,
        word: Span,
        operand: &ast::Expr,
    ) -> Option<Diagnostic> {
        self.needs_wrong = true;
        // That is said about `in_background` itself.
        if let ast::ExprKind::Call(call) = &without_parens(operand).kind {
            if matches!(call.callee.kind, ast::ExprKind::Name(name) if name == "in_background") {
                return None;
            }
            self.c.waited_in_works.push(call.callee.span);
        }
        let is_wait = self.c.text(word) == "await";
        Some(
            Diagnostic::error(
                "background.effect",
                word,
                if is_wait {
                    "nothing can be waited for in the background"
                } else {
                    "nothing can be started in the background"
                },
            )
            .note(WAIT_BEFORE),
        )
    }

    /// Whether a value comes from a call that could run in the background, as far as the heads say of the function and of the one around.
    pub(super) fn only_computes(&self, value: &Expr) -> bool {
        let ExprKind::Call(func, ..) = &value.kind else {
            return false;
        };
        // Pure code can't wait.
        let may_wait = !self.func.is_some_and(|around| self.c.must_be_pure(around));
        may_wait && value.ty != TypeTable::VOID && self.c.funcs[*func].needs.is_none()
    }

    /// Adds that a call can be made in the background, so that there is something to wait for.
    pub(super) fn with_background(&self, diagnostic: Diagnostic, call: Span) -> Diagnostic {
        let edits = vec![
            Edit {
                span: call.at_start(),
                text: "in_background(() => ".into(),
            },
            Edit {
                span: call.at_end(),
                text: ")".into(),
            },
        ];
        diagnostic.fix_edits(FixStatus::Likely, "run it beside the window", edits)
    }
}

pub(super) fn without_parens(mut e: &ast::Expr) -> &ast::Expr {
    while let ast::ExprKind::Paren(inner) = &e.kind {
        e = inner;
    }
    e
}
