//! Which components a program uses. Nothing is written for the others.

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, Provided, ServiceId, TyId};

use super::app::Roots;
use crate::context::Cx;
use crate::maps::HashSet;

struct Reach<'c, 'p> {
    cx: &'c Cx<'p>,
    roots: &'c Roots,
    comps: HashSet<CompId>,
    funcs: HashSet<FuncId>,
    services: HashSet<ServiceId>,
    waiting: Vec<CompId>,
}

/// Every component that can have an instance.
pub(super) fn reach(cx: &Cx, roots: &Roots) -> HashSet<CompId> {
    let mut find = Reach {
        cx,
        roots,
        comps: HashSet::default(),
        funcs: HashSet::default(),
        services: HashSet::default(),
        waiting: Vec::new(),
    };
    roots.comps(cx.program).for_each(|comp| find.comp(comp));
    for func in &roots.funcs {
        find.func_id(func, None);
    }
    for service in roots.services(cx.program) {
        find.service_id(&service);
    }
    while let Some(comp) = find.waiting.pop() {
        find.component(&cx.program.comps[comp]);
        let level = roots
            .tests
            .as_ref()
            .and_then(|tests| tests.levels.get(&comp));
        for given in level.into_iter().flat_map(|level| &level.gives) {
            find.func_id(&given.make, None);
        }
    }
    find.comps
}

impl Reach<'_, '_> {
    fn comp(&mut self, comp: CompId) {
        if self.comps.insert(comp) {
            self.waiting.push(comp);
        }
    }
}

impl Visitor for Reach<'_, '_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        let id = crate::analysis::target(self.cx.program, *id);
        if !self.funcs.insert(id) {
            return;
        }
        if let Some((owner, _)) = self.cx.program.funcs[id].owner {
            self.comp(owner);
        }
        if let Some(body) = self.cx.body(id) {
            self.expr(body);
        }
        if let FuncBody::Intrinsic(name) = &self.cx.program.funcs[id].body
            && name.as_str() == "router.view"
        {
            let routes = self.roots.app(self.cx.program).map(|app| &app.routes);
            for route in routes.into_iter().flatten() {
                self.comp(route.comp);
            }
        }
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        self.comp(*id);
    }

    fn service_id(&mut self, id: &ServiceId) {
        if !self.services.insert(*id) {
            return;
        }
        let program = self.cx.program;
        let app = self.roots.app(program);
        match app.and_then(|app| app.provides.iter().find(|(service, _)| service == id)) {
            Some((_, provided)) => self.provided(provided),
            None => program.services[*id]
                .default
                .into_iter()
                .for_each(|comp| self.comp(comp)),
        }
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.comp(usage.comp);
        read::walk_comp_use(self, usage);
    }

    fn provided(&mut self, provided: &Provided) {
        self.comp(provided.comp);
        read::walk_provided(self, provided);
    }

    fn component(&mut self, comp: &mosaic_ir::Component) {
        read::walk_component(self, comp);
        for cell in &comp.cells {
            if let mosaic_ir::CellKind::Service(service, _) = cell.kind {
                self.service_id(&service);
            }
        }
    }

    fn spec(&mut self, _: &mosaic_ir::Spec) {}

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::MakeView(usage) => self.comp(usage.comp),
            ExprKind::MakeService(comp, _) => self.comp(*comp),
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.service_id(service);
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
