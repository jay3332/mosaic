//! Specialization: makes a copy of everything generic for each combination of type arguments it is used with, replaces calls through
//! traits by calls of the implementing functions, and leaves out what is not used.
//!
//! It walks the program from its [roots](MonoOptions), and copies what it meets into a new program. So the result only has what the
//! roots can reach, in an order that depends on nothing but the program.
//!
//! # Type parameters of functions
//!
//! [`crate::Func::generics`] starts with the type parameters of what the function is declared in: the component that owns it, or the type or
//! implementation it is a method of. The function's own come after them. Where the IR gives a function or component fewer type
//! arguments than it has parameters, the first ones are those of the code that mentions it. So closures and handlers, which take no
//! arguments, always run with the types of the code around them.
//!
//! # Functions of services
//!
//! A generic function of a service has an instance for each combination of type arguments that something calls it with. In the result, these
//! are functions of the service like any other, behind those that aren't generic, and every implementation has its own of each.
//! [`ExprKind::CallService`] has no type arguments: they follow from the values and the result.
//!
//! # Traits
//!
//! `Comparable` for numbers, dimensions, strings, chars, bools and tuples, and `Describable` for all of those but tuples, work without an
//! implementation; the functions are made here where needed. A refinement type uses the implementation of the type it narrows
//! unless it has its own.

mod binary;
mod hash;
mod plain;
mod rewrite;
mod service;
mod target;
mod traits;
mod types;

use std::collections::HashMap;

use mosaic_base::{BitSet, Diagnostic, Idx, IndexVec, Span, Symbol};

use crate::{
    App, Code, CompId, CompKind, Component, Const, ContextId, Dimension, Enum, EnumId, Explore,
    Expr, ExprKind, Extern, ExternFunc, ExternId, Func, FuncBody, FuncId, GenericParam, Global,
    GlobalId, JsonOp, Kernel, KernelId, Lang, Opaque, OpaqueId, Program, Refined, RefinedId,
    Service, ServiceId, Struct, StructId, Test, Token, Ty, TyId, TypeTable, background, direction,
    effects, field_keys, guards,
    json::{self, JsonForms},
    locale, offsets, shape, text,
    visit::write,
};
use rewrite::Rewrite;

/// Which parts of a program to keep.
#[derive(Clone, Debug)]
pub struct MonoOptions {
    /// Keep everything that isn't generic, used or not.
    pub keep_all: bool,
    /// Keep exported components and what they use. For libraries, previews, and programs without an `app`.
    pub exported: bool,
    /// Keep tests and what they use.
    pub tests: bool,
    /// Keep explorations and what they use.
    pub explores: bool,
    /// Keep the specs of components.
    pub specs: bool,
    /// Keep the defaults of fields and of parts of cases, for whoever makes values out of others: a changed program that goes on with the
    /// state of the one before. Without it they are there only if the program itself decodes text.
    pub defaults: bool,
    /// Paths of more components to keep.
    pub roots: Vec<Symbol>,
    /// The only target that the result is for, such as `web`. Then `system.platform()` is a constant, and what only runs on
    /// others is left out. `None` when the platform is found out by whoever runs the program.
    pub target: Option<Symbol>,
    /// Keep what the library says to whoever writes the program, with `advise`. Without it, those calls do nothing.
    pub advice: bool,
}

impl Default for MonoOptions {
    /// Everything with a purpose: exported components, tests, explorations and specs.
    fn default() -> Self {
        Self {
            keep_all: false,
            exported: true,
            tests: true,
            explores: true,
            specs: true,
            defaults: false,
            roots: Vec::new(),
            target: None,
            advice: false,
        }
    }
}

impl MonoOptions {
    /// Only what a finished program needs: what `app` can reach.
    pub fn app() -> Self {
        Self {
            exported: false,
            tests: false,
            explores: false,
            specs: false,
            ..Self::default()
        }
    }
}

/// Specializes a program with the default options.
pub fn mono(program: Program) -> Result<Program, Box<Diagnostic>> {
    mono_with(program, &MonoOptions::default())
}

/// Specializes a program. What runs in the background gets everything that it reads handed over: see [`crate::background`].
///
/// Components in the result are [`Component::exported`] when they are there for someone outside of the program: exported ones when
/// `options.exported` is set, and `options.roots`. A program without an `app` keeps its component called `App` too.
///
/// # Errors
///
/// `generic.infinite` when something generic needs itself with ever larger type arguments, and `generic.missing` when a type doesn't
/// implement a trait or a type argument can't be known, which the checker doesn't let through.
pub fn mono_with(mut program: Program, options: &MonoOptions) -> Result<Program, Box<Diagnostic>> {
    if let Some(target) = options.target {
        target::settle(&mut program, target, options.tests);
    }
    if !options.advice {
        for func in program.funcs.iter_mut() {
            if matches!(&func.body, FuncBody::Intrinsic(name) if *name == "advise") {
                let nothing = ExprKind::Block(Vec::new(), None);
                func.body = FuncBody::Expr(Expr::new(nothing, TypeTable::VOID, func.span));
            }
        }
    }
    contexts_of_app(&mut program);
    plain::leave_out(&mut program);
    field_keys::mark(&mut program);
    let mut m = Mono::new(program, options);
    m.roots();
    m.work();
    if let Some(error) = m.error {
        return Err(error);
    }
    let mut new = m.finish();
    locale::resolve(&mut new, options.keep_all);
    direction::resolve(&mut new);
    // `mono` runs again after the optimizer, and what it has seen before is done.
    let first = new
        .comps
        .iter_enumerated()
        .filter(|(_, comp)| comp.uses_size.is_none());
    let first: BitSet = first.map(|(id, _)| id.index()).collect();
    text::record(&mut new);
    background::lift(&mut new);
    // The program had them for something in the library that it doesn't use.
    offsets::drop_idle(&mut new);
    plain::leave_out_hidden(&mut new);
    effects::compute(&mut new);
    if guards::add(&mut new, &first) {
        effects::compute(&mut new);
    }
    Ok(new)
}

/// Gives contexts the values of the app where nothing else provides them. A test doesn't have those: there, a context has the value that it is
/// declared with.
fn contexts_of_app(program: &mut Program) {
    let Some(app) = &mut program.app else { return };
    for (context, value) in std::mem::take(&mut app.contexts) {
        let declared = std::mem::replace(&mut program.contexts[context].default, value);
        if matches!(
            declared.expr.kind,
            ExprKind::Convert(crate::Conversion::FromNever, _)
        ) {
            // It has none, and a test says itself what it is.
            continue;
        }
        for test in &mut program.tests {
            if test.contexts.iter().all(|(given, _)| *given != context) {
                test.contexts.push((context, declared.clone()));
            }
        }
    }
}

/// What type parameters stand for in the copy being made.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Args {
    /// Types in the new program, by [`crate::Ty::Param`] number.
    params: Vec<TyId>,
    /// For default functions of traits.
    self_ty: Option<TyId>,
}

/// A copy whose id is given out and that still has to be made.
enum Work {
    Struct(StructId, StructId, Args),
    Enum(EnumId, EnumId, Args),
    Refined(RefinedId, RefinedId),
    Opaque(OpaqueId, OpaqueId),
    Global(GlobalId, GlobalId),
    Func(FuncId, FuncId, Args),
    Comp(CompId, CompId, Args),
    Service(ServiceId, ServiceId),
    Context(ContextId, ContextId),
    Kernel(KernelId, KernelId, FuncId),
}

struct Mono<'a> {
    options: &'a MonoOptions,
    /// The program being read. Bodies of functions that aren't generic are moved out of it.
    old: Program,
    new: Program,
    todo: Vec<Work>,
    /// The type parameters of what is being copied.
    names: Vec<Symbol>,
    error: Option<Box<Diagnostic>>,

    structs: HashMap<(StructId, Vec<TyId>), StructId>,
    enums: HashMap<(EnumId, Vec<TyId>), EnumId>,
    funcs: HashMap<(FuncId, Args), FuncId>,
    comps: HashMap<(CompId, Vec<TyId>), CompId>,
    refined: HashMap<RefinedId, RefinedId>,
    opaques: HashMap<OpaqueId, OpaqueId>,
    /// Opaque types whose arguments come from generic code, by their new names.
    named_opaques: HashMap<Symbol, OpaqueId>,
    globals: HashMap<GlobalId, GlobalId>,
    services: HashMap<ServiceId, ServiceId>,
    /// Which instances of generic functions of services are needed, and who has them.
    generic: service::Generic,
    contexts: HashMap<ContextId, ContextId>,
    externs: HashMap<ExternId, ExternId>,
    kernels: HashMap<KernelId, KernelId>,
    /// For components that a test renders with type arguments found from the properties, the instance made last.
    rendered: HashMap<CompId, CompId>,

    /// Where the new structs, enums, … come from.
    origins: Origins,
    /// New ids of types without type parameters.
    closed: Vec<Option<TyId>>,
    /// Functions made for `Comparable`, `Describable` and `Binary`, by their places in the trait and the type.
    made: HashMap<(crate::TraitId, u32, TyId), FuncId>,
    /// Implementations by trait.
    impls: Vec<Vec<usize>>,
    /// Functions of traits that change their `self`, with the trait and their number in it.
    changing: HashMap<FuncId, (crate::TraitId, u32)>,
    /// Implementations found so far, by trait, its type arguments and the implementing type.
    found: HashMap<(crate::TraitId, Vec<TyId>, TyId), traits::Found>,
    /// Text is decoded into values of some type, which needs the defaults of fields.
    decodes: bool,
    /// Structs whose fields' defaults are only needed when something is decoded.
    defaults: Vec<(StructId, StructId, Args)>,
    /// The same for enums and the parts of their cases.
    part_defaults: Vec<(EnumId, EnumId, Args)>,
    /// Which member functions a component had, for [`Component::funcs`].
    members: Vec<(CompId, Args, Members)>,
}

/// Member functions by name, as in [`Component::funcs`].
type Members = Vec<(Symbol, FuncId)>;

/// Where types of the new program come from, with their type arguments, and how large they are.
#[derive(Default)]
struct Origins {
    structs: IndexVec<StructId, (StructId, Vec<TyId>, types::Extent)>,
    enums: IndexVec<EnumId, (EnumId, Vec<TyId>, types::Extent)>,
    refined: IndexVec<RefinedId, RefinedId>,
    opaques: IndexVec<OpaqueId, OpaqueId>,
}

impl<'a> Mono<'a> {
    fn new(old: Program, options: &'a MonoOptions) -> Self {
        let mut impls = vec![Vec::new(); old.traits.len()];
        for (i, implementation) in old.impls.iter().enumerate() {
            impls[implementation.of.index()].push(i);
        }
        let mut changing = HashMap::new();
        for (of, declared) in old.traits.iter_enumerated() {
            for (method, func) in declared.methods.iter().enumerate() {
                if old.funcs[*func].inout_self {
                    changing.insert(*func, (of, method as u32));
                }
            }
        }
        Self {
            options,
            closed: vec![None; old.types.len()],
            old,
            new: Program::default(),
            todo: Vec::new(),
            names: Vec::new(),
            error: None,
            structs: HashMap::new(),
            enums: HashMap::new(),
            funcs: HashMap::new(),
            comps: HashMap::new(),
            refined: HashMap::new(),
            opaques: HashMap::new(),
            named_opaques: HashMap::new(),
            globals: HashMap::new(),
            services: HashMap::new(),
            generic: service::Generic::default(),
            contexts: HashMap::new(),
            externs: HashMap::new(),
            kernels: HashMap::new(),
            rendered: HashMap::new(),
            origins: Origins::default(),
            made: HashMap::new(),
            impls,
            changing,
            found: HashMap::new(),
            decodes: false,
            defaults: Vec::new(),
            part_defaults: Vec::new(),
            members: Vec::new(),
        }
    }

    /// Runs `f` with a rewriter for code with these type arguments.
    fn rewrite<R>(&mut self, args: &Args, f: impl FnOnce(&mut Rewrite<'_, 'a>) -> R) -> R {
        f(&mut Rewrite::new(self, args))
    }

    fn fail(&mut self, error: Diagnostic) {
        // Later errors come from guesses made after the first one.
        self.error.get_or_insert_with(|| Box::new(error));
    }

    // Roots

    fn roots(&mut self) {
        let none = Args::default();
        // Every theme can be chosen while running, and tokens are looked up by name.
        let mut tokens = std::mem::take(&mut self.old.tokens);
        let mut themes = std::mem::take(&mut self.old.themes);
        self.rewrite(&none, |r| {
            for t in tokens.iter_mut() {
                r.token(t);
            }
            for value in themes.iter_mut().flat_map(|t| t.values.iter_mut()) {
                r.at = value.span;
                write::VisitorMut::expr(r, value);
            }
        });
        (self.new.tokens, self.new.themes) = (tokens, themes);
        self.new.usual = self.old.usual;
        self.new.hidden_themes = self.old.hidden_themes.clone();

        for (name, id) in self.old.lang.structs.clone() {
            if self.old.structs[id].generics.is_empty() && name != Lang::MARKDOWN_STYLE {
                self.struct_id(id, Vec::new(), Span::default());
            }
        }
        for (_, id) in self.old.lang.enums.clone() {
            if self.old.enums[id].generics.is_empty() {
                self.enum_id(id, Vec::new(), Span::default());
            }
        }

        let app = self.old.app.take();
        let called_app = |c: &Component| app.is_none() && c.name == "App";
        for id in self.old.comps.indices() {
            let c = &self.old.comps[id];
            let kept = (self.options.exported && c.exported)
                || self.options.roots.contains(&c.path)
                || called_app(c);
            let wanted = kept || self.options.keep_all;
            if wanted && c.generics.is_empty() {
                let new = self.comp_id(id, Vec::new(), Span::default());
                self.new.comps[new].exported = kept;
            }
        }
        if let Some(mut app) = app {
            self.rewrite(&none, |r| r.app(&mut app));
            self.new.app = Some(app);
        }
        if self.options.tests && !self.old.tests.is_empty() {
            // Whoever runs tests puts them in the place of `clock` and `random`, whether the program names them or not.
            for id in self.old.comps.indices() {
                if self.old.comps[id].is_stand_in() {
                    self.comp_id(id, Vec::new(), Span::default());
                }
            }
            for mut test in std::mem::take(&mut self.old.tests) {
                test.func = self.func_id(test.func, &none, test.span);
                self.rewrite(&none, |r| r.test(&mut test));
                self.new.tests.push(test);
            }
        }
        if self.options.explores {
            for mut x in std::mem::take(&mut self.old.explores) {
                self.rewrite(&none, |r| r.explore(&mut x));
                self.new.explores.push(x);
            }
        }
        if self.options.keep_all {
            self.all();
        }
    }

    fn all(&mut self) {
        let at = Span::default();
        for id in self.old.structs.indices() {
            if self.old.structs[id].generics.is_empty() {
                self.struct_id(id, Vec::new(), at);
            }
        }
        for id in self.old.enums.indices() {
            if self.old.enums[id].generics.is_empty() {
                self.enum_id(id, Vec::new(), at);
            }
        }
        for id in self.old.refined.indices() {
            self.refined_id(id);
        }
        for id in self.old.opaques.indices() {
            self.opaque_id(id);
        }
        for id in self.old.globals.indices() {
            self.global_id(id);
        }
        for id in self.old.services.indices() {
            self.service_id(id);
        }
        for id in self.old.contexts.indices() {
            self.context_id(id);
        }
        let of_traits: BitSet = (self.old.traits.iter())
            .flat_map(|t| t.methods.iter().map(|f| f.index()))
            .collect();
        for id in self.old.funcs.indices() {
            let f = &self.old.funcs[id];
            let generic = !f.generics.is_empty()
                || f.owner
                    .is_some_and(|(comp, _)| !self.old.comps[comp].generics.is_empty());
            if !generic && !of_traits.contains(id.index()) {
                self.func_id(id, &Args::default(), at);
            }
        }
    }

    // Ids, giving out new ones when needed

    fn func_id(&mut self, id: FuncId, args: &Args, at: Span) -> FuncId {
        if let Some(new) = self.funcs.get(&(id, args.clone())) {
            return *new;
        }
        let old = &self.old.funcs[id];
        let name = old.name;
        let new = self.new.funcs.push(Func {
            name: self.specialized(name, &args.params),
            span: old.span,
            owner: None,
            generics: Vec::new(),
            locals: IndexVec::new(),
            captures: old.captures,
            params: old.params,
            defaults: Vec::new(),
            inout_self: old.inout_self,
            ret: crate::TypeTable::ERROR,
            is_async: old.is_async,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: old.is_pure,
        });
        self.funcs.insert((id, args.clone()), new);
        if self.reasonable(name, &args.params, at) {
            self.todo.push(Work::Func(id, new, args.clone()));
        }
        new
    }

    fn comp_id(&mut self, id: CompId, params: Vec<TyId>, at: Span) -> CompId {
        if let Some(new) = self.comps.get(&(id, params.clone())) {
            return *new;
        }
        let old = &self.old.comps[id];
        let (name, path) = (old.name, old.path);
        let placeholder = Component {
            name: self.specialized(name, &params),
            path: self.specialized(path, &params),
            exported: false,
            // Cells are looked up while copies are being made, so they are never taken out of the old program.
            ..empty_component(old)
        };
        let new = self.new.comps.push(placeholder);
        self.comps.insert((id, params.clone()), new);
        if self.reasonable(name, &params, at) {
            let args = Args {
                params,
                self_ty: None,
            };
            self.todo.push(Work::Comp(id, new, args));
        }
        new
    }

    fn struct_id(&mut self, id: StructId, params: Vec<TyId>, at: Span) -> StructId {
        if let Some(new) = self.structs.get(&(id, params.clone())) {
            return *new;
        }
        let old = &self.old.structs[id];
        let (name, span) = (old.name, old.span);
        let new = self.new.structs.push(Struct {
            name: self.specialized(name, &params),
            generics: Vec::new(),
            fields: Vec::new(),
            span,
        });
        let extent = self.extent_of_all(&params);
        self.origins.structs.push((id, params.clone(), extent));
        self.structs.insert((id, params.clone()), new);
        if self.reasonable(name, &params, at) {
            let args = Args {
                params,
                self_ty: None,
            };
            self.todo.push(Work::Struct(id, new, args));
        }
        new
    }

    fn enum_id(&mut self, id: EnumId, params: Vec<TyId>, at: Span) -> EnumId {
        if let Some(new) = self.enums.get(&(id, params.clone())) {
            return *new;
        }
        let old = &self.old.enums[id];
        let (name, span) = (old.name, old.span);
        let new = self.new.enums.push(Enum {
            name: self.specialized(name, &params),
            generics: Vec::new(),
            cases: Vec::new(),
            numbers: old.numbers.clone(),
            foreign: old.foreign.clone(),
            span,
        });
        let extent = self.extent_of_all(&params);
        self.origins.enums.push((id, params.clone(), extent));
        self.enums.insert((id, params.clone()), new);
        if self.reasonable(name, &params, at) {
            let args = Args {
                params,
                self_ty: None,
            };
            self.todo.push(Work::Enum(id, new, args));
        }
        new
    }

    fn refined_id(&mut self, id: RefinedId) -> RefinedId {
        if let Some(new) = self.refined.get(&id) {
            return *new;
        }
        let old = &self.old.refined[id];
        // The base is needed as soon as the type is mentioned, to look up implementations.
        let (base, name, span, condition) = (old.base, old.name, old.span, old.condition);
        let count = old.count;
        let base = self.ty(base, &Args::default(), span);
        let new = self.new.refined.push(Refined {
            name,
            base,
            condition,
            span,
            count,
        });
        self.origins.refined.push(id);
        self.refined.insert(id, new);
        self.todo.push(Work::Refined(id, new));
        new
    }

    fn opaque_id(&mut self, id: OpaqueId) -> OpaqueId {
        if let Some(new) = self.opaques.get(&id) {
            return *new;
        }
        let new = self.new.opaques.push(self.old.opaques[id].clone());
        self.origins.opaques.push(id);
        self.opaques.insert(id, new);
        self.todo.push(Work::Opaque(id, new));
        new
    }

    /// The opaque type with a name, or a copy of `like` that gets it.
    fn opaque_named(&mut self, like: OpaqueId, name: Symbol) -> OpaqueId {
        if let Some(new) = self.named_opaques.get(&name) {
            return *new;
        }
        let same = self
            .old
            .opaques
            .iter_enumerated()
            .find(|(_, o)| o.name == name)
            .map(|(id, _)| id);
        let new = match same {
            Some(same) => self.opaque_id(same),
            None => {
                let new = self.new.opaques.push(Opaque {
                    name,
                    ..self.old.opaques[like].clone()
                });
                self.origins.opaques.push(like);
                self.todo.push(Work::Opaque(like, new));
                new
            }
        };
        self.named_opaques.insert(name, new);
        new
    }

    fn global_id(&mut self, id: GlobalId) -> GlobalId {
        if let Some(new) = self.globals.get(&id) {
            return *new;
        }
        let old = &self.old.globals[id];
        let placeholder = Global {
            name: old.name,
            ty: crate::TypeTable::ERROR,
            value: Code::constant(crate::Expr::new(
                crate::ExprKind::Error,
                crate::TypeTable::ERROR,
                old.span,
            )),
            span: old.span,
        };
        let new = self.new.globals.push(placeholder);
        self.globals.insert(id, new);
        self.todo.push(Work::Global(id, new));
        new
    }

    fn service_id(&mut self, id: ServiceId) -> ServiceId {
        if let Some(new) = self.services.get(&id) {
            return *new;
        }
        let old = &self.old.services[id];
        let new = self.new.services.push(Service {
            name: old.name,
            span: old.span,
            is_library: old.is_library,
            methods: Vec::new(),
            cells: Vec::new(),
            default: None,
        });
        self.services.insert(id, new);
        self.todo.push(Work::Service(id, new));
        new
    }

    fn context_id(&mut self, id: ContextId) -> ContextId {
        if let Some(new) = self.contexts.get(&id) {
            return *new;
        }
        let new = self.new.contexts.push(self.old.contexts[id].clone());
        self.contexts.insert(id, new);
        self.todo.push(Work::Context(id, new));
        new
    }

    /// The new place of a foreign function, whose only user is `func`.
    fn extern_func(&mut self, id: ExternId, index: u32, func: FuncId) -> (ExternId, u32) {
        let old = &self.old.externs[id];
        let library = *self.externs.entry(id).or_insert_with(|| {
            self.new.externs.push(Extern {
                lang: old.lang,
                source: old.source.clone(),
                options: old.options.clone(),
                funcs: Vec::new(),
                span: old.span,
            })
        });
        let funcs = &mut self.new.externs[library].funcs;
        funcs.push(ExternFunc {
            func,
            ..old.funcs[index as usize].clone()
        });
        (library, funcs.len() as u32 - 1)
    }

    fn kernel_id(&mut self, id: KernelId, func: FuncId) -> KernelId {
        if let Some(new) = self.kernels.get(&id) {
            return *new;
        }
        let old = &self.old.kernels[id];
        let new = self.new.kernels.push(Kernel {
            func,
            reference: old.reference,
            impls: Vec::new(),
            card: old.card,
            verify: old.verify,
            keep: None,
        });
        self.kernels.insert(id, new);
        self.todo.push(Work::Kernel(id, new, func));
        new
    }

    // Copies

    /// Makes every copy that is still missing. The newest one is made first, so that something that needs itself with ever larger types is
    /// found quickly instead of filling the memory with all its variants.
    fn work(&mut self) {
        while self.error.is_none() {
            if let Some(work) = self.todo.pop() {
                self.copy(work);
            } else if self.give_instances() {
                // They are copied next.
            } else if (self.decodes || self.options.keep_all || self.options.defaults)
                && !(self.defaults.is_empty() && self.part_defaults.is_empty())
            {
                for (old, new, args) in std::mem::take(&mut self.defaults) {
                    self.field_defaults(old, new, &args);
                }
                for (old, new, args) in std::mem::take(&mut self.part_defaults) {
                    self.case_defaults(old, new, &args);
                }
            } else {
                break;
            }
        }
    }

    fn copy(&mut self, work: Work) {
        let generics: &[GenericParam] = match &work {
            Work::Struct(old, ..) => &self.old.structs[*old].generics,
            Work::Enum(old, ..) => &self.old.enums[*old].generics,
            Work::Func(old, ..) => &self.old.funcs[*old].generics,
            Work::Comp(old, ..) => &self.old.comps[*old].generics,
            _ => &[],
        };
        self.names = generics.iter().map(|g| g.name).collect();
        match work {
            Work::Struct(old, new, args) => {
                let decl = &self.old.structs[old];
                let span = decl.span;
                let mut fields = decl.fields.clone();
                for field in &mut fields {
                    field.ty = self.ty(field.ty, &args, span);
                    let default = field.default.take();
                    // The second time, the optimizer may have found out that it is `none`. How it was written still counts.
                    field.has_other_default |=
                        default.is_some_and(|code| !matches!(code.expr.kind, ExprKind::None));
                }
                self.new.structs[new].fields = fields;
                self.defaults.push((old, new, args));
            }
            Work::Enum(old, new, args) => {
                let decl = &self.old.enums[old];
                let span = decl.span;
                let mut cases = decl.cases.clone();
                let mut has_defaults = false;
                for case in &mut cases {
                    for (_, ty) in &mut case.payload {
                        *ty = self.ty(*ty, &args, span);
                    }
                    has_defaults |= !case.defaults.is_empty();
                    case.defaults.clear();
                }
                self.new.enums[new].cases = cases;
                if has_defaults {
                    self.part_defaults.push((old, new, args));
                }
            }
            Work::Refined(old, new) => {
                let decl = &self.old.refined[old];
                let (condition, span) = (decl.condition, decl.span);
                self.new.refined[new].condition = self.func_id(condition, &Args::default(), span);
            }
            Work::Opaque(old, new) => {
                let Opaque { close, cancel, .. } = self.old.opaques[old];
                let [close, cancel] = [close, cancel]
                    .map(|func| func.map(|f| self.func_id(f, &Args::default(), Span::default())));
                self.new.opaques[new].close = close;
                self.new.opaques[new].cancel = cancel;
            }
            Work::Global(old, new) => {
                let mut global = self.old.globals[old].clone();
                global.ty = self.ty(global.ty, &Args::default(), global.span);
                self.rewrite(&Args::default(), |r| r.code(&mut global.value));
                self.new.globals[new] = global;
            }
            Work::Func(old, new, args) => self.copy_func(old, new, &args),
            Work::Comp(old, new, args) => self.copy_comp(old, new, &args),
            Work::Service(old, new) => {
                let mut service = self.old.services[old].clone();
                self.offer_in_service(old, new, &mut service);
                self.rewrite(&Args::default(), |r| r.service(&mut service));
                self.new.services[new] = service;
            }
            Work::Context(old, new) => {
                let mut context = self.old.contexts[old].clone();
                context.ty = self.ty(context.ty, &Args::default(), context.span);
                self.rewrite(&Args::default(), |r| r.code(&mut context.default));
                self.new.contexts[new] = context;
            }
            Work::Kernel(old, new, func) => {
                let kernel = self.old.kernels[old].clone();
                let span = self.new.funcs[func].span;
                let none = Args::default();
                let reference = self.func_id(kernel.reference, &none, span);
                let impls = kernel
                    .impls
                    .into_iter()
                    .map(|(target, f)| (target, self.func_id(f, &none, span)))
                    .collect();
                let keep = kernel.keep.map(|f| self.func_id(f, &none, span));
                let new = &mut self.new.kernels[new];
                (new.reference, new.impls, new.keep) = (reference, impls, keep);
            }
        }
    }

    fn copy_func(&mut self, old: FuncId, new: FuncId, args: &Args) {
        let source = &mut self.old.funcs[old];
        // The only copy can have the body itself.
        let body = if source.generics.is_empty() && args.self_ty.is_none() {
            std::mem::replace(&mut source.body, FuncBody::None)
        } else {
            source.body.clone()
        };
        let mut f = Func {
            name: self.new.funcs[new].name,
            span: source.span,
            owner: source.owner,
            generics: Vec::new(),
            locals: source.locals.clone(),
            captures: source.captures,
            params: source.params,
            defaults: if self.options.keep_all {
                source.defaults.clone()
            } else {
                Vec::new()
            },
            inout_self: source.inout_self,
            ret: source.ret,
            is_async: source.is_async,
            body,
            needs: source.needs.clone(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: source.is_pure,
        };
        if let FuncBody::Intrinsic(name) = &f.body {
            self.decodes |= name.as_str().ends_with("decode");
            if name == shape::SHAPE_OF {
                f.body = self.shape_of(args, f.span);
            } else if name == json::FIELD_NAMES {
                f.body = self.field_names(args, f.span);
            }
        }
        self.rewrite(args, |r| {
            r.func = Some(new);
            r.whole_func(&mut f);
        });
        self.new.funcs[new] = f;
    }

    /// The names of the fields of the only type argument, as a text.
    fn field_names(&self, args: &Args, span: Span) -> FuncBody {
        // As in `shape_of`: the old program has the fields already.
        let mut ty = args.params.first().map(|ty| self.new.types.get(*ty));
        while let Some(Ty::Refined(id)) = ty {
            ty = Some(self.new.types.get(self.new.refined[*id].base));
        }
        let names = match ty {
            Some(Ty::Struct(id, _)) => {
                let (id, args, _) = &self.origins.structs[*id];
                let old = Ty::Struct(*id, args.clone());
                JsonForms::of(&self.old).field_names(&self.old, &old)
            }
            _ => String::new(),
        };
        let text = ExprKind::Const(Const::Str(Symbol::new(&names)));
        FuncBody::Expr(Expr::new(text, TypeTable::STR, span))
    }

    /// The shape of the only type argument, as a text.
    fn shape_of(&mut self, args: &Args, span: Span) -> FuncBody {
        let ty = args.params.first().map(|ty| self.new.types.get(*ty));
        // The shape is made from the old program, whose types have their fields already.
        let old = match ty {
            Some(Ty::Struct(id, _)) => {
                let (id, args, _) = &self.origins.structs[*id];
                Ty::Struct(*id, args.clone())
            }
            Some(Ty::Enum(id, _)) => {
                let (id, args, _) = &self.origins.enums[*id];
                Ty::Enum(*id, args.clone())
            }
            _ => Ty::Error,
        };
        let text = shape::shape_of(&self.old, &old).unwrap_or_else(|unfit| {
            let what = unfit.part.map_or("the type".to_owned(), |(of, part)| {
                format!("`{part}` of `{of}`")
            });
            let message = format!(
                "this can't be read from a command line: {what} {}",
                unfit.why
            );
            self.fail(Diagnostic::error("cli.options", span, message));
            String::new()
        });
        let text = ExprKind::Const(Const::Str(Symbol::new(&text)));
        FuncBody::Expr(Expr::new(text, TypeTable::STR, span))
    }

    fn copy_comp(&mut self, old: CompId, new: CompId, args: &Args) {
        let source = &mut self.old.comps[old];
        let blocks = if source.generics.is_empty() {
            std::mem::take(&mut source.blocks)
        } else {
            source.blocks.clone()
        };
        let mut c = Component {
            name: self.new.comps[new].name,
            path: self.new.comps[new].path,
            kind: source.kind.clone(),
            shows: source.shows,
            pixel: source.pixel,
            exported: self.new.comps[new].exported,
            generics: Vec::new(),
            cells: source.cells.clone(),
            props: source.props.clone(),
            events: source.events.clone(),
            consumes: source.consumes.clone(),
            // Listing a function is no use of it; ones that are used otherwise are added at the end.
            funcs: Vec::new(),
            watches: source.watches.clone(),
            mounts: source.mounts.clone(),
            page: source.page.clone(),
            blocks,
            implements: source.implements.clone(),
            specs: if self.options.specs || self.options.keep_all {
                source.specs.clone()
            } else {
                Vec::new()
            },
            uses_size: source.uses_size,
            kept: source.kept.clone(),
            span: source.span,
        };
        let members = source.funcs.clone();
        if let Some(implements) = &mut c.implements {
            self.offer_in_comp(implements, new, args);
        }
        self.rewrite(args, |r| write::VisitorMut::component(r, &mut c));
        self.new.comps[new] = c;
        self.members.push((new, args.clone(), members));
    }

    fn field_defaults(&mut self, old: StructId, new: StructId, args: &Args) {
        self.names = self.old.structs[old]
            .generics
            .iter()
            .map(|g| g.name)
            .collect();
        for i in 0..self.old.structs[old].fields.len() {
            if let Some(mut default) = self.old.structs[old].fields[i].default.clone() {
                self.rewrite(args, |r| r.code(&mut default));
                self.new.structs[new].fields[i].default = Some(default);
            }
        }
    }

    fn case_defaults(&mut self, old: EnumId, new: EnumId, args: &Args) {
        self.names = (self.old.enums[old].generics.iter())
            .map(|g| g.name)
            .collect();
        for i in 0..self.old.enums[old].cases.len() {
            let mut defaults = self.old.enums[old].cases[i].defaults.clone();
            for default in defaults.iter_mut().flatten() {
                self.rewrite(args, |r| r.code(default));
            }
            self.new.enums[new].cases[i].defaults = defaults;
        }
    }

    fn finish(mut self) -> Program {
        for (comp, args, members) in std::mem::take(&mut self.members) {
            for (name, func) in members {
                // A generic member function has no single instance to list.
                if let Some(new) = self.funcs.get(&(func, args.clone())) {
                    self.new.comps[comp].funcs.push((name, *new));
                }
            }
        }
        let mut lang = Lang::default();
        for (name, old) in &self.old.lang.structs {
            for (new, (origin, ..)) in self.origins.structs.iter_enumerated() {
                if origin == old {
                    lang.structs.push((*name, new));
                }
            }
        }
        for (name, old) in &self.old.lang.enums {
            for (new, (origin, ..)) in self.origins.enums.iter_enumerated() {
                if origin == old {
                    lang.enums.push((*name, new));
                }
            }
        }
        self.new.lang = lang;
        self.new.languages = self.old.languages;
        self.new
    }
}

/// A component with the name and place of another and nothing in it.
pub(crate) fn empty_component(of: &Component) -> Component {
    Component {
        name: of.name,
        path: of.path,
        kind: CompKind::View,
        shows: of.shows,
        pixel: None,
        exported: false,
        generics: Vec::new(),
        cells: IndexVec::new(),
        props: Vec::new(),
        events: Vec::new(),
        consumes: Vec::new(),
        funcs: Vec::new(),
        watches: Vec::new(),
        mounts: Vec::new(),
        page: Vec::new(),
        blocks: IndexVec::new(),
        implements: None,
        specs: Vec::new(),
        uses_size: of.uses_size,
        kept: BitSet::new(),
        span: of.span,
    }
}
