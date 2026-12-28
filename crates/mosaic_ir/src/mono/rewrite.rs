//! Copies code from the old program to the new one.

use mosaic_base::{Diagnostic, Span};

use super::{App, Args, Dimension, Explore, JsonOp, Mono, Service, Test, Token};
use crate::{
    CellId, Code, CompId, ContextId, Expr, ExprKind, ExternId, Func, FuncId, GlobalId, Iter,
    KernelId, LocalId, RefinedId, ServiceId, Stmt, StmtKind, TraitId, Ty, TyId, View, print,
    visit::{VisitorMut, write},
};

/// Changes ids of the old program to those of the new one, with type parameters replaced.
pub(super) struct Rewrite<'m, 'a> {
    m: &'m mut Mono<'a>,
    args: Args,
    /// Where the code being changed is written, for messages.
    pub at: Span,
    /// The new function whose body this is.
    pub func: Option<FuncId>,
    /// Locals that hold an instance rendered with type arguments found from its properties.
    rendered: Vec<(LocalId, TyId)>,
}

impl<'m, 'a> Rewrite<'m, 'a> {
    pub fn new(m: &'m mut Mono<'a>, args: &Args) -> Self {
        Self {
            m,
            args: args.clone(),
            at: Span::default(),
            func: None,
            rendered: Vec::new(),
        }
    }

    pub fn code(&mut self, code: &mut Code) {
        VisitorMut::code(self, code);
    }

    pub fn whole_func(&mut self, f: &mut Func) {
        self.at = f.span;
        write::walk_func(self, f);
        for (local, ty) in &self.rendered {
            f.locals[*local].ty = *ty;
        }
    }

    pub fn token(&mut self, t: &mut Token) {
        self.ty(&mut t.ty);
        if let Some(derived) = &mut t.derived {
            self.expr(derived);
        }
    }

    pub fn service(&mut self, s: &mut Service) {
        self.at = s.span;
        for f in &mut s.methods {
            self.func_id(f, None);
        }
        for (_, ty) in &mut s.cells {
            self.ty(ty);
        }
        if let Some(default) = &mut s.default {
            self.comp_id(default, None);
        }
    }

    /// What stands around a test. Its function is done already.
    pub fn test(&mut self, t: &mut Test) {
        self.at = t.span;
        for (service, code) in &mut t.services {
            VisitorMut::service_id(self, service);
            VisitorMut::code(self, code);
        }
        for (context, code) in &mut t.contexts {
            VisitorMut::context_id(self, context);
            VisitorMut::code(self, code);
        }
    }

    pub fn explore(&mut self, x: &mut Explore) {
        self.at = x.span;
        let comp = x.comp;
        self.comp_id(&mut x.comp, None);
        for d in x.vary.iter_mut().chain(&mut x.across) {
            let d: &mut Dimension = d;
            write::walk_dimension(self, comp, d);
        }
    }

    pub fn app(&mut self, app: &mut App) {
        self.at = app.span;
        for w in &mut app.windows {
            self.comp_id(&mut w.comp, None);
            for (_, e) in &mut w.args {
                self.expr(e);
            }
        }
        for route in &mut app.routes {
            // Only the search for paths needs what the route goes through, and it is over.
            route.items = None;
            self.comp_id(&mut route.comp, None);
        }
        app.own_answer = None;
        for file in &mut app.files {
            self.global_id(&mut file.content);
        }
        for (service, provided) in &mut app.provides {
            self.service_id(service);
            self.provided(provided);
        }
        if let Some(func) = &mut app.on_stop {
            self.func_id(func, None);
        }
    }

    /// Makes the type of the items of a loop through a map, which nothing else may mention.
    fn entries(&mut self, ty: TyId) {
        if let Ty::Map(key, value) = *self.m.new.types.get(ty) {
            self.m.new.types.intern(Ty::Tuple(vec![key, value]));
        }
    }

    /// All type arguments for something with `declared` parameters: the first ones may be left out and are those here.
    fn complete(&mut self, declared: usize, args: Option<&mut Vec<TyId>>) -> Vec<TyId> {
        let given = args.map(std::mem::take).unwrap_or_default();
        let left_out = declared.saturating_sub(given.len());
        let mut all: Vec<TyId> = self.args.params.iter().copied().take(left_out).collect();
        for ty in given {
            all.push(self.m.ty(ty, &self.args, self.at));
        }
        all
    }

    /// Replaces a call through a trait.
    fn call_trait(&mut self, e: &mut Expr) {
        let ExprKind::CallTrait {
            of,
            args,
            method,
            self_ty,
            type_args,
            values,
        } = &mut e.kind
        else {
            return;
        };
        for value in values.iter_mut() {
            self.expr(value);
        }
        let mut all = |types: &[TyId]| -> Vec<TyId> {
            let map = |t: &TyId| self.m.ty(*t, &self.args, e.span);
            types.iter().map(map).collect()
        };
        let (args, type_args) = (all(args), all(type_args));
        let self_ty = all(&[*self_ty])[0];
        let (func, found) =
            (self.m).implementation(*of, &args, *method, self_ty, &type_args, e.span);
        let mut values = std::mem::take(values);
        if found != self_ty {
            // Uses the implementation of the type below a refinement, so what is declared as `Self` is converted to that.
            let declared = self.m.old.traits[*of].methods[*method as usize];
            let declared = &self.m.old.funcs[declared].locals.raw;
            let is_self: Vec<bool> = declared
                .iter()
                .map(|l| *self.m.old.types.get(l.ty) == Ty::SelfTy)
                .collect();
            values = values
                .into_iter()
                .zip(is_self)
                .map(|(v, is_self)| {
                    if is_self {
                        self.m.unrefined(v, found)
                    } else {
                        v
                    }
                })
                .collect();
        }
        e.kind = ExprKind::Call(func, Vec::new(), values);
        self.ty(&mut e.ty);
    }

    /// The same for a function that changes the value it is called on.
    fn call_trait_mut(&mut self, e: &mut Expr, of: TraitId, method: u32) {
        let ExprKind::CallMut(func, args, place, values) = &mut e.kind else {
            return;
        };
        self.place(place);
        for value in values {
            self.expr(value);
        }
        for ty in args.iter_mut() {
            self.ty(ty);
        }
        let args = std::mem::take(args);
        let (args, type_args) = args.split_at(self.m.old.traits[of].generics.len());
        let (own, found) = (self.m).implementation(of, args, method, place.ty, type_args, e.span);
        if found != place.ty {
            let refined = print::ty(&self.m.new, place.ty);
            let base = print::ty(&self.m.new, found);
            let name = self.m.old.funcs[*func].name;
            self.m.fail(Diagnostic::error(
                "generic.missing",
                e.span,
                format!("`{name}` of `{base}` could make a value that isn't a `{refined}`."),
            ));
        }
        *func = own;
        self.ty(&mut e.ty);
    }

    /// Calls the instance of a service's function for the types of the values and the result.
    fn call_service(&mut self, e: &mut Expr) {
        let ExprKind::CallService(service, method, values) = &mut e.kind else {
            return;
        };
        for value in values.iter_mut() {
            self.expr(value);
        }
        self.ty(&mut e.ty);
        *method = (self.m).method_of_service(*service, *method, values, e.ty, e.span);
        self.service_id(service);
    }

    /// `render` has no place for type arguments: they follow from the properties.
    fn render(&mut self, e: &mut Expr) {
        let ExprKind::Render(render) = &mut e.kind else {
            return;
        };
        let old = render.comp;
        if self.m.old.comps[old].generics.is_empty() {
            write::walk_expr(self, e);
            return;
        }
        for (_, value) in &mut render.props {
            self.expr(value);
        }
        for (service, value) in &mut render.services {
            self.service_id(service);
            self.expr(value);
        }
        for (context, value) in &mut render.contexts {
            self.context_id(context);
            self.expr(value);
        }
        if let Some((width, height)) = &mut render.size {
            self.expr(width);
            self.expr(height);
        }
        let mut bound = vec![None; self.m.old.comps[old].generics.len()];
        for (cell, value) in &render.props {
            let pattern = self.m.old.comps[old].cells[*cell].ty;
            self.m.unify(pattern, value.ty, &mut bound);
        }
        let Some(params) = bound.into_iter().collect::<Option<Vec<TyId>>>() else {
            let name = self.m.old.comps[old].name;
            self.m.fail(mosaic_base::Diagnostic::error(
                "generic.missing",
                e.span,
                format!("The properties given to `{name}` don't say what its type arguments are."),
            ));
            return;
        };
        render.comp = self.m.comp_id(old, params, e.span);
        self.m.rendered.insert(old, render.comp);
        e.ty = self.m.new.types.intern(Ty::Rendered(render.comp));
    }
}

impl VisitorMut for Rewrite<'_, '_> {
    fn ty(&mut self, id: &mut TyId) {
        *id = self.m.ty(*id, &self.args, self.at);
    }

    fn func_id(&mut self, id: &mut FuncId, args: Option<&mut Vec<TyId>>) {
        // Closures and handlers are part of the code around them, with the same `Self`.
        let self_ty = if args.is_none() {
            self.args.self_ty
        } else {
            None
        };
        let declared = self.m.old.funcs[*id].generics.len();
        let params = self.complete(declared, args);
        *id = self.m.func_id(*id, &Args { params, self_ty }, self.at);
    }

    fn comp_id(&mut self, id: &mut CompId, args: Option<&mut Vec<TyId>>) {
        let declared = self.m.old.comps[*id].generics.len();
        let params = self.complete(declared, args);
        *id = self.m.comp_id(*id, params, self.at);
    }

    fn global_id(&mut self, id: &mut GlobalId) {
        *id = self.m.global_id(*id);
    }
    fn refined_id(&mut self, id: &mut RefinedId) {
        *id = self.m.refined_id(*id);
    }
    fn service_id(&mut self, id: &mut ServiceId) {
        *id = self.m.service_id(*id);
    }
    fn context_id(&mut self, id: &mut ContextId) {
        *id = self.m.context_id(*id);
    }
    fn kernel_id(&mut self, id: &mut KernelId) {
        if let Some(func) = self.func {
            *id = self.m.kernel_id(*id, func);
        }
    }
    fn extern_id(&mut self, id: &mut ExternId, index: &mut u32) {
        if let Some(func) = self.func {
            (*id, *index) = self.m.extern_func(*id, *index, func);
        }
    }
    fn foreign_cell(&mut self, _: CompId, _: &mut CellId) {}

    fn expr(&mut self, e: &mut Expr) {
        let outside = std::mem::replace(&mut self.at, e.span);
        match &e.kind {
            ExprKind::CallTrait { .. } => self.call_trait(e),
            ExprKind::CallMut(func, ..) if let Some(&(of, method)) = self.m.changing.get(func) => {
                self.call_trait_mut(e, of, method);
            }
            ExprKind::Render(_) => self.render(e),
            ExprKind::CallService(..) => self.call_service(e),
            ExprKind::Json(JsonOp::Decode, _) => {
                self.m.decodes = true;
                write::walk_expr(self, e);
            }
            ExprKind::Local(id) => {
                let known = self.rendered.iter().find(|(local, _)| local == id);
                match known {
                    Some((_, ty)) => e.ty = *ty,
                    None => self.ty(&mut e.ty),
                }
            }
            _ => write::walk_expr(self, e),
        }
        self.at = outside;
    }

    fn stmt(&mut self, s: &mut Stmt) {
        write::walk_stmt(self, s);
        if let StmtKind::Let(id, value) = &s.kind
            && matches!(self.m.new.types.get(value.ty), Ty::Rendered(_))
        {
            self.rendered.push((*id, value.ty));
        }
        if let StmtKind::For {
            iter: Iter::Value(value),
            ..
        } = &s.kind
        {
            self.entries(value.ty);
        }
    }

    fn view(&mut self, block: crate::BlockId, view: &mut View) {
        let outside = self.at;
        match view {
            View::Node(node) => self.at = node.span,
            View::Comp(usage) => self.at = usage.span,
            _ => {}
        }
        write::walk_view(self, block, view);
        if let View::For { iter, .. } = view {
            self.entries(iter.expr.ty);
        }
        self.at = outside;
    }
}
