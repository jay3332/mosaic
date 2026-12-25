//! `Router`, which shows the current route.

use std::sync::Arc;

use mosaic_base::{Diagnostic, IndexVec, Symbol};
use mosaic_ir::{
    BlockId, Code, CompId, CompKind, Expr, ExprKind, FuncBody, Local, LocalId, TypeTable, View,
};
use mosaic_syntax::ast;

use crate::checker::{Checker, ServiceMember};
use crate::comps::{Sort, ViewSig, ViewTarget};
use crate::decl::{Def, FuncInfo, ModuleId, Owner, Sig, TypeParams};
use crate::index::DefinitionId;
use crate::members::Env;

/// Its name.
pub(crate) const ROUTER: &str = "Router";

impl<'a> Checker<'a> {
    /// What `Router` looks like from outside. The library declares it, and it is made here, because no other component
    /// can show what an app has as its routes.
    pub fn router_component(
        &mut self,
        ast: &'a ast::Component,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let names = TypeParams::from([]);
        let env = Env::module(module);
        let comp = self.new_comp(
            ast.name,
            module,
            Sort::Primitive,
            CompKind::View,
            env,
            names,
        );
        self.program.comps[comp].exported = true;
        self.new_block(comp, None);
        self.comps[comp].def = Some(def);
        self.apps.router = Some((comp, def));
        ViewSig {
            sig: Arc::new(Sig {
                name: ast.name.name,
                generics: Vec::new(),
                params: Vec::new(),
                this: None,
                ret: TypeTable::VIEW,
                is_async: false,
            }),
            prop_defs: Vec::new(),
            cells: Vec::new(),
            events: Vec::new(),
            def,
            target: ViewTarget::Comp(comp),
        }
    }

    /// Gives it its only view: a slot with what the route for `router.path` shows.
    pub(super) fn finish_router(&mut self) {
        let Some((comp, _)) = self.apps.router else {
            return;
        };
        let service = match self.prelude.get(&Symbol::new("router")).map(|e| e.def) {
            Some(Def::Service(service)) => service,
            _ => return,
        };
        let path = self.services[service].members.get(&Symbol::new("path"));
        let Some(ServiceMember::Cell(path)) = path.copied() else {
            return;
        };
        let span = self.program.comps[comp].span;
        let module = self.comps[comp].module;
        self.program.comps[comp].consumes.push(service);
        let cell = self.service_cell(comp, service, path);
        let name = Symbol::new("router.view");
        let info = FuncInfo::made(module, Owner::Made, TypeParams::from([]));
        let view = self.new_func(name, span, info);
        let func = &mut self.program.funcs[view];
        func.locals = IndexVec::<LocalId, Local>::from_iter([Local {
            name: Symbol::new("path"),
            ty: TypeTable::STR,
            mutable: false,
            span,
        }]);
        func.params = 1;
        func.defaults = vec![None];
        func.ret = TypeTable::VIEW;
        func.body = FuncBody::Intrinsic(name);
        let path = Expr::new(ExprKind::Cell(cell), TypeTable::STR, span);
        let shown = Expr::new(
            ExprKind::Call(view, Vec::new(), vec![path]),
            TypeTable::VIEW,
            span,
        );
        self.program.comps[comp].blocks[BlockId(0)].views = vec![View::Slot {
            value: Code::constant(shown),
            span,
        }];
    }

    pub(crate) fn is_router(&self, comp: CompId) -> bool {
        self.apps.router.is_some_and(|(router, _)| router == comp)
    }

    /// Reports a `Router` in a program whose app has no routes.
    pub(super) fn unused_router(&mut self) {
        let Some((_, def)) = self.apps.router else {
            return;
        };
        let Some(root) = self.project.root() else {
            return;
        };
        let Some(app) = self.apps.ast else {
            return;
        };
        // Without a window either, that is the mistake.
        if !app.routes.is_empty() || app.windows.is_empty() {
            return;
        }
        let uses = self.index.references.iter().filter(|(span, to)| {
            let file = &self.project.files[crate::project::FileIx(span.file.0)];
            *to == def && file.package == root
        });
        let Some(first) = uses
            .map(|(span, _)| *span)
            .min_by_key(|s| (s.file, s.start))
        else {
            return;
        };
        self.report(
            Diagnostic::error(
                "route.none",
                first,
                "`Router` shows the current route, and the app has none",
            )
            .note("a route is written in the `app`: `route \"/\" => Home()`"),
        );
    }
}
