//! Handlers of events.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CompId, Const, Expr, ExprKind, FuncBody, FuncId, LocalId, Stmt, StmtKind, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::super::instance::Waits;
use super::super::{Body, Brings, Ret, VarKind};
use super::bind::Bound;
use crate::comps::EventSig;
use crate::decl::{FuncInfo, Owner};
use crate::syms::sym;
use crate::text::has_word;

/// The handlers that one event has in a call or a phase.
#[derive(Clone, Copy, Default)]
pub(crate) struct Handling<'s, 'a> {
    /// Those with a condition, which only `key`, `wheel` and `drop` can have, in the order in which they are asked.
    pub guarded: &'s [&'a ast::Handler],
    /// The one without.
    pub last: Option<&'a ast::Handler>,
    /// The last parameter of the event says that somebody only asks whether a condition holds.
    pub is_asked: bool,
    /// What the view does first with a click.
    pub command: Option<&'s Expr>,
}

/// What is known of the function of a handler before its code.
pub(super) struct Made<'m> {
    /// Of the event.
    pub name: &'m str,
    /// Of what the event brings, which are its parameters.
    pub types: &'m [TyId],
    pub ret: TyId,
    pub is_async: bool,
    pub must_wait: bool,
    pub brings: Option<Brings>,
    pub span: Span,
}

impl<'a> Body<'_, 'a> {
    /// The function that an event calls: first it stores what `bind` asks for, and then it runs the handler.
    ///
    /// `types` are those of the parameters of the event. The function has all of them, whatever the handler leaves out. Handlers with a
    /// condition become a part of the same function, in front of the one without.
    pub(super) fn handler(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        is_key: bool,
        bound: Option<&Bound<'a>>,
        handling: Handling<'_, 'a>,
    ) -> FuncId {
        let Handling {
            guarded,
            last: ast,
            command,
            ..
        } = handling;
        let first = guarded.first().copied().or(ast);
        let span = first.map_or_else(
            || {
                let command = command.map(|command| command.span);
                bound.map(|b| b.span).or(command).unwrap_or_default()
            },
            |h| h.event.span,
        );
        let waits = ast.map(|h| Waits::of(&h.body)).unwrap_or_default();
        let can_wait = waits.waits || waits.spawns;
        let gives = !guarded.is_empty() || is_key && (!can_wait || waits.returns);
        let made = Made {
            name: event.sig.name.as_str(),
            types,
            ret: if gives {
                TypeTable::BOOL
            } else {
                TypeTable::VOID
            },
            is_async: can_wait && !gives,
            must_wait: waits.waits && guarded.is_empty(),
            brings: Some(brings(event, types, first)),
            span,
        };
        self.made_handler(made, |b| {
            if !guarded.is_empty() {
                return b.first_that_uses(event, types, handling, span);
            }
            b.handler_params(event, types, ast);
            let mut stmts = Vec::new();
            if let Some(bound) = bound {
                b.store(bound, types[0], &mut stmts);
            }
            stmts.extend(command.and_then(|command| b.click_of_command(command)));
            match ast {
                Some(ast) if ast.passed_on => {
                    let code = b.pass_on(event, types, is_key, ast);
                    b.sequence(stmts, Some(code), span)
                }
                Some(ast) => b.handler_code(ast, is_key, gives, waits.returns, stmts),
                None => b.sequence(stmts, None, span),
            }
        })
    }

    /// Makes the function of a handler. `code` begins with a local for each parameter.
    pub(super) fn made_handler(
        &mut self,
        made: Made<'_>,
        code: impl FnOnce(&mut Self) -> Expr,
    ) -> FuncId {
        let (comp, block) = self.here();
        let params = made.types.len();
        let id = self.new_handler(comp, made.name, made.span);
        let func = &mut self.c.program.funcs[id];
        func.owner = Some((comp, block));
        func.params = params as u32;
        func.defaults = vec![None; params];
        func.ret = made.ret;
        func.is_async = made.is_async;

        // It runs later, when states can have other values.
        let facts = self.flow.fork();
        let outer = self.func.replace(id);
        let role = self.role.take();
        let needs_wrong = std::mem::take(&mut self.needs_wrong);
        self.enter(Ret::Known(made.ret), made.is_async);
        let frame = self.frame();
        frame.must_wait = made.must_wait;
        frame.params = params as u32;
        frame.handler = made.brings;
        self.begins_later();
        let code = self.apart(|b| b.scoped(code));
        let frame = self.leave();
        self.flow.back(facts);
        self.func = outer;
        self.role = role;
        let func = &mut self.c.program.funcs[id];
        func.locals = frame.locals;
        func.body = FuncBody::Expr(code);
        let info = &mut self.c.funcs[id];
        info.effects = frame.effects;
        info.uses = frame.uses;
        info.closures = frame.closures;
        info.needs_wrong = std::mem::replace(&mut self.needs_wrong, needs_wrong);
        id
    }

    fn new_handler(&mut self, comp: CompId, event: &str, span: Span) -> FuncId {
        let name = format!("{}.on_{event}", self.c.comps[comp].name);
        let names = self.scope.names.clone();
        let info = FuncInfo::made(self.env.module, Owner::Component(comp), names);
        let id = self.c.new_func(Symbol::new(&name), span, info);
        self.c.program.funcs[id].generics = self.env.generics.to_vec();
        id
    }

    fn handler_params(&mut self, event: &EventSig, types: &[TyId], ast: Option<&'a ast::Handler>) {
        let written = ast.map_or(&[][..], |h| &h.params);
        for (i, ty) in types.iter().enumerate() {
            match written.get(i).map(|param| param.name) {
                Some(name) if name.name != sym().underscore => {
                    let (var, _) = self.declare(name, *ty, VarKind::LambdaParam);
                    self.vars[var].used |= written.len() > types.len();
                }
                Some(name) => {
                    self.temporary(*ty, name.span);
                }
                None => {
                    let span = ast.map_or(Span::default(), |h| h.event.span);
                    self.temporary(*ty, span);
                }
            }
        }
        self.too_many_params(event, types, ast);
    }

    /// Reports names for more than an event brings.
    pub(super) fn too_many_params(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        ast: Option<&'a ast::Handler>,
    ) {
        let written = ast.map_or(&[][..], |h| &h.params);
        let Some(extra) = written.get(types.len()..).filter(|e| !e.is_empty()) else {
            return;
        };
        let (first, last) = (extra[0].name.span, extra[extra.len() - 1].name.span);
        let name = event.sig.name;
        let brings = match &event.sig.params[..] {
            [] => format!("`{name}` brings nothing"),
            [one] => format!("`{name}` only brings `{}`", one.name),
            params => {
                let names: Vec<String> = params.iter().map(|p| format!("`{}`", p.name)).collect();
                format!("`{name}` only brings {}", names.join(", "))
            }
        };
        let mut diagnostic = Diagnostic::error("event.parameters", first.to(last), brings);
        // Those that the handler uses are the ones that it means.
        let body = ast.map_or("", |h| self.c.text(h.body.span));
        let names = written.iter().map(|param| param.name.name.as_str());
        let mut kept: Vec<&str> = (names.clone())
            .filter(|name| has_word(body, name))
            .collect();
        if kept.len() <= types.len() {
            if kept.is_empty() {
                kept = names.take(types.len()).collect();
            }
            let all = written[0].name.span.to(last);
            let place = match kept.len() {
                0 => self.parens_around(all, all),
                _ => Some(all),
            };
            if let Some(place) = place {
                let title = "leave out the rest";
                diagnostic = diagnostic.fix(FixStatus::Likely, title, place, kept.join(", "));
            }
        }
        self.report(diagnostic);
        for name in extra.iter().map(|param| param.name) {
            if name.name == sym().underscore {
                continue;
            }
            let (var, _) = self.declare(name, TypeTable::ERROR, VarKind::LambdaParam);
            self.vars[var].used = true;
        }
    }

    /// The parentheses around some names.
    fn parens_around(&self, first: Span, last: Span) -> Option<Span> {
        let text = &self.c.project.sources.file(first.file).text;
        let start = text[..first.start as usize].trim_end();
        let end = &text[last.end as usize..];
        let close = end.len() - end.trim_start().len();
        (start.ends_with('(') && end.trim_start().starts_with(')')).then(|| {
            let close = last.end + close as u32 + 1;
            Span::new(first.file, start.len() as u32 - 1, close)
        })
    }

    pub(super) fn handler_code(
        &mut self,
        ast: &'a ast::Handler,
        is_key: bool,
        gives: bool,
        returns: bool,
        mut stmts: Vec<Stmt>,
    ) -> Expr {
        let span = ast.body.span;
        let value = value_after_arrow(ast);
        if !gives {
            let code = self.steps(&ast.body);
            if is_key && value.is_some() {
                self.answers_later(&code);
            }
            return self.sequence(stmts, Some(code), span);
        }
        let no = Expr::new(ExprKind::Const(Const::Bool(false)), TypeTable::BOOL, span);
        if let Some(e) = value {
            let value = self.run(e);
            if let Some(answer) = self.answer(&value) {
                return self.sequence(stmts, Some(answer), span);
            }
            let value = self.dropped(value);
            if value.ty == TypeTable::NEVER {
                return self.sequence(stmts, Some(value), span);
            }
            stmts.push(Stmt {
                kind: StmtKind::Expr(value),
                span,
            });
            return self.sequence(stmts, Some(no), span);
        }
        let code = self.steps(&ast.body);
        if code.ty == TypeTable::NEVER {
            let last = ast.body.stmts.last().map(|stmt| &stmt.kind);
            if matches!(last, Some(ast::StmtKind::Return(None))) {
                self.answer_is_returned(ast, &code, returns);
            }
            return self.sequence(stmts, Some(code), span);
        }
        // A statement after `=>`, such as `open = true`, has no answer and isn't a place to forget one.
        let is_statement = ast.arrow
            && matches!(&ast.body.stmts[..], [only] if !matches!(only.kind, ast::StmtKind::Expr(_)));
        if !is_statement {
            self.answer_is_returned(ast, &code, returns);
        }
        stmts.push(Stmt {
            kind: StmtKind::Expr(code),
            span,
        });
        self.sequence(stmts, Some(no), span)
    }

    /// Statements, and then a value.
    pub(super) fn sequence(&mut self, stmts: Vec<Stmt>, last: Option<Expr>, span: Span) -> Expr {
        let last = last.filter(|l| !matches!(l.kind, ExprKind::Const(Const::Void)));
        match last {
            Some(last) if stmts.is_empty() => last,
            None if stmts.is_empty() => self.void(span),
            last => {
                let ty = last.as_ref().map_or(TypeTable::VOID, |l| l.ty);
                Expr::new(ExprKind::Block(stmts, last.map(Box::new)), ty, span)
            }
        }
    }

    /// The value that an event brings, in its handler.
    pub(super) fn brought(&self, ty: TyId, span: Span) -> Expr {
        Expr::new(ExprKind::Local(LocalId(0)), ty, span)
    }
}

/// The expression after `=>`, whose value is the answer of a handler for keys.
fn value_after_arrow(ast: &ast::Handler) -> Option<&ast::Expr> {
    match &ast.body.stmts[..] {
        [only] if ast.arrow => match &only.kind {
            ast::StmtKind::Expr(e) if !matches!(e.kind, ast::ExprKind::Block(_)) => Some(e),
            _ => None,
        },
        _ => None,
    }
}

/// What a handler gets, by the names that it has for it, or else by those in the declaration of the event.
pub(super) fn brings(event: &EventSig, types: &[TyId], ast: Option<&ast::Handler>) -> Brings {
    let written = ast.map_or(&[][..], |handler| &handler.params);
    let is_named = !written.is_empty();
    Brings {
        names: if is_named {
            written.iter().map(|param| param.name.name).collect()
        } else {
            event.sig.params.iter().map(|param| param.name).collect()
        },
        types: types.to_vec(),
        place: ast.filter(|_| !is_named).map(|h| h.event.span.at_end()),
    }
}
