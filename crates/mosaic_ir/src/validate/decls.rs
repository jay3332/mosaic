//! Checks declarations: types, functions, constants, services, themes, foreign code and the app.

use mosaic_base::Idx;

use super::{
    Stage, Validator,
    code::{At, param_types},
    repeated,
};
use crate::{
    BlockId, CompId, CompKind, DimensionKind, Expr, ExternId, Func, FuncBody, FuncId, KernelId,
    Provided, Ty, TyId, TypeTable,
    types_util::{Env, matches},
    visit::{Visitor, read},
};

impl At {
    /// Outside of any instance.
    const NOWHERE: At = At {
        comp: None,
        block: None,
        generics: 0,
        spec: false,
    };
}

impl<'a> Validator<'a> {
    pub(super) fn declarations(&mut self) {
        self.types();
        self.traits();
        self.services();
        self.foreign();
        self.themes();
        self.entry_points();
    }

    fn types(&mut self) {
        let program = self.program;
        let mono = self.stage == Stage::Mono;
        for s in &program.structs {
            self.place = format!("struct `{}`", s.name);
            self.ensure(!mono || s.generics.is_empty(), || {
                "still has type parameters".into()
            });
            if let Some(name) = repeated(s.fields.iter().map(|f| f.name)) {
                self.error(format!("has two fields `{name}`"));
            }
            for field in &s.fields {
                self.value_type(field.ty);
                if let Some(default) = &field.default {
                    let at = At {
                        generics: s.generics.len(),
                        ..At::NOWHERE
                    };
                    self.code(at, default, field.ty);
                }
            }
        }
        for e in &program.enums {
            self.place = format!("enum `{}`", e.name);
            self.ensure(!mono || e.generics.is_empty(), || {
                "still has type parameters".into()
            });
            if let Some(name) = repeated(e.cases.iter().map(|c| c.name)) {
                self.error(format!("has two cases `{name}`"));
            }
            for case in &e.cases {
                for (i, (_, ty)) in case.payload.iter().enumerate() {
                    self.value_type(*ty);
                    if let Some(default) = case.default_of(i) {
                        let at = At {
                            generics: e.generics.len(),
                            ..At::NOWHERE
                        };
                        self.code(at, default, *ty);
                    }
                }
                self.ensure(
                    case.defaults.is_empty() || case.defaults.len() == case.payload.len(),
                    || {
                        format!(
                            "has another number of defaults than parts in `{}`",
                            case.name
                        )
                    },
                );
            }
        }
        for (id, r) in program.refined.iter_enumerated() {
            self.place = format!("type `{}`", r.name);
            let mut base = r.base;
            while let Ty::Refined(next) = program.types.get(base) {
                if *next >= id {
                    // Refinements are declared after what they narrow, so this could go in circles.
                    self.error("narrows a type declared after it");
                    break;
                }
                base = program.refined[*next].base;
            }
            let condition = &program.funcs[r.condition];
            let fits = param_types(condition, 0) == [r.base]
                && condition.ret == TypeTable::BOOL
                && condition.owner.is_none()
                && condition.is_pure
                && !condition.is_async;
            self.ensure(fits, || {
                "its condition isn't a pure function from the base type to `bool`".into()
            });
        }
        self.place = "opaque types".into();
        for (id, o) in program.opaques.iter_enumerated() {
            for (func, what) in [(o.close, "closed"), (o.cancel, "cancelled")] {
                let Some(func) = func else { continue };
                let params = param_types(&program.funcs[func], 0);
                let fits = matches!(params[..], [p] if *program.types.get(p) == Ty::Opaque(id));
                self.ensure(fits, || {
                    format!("`{}` is {what} by something that doesn't take it", o.name)
                });
            }
            if let Some(cancel) = o.cancel {
                let f = &program.funcs[cancel];
                let fits = f.ret == TypeTable::VOID
                    && !f.is_async
                    && matches!(f.body, FuncBody::Extern(..));
                self.ensure(fits, || {
                    format!("`{}` is cancelled by a function that gives something, waits or isn't foreign", o.name)
                });
            }
        }
        self.place = "types".into();
        for (id, ty) in program.types.iter() {
            let (name, args, declared) = match ty {
                Ty::Struct(s, args) => (
                    program.structs[*s].name,
                    args,
                    program.structs[*s].generics.len(),
                ),
                Ty::Enum(e, args) => (
                    program.enums[*e].name,
                    args,
                    program.enums[*e].generics.len(),
                ),
                _ => continue,
            };
            self.ensure(args.len() == declared, || {
                format!(
                    "number {} is `{name}` with {} type arguments instead of {declared}",
                    id.0,
                    args.len()
                )
            });
        }
        let known = |e: &crate::EnumId| e.index() < program.enums.len();
        let fine = program.lang.enums.iter().all(|(_, e)| known(e))
            && (program.lang.structs.iter()).all(|(_, s)| s.index() < program.structs.len());
        self.ensure(fine, || "well-known types that don't exist".into());
        for global in &program.globals {
            self.place = format!("constant `{}`", global.name);
            self.value_type(global.ty);
            self.code(At::NOWHERE, &global.value, global.ty);
        }
        self.constant_cycles();
    }

    /// A type that values in fields, locals and cells can have.
    pub(super) fn value_type(&mut self, ty: TyId) {
        let bad = match self.program.types.get(ty) {
            Ty::Error => self.stage == Stage::Mono,
            Ty::Infer(_) => true,
            _ => false,
        };
        self.ensure(!bad, || {
            format!("uses the type {:?}", self.program.types.get(ty))
        });
    }

    /// Constants are values, so none can be made from itself.
    fn constant_cycles(&mut self) {
        struct Uses<'p>(&'p crate::Program, Vec<usize>, Vec<bool>);
        impl Visitor for Uses<'_> {
            fn global_id(&mut self, id: &crate::GlobalId) {
                self.1.push(id.index());
            }
            fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
                if !std::mem::replace(&mut self.2[id.index()], true)
                    && let FuncBody::Expr(e) = &self.0.funcs[*id].body
                {
                    self.expr(e);
                }
            }
        }
        let program = self.program;
        let uses: Vec<Vec<usize>> = program
            .globals
            .iter()
            .map(|g| {
                let mut uses = Uses(program, Vec::new(), vec![false; program.funcs.len()]);
                read::walk_code(&mut uses, &g.value);
                uses.1
            })
            .collect();
        // Remove constants made only from ones already removed; what is left is in or behind a circle.
        let mut left: Vec<usize> = (0..uses.len()).collect();
        loop {
            let before = left.len();
            let now = left.clone();
            left.retain(|g| uses[*g].iter().any(|u| now.contains(u)));
            if left.len() == before {
                break;
            }
        }
        if !left.is_empty() {
            let names: Vec<&str> = left
                .iter()
                .map(|g| program.globals.raw[*g].name.as_str())
                .collect();
            self.place = "constants".into();
            self.error(format!("are made from themselves: {}", names.join(", ")));
        }
    }

    fn traits(&mut self) {
        let program = self.program;
        if self.stage == Stage::Mono {
            return;
        }
        for t in &program.traits {
            self.place = format!("trait `{}`", t.name);
            for method in &t.methods {
                let f = &program.funcs[*method];
                self.ensure(f.generics.len() >= t.generics.len(), || {
                    format!("`{}` leaves out the trait's type parameters", f.name)
                });
            }
        }
        for i in &program.impls {
            let of = &program.traits[i.of];
            self.place = format!("`{}` for `{}`", of.name, self.ty_name(i.ty));
            self.ensure(i.args.len() == of.generics.len(), || {
                "has the wrong number of type arguments".into()
            });
            if i.methods.len() != of.methods.len() {
                self.error("doesn't have a function for each of the trait's");
                continue;
            }
            for (method, declared) in i.methods.iter().zip(&of.methods) {
                let (f, declared_f) = (&program.funcs[*method], &program.funcs[*declared]);
                if method == declared {
                    self.ensure(!matches!(f.body, FuncBody::None), || {
                        format!("`{}` has no default", f.name)
                    });
                    continue;
                }
                let own = declared_f.generics.len().saturating_sub(of.generics.len());
                if f.generics.len() != i.generics.len() + own {
                    self.error(format!(
                        "`{}` has {} type parameters instead of {}",
                        f.name,
                        f.generics.len(),
                        i.generics.len() + own
                    ));
                    continue;
                }
                // The trait's parameters are the implementation's arguments, and the function's own are its own.
                let mut args = i.args.clone();
                for k in 0..own {
                    let index = (i.generics.len() + k) as u32;
                    let own = |ty: &Ty| matches!(ty, Ty::Param(j, _) if *j == index);
                    match program.types.iter().find(|(_, ty)| own(ty)) {
                        Some((id, _)) => args.push(id),
                        // Never mentioned, so it doesn't matter.
                        None => args.push(TypeTable::ERROR),
                    }
                }
                let env = Env {
                    self_ty: Some(i.ty),
                    ..Env::of(&args)
                };
                let (a, b) = (param_types(declared_f, 0), param_types(f, 0));
                let fits = a.len() == b.len()
                    && (a.iter().zip(&b)).all(|(a, b)| matches(program, *a, env, *b))
                    && matches(program, declared_f.ret, env, f.ret)
                    && f.is_async == declared_f.is_async
                    && f.inout_self == declared_f.inout_self;
                self.ensure(fits, || {
                    format!("`{}` has another signature than in the trait", f.name)
                });
            }
        }
    }

    fn services(&mut self) {
        let program = self.program;
        for (id, s) in program.services.iter_enumerated() {
            self.place = format!("service `{}`", s.name);
            for method in &s.methods {
                let f = &program.funcs[*method];
                self.ensure(
                    matches!(f.body, FuncBody::None) && f.owner.is_none(),
                    || format!("interface function `{}` has a body or an owner", f.name),
                );
            }
            for (_, ty) in &s.cells {
                self.value_type(*ty);
            }
            if let Some(default) = s.default {
                let implements = &program.comps[default].implements;
                self.ensure(implements.as_ref().is_some_and(|i| i.service == id), || {
                    "its default doesn't implement it".into()
                });
                self.nothing_required(default);
            }
        }
        for c in &program.contexts {
            self.place = format!("context `{}`", c.name);
            self.code(At::NOWHERE, &c.default, c.ty);
        }
    }

    fn foreign(&mut self) {
        let program = self.program;
        for (id, library) in program.externs.iter_enumerated() {
            self.place = format!("extern {:?}", library.source);
            for (i, f) in library.funcs.iter().enumerate() {
                let body = &program.funcs[f.func].body;
                let fine = matches!(body, FuncBody::Extern(e, j) if *e == id && *j as usize == i);
                self.ensure(fine, || {
                    format!(
                        "`{}` isn't this foreign function",
                        program.funcs[f.func].name
                    )
                });
            }
        }
        for (id, k) in program.kernels.iter_enumerated() {
            let f = &program.funcs[k.func];
            self.place = format!("kernel `{}`", f.name);
            self.ensure(matches!(f.body, FuncBody::Kernel(i) if i == id), || {
                "its function has another body".into()
            });
            let versions = std::iter::once((None, k.reference))
                .chain(k.impls.iter().map(|(target, f)| (Some(*target), *f)));
            for (target, version) in versions {
                let v = &program.funcs[version];
                let on_lanes = target.is_some_and(|target| target != "portable");
                let fits = |own: TyId, declared: TyId| match on_lanes {
                    true => self.are_lanes_of(own, declared),
                    false => own == declared,
                };
                let (own, declared) = (param_types(v, 0), param_types(f, 0));
                let same = own.len() == declared.len()
                    && own.iter().zip(&declared).all(|(a, b)| fits(*a, *b))
                    && fits(v.ret, f.ret)
                    && !v.is_async
                    && v.owner.is_none();
                self.ensure(same, || {
                    format!("version `{}` has another signature", v.name)
                });
            }
            if let Some(keep) = k.keep {
                let keep = &program.funcs[keep];
                let fits =
                    param_types(keep, 0) == [TypeTable::RATIO] && keep.ret == TypeTable::BOOL;
                self.ensure(fits, || {
                    format!("`{}` doesn't decide about a speedup", keep.name)
                });
            }
        }
        for (id, f) in program.funcs.iter_enumerated() {
            self.place = format!("function `{}`", self.func_name(id));
            match &f.body {
                FuncBody::Extern(library, i) => {
                    self.linked_extern(id, *library, *i);
                }
                FuncBody::Kernel(kernel) => self.linked_kernel(id, *kernel),
                _ => {}
            }
        }
    }

    /// Whether `lanes` is the `Lanes<T>` for a type, or for the base of a refinement type.
    fn are_lanes_of(&self, lanes: TyId, mut ty: TyId) -> bool {
        while let Ty::Refined(id) = self.program.types.get(ty) {
            ty = self.program.refined[*id].base;
        }
        let Ty::Opaque(id) = self.program.types.get(lanes) else {
            return false;
        };
        let name = self.program.opaques[*id].name;
        name == format!("Lanes<{}>", crate::print::ty(self.program, ty)).as_str()
    }

    fn linked_extern(&mut self, id: FuncId, library: ExternId, index: u32) {
        let linked = &self.program.externs[library].funcs[index as usize];
        self.ensure(linked.func == id, || {
            "isn't the function listed in its library".into()
        });
        let is_plain = self.program.funcs[id].params == 0 && !self.program.funcs[id].is_async;
        self.ensure(!linked.is_const || is_plain, || {
            "reads a constant, so it has no parameters".into()
        });
        let is_out = |at: usize| linked.outs.get(at).copied().unwrap_or(false);
        let outs = linked.outs.iter().filter(|out| **out).count();
        let all = self.program.funcs[id].params as usize + outs;
        let mut keeps = linked.keeps.iter().enumerate();
        let fits = keeps.all(|(at, keep)| !keep || at < all && !is_out(at));
        self.ensure(fits, || "keeps something that isn't an argument".into());
    }

    fn linked_kernel(&mut self, id: FuncId, kernel: KernelId) {
        self.ensure(self.program.kernels[kernel].func == id, || {
            "isn't the function of its kernel".into()
        });
    }

    fn themes(&mut self) {
        let program = self.program;
        self.place = "tokens".into();
        if let Some(name) = repeated(program.tokens.iter().map(|t| t.name)) {
            self.error(format!("two are called `{name}`"));
        }
        for t in &program.tokens {
            self.place = format!("token `{}`", t.name);
            if let Some(derived) = &t.derived {
                self.plain(At::NOWHERE, derived, t.ty);
            }
        }
        for t in &program.themes {
            self.place = format!("theme `{}`", t.name);
            if t.values.len() != program.tokens.len() {
                self.error(format!(
                    "has {} values for {} tokens",
                    t.values.len(),
                    program.tokens.len()
                ));
                continue;
            }
            for (value, token) in t.values.iter().zip(&program.tokens) {
                self.plain(At::NOWHERE, value, token.ty);
            }
            self.token_cycles(&t.values.raw);
        }
    }

    fn token_cycles(&mut self, values: &[Expr]) {
        struct Uses(Vec<usize>);
        impl Visitor for Uses {
            fn token_id(&mut self, id: &crate::TokenId) {
                self.0.push(id.index());
            }
        }
        // As far as each token has been followed: not yet, on the way, or done.
        fn follow(at: usize, uses: &[Vec<usize>], state: &mut [u8]) -> Option<usize> {
            match state[at] {
                1 => return Some(at),
                2 => return None,
                _ => {}
            }
            state[at] = 1;
            let found = uses[at].iter().find_map(|next| follow(*next, uses, state));
            state[at] = 2;
            found
        }
        let uses: Vec<Vec<usize>> = values
            .iter()
            .map(|value| {
                let mut uses = Uses(Vec::new());
                uses.expr(value);
                uses.0
            })
            .collect();
        let mut state = vec![0; values.len()];
        if let Some(token) = (0..values.len()).find_map(|i| follow(i, &uses, &mut state)) {
            let name = self.program.tokens.raw[token].name;
            self.error(format!("token `{name}` is made from itself"));
        }
    }

    fn entry_points(&mut self) {
        let program = self.program;
        for t in &program.tests {
            self.place = format!("test {:?}", t.name);
            let f = &program.funcs[t.func];
            let mut params = f.locals.iter().take(f.params as usize);
            let is_given = |ty| t.services.iter().any(|(_, code)| code.expr.ty == ty);
            let fits = f.is_async
                && params.all(|param| is_given(param.ty))
                && f.captures == 0
                && f.owner.is_none();
            self.ensure(fits, || {
                "isn't an async function of what stands in for services".into()
            });
            for (service, code) in &t.services {
                self.code(At::NOWHERE, code, code.expr.ty);
                let ty = program.types.get(code.expr.ty);
                let fits = matches!(ty, Ty::Service(s, _) if s == service);
                self.ensure(fits, || {
                    "gives something that isn't an implementation of the service".into()
                });
            }
            for (context, code) in &t.contexts {
                self.code(At::NOWHERE, code, program.contexts[*context].ty);
            }
        }
        for x in &program.explores {
            self.place = format!("explore `{}`", program.comps[x.comp].path);
            for d in x.vary.iter().chain(&x.across) {
                let ty = d.values.expr.ty;
                self.code(At::NOWHERE, &d.values, ty);
                let item = match program.types.get(ty) {
                    Ty::List(item) => *item,
                    _ => {
                        self.error("a dimension isn't a list");
                        continue;
                    }
                };
                match &d.what {
                    DimensionKind::Property(cell) => {
                        let wanted = program.comps[x.comp].cells[*cell].ty;
                        self.ensure(item == wanted, || {
                            "gives a property values of another type".into()
                        });
                    }
                    DimensionKind::Width | DimensionKind::Height => {
                        self.ensure(item == TypeTable::PX, || {
                            "gives sizes that aren't lengths".into()
                        });
                    }
                    DimensionKind::Dark
                    | DimensionKind::ReducedMotion
                    | DimensionKind::CanHover => {
                        self.ensure(item == TypeTable::BOOL, || {
                            "gives a preference that isn't `true` or `false`".into()
                        });
                    }
                    DimensionKind::Theme | DimensionKind::Token(_) | DimensionKind::Direction => {}
                }
            }
        }
        let Some(app) = &program.app else { return };
        self.place = format!("app `{}`", app.name);
        self.ensure(!app.windows.is_empty() || !app.routes.is_empty(), || {
            "has nothing to show".into()
        });
        for window in &app.windows {
            self.is_view(window.comp);
            self.nothing_required(window.comp);
            for (_, value) in &window.args {
                self.plain(At::NOWHERE, value, value.ty);
            }
        }
        if let Some(func) = app.on_stop {
            let func = &program.funcs[func];
            self.ensure(func.params == 1 && func.ret == TypeTable::VOID, || {
                "has an `on stop` that doesn't take one problem".into()
            });
        }
        for route in &app.routes {
            let pattern = &route.pattern;
            self.is_view(route.comp);
            let decl = &program.comps[route.comp];
            let mut props = &decl.props[..];
            if route.is_many {
                let first = props.split_off_first().map(|prop| decl.cells[prop.cell].ty);
                self.ensure(first == Some(TypeTable::INT), || {
                    format!("route {pattern:?} has no property for the number of the item")
                });
            }
            for prop in props {
                let cell = &decl.cells[prop.cell];
                let given = pattern
                    .split('/')
                    .any(|part| part.strip_prefix([':', '*']) == Some(cell.name.as_str()));
                self.ensure(prop.default.is_some() || given, || {
                    format!("route {pattern:?} doesn't give `{}`", cell.name)
                });
                self.ensure(!given || cell.ty == TypeTable::STR, || {
                    format!("route {pattern:?} gives text for `{}`", cell.name)
                });
            }
        }
        for (service, provided) in &app.provides {
            self.provided(At::NOWHERE, *service, provided);
        }
        for (context, code) in &app.contexts {
            self.code(At::NOWHERE, code, program.contexts[*context].ty);
        }
    }

    fn is_view(&mut self, comp: CompId) {
        let decl = &self.program.comps[comp];
        self.ensure(matches!(decl.kind, CompKind::View), || {
            format!("shows `{}`, which has no views", decl.path)
        });
    }

    /// A component made without any properties must not have required ones.
    fn nothing_required(&mut self, comp: CompId) {
        if let Some(problem) = self.given_props(comp, &[]) {
            self.error(format!(
                "makes `{}`: {problem}",
                self.program.comps[comp].path
            ));
        }
    }

    /// Checks an implementation given to a scope.
    pub(super) fn provided(&mut self, at: At, service: crate::ServiceId, p: &'a Provided) {
        let decl = &self.program.comps[p.comp];
        let implements = decl.implements.as_ref().map(|i| i.service);
        self.ensure(implements == Some(service), || {
            format!(
                "provides `{}`, which doesn't implement the service",
                decl.path
            )
        });
        let given: Vec<_> = p.props.iter().map(|(cell, _)| *cell).collect();
        if let Some(problem) = self.given_props(p.comp, &given) {
            self.error(problem);
        }
        for (cell, value) in &p.props {
            self.code(at, value, decl.cells[*cell].ty);
        }
    }

    pub(super) fn func(&mut self, id: FuncId) {
        let program = self.program;
        let f: &'a Func = &program.funcs[id];
        self.place = format!("function `{}`", self.func_name(id));
        self.ensure(self.stage != Stage::Mono || f.generics.is_empty(), || {
            "still has type parameters".into()
        });
        let given = (f.captures + f.params) as usize;
        if given > f.locals.len() {
            self.error("has more parameters than locals");
            return;
        }
        for local in &f.locals {
            self.value_type(local.ty);
        }
        self.ensure(!f.inout_self || f.params > 0, || {
            "changes `self` but has no parameters".into()
        });
        self.ensure(
            f.defaults.is_empty() || f.defaults.len() == f.params as usize,
            || "doesn't have a default for each parameter".into(),
        );
        // Functions about views can only be called from specs.
        let is_fact = |ty: &TyId| {
            matches!(
                program.types.get(*ty),
                Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_)
            )
        };
        let at = At {
            comp: f.owner.map(|(comp, _)| comp),
            block: f.owner.map(|(_, block)| block),
            generics: f.generics.len(),
            spec: f.locals.iter().any(|local| is_fact(&local.ty)),
        };
        if let Some((comp, block)) = f.owner {
            let blocks = &program.comps[comp].blocks;
            // Components without views have no blocks.
            self.ensure(block == BlockId(0) || blocks.get(block).is_some(), || {
                "belongs to a block that doesn't exist".into()
            });
        }
        for (default, ty) in f.defaults.iter().zip(param_types(f, 0)) {
            if let Some(default) = default {
                self.code(at, default, ty);
            }
        }
        if let FuncBody::Expr(e) = &f.body {
            self.body(at, f, e);
        }
    }

    /// Checks that `func` can be started by a component on its own: a `watch`, `mount` or handler.
    pub(super) fn runs_in(&mut self, func: FuncId, comp: CompId, what: &str) -> Vec<TyId> {
        let f = &self.program.funcs[func];
        self.ensure(f.owner.is_some_and(|(c, _)| c == comp), || {
            format!("{what} `{}` belongs elsewhere", f.name)
        });
        self.ensure(f.captures == 0, || {
            format!("{what} `{}` has captured values", f.name)
        });
        self.ensure(!f.inout_self, || {
            format!("{what} `{}` changes `self`", f.name)
        });
        param_types(f, 0)
    }
}
