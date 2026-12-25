//! What an app shows: the content of its windows, and the views of its routes. Each becomes a component of its own.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    BlockId, Cell, CellId, CellKind, CompId, CompKind, Expr, ExprKind, Prop, Provided, ServiceId,
    TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::super::members::Target;
use super::super::{Body, Ret};
use crate::checker::Checker;
use crate::comps::{CellInfo, CodeRole, Sort};
use crate::decl::{Def, ModuleId, TypeParams};
use crate::members::Env;
use crate::text::similar;

/// The names in the pattern of a route, with their cells.
pub(in crate::body) type InRoute = Rc<[(Symbol, CellId)]>;

impl<'a> Checker<'a> {
    /// Makes the component for the content of a window.
    pub fn window_content(
        &mut self,
        app: Symbol,
        name: Ident,
        module: ModuleId,
        block: &'a ast::Block,
    ) -> CompId {
        let comp = self.part_of_app(app, name, module, Sort::Component);
        self.apps.windows.push(comp);
        let stmts: Vec<&'a ast::Stmt> = block.stmts.iter().collect();
        self.root_view(comp, module, &stmts, &[]);
        comp
    }

    /// Makes the component for a route, which has the names in the pattern as its properties.
    pub fn route_content(
        &mut self,
        app: Symbol,
        name: Ident,
        module: ModuleId,
        names: &[Symbol],
        view: &'a ast::Expr,
    ) -> CompId {
        let comp = self.part_of_app(app, name, module, Sort::Made);
        let mut cells = Vec::with_capacity(names.len());
        for param in names {
            let cell = Cell {
                name: *param,
                ty: TypeTable::STR,
                kind: CellKind::Prop,
                block: None,
                span: name.span,
            };
            let cell = self.new_cell(comp, cell, CellInfo::done(module));
            self.program.comps[comp].props.push(Prop {
                cell,
                default: None,
            });
            cells.push((*param, cell));
        }
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        body.route = Some(cells.into());
        body.route_view(view);
        body.end_names(0);
        comp
    }

    fn part_of_app(&mut self, app: Symbol, name: Ident, module: ModuleId, sort: Sort) -> CompId {
        let name = Ident {
            name: Symbol::new(&format!("{app}.{}", name.name)),
            span: name.span,
        };
        let (env, names) = (Env::module(module), TypeParams::from([]));
        let comp = self.new_comp(name, module, sort, CompKind::View, env, names);
        self.new_block(comp, None);
        comp
    }

    /// An implementation of a service for the whole app.
    pub fn provided_by_app(
        &mut self,
        service: ServiceId,
        value: &'a ast::Expr,
        name: Span,
        module: ModuleId,
    ) -> Option<Provided> {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.provided(service, value, name)
    }

    /// Checks code after `provide` in an app that names no service, for the mistakes in it.
    pub fn provided_for_nothing(&mut self, value: &'a ast::Expr, module: ModuleId) {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.enter(Ret::Nothing, false);
        body.value(value, Some(TypeTable::ERROR));
        body.leave();
    }
}

impl<'a> Body<'_, 'a> {
    fn route_view(&mut self, view: &'a ast::Expr) {
        let mut inner = view;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Error = inner.kind {
            return;
        }
        let is_call = matches!(&inner.kind, ast::ExprKind::Call(call) if self.is_view_called(call));
        let reported = self.c.diagnostics.len();
        self.fill(BlockId(0), |b, out| b.view(inner, out));
        if !is_call && self.c.diagnostics.len() == reported {
            let mut diagnostic = Diagnostic::error(
                "view.type",
                inner.span,
                "a route shows a component, as in `route \"/\" => Home()`",
            );
            if let ast::ExprKind::Name(_) = inner.kind {
                let at = inner.span.at_end();
                diagnostic = diagnostic.fix(FixStatus::Certain, "call it", at, "()");
            }
            self.report(diagnostic);
        }
    }

    /// Whether what is called is something that views show.
    fn is_view_called(&mut self, call: &ast::Call) -> bool {
        let module = self.env.module;
        let entry = match &call.callee.kind {
            ast::ExprKind::Name(name) => self.c.lookup(module, *name),
            ast::ExprKind::Member { object, name, .. } => match &object.kind {
                ast::ExprKind::Name(of) => match self.c.lookup(module, *of).map(|e| e.def) {
                    Some(Def::Module(of)) => self.c.modules[of].names.get(&name.name).copied(),
                    _ => None,
                },
                _ => None,
            },
            // The parser reports what isn't a name.
            _ => None,
        };
        entry.is_none_or(|e| match e.def {
            Def::Other(id) => self.c.others[id].is_view(),
            Def::Error => true,
            _ => false,
        })
    }

    /// `route.id`, where nothing else is called `route`.
    pub(in crate::body) fn route_value(
        &mut self,
        object: &ast::Expr,
        name: Ident,
    ) -> Option<Target<'a>> {
        let ast::ExprKind::Name(route) = object.kind else {
            return None;
        };
        if route != "route" || self.is_near(route) {
            return None;
        }
        if self.route.is_none() && self.c.lookup(self.env.module, route).is_some() {
            return None;
        }
        let whole = object.span.to(name.span);
        let Some(route) = self.route.clone() else {
            self.report(
                Diagnostic::error(
                    "route.value",
                    whole,
                    "`route` is only known after the `=>` of a route in the `app`",
                )
                .note("a component gets a part of the address as a property: `route \"/notes/:id\" => Note(id: route.id)`"),
            );
            return Some(Target::Error);
        };
        if let Some((_, cell)) = route.iter().find(|(n, _)| *n == name.name) {
            return Some(Target::Value(Expr::new(
                ExprKind::Cell(*cell),
                TypeTable::STR,
                whole,
            )));
        }
        if name.name == Symbol::EMPTY {
            return Some(Target::Error);
        }
        let mut diagnostic = Diagnostic::error(
            "route.value",
            name.span,
            match &route[..] {
                [] => format!("the pattern of this route has no `:{}`", name.name),
                _ => format!(
                    "the pattern of this route has {}, and no `:{}`",
                    crate::text::list_of_names(route.iter().map(|(n, _)| format!(":{n}"))),
                    name.name
                ),
            },
        );
        let names: Vec<&str> = route.iter().map(|(n, _)| n.as_str()).collect();
        // With one name there is nothing else that could be meant.
        let better = match names[..] {
            [only] => Some(only),
            _ => similar(name.name.as_str(), names),
        };
        if let Some(better) = better {
            let title = format!("use `{better}`");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, name.span, better);
        }
        self.report(diagnostic);
        Some(Target::Error)
    }
}
