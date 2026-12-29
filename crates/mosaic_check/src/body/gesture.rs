//! What only code of gestures can do: `go`, and `claim()`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, CompId, CompKind, Const, Expr, ExprKind, FuncId, Place, PlaceRoot, Stmt, StmtKind, Ty,
    TypeTable,
};
use mosaic_syntax::ast::Ident;

use super::{Body, Ret, Want};
use crate::comps::Sort;
use crate::effects::EffectKind;

impl<'a> Body<'_, 'a> {
    /// The gesture around the code.
    fn gesture(&self) -> Option<CompId> {
        let comp = self.comp()?;
        (self.c.comps[comp].sort == Sort::Gesture).then_some(comp)
    }

    /// Whether the code is directly in a handler of a phase.
    pub(super) fn in_phase(&self) -> bool {
        let is_handler = matches!(&self.frames[..], [only] if only.handler.is_some());
        is_handler && self.gesture().is_some()
    }

    /// `go x`: the phase changes, and the handler is left.
    pub(super) fn go(&mut self, to: Ident, span: Span, out: &mut Vec<Stmt>) {
        let word = Span::new(span.file, span.start, span.start + 2);
        let Some(comp) = self.gesture() else {
            self.report(Diagnostic::error(
                "gesture.go",
                word,
                "`go` changes the phase of a gesture, and this isn't in one",
            ));
            return;
        };
        if to.name == Symbol::EMPTY {
            return;
        }
        let found = self.c.reach_phase(comp, to.name);
        match found {
            Some((_, def)) => self.c.index.refer(to.span, def),
            None => self.c.unknown_phase(comp, to),
        }
        if !self.in_phase() {
            let what = match self.frame().lambda {
                Some(_) => "a lambda",
                None => "a function",
            };
            self.report(
                Diagnostic::error(
                    "gesture.go",
                    word,
                    format!("`go` ends a handler of a phase, and this is in {what}"),
                )
                .note(format!(
                    "`go {}` has to stand in the handler itself, which can also ask what a function gives",
                    to.name
                )),
            );
            return;
        }
        if self.frame().in_defer {
            self.report(Diagnostic::error(
                "defer.leaves",
                word,
                "code after `defer` can't leave the handler, because it is being left already",
            ));
            return;
        }
        let CompKind::Gesture { phase, .. } = self.c.program.comps[comp].kind else {
            return;
        };
        let Some((number, _)) = found else {
            return;
        };
        out.push(self.set_phase(phase, number, span));
        // A key that changes the phase is used.
        let answer = matches!(self.frame().ret, Ret::Known(TypeTable::BOOL));
        let answer =
            answer.then(|| Expr::new(ExprKind::Const(Const::Bool(true)), TypeTable::BOOL, span));
        out.push(Stmt {
            kind: StmtKind::Return(answer),
            span,
        });
    }

    /// Reports `go(held)`, `go("held")` and `go .held`, if nothing is called `go`.
    pub(super) fn report_go(&mut self, go: Ident) -> bool {
        let Some(comp) = self.gesture().filter(|_| go.name == "go") else {
            return false;
        };
        let after = self.after(go.span);
        let name = after.trim_start_matches([' ', '(', '.', '"']);
        let end = name.find(|c: char| !c.is_alphanumeric() && c != '_');
        let (name, mut rest) = name.split_at(end.unwrap_or(name.len()));
        if after.trim_start().starts_with('(') {
            let Some(behind) = rest.trim_start_matches('"').strip_prefix(')') else {
                return false;
            };
            rest = behind;
        }
        let phase = Symbol::new(name);
        if self.c.reach_phase(comp, phase).is_none() {
            return false;
        }
        // It is no name of a value either, which this says already.
        self.unknown.insert(phase, None);
        let end = go.span.end + (after.len() - rest.len()) as u32;
        let between = Span::new(go.span.file, go.span.end, end);
        let unknown = Diagnostic::error("name.unknown", go.span, "there is no name `go` here");
        let text = &self.c.project.sources.file(go.span.file).text[..go.span.start as usize];
        let before = text.trim_end_matches([' ', '\t']);
        let is_step = before.ends_with(['{', ';', '\n']) || before.ends_with("=>");
        self.report(if is_step {
            let title = format!("write `go {name}`, which changes the phase");
            unknown.fix(FixStatus::Certain, title, between, format!(" {name}"))
        } else {
            unknown.note(format!("`go {name}` changes the phase, and is a statement"))
        });
        true
    }

    fn set_phase(&mut self, phase: CellId, number: usize, span: Span) -> Stmt {
        self.effect(EffectKind::Write(Symbol::new("phase")), span);
        let place = Place {
            root: PlaceRoot::Cell(phase),
            path: Vec::new(),
            ty: TypeTable::INT,
        };
        let number = ExprKind::Const(Const::Int(number as i128));
        let number = Expr::new(number, TypeTable::INT, span);
        Stmt {
            kind: StmtKind::Assign(place, number),
            span,
        }
    }

    /// Reports an `await` in a handler of a phase.
    pub(super) fn no_wait_in_phase(&self, word: Span) -> Diagnostic {
        Diagnostic::error(
            "gesture.handler",
            word,
            "a handler of a phase can't wait, because the gesture goes on with the next event",
        )
        .note("call an `async` function without `await`: that starts a task, which can wait")
    }

    /// `claim()`. Gives whether it can stand here.
    pub(super) fn claims(&mut self, claim: FuncId, name: Span) -> bool {
        // Its own effect says more than that it is called.
        let effects = &mut self.frame().effects;
        effects.pop_if(|effect| effect.kind == EffectKind::Call(claim));
        let fits = self.gesture().is_some();
        if fits {
            self.effect(EffectKind::Claim, name);
        } else {
            // Without the call there is no effect either.
            self.frame().effects.retain(|e| e.span != name);
            self.not_in_gesture(name);
        }
        fits
    }

    fn not_in_gesture(&mut self, name: Span) {
        self.report(
            Diagnostic::error(
                "gesture.claim",
                name,
                "`claim` takes a press for a gesture, and this isn't in one",
            )
            .note("a `gesture` has handlers that can, and `use` attaches it to a view"),
        );
    }

    /// `claim` without a call.
    pub(super) fn claim_as_value(&mut self, span: Span, want: Want) -> Expr {
        if self.gesture().is_none() {
            self.not_in_gesture(span);
            return self.error(span);
        }
        let mut diagnostic = Diagnostic::error(
            "gesture.claim",
            span,
            "`claim` can only be called, and isn't a value",
        );
        let is_action = want.is_none_or(|ty| {
            matches!(self.c.kind(ty), Ty::Func { params, ret, .. }
                if params.is_empty() && *ret == TypeTable::VOID)
        });
        // A lambda would never be called where the value is lost: as a statement, or as all that a lambda does.
        let ends_lambda = self.frame().lambda.is_some_and(|l| l.end == span.end);
        if want.is_none() && (self.task_ok || ends_lambda) {
            diagnostic = diagnostic.fix(FixStatus::Certain, "call it", span.at_end(), "()");
        } else if is_action {
            let title = "call it in a lambda";
            diagnostic = diagnostic.fix(FixStatus::Certain, title, span, "() => claim()");
        }
        self.report(diagnostic);
        self.error(span)
    }
}
