//! The answer of a `key` handler: whether it has used the key.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Conversion, Expr, ExprKind, Stmt, StmtKind, Ty, TypeTable};
use mosaic_syntax::ast;

use super::super::Body;
use super::super::control::to_type;

const ANSWER: &str = "a `key` handler gives `true` if it has used the key, and with `false` the key goes on to the views around";

/// Where code ends, if nothing leaves it earlier.
enum End<'e> {
    Value(&'e Expr),
    /// A block without a value.
    Nothing(Span),
    /// The other way of an `if` without `else`.
    NoElse(Span),
}

impl Body<'_, '_> {
    /// The answer after `=>`. `None` if the code there has no value, which is fine for a call that only does something.
    ///
    /// An `if` and a `match` have run as statements, because only their types tell whether they are more than that.
    pub(super) fn answer(&mut self, code: &Expr) -> Option<Expr> {
        let mut ends = Vec::new();
        each_end(code, &mut ends);
        let is_branched = matches!(code.kind, ExprKind::If(..) | ExprKind::Match(..));
        let has_answer = ends.iter().any(|end| match end {
            End::Value(value) if is_branched => self.is_answer(value),
            End::Value(value) => !matches!(
                self.c.kind(value.ty),
                Ty::Void | Ty::Never | Ty::Error | Ty::Task(_)
            ),
            End::Nothing(_) | End::NoElse(_) => false,
        });
        if !has_answer {
            return None;
        }
        let mut is_right = true;
        for end in ends {
            let diagnostic = match end {
                End::Value(value) => {
                    self.is_meant_as_result(value.span);
                    if self.is_answer(value) {
                        continue;
                    }
                    is_right = false;
                    if value.ty != TypeTable::VOID {
                        let before = self.c.diagnostics.len();
                        self.mismatch(value, TypeTable::BOOL, value.span);
                        if self.c.diagnostics.len() > before
                            && let Some(last) = self.c.diagnostics.last_mut()
                        {
                            last.notes.push(ANSWER.into());
                        }
                        continue;
                    }
                    let title = "say that the key is used";
                    let message = "this gives nothing, and the other branches give an answer";
                    Diagnostic::error("type.void", value.span, message).fix(
                        FixStatus::Likely,
                        title,
                        value.span.at_end(),
                        "; true",
                    )
                }
                End::Nothing(span) => {
                    let message = "this gives nothing, and the other branches give an answer";
                    Diagnostic::error("type.void", span, message)
                }
                End::NoElse(span) => {
                    let message = "without `else`, there is no answer when the condition is false";
                    Diagnostic::error("type.missing_else", span, message).fix(
                        FixStatus::Likely,
                        "pass the key on then",
                        span.at_end(),
                        " else { false }",
                    )
                }
            };
            is_right = false;
            self.report(diagnostic.note(ANSWER));
        }
        Some(if is_right {
            self.with_answer(code.clone())
        } else {
            self.error(code.span)
        })
    }

    /// Reports `on key(k) => k.is(.enter) && await ask()`: the answer would come too late. `code` is what follows `=>`.
    ///
    /// Without an answer, as in `on key => await save()`, a handler can wait, and doesn't use the key.
    pub(super) fn answers_later(&mut self, code: &Expr) {
        let mut ends = Vec::new();
        each_end(code, &mut ends);
        let mut answers = Vec::new();
        for end in ends {
            if let End::Value(value) = end
                && self.c.underlying(value.ty) == TypeTable::BOOL
            {
                answers.push(value.span);
            }
        }
        if answers.is_empty() {
            return;
        }
        for span in &answers {
            self.is_meant_as_result(*span);
        }
        let mut waiting = Waiting::default();
        waiting.expr(code);
        for (whole, task, name) in waiting.found {
            let word = Span::new(whole.file, whole.start, whole.start + 5);
            let is_statement = waiting.statements.contains(&whole) && !answers.contains(&whole);
            let diagnostic = self.key_waits(word, task, name, is_statement);
            self.report(diagnostic);
        }
    }

    /// Whether a value is a `bool`. Something that was reported can be one.
    fn is_answer(&self, value: &Expr) -> bool {
        matches!(
            self.c.underlying(value.ty),
            TypeTable::BOOL | TypeTable::ERROR
        )
    }

    /// Gives the value at the ends of code that ran as a statement.
    fn with_answer(&mut self, code: Expr) -> Expr {
        if code.ty == TypeTable::NEVER {
            return to_type(code, TypeTable::BOOL);
        }
        let kind = match code.kind {
            ExprKind::Convert(Conversion::FromNever, inner) => {
                return to_type(*inner, TypeTable::BOOL);
            }
            ExprKind::If(condition, then, or_else) => {
                let then = Box::new(self.with_answer(*then));
                let or_else = or_else.map(|e| Box::new(self.with_answer(*e)));
                ExprKind::If(condition, then, or_else)
            }
            ExprKind::Match(value, mut arms) => {
                for arm in &mut arms {
                    let body = std::mem::replace(&mut arm.body, self.void(code.span));
                    arm.body = self.with_answer(body);
                }
                ExprKind::Match(value, arms)
            }
            ExprKind::Block(mut stmts, None) => match stmts.pop() {
                Some(Stmt {
                    kind: StmtKind::Expr(value),
                    ..
                }) => {
                    let value = self.with_answer(value);
                    if stmts.is_empty() {
                        return value;
                    }
                    ExprKind::Block(stmts, Some(Box::new(value)))
                }
                last => {
                    stmts.extend(last);
                    ExprKind::Block(stmts, None)
                }
            },
            kind => return self.without_refinement(Expr { kind, ..code }),
        };
        Expr::new(kind, TypeTable::BOOL, code.span)
    }

    /// Reports a block that never gives an answer, or drops it at its end.
    ///
    /// The end of a block is `false` as well, but only if it also has a `return` with a value.
    pub(super) fn answer_is_returned(&mut self, ast: &ast::Handler, code: &Expr, returns: bool) {
        let mut ends = Vec::new();
        each_end(code, &mut ends);
        let mut dropped = Vec::new();
        for end in ends {
            if let End::Value(value) = end
                && self.c.underlying(value.ty) == TypeTable::BOOL
            {
                dropped.push(value.span);
            }
        }
        for span in &dropped {
            self.is_meant_as_result(*span);
        }
        let code = "function.missing_return";
        if let Some(first) = dropped.first() {
            let edits = dropped.iter().map(|span| Edit {
                span: span.at_start(),
                text: "return ".into(),
            });
            let message =
                "whether the key is used stands after `return`, and this value is dropped";
            self.report(
                Diagnostic::error(code, *first, message)
                    .note(ANSWER)
                    .fix_edits(FixStatus::Certain, "return it", edits.collect()),
            );
        } else if !returns {
            let message = "this never says whether it has used the key, so the key also goes to the views around";
            let note =
                "write `return true` where the key is used, and `return false` where it isn't";
            let mut diagnostic = Diagnostic::error(code, ast.event.span, message).note(note);
            let mut edits = Vec::new();
            if self.where_key_is_used(&ast.body, &mut edits) && !edits.is_empty() {
                let title = "say that the key is used where something is done";
                diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
            }
            self.report(diagnostic);
        }
    }
}

/// Each `await` and `spawn` in some code.
#[derive(Default)]
struct Waiting {
    /// All of it, and what is waited for.
    found: Vec<(Span, Span, &'static str)>,
    /// Where statements are that are only an expression.
    statements: Vec<Span>,
}

impl Visitor for Waiting {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Await(task) => self.found.push((e.span, task.span, "await")),
            ExprKind::Spawn(task) => self.found.push((e.span, task.span, "spawn")),
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Expr(e) = &stmt.kind {
            self.statements.push(e.span);
        }
        read::walk_stmt(self, stmt);
    }
}

/// Finds all places where code can end.
fn each_end<'e>(code: &'e Expr, out: &mut Vec<End<'e>>) {
    match &code.kind {
        _ if code.ty == TypeTable::NEVER => {}
        ExprKind::Convert(Conversion::FromNever, _) => {}
        ExprKind::If(_, then, or_else) => {
            each_end(then, out);
            match or_else {
                Some(or_else) => each_end(or_else, out),
                None => out.push(End::NoElse(code.span)),
            }
        }
        ExprKind::Match(_, arms) => {
            for arm in arms {
                each_end(&arm.body, out);
            }
        }
        ExprKind::Block(_, Some(value)) => each_end(value, out),
        ExprKind::Block(stmts, None) => match stmts.last().map(|s| &s.kind) {
            Some(StmtKind::Expr(value)) => each_end(value, out),
            _ => out.push(End::Nothing(code.span)),
        },
        _ => out.push(End::Value(code)),
    }
}
