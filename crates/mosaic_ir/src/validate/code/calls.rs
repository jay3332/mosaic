//! Checks calls, and code that is about views and specs.

use super::*;
use crate::FuncBody;

impl<'v, 'a> Body<'v, 'a> {
    /// The files of a program are known when it was checked. Of the functions that take a path, only `asset` and `asset_address` are left, with the name
    /// of a file that comes with the program.
    fn opens_a_file(&mut self, e: &'a Expr, f: &Func, values: &'a [Expr]) {
        let FuncBody::Intrinsic(name) = &f.body else {
            return;
        };
        let is_known =
            matches!(values, [path] if matches!(path.kind, ExprKind::Const(Const::Str(_))));
        let is_left = matches!(name.as_str(), "text" | "names" | "files" | "found");
        if is_left || matches!(name.as_str(), "asset" | "asset_address") && !is_known {
            self.error(e, "a file is opened with a path that isn't known");
        }
    }

    pub(super) fn any_call(&mut self, e: &'a Expr) {
        let program = self.v.program;
        match &e.kind {
            ExprKind::Call(func, args, values) => {
                let f = &program.funcs[*func];
                if f.inout_self {
                    self.error(e, "a function that changes `self` needs a place");
                }
                if values.len() == f.params as usize + 1 {
                    self.call_on_service(e, f, &values[0]);
                    self.call(e, f, args, &values[1..], 0);
                    return;
                }
                self.callable(e, *func);
                self.opens_a_file(e, f, values);
                self.call(e, f, args, values, 0);
            }
            ExprKind::CallMut(func, args, place, values) => {
                self.place_as_base(place);
                let f = &program.funcs[*func];
                if !f.inout_self || f.params == 0 {
                    self.exprs(values);
                    self.error(e, "this function doesn't change its `self`");
                    return;
                }
                let of_trait = program.traits.iter().any(|t| t.methods.contains(func));
                if !of_trait {
                    self.callable(e, *func);
                } else if self.v.stage == Stage::Mono {
                    self.error(e, "a trait function is still called after specialization");
                }
                let Some(mut env) = self.env(e, f, args) else {
                    self.exprs(values);
                    return;
                };
                if of_trait {
                    env.self_ty = Some(place.ty);
                }
                let this = f.locals.raw[f.captures as usize].ty;
                self.fits(e, this, env, place.ty, "`self`");
                self.parts(e, values, &param_types(f, 1), env, "argument");
                self.call_result(e, f.is_async, f.ret, env);
            }
            ExprKind::CallValue(callee, values) => {
                self.expr(callee);
                match self.ty(callee.ty) {
                    Ty::Func {
                        is_async,
                        params,
                        ret,
                    } => {
                        self.parts(e, values, params, Env::SAME, "argument");
                        self.call_result(e, *is_async, *ret, Env::SAME);
                    }
                    Ty::Error | Ty::Never => self.exprs(values),
                    _ => self.wrong_kind(callee, values, "a function"),
                }
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                if self.v.stage == Stage::Mono {
                    self.error(e, "a trait function is still called after specialization");
                }
                let of = &program.traits[*of];
                let Some(func) = of.methods.get(*method as usize) else {
                    self.error(e, "the trait has no such function");
                    return;
                };
                let f = &program.funcs[*func];
                let all: Vec<TyId> = args.iter().chain(type_args).copied().collect();
                if args.len() != of.generics.len() || f.generics.len() != all.len() {
                    self.error(e, "the wrong number of type arguments");
                }
                let env = Env {
                    self_ty: Some(*self_ty),
                    ..Env::of(&all)
                };
                let types = param_types(f, 0);
                self.parts(e, values, &types, env, "argument");
                self.call_result(e, f.is_async, f.ret, env);
            }
            ExprKind::CallService(service, method, values) => {
                match program.services[*service].methods.get(*method as usize) {
                    // What its type arguments are is found out by `mono`.
                    Some(func) if !program.funcs[*func].generics.is_empty() => {
                        self.exprs(values);
                        if values.len() != program.funcs[*func].params as usize {
                            self.error(e, "the wrong number of arguments");
                        }
                    }
                    Some(func) => self.call(e, &program.funcs[*func], &[], values, 0),
                    None => {
                        self.exprs(values);
                        self.error(e, "the service has no such function");
                    }
                }
            }
            ExprKind::Closure(func, captures) => {
                let f = &program.funcs[*func];
                self.exprs(captures);
                self.same_instance(e, f);
                if f.generics.len() > self.at.generics {
                    self.error(
                        e,
                        "a closure has more type parameters than the code around it",
                    );
                }
                if captures.len() != f.captures as usize {
                    self.error(e, "the wrong number of captured values");
                    return;
                }
                for (capture, local) in captures.iter().zip(&f.locals) {
                    self.fits(capture, local.ty, Env::SAME, capture.ty, "a captured value");
                }
                let fine = matches!(self.ty(e.ty), Ty::Func { is_async, params, ret }
                    if *is_async == f.is_async && *params == param_types(f, 0) && *ret == f.ret);
                if !fine {
                    self.error(e, "the type isn't that of the function");
                }
            }
            ExprKind::Background(func, captures) => {
                let f = &program.funcs[*func];
                self.exprs(captures);
                self.same_instance(e, f);
                if f.generics.len() > self.at.generics {
                    self.error(e, "a work has more type parameters than the code around it");
                }
                if captures.len() != f.captures as usize || f.params != 0 || f.is_async {
                    self.error(e, "a work has parameters, waits, or lacks a captured value");
                    return;
                }
                for (capture, local) in captures.iter().zip(&f.locals) {
                    self.fits(capture, local.ty, Env::SAME, capture.ty, "a captured value");
                }
                self.call_result(e, true, f.ret, Env::SAME);
                if self.v.stage == Stage::Mono && !crate::background::is_apart(program, *func) {
                    self.error(e, "a work reads something of the place where it is started");
                }
            }
            _ => {}
        }
    }

    /// What the type parameters of `f` are for a call with these type arguments.
    fn env<'e>(&mut self, e: &Expr, f: &Func, args: &'e [TyId]) -> Option<Env<'e>> {
        let env = Env::for_use(f.generics.len(), args, self.at.generics);
        if env.is_none() {
            self.error(e, "the wrong number of type arguments");
        }
        env
    }

    /// Checks arguments, after `skip` parameters that are given otherwise, and the result.
    fn call(&mut self, e: &Expr, f: &Func, args: &[TyId], values: &'a [Expr], skip: usize) {
        match self.env(e, f, args) {
            Some(env) => {
                self.parts(e, values, &param_types(f, skip), env, "argument");
                self.call_result(e, f.is_async, f.ret, env);
            }
            None => self.exprs(values),
        }
    }

    fn call_result(&mut self, e: &Expr, is_async: bool, ret: TyId, env: Env<'_>) {
        if !is_async {
            // `never` is accepted anywhere, but a call must say when it doesn't return.
            if e.ty == TypeTable::NEVER && ret != TypeTable::NEVER {
                self.result(e, ret);
            }
            self.fits(e, ret, env, e.ty, "the result");
            return;
        }
        match self.ty(e.ty) {
            Ty::Task(result) => self.fits(e, ret, env, *result, "the task's result"),
            Ty::Error if self.v.stage == Stage::Checked => {}
            _ => self.error(e, "calling an async function gives a task"),
        }
    }

    fn callable(&mut self, e: &Expr, id: FuncId) {
        let f = &self.v.program.funcs[id];
        if f.captures > 0 {
            self.error(e, "a function with captured values is called directly");
        }
        if matches!(f.body, crate::FuncBody::None) {
            self.error(e, "a function without behavior is called directly");
        }
        self.same_instance(e, f);
    }

    /// A function of a service implementation, called on a value of it.
    fn call_on_service(&mut self, e: &Expr, f: &Func, service: &'a Expr) {
        self.expr(service);
        let fine = matches!((self.ty(service.ty), f.owner), (Ty::Service(_, comp), Some((owner, BlockId(0)))) if *comp == owner);
        if !fine {
            self.error(e, "the wrong number of arguments");
        }
    }

    /// A function that runs in an instance can only be used from that instance, where its cells exist.
    fn same_instance(&mut self, e: &Expr, f: &Func) {
        if let Some((comp, block)) = f.owner {
            let fine = self.at.comp == Some(comp)
                && (block == BlockId(0) || self.v.inside(comp, self.at.block, block));
            if !fine {
                self.error(e, "this function belongs to another instance or block");
            }
        }
    }

    pub(super) fn try_(&mut self, e: &'a Expr, value: &'a Expr, wrap: Option<u32>) {
        self.expr(value);
        if self.in_defer {
            self.error(e, "`?` in `defer`");
        }
        let Some(func) = self.func else {
            self.error(e, "`?` outside of a function");
            return;
        };
        match self.ty(value.ty) {
            Ty::Error | Ty::Never => return,
            Ty::Optional(inner) => {
                self.result(e, *inner);
                if wrap.is_some() || !matches!(self.ty(func.ret), Ty::Optional(_) | Ty::Error) {
                    self.error(
                        e,
                        "`?` on an optional in a function that doesn't return one",
                    );
                }
                return;
            }
            _ => {}
        }
        let Some((ok, error)) = self.outcome(value.ty) else {
            self.error(e, "`?` on something else than an optional or `Result`");
            return;
        };
        self.result(e, ok);
        let Some((_, wanted)) = self.outcome(func.ret) else {
            if func.ret != TypeTable::ERROR {
                self.error(e, "`?` on a `Result` in a function that doesn't return one");
            }
            return;
        };
        let fine = match (wrap, self.ty(wanted)) {
            (None, _) => self.accepts(wanted, error),
            (Some(case), Ty::Enum(id, args)) => {
                let case = self.v.program.enums[*id].cases.get(case as usize);
                case.is_some_and(|c| {
                    matches!(c.payload[..], [(_, ty)]
                        if matches(self.v.program, ty, Env::of(args), error))
                })
            }
            _ => false,
        };
        if !fine {
            self.error(e, "the error doesn't fit the function's error type");
        }
    }

    /// The types inside a `Result`: value and error.
    pub(super) fn outcome(&self, ty: TyId) -> Option<(TyId, TyId)> {
        let program = self.v.program;
        let Ty::Enum(id, args) = self.ty(ty) else {
            return None;
        };
        let known = |(name, e): &(mosaic_base::Symbol, crate::EnumId)| *name == "Result" && e == id;
        if !program.lang.enums.iter().any(known) {
            return None;
        }
        let [ok, error] = &program.enums[*id].cases[..] else {
            return None;
        };
        let part = |case: &crate::Case| self.instance_of(case.payload.first()?.1, args);
        Some((part(ok)?, part(error)?))
    }

    pub(super) fn may_wait(&mut self, e: &Expr) {
        if !self.func.is_some_and(|f| f.is_async) {
            self.error(e, "`await` outside of an async function");
        }
    }

    // Views and specs

    pub(super) fn view_block(&mut self, e: &Expr, block: BlockId) {
        let Some(comp) = self.at.comp else {
            self.error(e, "a view block outside of a component");
            return;
        };
        let program = self.v.program;
        let decl = &program.comps[comp];
        let Some(b) = decl.blocks.get(block) else {
            self.error(e, "a view block that doesn't exist");
            return;
        };
        if let Some(parent) = b.parent
            && parent != BlockId(0)
            && !self.v.inside(comp, self.at.block, parent)
        {
            self.error(e, "a view block nested in a block that isn't around this");
        }
        let params: Vec<TyId> = b.params.iter().map(|c| decl.cells[*c].ty).collect();
        let shown = match self.ty(e.ty) {
            Ty::View | Ty::ScenePart if params.is_empty() => Some(e.ty),
            Ty::Func {
                is_async: false,
                params: types,
                ret,
            } if *types == params => Some(*ret),
            _ => None,
        };
        let kind = self.v.kind(decl, &b.views);
        let fine = shown.is_some_and(|ty| match kind {
            Some(kind) => ty == self.v.view_type(kind),
            None => ViewKind::of(ty).is_some(),
        });
        if !fine {
            self.error(e, "the type isn't that of the view block");
        }
    }

    /// Checks a use of a component inside of an expression. Its codes use the locals here.
    pub(super) fn comp_use(&mut self, usage: &'a crate::CompUse) {
        self.v.comp_use(self.at, usage);
        let mut codes = Vec::new();
        self.v.codes_of_use(usage, &mut codes);
        for (code, want) in codes {
            self.v.ensure(code.locals.is_empty(), || {
                "code inside of an expression has its own locals".into()
            });
            self.expr(&code.expr);
            self.wanted(&code.expr, want);
        }
    }

    pub(super) fn wanted(&mut self, e: &Expr, want: Want<'_>) {
        match want {
            Want::Prop(comp, ty, args) => {
                let declared = self.v.program.comps[comp].generics.len();
                match Env::for_use(declared, args, self.at.generics) {
                    Some(env) => self.fits(e, ty, env, e.ty, "a property"),
                    None => self.error(e, "the wrong number of type arguments"),
                }
            }
            Want::Attr(prop) => {
                let vague = matches!(self.ty(e.ty), Ty::Never | Ty::Error);
                if !vague && !self.v.fits_prop(prop, e.ty) {
                    let message = format!("`{}` is given a `{}`", prop.name(), self.name(e.ty));
                    self.error(e, message);
                }
            }
            Want::Condition => self.has_type(e, TypeTable::BOOL, "a condition"),
        }
    }

    /// Checks properties given to a component as expressions.
    pub(super) fn props(
        &mut self,
        e: &Expr,
        comp: CompId,
        args: &[TyId],
        props: &'a [(CellId, Expr)],
    ) {
        let program = self.v.program;
        let decl = &program.comps[comp];
        // Rendering a generic component leaves its type arguments to be found from the properties.
        let known = args.len() == decl.generics.len();
        for (cell, value) in props {
            self.expr(value);
            if known {
                self.fits(
                    value,
                    decl.cells[*cell].ty,
                    Env::of(args),
                    value.ty,
                    "a property",
                );
            }
        }
        let given: Vec<CellId> = props.iter().map(|(cell, _)| *cell).collect();
        if let Some(problem) = self.v.given_props(comp, &given) {
            self.error(e, problem);
        }
    }

    pub(super) fn render(&mut self, e: &'a Expr, render: &'a Render) {
        let program = self.v.program;
        self.props(e, render.comp, &[], &render.props);
        for (service, value) in &render.services {
            self.expr(value);
            if !matches!(self.ty(value.ty), Ty::Service(s, _) if s == service) {
                self.error(value, "not an implementation of the service it replaces");
            }
        }
        for (context, value) in &render.contexts {
            self.typed(value, program.contexts[*context].ty, "a context");
        }
        if let Some((width, height)) = &render.size {
            self.typed(width, TypeTable::PX, "the width");
            self.typed(height, TypeTable::PX, "the height");
        }
        if *self.ty(e.ty) != Ty::Rendered(render.comp) {
            self.error(e, "the type isn't that of what is rendered");
        }
    }

    pub(super) fn in_spec(&mut self, e: &Expr) {
        if !self.at.spec {
            self.error(e, "only specs can ask about views and states");
        }
    }

    pub(super) fn spec_subject(&mut self, e: &Expr) {
        let fine = matches!(
            self.ty(e.ty),
            Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_) | Ty::Error
        );
        if !fine {
            self.error(e, "not a view, state or transition");
        }
    }
}
