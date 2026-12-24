//! Handlers of events.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CompId, Const, Expr, ExprKind, FuncBody, FuncId, LocalId, Stmt, StmtKind, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::super::instance::Waits;
use super::super::{Body, Handling, Ret, VarKind};
use super::bind::Bound;
use crate::comps::EventSig;
use crate::decl::{FuncInfo, Owner};
use crate::syms::sym;

impl<'a> Body<'_, 'a> {
    /// The function that an event calls: first it stores what `bind` asks for, and then it runs the handler.
    ///
    /// `types` are those of the parameters of the event. The function has all of them, whatever the handler leaves out.
    pub(super) fn handler(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        is_key: bool,
        bound: Option<&Bound<'a>>,
        ast: Option<&'a ast::Handler>,
    ) -> FuncId {
        let (comp, block) = self.here();
        let name = event.sig.name;
        let span = ast.map_or_else(|| bound.map_or(Span::default(), |b| b.span), |h| h.event.span);
        let waits = ast.map(|h| Waits::of(&h.body)).unwrap_or_default();
        let can_wait = waits.waits || waits.spawns;
        let gives = is_key && (!can_wait || waits.returns);
        let id = self.new_handler(comp, name, span);
        let ret = if gives { TypeTable::BOOL } else { TypeTable::VOID };
        let is_async = can_wait && !gives;
        let func = &mut self.c.program.funcs[id];
        func.owner = Some((comp, block));
        func.params = types.len() as u32;
        func.defaults = vec![None; types.len()];
        func.ret = ret;
        func.is_async = is_async;

        // It runs later, when states can have other values.
        let facts = self.flow.fork();
        let outer = std::mem::replace(&mut self.func, Some(id));
        let role = self.role.take();
        let needs_wrong = std::mem::take(&mut self.needs_wrong);
        self.enter(Ret::Known(ret), is_async);
        let frame = self.frame();
        frame.must_wait = waits.waits;
        frame.params = types.len() as u32;
        frame.handler = Some(if gives { Handling::Key } else { Handling::Other });
        self.states_changed();
        let code = self.apart(|b| {
            b.scoped(|b| {
                b.handler_params(event, types, ast);
                let mut stmts = Vec::new();
                if let Some(bound) = bound {
                    b.store(bound, types[0], &mut stmts);
                }
                match ast {
                    Some(ast) => b.handler_code(ast, gives, stmts),
                    None => b.sequence(stmts, None, span),
                }
            })
        });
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

    fn new_handler(&mut self, comp: CompId, event: Symbol, span: Span) -> FuncId {
        let name = format!("{}.on_{event}", self.c.comps[comp].name);
        let names = self.scope.names.clone();
        let info = FuncInfo::made(self.env.module, Owner::Component(comp), names);
        let id = self.c.new_func(Symbol::new(&name), span, info);
        self.c.program.funcs[id].generics = self.env.generics.to_vec();
        id
    }

    fn handler_params(&mut self, event: &EventSig, types: &[TyId], ast: Option<&'a ast::Handler>) {
        let written: &[Ident] = ast.map_or(&[], |h| &h.params);
        for (i, ty) in types.iter().enumerate() {
            match written.get(i) {
                Some(name) if name.name != sym().underscore => {
                    self.declare(*name, *ty, VarKind::LambdaParam);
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
        let Some(extra) = written.get(types.len()..).filter(|e| !e.is_empty()) else {
            return;
        };
        let (first, last) = (extra[0].span, extra[extra.len() - 1].span);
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
        // Without the parentheses, if nothing is left in them.
        let cut = match types.len() {
            0 => self.parens_around(first, last),
            n => Some(Span::new(first.file, written[n - 1].span.end, last.end)),
        };
        if let Some(cut) = cut {
            diagnostic = diagnostic.fix(FixStatus::Likely, "leave out the rest", cut, "");
        }
        self.report(diagnostic);
        for name in extra {
            if name.name == sym().underscore {
                continue;
            }
            let (var, _) = self.declare(*name, TypeTable::ERROR, VarKind::LambdaParam);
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

    fn handler_code(&mut self, ast: &'a ast::Handler, gives: bool, mut stmts: Vec<Stmt>) -> Expr {
        let span = ast.body.span;
        if !gives {
            let code = self.steps(&ast.body);
            return self.sequence(stmts, Some(code), span);
        }
        let no = Expr::new(ExprKind::Const(Const::Bool(false)), TypeTable::BOOL, span);
        // After `=>`, a `bool` is the value.
        if ast.arrow
            && let [only] = &ast.body.stmts[..]
            && let ast::StmtKind::Expr(e) = &only.kind
            && !matches!(e.kind, ast::ExprKind::Block(_))
        {
            let value = self.run(e);
            let base = self.c.underlying(value.ty);
            if base == TypeTable::BOOL {
                let value = self.without_refinement(value);
                return self.sequence(stmts, Some(value), span);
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
            return self.sequence(stmts, Some(code), span);
        }
        stmts.push(Stmt {
            kind: StmtKind::Expr(code),
            span,
        });
        self.sequence(stmts, Some(no), span)
    }

    /// Statements, and then a value.
    fn sequence(&mut self, stmts: Vec<Stmt>, last: Option<Expr>, span: Span) -> Expr {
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
