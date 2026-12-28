//! `carry: task` and `on drop(task: Task, before: Task?) if !full => …`: views that are carried to a place.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Code, Expr, ExprKind, Handler, HandlerEvent, LocalId, Stmt, StmtKind, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::super::control::to_type;
use super::super::{Body, LocalName};
use super::args::{EventOf, Handled, Use, Value};
use super::guard::answer;
use super::handler::Handling;
use crate::checker::Checker;
use crate::decl::Structural;

/// What everything brings that comes from other programs.
const FROM_OUTSIDE: &str = "List<DropItem>";

impl Checker<'_> {
    /// Whether this is what a `drop` from another program brings: `List<DropItem>`.
    pub(crate) fn is_from_outside(&self, ty: TyId) -> bool {
        let Ty::List(item) = self.kind(ty) else {
            return false;
        };
        let Ty::Enum(id, _) = self.kind(*item) else {
            return false;
        };
        self.lang.enums.get(&Symbol::new("DropItem")) == Some(id)
    }

    /// Reports the types of parameters where the event has them.
    pub(crate) fn no_types_here(&mut self, handler: &ast::Handler) {
        for param in &handler.params {
            let Some(ty) = &param.ty else {
                continue;
            };
            let name = param.name.span;
            let whole = Span::new(name.file, name.end, ty.span.end);
            self.report(
                Diagnostic::error(
                    "syntax.handler",
                    whole,
                    "handler parameters have no types; the event declares them",
                )
                .fix(FixStatus::Certain, "remove the type", whole, ""),
            );
        }
    }
}

/// Whether this is the `drop` that every view has.
pub(super) fn is_drop(call: &Use<'_>, event: EventOf) -> bool {
    matches!(event, EventOf::Every(_)) && call.event(event).sig.name == EventId::Drop.name()
}

impl<'a> Body<'_, 'a> {
    /// The value that a view carries. Its type is what decides where it can go.
    pub(super) fn carried(&mut self, value: &Value<'a>, call: &Use<'a>) -> Code {
        let mut code = self.code(|b| b.value(value.value, None));
        let ty = match self.c.kind(code.expr.ty) {
            Ty::Optional(inner) => *inner,
            _ => code.expr.ty,
        };
        if !self.c.has_error(ty) && !self.can_be_carried(ty, value.value.span) {
            // Nobody has to say that no target takes it either.
            code.expr.ty = TypeTable::ERROR;
        }
        let drag = (call.handlers.iter()).find(|handled| {
            let name = call.event(handled.event).sig.name;
            matches!(handled.event, EventOf::Every(_)) && name == EventId::Drag.name()
        });
        if let Some(drag) = drag {
            self.report(
                Diagnostic::error(
                    "carry.drag",
                    drag.ast.event.span,
                    "`carry` and `on drag` stand on one view, and both want the same movement",
                )
                .label(value.value.span, "it carries this")
                .note("put one of them on a view inside of it, which wins where it is"),
            );
        }
        code
    }

    /// Whether a value of a type can be carried. Reports it if not.
    fn can_be_carried(&mut self, ty: TyId, at: Span) -> bool {
        if self.c.has(ty, Structural::Equatable, &self.env) {
            return true;
        }
        let message = format!(
            "a `{}` can't be carried, because nobody could tell two of them apart",
            self.show(ty)
        );
        let mut diagnostic = Diagnostic::error("carry.type", at, message);
        let part = self.c.culprit(ty, Structural::Equatable, &self.env);
        if let Some(part) = part.filter(|part| *part != ty) {
            diagnostic = diagnostic.note(format!(
                "it holds a `{}`: carry something without it, such as its `id`",
                self.show(part)
            ));
        }
        let part = part.unwrap_or(ty);
        diagnostic = self.c.with_bound(diagnostic, part, "Equatable", at);
        self.report(diagnostic);
        false
    }

    /// One of the handlers of a view for `drop`. `before` has those in front of it, with what they take.
    pub(super) fn drop_handler(
        &mut self,
        call: &Use<'a>,
        handled: &Handled<'a>,
        before: &mut Vec<(TyId, &'a ast::Handler)>,
    ) -> Option<Handler> {
        let ast = handled.ast;
        let event = call.event(handled.event).clone();
        let Some(mut types) = self.taken(ast) else {
            self.quietly_handler(ast);
            return None;
        };
        self.not_asked(types[0], ast, before);
        before.push((types[0], ast));
        let guarded = [ast];
        let handling = match ast.guard {
            Some(_) => {
                // Asked whether it would take it, the function does nothing.
                types.push(TypeTable::BOOL);
                Handling {
                    guarded: &guarded,
                    last: None,
                    is_asked: true,
                }
            }
            None => Handling {
                last: Some(ast),
                ..Handling::default()
            },
        };
        let func = self.handler(&event, &types, false, None, handling);
        Some(Handler {
            event: HandlerEvent::Scene(EventId::Drop),
            func,
            span: ast.span,
        })
    }

    /// Reports a handler that nothing reaches, because one before it takes everything of the type.
    fn not_asked(&mut self, ty: TyId, ast: &'a ast::Handler, before: &[(TyId, &'a ast::Handler)]) {
        if self.c.has_error(ty) {
            return;
        }
        let first = (before.iter()).find(|(taken, first)| *taken == ty && first.guard.is_none());
        let Some((_, first)) = first else {
            return;
        };
        let message = format!(
            "each `{}` goes to the `drop` before this one",
            self.show(ty)
        );
        self.report(
            Diagnostic::error("event.duplicate", ast.event.span, message)
                .label(first.event.span, "this one has no condition")
                .note("the one without a condition comes last"),
        );
    }

    /// The types that a handler for `drop` says it takes, or nothing if it doesn't say so.
    fn taken(&mut self, ast: &'a ast::Handler) -> Option<Vec<TyId>> {
        let event = ast.event.span;
        let Some(item) = ast.params.first() else {
            let mut diagnostic = untyped(event);
            if !ast.passed_on {
                let new = format!("(_: {FROM_OUTSIDE})");
                let title = "take files and text from other programs";
                diagnostic = diagnostic.fix(FixStatus::Likely, title, event.at_end(), new);
            }
            self.report(diagnostic);
            return None;
        };
        let Some(written) = &item.ty else {
            let at = item.name.span;
            let title = "take files and text from other programs";
            let new = format!(": {FROM_OUTSIDE}");
            self.report(untyped(at).fix(FixStatus::Likely, title, at.at_end(), new));
            return None;
        };
        let ty = self.written(written);
        let is_from_outside = self.c.is_from_outside(ty);
        if !is_from_outside && !self.c.has_error(ty) {
            let listed = match self.c.kind(ty) {
                Ty::List(item) => Some(*item),
                _ => None,
            };
            if let Some(item) = listed {
                let shown = self.show(item);
                self.report(
                    Diagnostic::error(
                        "drop.type",
                        written.span,
                        "only one thing is carried at a time, never a list of them",
                    )
                    .fix(
                        FixStatus::Likely,
                        format!("take one `{shown}`"),
                        written.span,
                        shown,
                    ),
                );
                return None;
            }
            self.can_be_carried(ty, written.span);
        }
        let mut types = vec![ty];
        if let Some(before) = ast.params.get(1) {
            if is_from_outside {
                self.report(Diagnostic::error(
                    "event.parameters",
                    before.name.span,
                    "what comes from another program goes to the whole view, not to a place between its items",
                ));
                return None;
            }
            types.push(self.place_taken(before)?);
        }
        if let Some(more) = ast.params.get(2) {
            self.report(Diagnostic::error(
                "event.parameters",
                more.name.span,
                "`drop` only brings what was carried and the item behind its new place",
            ));
            return None;
        }
        Some(types)
    }

    /// The type of the item after the place: an optional.
    fn place_taken(&mut self, param: &'a ast::Param) -> Option<TyId> {
        let Some(written) = &param.ty else {
            let at = param.name.span;
            self.report(untyped(at));
            return None;
        };
        let ty = self.written(written);
        if self.c.has_error(ty) || matches!(self.c.kind(ty), Ty::Optional(_)) {
            return Some(ty);
        }
        self.report(
            Diagnostic::error(
                "drop.place",
                written.span,
                "behind the last item there is no item, so this can be `none`",
            )
            .fix(FixStatus::Certain, "add `?`", written.span.at_end(), "?"),
        );
        Some(self.c.optional(ty))
    }

    /// Reports a condition that has asked about something which isn't known before the view is let go.
    pub(super) fn asked_too_early(&mut self, types: &[TyId], ast: &'a ast::Handler) {
        let Some(guard) = &ast.guard else {
            return;
        };
        for (i, param) in ast.params.iter().enumerate() {
            let name = param.name.name;
            let known = (self.names.iter().rev()).find(|(known, _)| *known == name);
            let is_used = matches!(known, Some((_, LocalName::Var(var))) if self.vars[*var].used);
            let why = match i {
                0 if !self.c.is_from_outside(types[0]) => continue,
                0 => "other programs only say what they bring when it is let go",
                _ => "the place is only looked for once something takes it",
            };
            if is_used {
                self.report(
                    Diagnostic::error(
                        "event.guard",
                        guard.span,
                        format!("the condition can't ask about `{name}`"),
                    )
                    .note(why)
                    .note("ask in the handler, which can do nothing then"),
                );
            }
        }
    }

    /// `if asks { return true }`, for a handler that is only asked whether it would take something.
    pub(super) fn only_asked(&self, asks: LocalId, span: Span) -> Stmt {
        let leave = Stmt {
            kind: StmtKind::Return(Some(answer(true, span))),
            span,
        };
        let then = Expr::new(ExprKind::Block(vec![leave], None), TypeTable::NEVER, span);
        let asks = Expr::new(ExprKind::Local(asks), TypeTable::BOOL, span);
        let then = Box::new(to_type(then, TypeTable::VOID));
        let whole = ExprKind::If(Box::new(asks), then, None);
        let kind = StmtKind::Expr(Expr::new(whole, TypeTable::VOID, span));
        Stmt { kind, span }
    }
}

fn untyped(at: Span) -> Diagnostic {
    Diagnostic::error("drop.type", at, "`drop` takes what the type says, and here is none")
        .note("`on drop(task: Task) => …` takes a view with `carry: task`, and `on drop(items: List<DropItem>) => …` files and text from other programs")
}
