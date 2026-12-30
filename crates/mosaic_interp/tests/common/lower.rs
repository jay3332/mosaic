//! Declarations: what is there and of which type, then what functions do.

use std::collections::HashMap;

use mosaic_abi::Role;
use mosaic_base::{BitSet, FileId, IndexVec, Symbol};
use mosaic_ir::builder::{Builder, make, steps};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::{
    BlockId, Case, CellId, CellKind, Code, CompId, CompKind, Component, ContextId, Dim, Event,
    ExprKind, Field, Func, FuncBody, FuncId, Handler, HandlerEvent, Implements, Local, LocalId,
    Program, Prop, Service, ServiceId, Ty, TyId, TypeTable as T, Watch,
};
use mosaic_syntax::ast::{self, ItemKind, MemberKind, TypeKind};

use super::program::BuiltIn;

/// A component, service implementation or gesture.
#[derive(Default)]
pub struct Comp {
    pub cells: HashMap<Symbol, CellId>,
    pub props: Vec<(Symbol, CellId)>,
    pub funcs: HashMap<Symbol, FuncId>,
    pub consumes: Vec<Symbol>,
    pub phases: Vec<Symbol>,
}

/// What code can see where it stands.
#[derive(Clone)]
pub struct Env {
    pub comp: Option<CompId>,
    pub block: BlockId,
    /// Cells of the blocks around.
    pub names: Vec<(Symbol, CellId)>,
    pub locals: IndexVec<LocalId, Local>,
    pub visible: Vec<(Symbol, LocalId)>,
    pub ret: TyId,
}

impl Env {
    pub fn new(comp: Option<CompId>, ret: TyId) -> Self {
        Self {
            comp,
            block: BlockId(0),
            names: Vec::new(),
            locals: IndexVec::new(),
            visible: Vec::new(),
            ret,
        }
    }

    pub fn local(&mut self, name: Symbol, ty: TyId, mutable: bool) -> LocalId {
        let id = self.locals.push(Local {
            name,
            ty,
            mutable,
            span: Default::default(),
        });
        self.visible.push((name, id));
        id
    }
}

pub struct Lower {
    pub b: Builder,
    pub types: HashMap<Symbol, TyId>,
    pub funcs: HashMap<Symbol, FuncId>,
    pub comps: HashMap<Symbol, CompId>,
    pub infos: IndexVec<CompId, Comp>,
    pub services: HashMap<Symbol, ServiceId>,
    pub contexts: HashMap<Symbol, ContextId>,
    /// Defaults of the fields of structs.
    pub defaults: HashMap<(Symbol, usize), ast::Expr>,
    /// Constants in the braces of structs.
    pub consts: HashMap<(Symbol, Symbol), ast::Expr>,
    /// Functions of the library for values of a type.
    pub built_ins: HashMap<(Symbol, Symbol), BuiltIn>,
    /// Functions of the library, and types made on demand, by a name of their own.
    pub made: HashMap<String, u32>,
}

type Members<'a> = (CompId, &'a [ast::Member], &'a [ast::Phase]);

/// Makes the program that a source describes.
pub fn lower(source: &str) -> Program {
    let parse = |text: &str| {
        let parsed = mosaic_syntax::parse(FileId::default(), text);
        assert!(parsed.is_ok(), "{:?}", parsed.diagnostics);
        parsed.module
    };
    let mut lower = Lower {
        b: Builder::new(),
        types: HashMap::new(),
        funcs: HashMap::new(),
        comps: HashMap::new(),
        infos: IndexVec::new(),
        services: HashMap::new(),
        contexts: HashMap::new(),
        defaults: HashMap::new(),
        consts: HashMap::new(),
        built_ins: HashMap::new(),
        made: HashMap::new(),
    };
    lower.common_types();
    let mut library = parse(super::PRELUDE);
    for text in super::LIBRARY {
        let known: Vec<Symbol> = library
            .items
            .iter()
            .map(|item| name_of(&item.kind))
            .collect();
        let module = parse(text);
        lower.learn(&module);
        library
            .items
            .extend(module.items.into_iter().filter(|item| {
                let name = name_of(&item.kind);
                let is_plain = match &item.kind {
                    ItemKind::Struct(s) => s.generics.is_empty(),
                    ItemKind::Enum(e) => e.generics.is_empty(),
                    _ => false,
                };
                is_plain
                    && !known.contains(&name)
                    && ![
                        "Role",
                        "Body",
                        "Request",
                        "Response",
                        "Sent",
                        "Received",
                        "HttpError",
                        "FileError",
                        "ServerEvent",
                        "Transfer",
                        "Lines",
                        "Events",
                    ]
                    .contains(&name.as_str())
            }));
    }
    lower.module(&library);
    lower.module(&parse(source));
    let mut program = lower.b.finish();
    // It doesn't go through `mono`.
    mosaic_ir::text::record(&mut program);
    let errors = validate(&program, Stage::Mono);
    let shown = std::env::var("SHOW").map_or_else(
        |_| "SHOW=1 shows the program".to_owned(),
        |_| mosaic_ir::print::program(&program),
    );
    assert!(errors.is_empty(), "{errors:#?}\n{shown}");
    program
}

fn name_of(kind: &ItemKind) -> Symbol {
    match kind {
        ItemKind::Struct(s) => s.name.name,
        ItemKind::Enum(e) => e.name.name,
        _ => Symbol::from(""),
    }
}

impl Lower {
    fn common_types(&mut self) {
        let named = [
            ("float", Ty::Float),
            ("string", Ty::Str),
            ("Words", Ty::Str),
            ("char", Ty::Char),
            ("bool", Ty::Bool),
            ("void", Ty::Void),
            ("never", Ty::Never),
            ("Color", Ty::Color),
            ("View", Ty::View),
            ("px", Ty::Dim(Dim::Px)),
            ("deg", Ty::Dim(Dim::Deg)),
            ("Duration", Ty::Dim(Dim::Duration)),
            ("Ratio", Ty::Dim(Dim::Ratio)),
            ("fr", Ty::Dim(Dim::Fr)),
            ("ByteSize", Ty::Dim(Dim::Bytes)),
        ];
        use mosaic_ir::IntTy::{I8, I16, I32, I64, U8, U16, U32, U64};
        let integers = [I8, I16, I32, I64, U8, U16, U32, U64].map(|ty| (ty.name(), Ty::Int(ty)));
        for (name, ty) in named.into_iter().chain(integers) {
            let ty = self.b.ty(ty);
            self.types.insert(name.into(), ty);
        }
        let byte = self.b.ty(Ty::Int(mosaic_ir::IntTy::U8));
        let bytes = self.b.list(byte);
        self.types.insert("Bytes".into(), bytes);
        for name in ["image", "Theme", "Found", "Canvas", "Child", "Layer"] {
            let id = self.b.program.opaques.push(mosaic_ir::Opaque {
                name: name.into(),
                foreign: None,
                close: None,
                cancel: None,
            });
            let ty = self.b.ty(Ty::Opaque(id));
            self.types.insert(name.into(), ty);
        }
        let child = self.named("Child");
        let children = self.b.list(child);
        self.types.insert("Children".into(), children);
        let roles: Vec<(&str, &[TyId])> = Role::ALL
            .iter()
            .map(|role| (role.name(), &[][..]))
            .collect();
        let role = self.b.enumeration("Role", &[], &roles);
        let role = self.b.enum_ty(role);
        self.types.insert("Role".into(), role);
    }

    pub fn named(&self, name: &str) -> TyId {
        self.types[&Symbol::from(name)]
    }

    pub fn ty(&mut self, ty: &ast::Type) -> TyId {
        let made = match &ty.kind {
            TypeKind::Named(path, args) => {
                let name = path.parts[0].name;
                let args: Vec<TyId> = args.iter().map(|arg| self.ty(arg)).collect();
                match (name.as_str(), &args[..]) {
                    ("List", [item]) => Ty::List(*item),
                    ("Map", [key, value]) => Ty::Map(*key, *value),
                    ("Set", [item]) => Ty::Set(*item),
                    ("Load", [value, error]) => return self.load(*value, *error),
                    _ => {
                        return *self
                            .types
                            .get(&name)
                            .unwrap_or_else(|| panic!("no type {name}"));
                    }
                }
            }
            TypeKind::Optional(inner) => Ty::Optional(self.ty(inner)),
            TypeKind::Fixed(of) => Ty::List(self.ty(&of.item)),
            TypeKind::Tuple(parts) => Ty::Tuple(parts.iter().map(|part| self.ty(part)).collect()),
            TypeKind::Func {
                is_async,
                params,
                ret,
                ..
            } => Ty::Func {
                is_async: *is_async,
                params: params.iter().map(|param| self.ty(param)).collect(),
                ret: self.ty(ret),
            },
            TypeKind::Given(..) | TypeKind::Asked(..) | TypeKind::Error => panic!("a broken type"),
        };
        self.b.ty(made)
    }

    /// `Load<value, error>`
    pub fn load(&mut self, value: TyId, error: TyId) -> TyId {
        let name = format!("Load {} {}", value.0, error.0);
        if let Some(id) = self.made.get(&name) {
            return TyId(*id);
        }
        let id = self.b.enumeration(
            "Load",
            &[],
            &[("loading", &[]), ("failed", &[error]), ("ready", &[value])],
        );
        let ty = self.b.enum_ty(id);
        self.made.insert(name, ty.0);
        ty
    }

    fn module(&mut self, module: &ast::Module) {
        // Types
        for item in &module.items {
            match &item.kind {
                ItemKind::Struct(s) => {
                    let id = self.b.strukt(s.name.name.as_str(), &[], &[]);
                    let ty = self.b.struct_ty(id);
                    self.types.insert(s.name.name, ty);
                }
                ItemKind::Enum(e) => {
                    let id = self.b.enumeration(e.name.name.as_str(), &[], &[]);
                    let ty = self.b.enum_ty(id);
                    self.types.insert(e.name.name, ty);
                }
                ItemKind::Service(s) if s.implements.is_none() => {
                    let service = Service {
                        name: s.name.name,
                        span: item.span,
                        // Tests write what they need of the library themselves.
                        is_library: true,
                        methods: Vec::new(),
                        cells: Vec::new(),
                        default: None,
                    };
                    self.services
                        .insert(s.name.name, self.b.program.services.next_id());
                    self.b.program.services.push(service);
                }
                _ => {}
            }
        }
        for item in &module.items {
            match &item.kind {
                ItemKind::Struct(s) => {
                    self.fields(s);
                    for member in &s.members {
                        if let ast::TypeMember::Const { decl: c, .. } = member {
                            let name = (s.name.name, c.name.name);
                            self.consts.insert(name, c.value.clone());
                        }
                    }
                }
                ItemKind::Enum(e) => self.cases(e),
                ItemKind::Context(c) => {
                    let ty = self.ty(&c.ty);
                    let default = c.default.as_ref().expect("a value for the context");
                    let default = self.code(&mut Env::new(None, T::VOID), default, Some(ty));
                    let context = mosaic_ir::Context {
                        name: c.name.name,
                        ty,
                        default,
                        // Those of the library, such as `dark`, stand nowhere in the source, and a test declares them here.
                        span: item.span.at_start(),
                    };
                    self.contexts
                        .insert(c.name.name, self.b.program.contexts.next_id());
                    self.b.program.contexts.push(context);
                }
                _ => {}
            }
        }
        // What components have
        let mut all: Vec<Members<'_>> = Vec::new();
        for item in &module.items {
            match &item.kind {
                ItemKind::Component(c) => all.push((self.component(c.name.name), &c.members, &[])),
                ItemKind::Gesture(g) => {
                    let id = self.component(g.name.name);
                    for param in &g.params {
                        self.property(id, param);
                    }
                    all.push((id, &g.members, &g.phases));
                }
                ItemKind::Service(s) if s.implements.is_some() || has_bodies(&s.members) => {
                    let id = self.component(s.name.name);
                    self.b.program.comps[id].kind = CompKind::Service;
                    all.push((id, &s.members, &[]));
                }
                _ => {}
            }
        }
        for (id, members, phases) in &all {
            self.members(*id, members, phases);
        }
        let mut primitives = Vec::new();
        for item in &module.items {
            if let ItemKind::Layout(p) | ItemKind::Draw(p) = &item.kind {
                let id = self.component(p.name.name);
                p.params.iter().for_each(|param| self.property(id, param));
                for f in &p.funcs {
                    let func = self.signature(f, Some(id), p.name.name.as_str());
                    self.infos[id].funcs.insert(f.name.name, func);
                }
                primitives.push((id, p));
            }
            if let ItemKind::Theme(theme) = &item.kind {
                self.theme(theme, item.span);
            }
        }
        for item in &module.items {
            if let ItemKind::Service(s) = &item.kind {
                self.service(s);
            }
        }
        // Functions
        let mut funcs = Vec::new();
        for item in &module.items {
            if let ItemKind::Func(f) = &item.kind {
                let id = self.signature(f, None, "");
                self.funcs.insert(f.name.name, id);
                funcs.push((id, f));
            }
        }
        for (id, members, _) in &all {
            self.cell_types(*id, members);
        }
        for (id, f) in funcs {
            self.body(id, f);
        }
        for item in &module.items {
            if let ItemKind::Struct(s) = &item.kind {
                self.field_defaults(s);
            }
        }
        for (id, primitive) in primitives {
            self.primitive(id, primitive);
        }
        for (id, members, phases) in &all {
            self.fill(*id, members, phases);
        }
        for item in &module.items {
            if let ItemKind::App(app) = &item.kind {
                self.app(app, item.span);
            }
        }
        for item in &module.items {
            if let ItemKind::Test(test) = &item.kind {
                let (services, contexts) = self.given_with(&test.with);
                // What stands in for a service has its name in the test.
                let mut env = Env::new(None, T::VOID);
                for (service, code) in &services {
                    if matches!(self.kind(code.expr.ty), Ty::Service(..)) {
                        env.local(self.b.program.services[*service].name, code.expr.ty, false);
                    }
                }
                let given = env.locals.iter();
                let given: Vec<_> = given.map(|local| (local.name.as_str(), local.ty)).collect();
                let id = self.b.declare("test", &given, T::VOID);
                let body = self.block(&mut env, &test.body, None);
                self.set_body(id, env, body, true);
                let test = mosaic_ir::Test {
                    name: test.name.value.clone(),
                    func: id,
                    services,
                    contexts,
                    span: item.span,
                };
                self.b.program.tests.push(test);
            }
        }
    }

    fn fields(&mut self, s: &ast::Struct) {
        let name = s.name.name;
        let Ty::Struct(id, _) = *self.b.program.types.get(self.types[&name]) else {
            unreachable!()
        };
        for (i, field) in s.fields.iter().enumerate() {
            let ty = self.ty(&field.ty);
            self.b.program.structs[id].fields.push(Field {
                name: field.name.name,
                ty,
                default: None,
                has_other_default: false,
                is_private: field.is_private,
            });
            if let Some(default) = &field.default {
                self.defaults.insert((name, i), default.clone());
            }
        }
    }

    fn field_defaults(&mut self, s: &ast::Struct) {
        let Ty::Struct(id, _) = *self.b.program.types.get(self.types[&s.name.name]) else {
            unreachable!()
        };
        for (i, field) in s.fields.iter().enumerate() {
            if let Some(default) = &field.default {
                let ty = self.b.program.structs[id].fields[i].ty;
                let code = self.code(&mut Env::new(None, T::VOID), default, Some(ty));
                self.b.program.structs[id].fields[i].default = Some(code);
            }
        }
    }

    fn cases(&mut self, e: &ast::Enum) {
        let Ty::Enum(id, _) = *self.b.program.types.get(self.types[&e.name.name]) else {
            unreachable!()
        };
        for case in &e.cases {
            let payload = case
                .payload
                .iter()
                .map(|part| (part.name.map(|name| name.name), self.ty(&part.ty)))
                .collect();
            self.b.program.enums[id].cases.push(Case {
                name: case.name.name,
                payload,
                defaults: Vec::new(),
            });
        }
    }

    pub fn component(&mut self, name: Symbol) -> CompId {
        let id = self.b.component(name.as_str());
        self.comps.insert(name, id);
        assert_eq!(self.infos.push(Comp::default()), id);
        id
    }

    pub fn comp(&mut self, id: CompId) -> &mut Component {
        &mut self.b.program.comps[id]
    }

    fn property(&mut self, id: CompId, param: &ast::Param) {
        let ty = param.ty.as_ref().map(|ty| self.ty(ty)).expect("a type");
        let cell = self
            .b
            .cell(id, param.name.name.as_str(), ty, CellKind::Prop);
        let default = param
            .default
            .as_ref()
            .map(|value| self.code(&mut Env::new(None, T::VOID), value, Some(ty)));
        self.comp(id).props.push(Prop { cell, default });
        self.infos[id].cells.insert(param.name.name, cell);
        self.infos[id].props.push((param.name.name, cell));
    }

    /// Cells in order, though not all types are known. Events and functions with their types.
    fn members(&mut self, id: CompId, members: &[ast::Member], phases: &[ast::Phase]) {
        let name = self.comp(id).name;
        if !phases.is_empty() {
            let start = Code::constant(mosaic_ir::builder::int(0));
            let phase = self.b.cell(id, "phase", T::INT, CellKind::State(start));
            self.comp(id).kind = CompKind::Gesture {
                phase,
                phases: Vec::new(),
            };
            self.infos[id].phases = phases.iter().map(|phase| phase.name.name).collect();
        }
        for member in members {
            match &member.kind {
                MemberKind::Property(param) => self.property(id, param),
                MemberKind::State(decl) | MemberKind::Computed { decl, .. } => {
                    let cell = self
                        .b
                        .cell(id, decl.name.name.as_str(), T::ERROR, CellKind::Prop);
                    self.infos[id].cells.insert(decl.name.name, cell);
                }
                MemberKind::Event {
                    name,
                    optional,
                    params,
                } => {
                    let params = params
                        .iter()
                        .map(|p| (p.name.name, self.ty(p.ty.as_ref().expect("a type"))))
                        .collect();
                    let event = Event {
                        name: name.name,
                        params,
                        optional: *optional,
                        span: member.span,
                    };
                    self.comp(id).events.push(event);
                }
                MemberKind::Consume(names) => {
                    for name in names {
                        self.consume(id, name.name);
                    }
                }
                MemberKind::Func(f) => {
                    let func = self.signature(f, Some(id), name.as_str());
                    self.infos[id].funcs.insert(f.name.name, func);
                    self.comp(id).funcs.push((f.name.name, func));
                }
                _ => {}
            }
        }
    }

    fn consume(&mut self, id: CompId, name: Symbol) {
        if let Some(context) = self.contexts.get(&name) {
            let (context, ty) = (*context, self.b.program.contexts[*context].ty);
            let cell = self
                .b
                .cell(id, name.as_str(), ty, CellKind::Context(context));
            self.infos[id].cells.insert(name, cell);
            return;
        }
        let service = *self
            .services
            .get(&name)
            .unwrap_or_else(|| panic!("no service {name}"));
        self.comp(id).consumes.push(service);
        self.infos[id].consumes.push(name);
    }

    fn signature(&mut self, f: &ast::Func, comp: Option<CompId>, prefix: &str) -> FuncId {
        let params: Vec<(String, TyId)> = f
            .params
            .iter()
            .map(|p| {
                (
                    p.name.name.as_str().to_owned(),
                    self.ty(p.ty.as_ref().expect("a type")),
                )
            })
            .collect();
        let params: Vec<(&str, TyId)> = params
            .iter()
            .map(|(name, ty)| (name.as_str(), *ty))
            .collect();
        let ret = f.ret.as_ref().map_or(T::VOID, |ret| self.ty(ret));
        let name = f.name.name.as_str();
        let full = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{}.{name}", prefix.to_lowercase())
        };
        let id = if f.is_intrinsic {
            self.b.intrinsic(&full, &params, ret)
        } else {
            self.b.declare(&full, &params, ret)
        };
        let func = self.func(id);
        func.is_async = f.is_async;
        func.owner = comp.map(|comp| (comp, BlockId(0)));
        id
    }

    pub fn func(&mut self, id: FuncId) -> &mut Func {
        &mut self.b.program.funcs[id]
    }

    /// The interface of a service, and how an implementation fulfils one.
    fn service(&mut self, s: &ast::Service) {
        let of = s
            .implements
            .as_ref()
            .map_or(s.name.name, |path| path.parts[0].name);
        let id = self.services[&of];
        let comp = self.comps.get(&s.name.name).copied();
        if s.implements.is_none() {
            for member in &s.members {
                if let MemberKind::Func(f) = &member.kind {
                    let mut f = f.clone();
                    f.is_intrinsic = false;
                    let func = self.signature(&f, None, of.as_str());
                    self.b.program.services[id].methods.push(func);
                }
            }
            self.b.program.services[id].default = comp.filter(|_| has_bodies(&s.members));
            for member in &s.members {
                // Only those whose type is written down.
                if let MemberKind::State(decl) | MemberKind::Computed { decl, .. } = &member.kind
                    && let Some(ty) = &decl.ty
                {
                    let ty = self.ty(ty);
                    self.b.program.services[id].cells.push((decl.name.name, ty));
                }
            }
        }
        let Some(comp) = comp else { return };
        let cells = self.b.program.services[id]
            .cells
            .iter()
            .map(|(name, _)| self.infos[comp].cells[name])
            .collect();
        let methods = self.b.program.services[id].methods.clone();
        let methods = methods.into_iter().map(|func| {
            let name = self.func(func).name;
            let short = name.as_str().rsplit('.').next().expect("a name");
            self.infos[comp].funcs[&Symbol::from(short)]
        });
        let methods = methods.collect();
        self.comp(comp).implements = Some(Implements {
            service: id,
            methods,
            cells,
        });
    }

    /// Types of cells: first those that are written down or follow from a value or a call, then of what is computed from them.
    fn cell_types(&mut self, id: CompId, members: &[ast::Member]) {
        for pass in 0..3 {
            for member in members {
                let (decl, kind) = match &member.kind {
                    MemberKind::State(decl) => (decl, 0),
                    MemberKind::Computed {
                        is_async: true,
                        decl,
                    } => (decl, 1),
                    MemberKind::Computed { decl, .. } => (decl, 2),
                    _ => continue,
                };
                if kind != pass {
                    continue;
                }
                let cell = self.infos[id].cells[&decl.name.name];
                // What is loaded can depend on what else is loaded.
                if let (1, ast::ExprKind::Call(call)) = (kind, &decl.value.kind) {
                    let result = match &call.callee.kind {
                        ast::ExprKind::Name(name) => {
                            self.b.program.funcs[self.infos[id].funcs[name]].ret
                        }
                        // From a service
                        _ => {
                            let called =
                                self.expr(&mut Env::new(Some(id), T::VOID), &decl.value, None);
                            let Ty::Task(ret) = self.kind(called.ty) else {
                                panic!("nothing to wait for")
                            };
                            ret
                        }
                    };
                    let ty = self.load(result, T::NEVER);
                    self.comp(id).cells[cell].ty = ty;
                    continue;
                }
                let want = decl.ty.as_ref().map(|ty| self.ty(ty));
                let mut env = Env::new(Some(id), T::VOID);
                let some = want.or_else(|| super::expr::wants_some(&decl.value));
                let code = self.code(&mut env, &decl.value, some);
                let ty = match self.kind(code.expr.ty) {
                    // The function of a service.
                    Ty::Task(result) if kind == 1 => self.load(result, T::NEVER),
                    _ => want.unwrap_or(code.expr.ty),
                };
                self.comp(id).cells[cell].ty = ty;
            }
        }
    }

    /// Values of cells, bodies of functions, and views.
    fn fill(&mut self, id: CompId, members: &[ast::Member], phases: &[ast::Phase]) {
        let name = self.comp(id).name;
        let mut views = Vec::new();
        for member in members {
            let mut env = Env::new(Some(id), T::VOID);
            match &member.kind {
                MemberKind::State(decl) | MemberKind::Computed { decl, .. } => {
                    let cell = self.infos[id].cells[&decl.name.name];
                    let ty = self.comp(id).cells[cell].ty;
                    let kind = match &member.kind {
                        MemberKind::State(_) => {
                            CellKind::State(self.code(&mut env, &decl.value, Some(ty)))
                        }
                        MemberKind::Computed { is_async: true, .. } => CellKind::Async {
                            call: self.code(&mut env, &decl.value, None),
                            fallible: false,
                            text: None,
                        },
                        _ => CellKind::Computed(self.code(&mut env, &decl.value, Some(ty))),
                    };
                    self.comp(id).cells[cell].kind = kind;
                }
                MemberKind::Func(f) => {
                    let func = self.infos[id].funcs[&f.name.name];
                    self.body(func, f);
                }
                MemberKind::Watch { value, body, .. } => {
                    let value = self.code(&mut env, value, None);
                    let func = self.member_func(id, &format!("{name}.watch"), body);
                    self.comp(id).watches.push(Watch { value, func });
                }
                MemberKind::Mount { body, .. } => {
                    let func = self.member_func(id, &format!("{name}.mount"), body);
                    self.comp(id).mounts.push(func);
                }
                MemberKind::View(stmt) => views.push(stmt.clone()),
                _ => {}
            }
        }
        if !phases.is_empty() {
            let phases = phases.iter().map(|phase| {
                let handlers = phase
                    .handlers
                    .iter()
                    .map(|handler| self.handler(&Env::new(Some(id), T::VOID), handler, None));
                handlers.collect::<Vec<Handler>>()
            });
            let filled: Vec<Vec<Handler>> = phases.collect();
            if let CompKind::Gesture { phases, .. } = &mut self.comp(id).kind {
                *phases = filled;
            }
        }
        if !views.is_empty() {
            let env = Env::new(Some(id), T::VOID);
            let mut views = self.views(&env, &views);
            for view in &mut views {
                if let mosaic_ir::View::Node(node) = view {
                    node.is_root = true;
                }
            }
            self.comp(id).blocks[BlockId(0)].views = views;
        }
    }

    fn member_func(&mut self, comp: CompId, name: &str, body: &ast::Block) -> FuncId {
        let id = self.b.declare(name, &[], T::VOID);
        self.func(id).owner = Some((comp, BlockId(0)));
        let mut env = Env::new(Some(comp), T::VOID);
        let body = self.block(&mut env, body, None);
        self.set_body(id, env, body, true);
        id
    }

    pub fn body(&mut self, id: FuncId, f: &ast::Func) {
        let Some(body) = &f.body else { return };
        let func = self.func(id);
        let mut env = Env::new(func.owner.map(|(comp, _)| comp), func.ret);
        env.locals = func.locals.clone();
        env.visible = env
            .locals
            .iter_enumerated()
            .map(|(id, local)| (local.name, id))
            .collect();
        let ret = env.ret;
        let body = match body {
            ast::FuncBody::Expr(e) => self.expr(&mut env, e, Some(ret)),
            ast::FuncBody::Block(block) => self.block(&mut env, block, None),
        };
        self.set_body(id, env, body, f.is_async);
    }

    pub fn set_body(&mut self, id: FuncId, env: Env, body: mosaic_ir::Expr, is_async: bool) {
        let func = self.func(id);
        func.locals = env.locals;
        // A value that nobody wants is dropped.
        let is_wrong = func.ret == T::VOID && body.ty != T::VOID && body.ty != T::NEVER;
        func.body = FuncBody::Expr(if is_wrong {
            steps(vec![mosaic_ir::builder::discard(body)])
        } else {
            body
        });
        func.is_async = is_async;
    }

    /// A handler. Its parameters are those of the event of the component, or what the runtime tells about a built-in event.
    pub fn handler(&mut self, around: &Env, handler: &ast::Handler, of: Option<CompId>) -> Handler {
        self.handler_of(around, handler, of, handler.event.name)
    }

    /// The same for an event with another name.
    pub fn handler_of(
        &mut self,
        around: &Env,
        handler: &ast::Handler,
        of: Option<CompId>,
        name: Symbol,
    ) -> Handler {
        let own = of.and_then(|comp| {
            self.b.program.comps[comp]
                .events
                .iter()
                .position(|event| event.name == name)
        });
        let (event, params) = match own {
            Some(i) => {
                let event = &self.b.program.comps[of.expect("it has the event")].events[i];
                (
                    HandlerEvent::Comp(i as u32),
                    event.params.iter().map(|(_, ty)| *ty).collect(),
                )
            }
            None => {
                let event = mosaic_abi::EventId::from_name(name.as_str())
                    .unwrap_or_else(|| panic!("no event {name}"));
                let params = match event {
                    // It takes what it says.
                    mosaic_abi::EventId::Drop => {
                        let types = handler.params.iter().map(|param| param.ty.as_ref());
                        types.map(|ty| self.ty(ty.expect("a type"))).collect()
                    }
                    _ => self.event_params(name.as_str()),
                };
                (HandlerEvent::Scene(event), params)
            }
        };
        let id = self.b.declare(&format!("on {name}"), &[], T::VOID);
        let mut env = Env {
            ret: T::VOID,
            locals: IndexVec::new(),
            visible: Vec::new(),
            ..around.clone()
        };
        for (i, ty) in params.iter().enumerate() {
            let name = handler
                .params
                .get(i)
                .map_or(Symbol::from("_"), |param| param.name.name);
            env.local(name, *ty, false);
        }
        self.func(id).params = params.len() as u32;
        self.func(id).defaults = vec![None; params.len()];
        self.func(id).owner = around.comp.map(|comp| (comp, around.block));
        let wants_result = matches!(name.as_str(), "key" | "shortcut");
        if wants_result {
            env.ret = T::BOOL;
            self.func(id).ret = T::BOOL;
        }
        let body = self.block(&mut env, &handler.body, wants_result.then_some(T::BOOL));
        let is_async = format!("{:?}", handler.body).contains("Await(");
        self.set_body(id, env, body, is_async);
        Handler {
            event,
            func: id,
            span: handler.span,
        }
    }

    fn event_params(&mut self, name: &str) -> Vec<TyId> {
        let ty = match name {
            "resize" => "Size",
            "drag" => "Drag",
            "wheel" => "Wheel",
            "key" | "key_up" | "shortcut" => "Key",
            "scroll" => "ScrollPosition",
            "pull" => "Pull",
            "selection_change" => "TextRange",
            "hover" => "bool",
            "change" => "string",
            "focus" | "submit" | "blur" | "appear" | "disappear" | "dismiss" => return Vec::new(),
            _ => "Pointer",
        };
        vec![self.named(ty)]
    }

    pub fn code(&mut self, env: &mut Env, e: &ast::Expr, want: Option<TyId>) -> Code {
        let mut inner = Env {
            locals: IndexVec::new(),
            visible: Vec::new(),
            ..env.clone()
        };
        let expr = self.expr(&mut inner, e, want);
        Code {
            locals: inner.locals,
            expr,
            deps: BitSet::new(),
            needs_size: false,
        }
    }

    /// A function of the library, which is declared when it is first used.
    pub fn library(&mut self, name: &str, params: &[TyId], ret: TyId) -> FuncId {
        let key = format!("{name} {params:?} {ret:?}");
        if let Some(id) = self.made.get(&key) {
            return FuncId(*id);
        }
        let params: Vec<(&str, TyId)> = params.iter().map(|ty| ("", *ty)).collect();
        let id = self.b.intrinsic(name, &params, ret);
        self.made.insert(key, id.0);
        id
    }

    /// The cell for the size of an instance, or for the last value of a `Load`, which is made when it is first used.
    pub fn special(&mut self, comp: CompId, name: &str, ty: TyId, kind: CellKind) -> CellId {
        if let Some(cell) = self.infos[comp].cells.get(&Symbol::from(name)) {
            return *cell;
        }
        let cell = self.b.cell(comp, name, ty, kind);
        self.infos[comp].cells.insert(name.into(), cell);
        cell
    }
}

fn has_bodies(members: &[ast::Member]) -> bool {
    members.iter().any(|member| match &member.kind {
        MemberKind::Func(f) => f.body.is_some() || f.is_intrinsic,
        MemberKind::State(_) => true,
        _ => false,
    })
}

pub fn void() -> mosaic_ir::Expr {
    make(ExprKind::Const(mosaic_ir::Const::Void), T::VOID)
}
