//! `on key(k) if k.is(.enter) => …`: handlers with a condition, which use a key or the wheel, or take what is carried, if it holds.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, LocalId, Stmt, StmtKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::super::control::to_type;
use super::super::instance::Waits;
use super::super::{Body, VarKind};
use super::handler::{Handling, brings};
use crate::checker::Checker;
use crate::comps::EventSig;
use crate::effects::EffectKind;
use crate::syms::sym;

/// Whether an event is offered to others when the condition of a handler is false. What is carried is another matter.
pub(crate) fn goes_on(event: Symbol) -> bool {
    event == "key" || event == "wheel"
}

impl Checker<'_> {
    /// Reports a condition of a handler for an event that nobody else would get.
    pub fn guard_of_other(&mut self, ast: &ast::Handler) {
        let Some(guard) = &ast.guard else {
            return;
        };
        let message = format!(
            "`{}` can't have a condition: only a `key`, a `wheel` or what is carried is offered to others when it is false",
            ast.event.name
        );
        let (cond, body) = (self.text(guard.span), self.text(ast.body.span));
        let new = match ast.arrow {
            true => format!("=> {cond} {{ {body} }}"),
            false => format!("{{ {cond} {body} }}"),
        };
        let whole = Span::new(ast.span.file, guard.span.start, ast.span.end);
        self.report(Diagnostic::error("event.guard", guard.span, message).fix(
            FixStatus::Certain,
            "ask in the handler",
            whole,
            new,
        ));
    }

    /// What to say about a handler for `key` or `wheel` behind one that has no condition.
    pub fn never_asked(code: &'static str, ast: &ast::Handler, last: &ast::Handler) -> Diagnostic {
        let message = match ast.event.name.as_str() {
            "wheel" => "this never runs, because the handler before it takes the wheel in any case",
            _ => "this never runs, because the handler before it takes every key",
        };
        Diagnostic::error(code, ast.event.span, message)
            .label(last.event.span, "this one has no condition")
            .note("the one without a condition comes last")
    }
}

impl<'a> Body<'_, 'a> {
    /// The code of all handlers of a call for `key` or `wheel`, if some have a condition. The first one whose condition holds uses it.
    pub(super) fn first_that_uses(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        Handling {
            guarded,
            last,
            is_asked,
            ..
        }: Handling<'_, 'a>,
        span: Span,
    ) -> Expr {
        let asks = is_asked.then(|| LocalId(types.len() as u32 - 1));
        for ty in types {
            self.temporary(*ty, span);
        }
        let mut stmts = Vec::new();
        for &handler in guarded {
            let code = self.scoped(|b| {
                let mut stmts = b.names_of_brought(event, types, handler);
                stmts.push(b.guarded(event, types, asks, handler));
                b.sequence(stmts, None, handler.span)
            });
            stmts.push(Stmt {
                kind: StmtKind::Expr(code),
                span: handler.span,
            });
        }
        let no = answer(false, span);
        let Some(last) = last else {
            return self.sequence(stmts, Some(no), span);
        };
        let code = self.scoped(|b| {
            let mut stmts = b.names_of_brought(event, types, last);
            if event.sig.name == "wheel" {
                // Whoever has no condition uses it, and has no answer to give.
                if !last.passed_on {
                    let code = b.uses(event, types, None, last, &last.body);
                    return b.sequence(stmts, Some(code), last.span);
                }
                stmts.push(Stmt {
                    kind: StmtKind::Expr(b.pass_on(event, types, false, last)),
                    span: last.span,
                });
                return b.sequence(stmts, Some(answer(true, last.span)), last.span);
            }
            let waits = Waits::of(&last.body);
            if (waits.waits || waits.spawns) && !waits.returns && !b.in_phase() {
                b.as_task(event, types, last, &mut stmts);
                b.sequence(stmts, Some(no), last.span)
            } else {
                b.handler_code(last, true, true, waits.returns, stmts)
            }
        });
        self.sequence(stmts, Some(code), span)
    }

    /// Gives what the event brings the names that a handler has for it. The function has it in its first locals.
    fn names_of_brought(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        ast: &'a ast::Handler,
    ) -> Vec<Stmt> {
        self.frame().handler = Some(brings(event, types, Some(ast)));
        let mut stmts = Vec::new();
        for (i, (param, ty)) in ast.params.iter().zip(types).enumerate() {
            let name = param.name;
            if name.name == sym().underscore {
                continue;
            }
            let (var, local) = self.declare(name, *ty, VarKind::LambdaParam);
            self.vars[var].used |= ast.params.len() > types.len();
            let value = Expr::new(ExprKind::Local(LocalId(i as u32)), *ty, name.span);
            stmts.push(Stmt {
                kind: StmtKind::Let(local, value),
                span: name.span,
            });
        }
        self.too_many_params(event, types, Some(ast));
        stmts
    }

    /// `if g { …; return true }`. `asks` holds `true` if somebody only asks for the answer.
    fn guarded(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        asks: Option<LocalId>,
        ast: &'a ast::Handler,
    ) -> Stmt {
        let span = ast.span;
        let Some(guard) = &ast.guard else {
            let kind = StmtKind::Expr(self.void(span));
            return Stmt { kind, span };
        };
        let from = self.frame().effects.len();
        let (condition, then, otherwise, before) = self.tested(&guard.cond, &ast.body);
        if asks.is_some() {
            let effects = self.frame().effects[from..].to_vec();
            self.c.drop_conditions.push(effects);
            self.asked_too_early(types, ast);
        }
        let (then, end) = self.branch(&then, |b, block| b.uses(event, types, asks, ast, block));
        self.meet(before, vec![end, Some(otherwise)]);
        let then = Box::new(to_type(then, TypeTable::VOID));
        let kind = ExprKind::If(Box::new(condition), then, None);
        let whole = Expr::new(kind, TypeTable::VOID, span);
        Stmt {
            kind: StmtKind::Expr(whole),
            span,
        }
    }

    /// What a handler does with an event that it uses: `…; return true`.
    fn uses(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        asks: Option<LocalId>,
        ast: &'a ast::Handler,
        block: &'a ast::Block,
    ) -> Expr {
        let mut stmts: Vec<Stmt> = asks
            .map(|asks| self.only_asked(asks, block.span))
            .into_iter()
            .collect();
        let waits = Waits::of(block);
        // A handler of a phase can't wait, which is said where it does.
        if (waits.waits || waits.spawns) && !self.in_phase() {
            self.as_task(event, types, ast, &mut stmts);
        } else {
            self.frame().uses_key = true;
            let code = self.steps(block);
            self.frame().uses_key = false;
            if code.ty == TypeTable::NEVER {
                return self.sequence(stmts, Some(code), block.span);
            }
            let span = code.span;
            let kind = StmtKind::Expr(code);
            stmts.push(Stmt { kind, span });
        }
        let used = StmtKind::Return(Some(answer(true, block.span)));
        stmts.push(Stmt {
            kind: used,
            span: block.span,
        });
        Expr::new(ExprKind::Block(stmts, None), TypeTable::NEVER, block.span)
    }

    /// Starts what a handler does as a task, because it waits.
    fn as_task(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        ast: &'a ast::Handler,
        out: &mut Vec<Stmt>,
    ) {
        let block = &ast.body;
        let span = block.span;
        let func = self.waiting_code(block, brings(event, types, Some(ast)));
        let of_func = func.ty;
        let local = self.temporary(of_func, span);
        out.push(Stmt {
            kind: StmtKind::Let(local, func),
            span,
        });
        self.effect(EffectKind::Start, span);
        let func = Expr::new(ExprKind::Local(local), of_func, span);
        let task = self.c.ty(Ty::Task(TypeTable::VOID));
        let call = ExprKind::CallValue(Box::new(func), Vec::new());
        out.push(Stmt {
            kind: StmtKind::Expr(Expr::new(call, task, span)),
            span,
        });
    }
}

/// Whether a handler has used what the event brings.
pub(super) fn answer(is_used: bool, span: Span) -> Expr {
    let value = ExprKind::Const(Const::Bool(is_used));
    Expr::new(value, TypeTable::BOOL, span)
}
