//! What a program can show, and what its code says about views.

use std::collections::HashSet;

use mosaic_abi::PropId;
use mosaic_ir::style::StyleValue;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellKind, CompId, CompKind, CompUse, Expr, ExprKind, FuncBody, Program, Render, TypeTable, View,
};

use super::NodePlan;
use crate::Entry;

/// Whether a type is that of views, or of functions that give them.
pub(in crate::code) fn is_view(program: &Program, ty: mosaic_ir::TyId) -> bool {
    match program.types.get(ty) {
        mosaic_ir::Ty::Optional(inner) => is_view(program, *inner),
        mosaic_ir::Ty::Func { ret, .. } => is_view(program, *ret),
        _ => ty == TypeTable::VIEW,
    }
}

/// A word for the class of a view.
pub(super) fn readable(program: &Program, of: &NodePlan<'_>) -> String {
    let comp = program.comps[of.comp].name.as_str();
    if of.node.is_root {
        return comp.to_owned();
    }
    let id = of.style.base.iter().find(|(prop, _)| *prop == PropId::Id);
    if let Some((_, StyleValue::Const(id))) = id
        && let ExprKind::Const(mosaic_ir::Const::Str(id)) = &id.expr().kind
        && !id.as_str().is_empty()
    {
        return id.as_str().to_owned();
    }
    format!("{comp}-{}", of.node.kind.name().to_lowercase())
}

/// The components that nothing is around.
pub(crate) fn outermost(program: &Program, entry: &Entry) -> Vec<CompId> {
    let mut out = Vec::new();
    match entry {
        Entry::App => {
            if let Some(app) = &program.app {
                out.extend(app.windows.iter().map(|window| window.comp));
                if app.windows.is_empty() {
                    let router = program.comps.iter_enumerated();
                    let mut router = router.filter(|(_, comp)| comp.name.as_str() == "Router");
                    out.extend(router.next().map(|(id, _)| id));
                }
            }
        }
        Entry::Tests => {
            struct Renders(Vec<CompId>);
            impl Visitor for Renders {
                fn expr(&mut self, e: &Expr) {
                    if let ExprKind::Render(render) = &e.kind {
                        self.0.push(render.comp);
                    }
                    walk::walk_expr(self, e);
                }
            }
            let mut renders = Renders(Vec::new());
            walk::walk_program(&mut renders, program);
            let mut seen = HashSet::new();
            out.extend(renders.0.into_iter().filter(|comp| seen.insert(*comp)));
        }
        Entry::Functions(_) => {}
        Entry::Parts(parts) => {
            let find = |path| {
                let mut comps = program.comps.iter_enumerated();
                comps.find(|(_, comp)| comp.path == path).map(|(id, _)| id)
            };
            out.extend(parts.all.iter().filter_map(|part| find(part.path)));
        }
    }
    out
}

/// The components that can be shown, starting from those that nothing is around.
pub(super) fn reachable(program: &Program, entry: &Entry) -> Vec<CompId> {
    struct Search<'p> {
        program: &'p Program,
        found: Vec<CompId>,
        seen: HashSet<CompId>,
        uses_router: bool,
        funcs: HashSet<mosaic_ir::FuncId>,
        next_funcs: Vec<mosaic_ir::FuncId>,
    }
    impl Search<'_> {
        fn add(&mut self, comp: CompId) {
            if self.seen.insert(comp) {
                self.found.push(comp);
            }
        }
    }
    impl Visitor for Search<'_> {
        fn comp_use(&mut self, usage: &CompUse) {
            if matches!(self.program.comps[usage.comp].kind, CompKind::View) {
                self.add(usage.comp);
            }
            walk::walk_comp_use(self, usage);
        }
        fn func_id(&mut self, id: &mosaic_ir::FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
            if self.funcs.insert(*id) {
                self.next_funcs.push(*id);
            }
        }
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Call(id, ..) = &e.kind
                && let FuncBody::Intrinsic(name) = &self.program.funcs[*id].body
                && mosaic_ir::intrinsics::normalized(name.as_str()) == "router.view"
            {
                self.uses_router = true;
            }
            walk::walk_expr(self, e);
        }
    }
    let found = outermost(program, entry);
    let mut search = Search {
        program,
        seen: found.iter().copied().collect(),
        found,
        uses_router: false,
        funcs: HashSet::new(),
        next_funcs: Vec::new(),
    };
    // Services and tests can hold views too.
    for comp in &program.comps {
        if matches!(comp.kind, CompKind::Service) {
            walk::walk_component(&mut search, comp);
        }
    }
    if *entry == Entry::Tests {
        for test in &program.tests {
            search.func_id(&test.func, None);
            let given = test.services.iter().map(|(_, code)| code);
            for code in given.chain(test.contexts.iter().map(|(_, code)| code)) {
                walk::walk_expr(&mut search, &code.expr);
            }
        }
    }
    let mut at = 0;
    loop {
        if let Some(id) = search.next_funcs.pop() {
            walk::walk_func(&mut search, &program.funcs[id]);
        } else if at < search.found.len() {
            let comp = search.found[at];
            at += 1;
            walk::walk_component(&mut search, &program.comps[comp]);
        } else if std::mem::take(&mut search.uses_router) {
            for route in program.app.iter().flat_map(|app| &app.routes) {
                search.add(route.comp);
            }
        } else {
            return search.found;
        }
    }
}

type Calls<'p> = Vec<(CompId, &'p CompUse)>;
type Renders<'p> = Vec<(CompId, &'p Render)>;

/// Calls of components that are values, and `render` in tests, with the component whose cells they can use.
pub(super) fn values_of_calls<'p>(
    program: &'p Program,
    comps: &[CompId],
) -> (Calls<'p>, Renders<'p>) {
    let (mut out, mut renders) = (Vec::new(), Vec::new());
    let mut add = |comp: CompId, e: &'p Expr| {
        let mut parts = vec![e];
        while let Some(e) = parts.pop() {
            if let ExprKind::MakeView(usage) = &e.kind {
                out.push((comp, &**usage));
                parts.extend(usage.props.iter().map(|(_, code)| &code.expr));
            }
            if let ExprKind::Render(render) = &e.kind {
                renders.push((comp, &**render));
            }
            super::super::parts::of_expr(e, &mut parts);
        }
    };
    let none = CompId(u32::MAX);
    for func in &program.funcs {
        if let FuncBody::Expr(body) = &func.body {
            add(func.owner.map_or(none, |(comp, _)| comp), body);
        }
    }
    for global in &program.globals {
        add(none, &global.value.expr);
    }
    for id in comps {
        let comp = &program.comps[*id];
        for cell in &comp.cells {
            match &cell.kind {
                CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
                    add(*id, &code.expr);
                }
                CellKind::Async { call, .. } => add(*id, &call.expr),
                _ => {}
            }
        }
        for prop in &comp.props {
            if let Some(default) = &prop.default {
                add(*id, &default.expr);
            }
        }
        for block in &comp.blocks {
            views_codes(&block.views, &mut |e| add(*id, e));
        }
    }
    (out, renders)
}

/// Calls `f` with the values in views where a view can be given: properties and slots.
fn views_codes<'p>(views: &'p [View], f: &mut dyn FnMut(&'p Expr)) {
    for view in views {
        match view {
            View::Node(node) => views_codes(&node.children, f),
            View::Comp(usage) => usage.props.iter().for_each(|(_, code)| f(&code.expr)),
            View::Slot { value, .. } => f(&value.expr),
            _ => {}
        }
    }
}
