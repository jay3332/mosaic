//! What components and everything else that a view can call look like from outside.

use std::sync::Arc;

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Block, BlockId, Cell, CellId, CellKind, CompId, CompKind, Event, Expr, ExprKind, FuncBody,
    Prop, TyId, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, MemberKind};

use super::{
    CellInfo, CellState, Change, Consumed, EventSig, InstanceKind, InstanceName, Sort, ViewSig,
    ViewTarget, Written, no_code, second_member,
};
use crate::checker::Checker;
use crate::decl::{Def, FuncInfo, ModuleId, Needed, OtherId, Owner, ParamSig, Sig, TypeParams};
use crate::hash::Map;
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::members::Env;
use crate::shaders::pixel_of;
use crate::shared::added;
use crate::syms::sym;
use crate::text::is_inside;
use crate::types::TypeScope;

/// The members that were declared so far, with where.
pub(super) type Members = Map<Symbol, (InstanceName, Span)>;

impl<'a> Checker<'a> {
    /// Resolves what everything with instances declares.
    pub fn component_signatures(&mut self) {
        for id in added!(self.others) {
            let (module, def) = (self.others[id].module, self.others[id].def);
            let sig = match &self.others[id].item.kind {
                ItemKind::Component(ast)
                    if ast.is_intrinsic
                        && ast.name.name == crate::apps::ROUTER
                        && self.modules[module].is_std =>
                {
                    self.router_component(ast, module, def)
                }
                ItemKind::Component(ast) if ast.is_intrinsic => {
                    self.intrinsic_component(id, ast, module, def)
                }
                ItemKind::Component(ast) => self.component_signature(id, ast, module, def),
                ItemKind::Layout(ast) | ItemKind::Draw(ast) => {
                    self.primitive_signature(id, ast, module, def)
                }
                ItemKind::Platform(ast) => self.platform_signature(id, ast, module, def),
                ItemKind::Gesture(ast) => self.gesture_signature(id, ast, module, def),
                _ => continue,
            };
            self.views.insert(id, Arc::new(sig));
        }
        self.service_implementations();
    }

    /// Type parameters with their bounds, for the inside of a component.
    fn component_generics(
        &mut self,
        generics: &'a [ast::Generic],
        module: ModuleId,
    ) -> (Env, TypeParams) {
        let (mut params, names) = self.generics(generics, &TypeScope::module(module));
        let scope = self.declared_scope(module, &names);
        self.bounds(generics, &mut params, &scope);
        let env = Env {
            module,
            generics: params.into(),
            this_trait: None,
        };
        (env, names)
    }

    /// The type of a property or of a parameter of an event.
    pub(super) fn declared_type(
        &mut self,
        param: &'a ast::Param,
        scope: &TypeScope,
        what: &str,
    ) -> TyId {
        let Some(written) = &param.ty else {
            return TypeTable::ERROR;
        };
        if self.modules[scope.module].is_std && is_anything(written) {
            return TypeTable::ERROR;
        }
        let ty = self.written(written, scope);
        if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
            self.no_value(written.span, ty, what);
            return TypeTable::ERROR;
        }
        ty
    }

    fn event_sig(&mut self, name: Ident, params: &'a [ast::Param], scope: &TypeScope) -> Arc<Sig> {
        let mut sigs: Vec<ParamSig> = Vec::with_capacity(params.len());
        for (i, param) in params.iter().enumerate() {
            let ty = self.declared_type(param, scope, "a parameter");
            if let Some(first) = params[..i].iter().find(|p| p.name.name == param.name.name) {
                self.report(
                    Diagnostic::error(
                        "function.duplicate_parameter",
                        param.name.span,
                        format!(
                            "there are two parameters with the name `{}`",
                            param.name.name
                        ),
                    )
                    .label(first.name.span, "the first one is here"),
                );
            }
            if let Some(default) = &param.default {
                let whole = param
                    .ty
                    .as_ref()
                    .map_or(param.name.span, |ty| ty.span)
                    .at_end();
                self.report(
                    Diagnostic::error(
                        "component.default",
                        default.span,
                        "a parameter of an event has no default",
                    )
                    .note(format!("whoever calls `{}` says what happened", name.name))
                    .fix(
                        FixStatus::Likely,
                        "leave it out",
                        whole.to(default.span),
                        "",
                    ),
                );
            }
            let Ident { name, span } = param.name;
            self.index.define_param(name, span, ty, None);
            sigs.push(ParamSig {
                name,
                ty,
                is_mutating: false,
                has_default: false,
                span,
            });
        }
        Arc::new(Sig {
            name: name.name,
            generics: Vec::new(),
            params: sigs,
            this: None,
            ret: TypeTable::VOID,
            is_async: false,
        })
    }

    fn define_member(
        &mut self,
        name: Ident,
        docs: Option<&str>,
        parent: DefinitionId,
        ty: TyId,
    ) -> DefinitionId {
        let def = self.define_once(name, DefinitionKind::Cell, docs, parent);
        self.index.definitions[def].meaning = Meaning::Type(ty);
        def
    }

    /// The definition of a member. Those of a service have one already, however many implementations take them over.
    pub(super) fn define_once(
        &mut self,
        name: Ident,
        kind: DefinitionKind,
        docs: Option<&str>,
        parent: DefinitionId,
    ) -> DefinitionId {
        if let Some(def) = self.service_defs.get(&name.span) {
            return *def;
        }
        self.index
            .define(name.name, kind, name.span, docs, Some(parent))
    }

    /// One of the components that every target implements.
    fn intrinsic_component(
        &mut self,
        id: OtherId,
        ast: &'a ast::Component,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        if !self.modules[module].is_std {
            self.is_reserved(ast.name.span);
        }
        let scope = TypeScope::module(module);
        let (target, kind) = match NodeKind::from_name(ast.name.name.as_str()) {
            Some(node) => (ViewTarget::Node(node), ViewKind::of_node(node)),
            None => {
                let mut every = ViewKind::ALL.into_iter();
                let kind = every.find(|kind| self.lang.every[*kind as usize] == Some(id));
                (ViewTarget::Every, kind.unwrap_or_default())
            }
        };
        let mut params = Vec::new();
        let mut prop_defs = Vec::new();
        let mut events = Vec::new();
        for member in &ast.members {
            let docs = member.docs.as_deref();
            match &member.kind {
                MemberKind::Property(param) => {
                    let ty = self.declared_type(param, &scope, "a property");
                    prop_defs.push(self.define_member(param.name, docs, def, ty));
                    params.push(ParamSig {
                        name: param.name.name,
                        ty,
                        is_mutating: false,
                        has_default: param.default.is_some() || ViewKind::of(ty).is_some(),
                        span: param.name.span,
                    });
                }
                MemberKind::Event {
                    name,
                    optional,
                    params,
                } => {
                    let sig = self.event_sig(*name, params, &scope);
                    let def = self.define_member(*name, docs, def, TypeTable::VOID);
                    self.index.definitions[def].meaning = Meaning::None;
                    events.push(EventSig {
                        sig,
                        optional: *optional || target == ViewTarget::Every,
                        def,
                    });
                }
                _ => {}
            }
        }
        ViewSig {
            sig: view_sig(kind, ast.name.name, Vec::new(), params),
            prop_defs,
            cells: Vec::new(),
            events,
            def,
            target,
        }
    }

    fn component_signature(
        &mut self,
        id: OtherId,
        ast: &'a ast::Component,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let from = self.obligations.len();
        let (mut env, names) = self.component_generics(&ast.generics, module);
        let comp = self.new_comp(
            ast.name,
            module,
            Sort::Component,
            CompKind::View,
            env.clone(),
            names,
        );
        self.program.comps[comp].exported = self.is_exported(module, ast.name.name, Def::Other(id));
        self.program.comps[comp].blocks.push(Block {
            parent: None,
            params: Vec::new(),
            lets: Vec::new(),
            views: Vec::new(),
        });
        self.comps[comp].def = Some(def);
        let written = ast.members.iter().map(|member| Written {
            member,
            module,
            quiet: false,
        });
        self.comps[comp].written = written.collect();
        let sig = self.declare_members(comp, def);
        // A type parameter that is the key of a map is hashable without saying so.
        let mut generics = env.generics.to_vec();
        self.settle(from, &mut generics);
        env.generics = generics.clone().into();
        self.program.comps[comp].generics = generics.clone();
        self.comps[comp].env = env;
        ViewSig {
            // What it really is, `kinds_of_components` finds out.
            sig: view_sig(ViewKind::Flat, ast.name.name, generics, sig.params),
            prop_defs: sig.prop_defs,
            cells: sig.cells,
            events: sig.events,
            def,
            target: ViewTarget::Comp(comp),
        }
    }

    /// Whether an item of a module can be used outside of its package.
    pub(super) fn is_exported(&self, module: ModuleId, name: Symbol, def: Def) -> bool {
        let entry = self.modules[module].names.get(&name);
        entry.is_some_and(|e| e.exported && e.def == def)
    }

    /// Makes cells, events and functions of the members, and the names by which code finds them.
    pub(super) fn declare_members(&mut self, comp: CompId, parent: DefinitionId) -> Declared {
        self.declare_others(comp, parent, Members::default(), Declared::default())
    }

    /// The same, next to what is declared already.
    pub(super) fn declare_others(
        &mut self,
        comp: CompId,
        parent: DefinitionId,
        mut members: Members,
        mut declared: Declared,
    ) -> Declared {
        let written = self.comps[comp].written.clone();
        for of in &written {
            let before = self.before();
            self.declare_member(comp, *of, parent, &mut members, &mut declared);
            if of.quiet {
                self.take_back_names(before, of.member.span);
            }
        }
        let names = members.into_iter().map(|(name, (what, _))| (name, what));
        self.comps[comp].members = Arc::new(names.collect());
        declared
    }

    fn declare_member(
        &mut self,
        comp: CompId,
        of: Written<'a>,
        parent: DefinitionId,
        members: &mut Members,
        declared: &mut Declared,
    ) {
        let scope = self.declared_scope(of.module, &self.comps[comp].names.clone());
        let docs = of.member.docs.as_deref();
        let (name, mut what) = match &of.member.kind {
            MemberKind::Property(param) => {
                let is_part = param.ty.as_ref().filter(|ty| crate::body::is_part(ty));
                self.allows_part = is_part
                    .filter(|_| self.comps[comp].sort == Sort::Component)
                    .map(|ty| ty.span);
                let ty = self.declared_type(param, &scope, "a property");
                let is_part = self.allows_part.take().is_some() && ty == TypeTable::VIEW;
                let def = self.define_member(param.name, docs, parent, ty);
                let cell = self.member_cell(
                    comp,
                    param.name,
                    ty,
                    CellKind::Prop,
                    param.default.as_ref(),
                    of,
                    def,
                );
                if is_part {
                    self.comps[comp].parts.push(cell);
                    if let Some(default) = &param.default {
                        self.report(Diagnostic::error(
                            "text.children",
                            default.span,
                            "a `TextPart` has no default: if nobody gives one, nothing is there",
                        ));
                    }
                }
                let default = param.default.as_ref().map(|d| no_code(d.span));
                self.program.comps[comp].props.push(Prop { cell, default });
                declared.prop_defs.push(def);
                declared.cells.push(cell);
                declared.params.push(ParamSig {
                    name: param.name.name,
                    ty,
                    is_mutating: false,
                    has_default: param.default.is_some() || ViewKind::of(ty).is_some(),
                    span: param.name.span,
                });
                let kind = InstanceKind::Cell(cell, Change::Property);
                (param.name, InstanceName::new(def, kind))
            }
            MemberKind::Event {
                name,
                optional,
                params,
            } => {
                let sig = self.event_sig(*name, params, &scope);
                let def = self.define_member(*name, docs, parent, TypeTable::VOID);
                self.index.definitions[def].meaning = Meaning::None;
                let events = &mut self.program.comps[comp].events;
                events.push(Event {
                    name: name.name,
                    params: sig.params.iter().map(|p| (p.name, p.ty)).collect(),
                    optional: *optional,
                    span: name.span,
                });
                let number = events.len() as u32 - 1;
                declared.events.push(EventSig {
                    sig: sig.clone(),
                    optional: *optional,
                    def,
                });
                let kind = InstanceKind::Event(number, sig);
                (*name, InstanceName::new(def, kind))
            }
            MemberKind::State(decl) => {
                let kind = CellKind::State(no_code(decl.value.span));
                let named = (decl.name, decl.ty.as_ref(), Some(&decl.value));
                self.declare_value(comp, named, kind, Change::Assigned, of, parent, &scope)
            }
            // Only the code that a service has itself is checked with it.
            MemberKind::Open {
                is_computed,
                name,
                ty,
            } => {
                let code = no_code(name.span);
                let (kind, change) = match is_computed {
                    true => (CellKind::Computed(code), Change::Derived),
                    false => (CellKind::State(code), Change::Assigned),
                };
                let named = (*name, Some(ty), None);
                self.declare_value(comp, named, kind, change, of, parent, &scope)
            }
            MemberKind::Computed { is_async, decl } => {
                let kind = match is_async {
                    true => CellKind::Async {
                        text: None,
                        call: no_code(decl.value.span),
                        fallible: false,
                    },
                    false => CellKind::Computed(no_code(decl.value.span)),
                };
                let named = (decl.name, decl.ty.as_ref(), Some(&decl.value));
                self.declare_value(comp, named, kind, Change::Derived, of, parent, &scope)
            }
            MemberKind::Func(ast) => {
                let docs = docs.or(ast.docs.as_deref());
                let def = self.define_once(ast.name, DefinitionKind::Func, docs, parent);
                let info = FuncInfo::written(ast, of.module, Owner::Component(comp), def, false);
                let full = format!("{}.{}", self.comps[comp].name, ast.name.name);
                let func = self.new_func(Symbol::new(&full), ast.name.span, info);
                if !self.service_defs.contains_key(&ast.name.span) {
                    self.index.definitions[def].meaning = Meaning::Func(func);
                }
                let outer = self.comps[comp].env.generics.clone();
                self.function(func, &scope, &outer, None);
                self.funcs[func].quiet = of.quiet;
                self.program.funcs[func].owner = Some((comp, BlockId(0)));
                self.program.comps[comp].funcs.push((ast.name.name, func));
                for need in self.funcs[func].needs.clone().unwrap_or_default() {
                    self.also_consume(comp, need.name, need.what);
                }
                let kind = InstanceKind::Func(func);
                (ast.name, InstanceName::new(def, kind))
            }
            MemberKind::Consume(names) => {
                for need in self.needs(names, of.module) {
                    self.consume(comp, need.name, need.what, members);
                }
                return;
            }
            MemberKind::Watch { needs, .. } | MemberKind::Mount { needs, .. } => {
                for need in self.needs(needs, of.module) {
                    self.also_consume(comp, need.name, need.what);
                }
                return;
            }
            MemberKind::Semantics(_)
            | MemberKind::Page(_)
            | MemberKind::Spec(_)
            | MemberKind::View(_) => return,
        };
        what.private_in = self.private_in(comp, of);
        self.add_member(comp, name, what, members);
    }

    /// Gives a member its name.
    fn add_member(&mut self, comp: CompId, name: Ident, what: InstanceName, members: &mut Members) {
        if name.name == Symbol::EMPTY {
            return;
        }
        if name.name == sym().self_ || name.name == sym().underscore {
            self.check_reserved(name);
            return;
        }
        if let Some((before, first)) = members.get(&name.name) {
            // That was said where the service declares both.
            let of_service = |at: &Span| self.service_defs.contains_key(at);
            if matches!(self.comps[comp].sort, Sort::Service(_))
                && of_service(first)
                && of_service(&name.span)
            {
                return;
            }
            let is_platform = matches!(self.program.comps[comp].kind, CompKind::Platform(_));
            let is_event = |what: &InstanceName| matches!(what.kind, InstanceKind::Event(..));
            let mut diagnostic = second_member(self.comp_word(comp), name, *first);
            if is_platform && is_event(before) != is_event(&what) {
                diagnostic.code = "platform.name";
            }
            self.report(diagnostic);
            return;
        }
        if let Some(at) = self.consumed_as(comp, name.name) {
            let first = self.comps[comp].consumed[at].name.span;
            self.report(second_member(self.comp_word(comp), name, first));
            return;
        }
        members.insert(name.name, (what, name.span));
    }

    /// Where a name stands among the ones that a `consume` gives to all code of the component.
    fn consumed_as(&self, comp: CompId, name: Symbol) -> Option<usize> {
        let mut consumed = self.comps[comp].consumed.iter();
        consumed
            .position(|c| c.name.name == name && c.name.span != Span::default() && c.is_everywhere)
    }

    #[allow(clippy::too_many_arguments)]
    fn declare_value(
        &mut self,
        comp: CompId,
        (name, written, value): (Ident, Option<&'a ast::Type>, Option<&'a ast::Expr>),
        kind: CellKind,
        change: Change,
        of: Written<'a>,
        parent: DefinitionId,
        scope: &TypeScope,
    ) -> (Ident, InstanceName) {
        let ty = match written {
            Some(written) => {
                let ty = self.written(written, scope);
                if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
                    self.no_value(written.span, ty, "a value of a component");
                    TypeTable::ERROR
                } else {
                    ty
                }
            }
            None => TypeTable::ERROR,
        };
        let docs = of.member.docs.as_deref();
        let def = self.define_member(name, docs, parent, ty);
        let cell = self.member_cell(comp, name, ty, kind, value, of, def);
        self.comps[comp].cells[cell].typed = written.is_some();
        let kind = InstanceKind::Cell(cell, change);
        (name, InstanceName::new(def, kind))
    }

    #[allow(clippy::too_many_arguments)]
    fn member_cell(
        &mut self,
        comp: CompId,
        name: Ident,
        ty: TyId,
        kind: CellKind,
        value: Option<&'a ast::Expr>,
        of: Written<'a>,
        def: DefinitionId,
    ) -> CellId {
        let cell = Cell {
            name: name.name,
            ty,
            kind,
            block: None,
            span: name.span,
        };
        let info = CellInfo {
            state: match value {
                Some(_) => CellState::New,
                None => CellState::Done,
            },
            value,
            typed: true,
            module: of.module,
            quiet: of.quiet,
            def: Some(def),
        };
        self.new_cell(comp, cell, info)
    }

    /// `consume store`
    fn consume(&mut self, comp: CompId, name: Ident, what: Needed, members: &mut Members) {
        if let Some((_, first)) = members.get(&name.name) {
            self.report(second_member(self.comp_word(comp), name, *first));
            return;
        }
        let same = self.consumed_as(comp, name.name);
        if let Some(at) = same
            && self.comps[comp].consumed[at].what == what
        {
            // An implementation may say again what the service consumes.
            let first = self.comps[comp].consumed[at].name.span;
            let is_first_taken = self.is_taken_over(comp, first);
            if is_first_taken {
                self.comps[comp].consumed[at].name = name;
            }
            if is_first_taken != self.is_taken_over(comp, name.span) {
                return;
            }
        }
        if let Some(first) = same.map(|at| self.comps[comp].consumed[at].name.span) {
            self.report(
                Diagnostic::error(
                    "component.duplicate_member",
                    name.span,
                    format!("`{}` is consumed twice", name.name),
                )
                .label(first, "the first time here"),
            );
            return;
        }
        // A function before it can have asked for the same.
        let mut consumed = self.comps[comp].consumed.iter_mut();
        if let Some(asked) = consumed.find(|c| c.what == what && !c.is_everywhere) {
            (asked.name, asked.used, asked.is_everywhere) = (name, false, true);
            return;
        }
        let cell = self.context_cell(comp, name, what);
        self.comps[comp].consumed.push(Consumed {
            name,
            what,
            used: what == Needed::Error,
            cell,
            is_everywhere: true,
        });
        if let Needed::Service(service) = what {
            let consumes = &mut self.program.comps[comp].consumes;
            if !consumes.contains(&service) {
                consumes.push(service);
            }
        }
    }

    /// Whether a member of an implementation stands in the service.
    pub(super) fn is_taken_over(&self, comp: CompId, name: Span) -> bool {
        let info = &self.comps[comp];
        let Sort::Service(id) = info.sort else {
            return false;
        };
        let place = &self.services[id].place;
        info.def != Some(place.def) && place.ast.members.iter().any(|m| is_inside(name, m.span))
    }

    /// A function, `watch` or `mount` of a component needs something, so the component has it too, but only under the name
    /// that it has there.
    pub fn also_consume(&mut self, comp: CompId, name: Ident, what: Needed) {
        if what == Needed::Error || self.comps[comp].consumed.iter().any(|c| c.what == what) {
            return;
        }
        let cell = self.context_cell(comp, name, what);
        self.comps[comp].consumed.push(Consumed {
            name,
            what,
            used: true,
            cell,
            is_everywhere: false,
        });
        if let Needed::Service(service) = what {
            self.program.comps[comp].consumes.push(service);
        }
    }

    fn context_cell(&mut self, comp: CompId, name: Ident, what: Needed) -> Option<CellId> {
        let Needed::Context(context) = what else {
            return None;
        };
        if let Some(same) = self.comps[comp].consumed.iter().find(|c| c.what == what) {
            return same.cell;
        }
        let cell = Cell {
            name: name.name,
            ty: self.program.contexts[context].ty,
            kind: CellKind::Context(context),
            block: None,
            span: name.span,
        };
        let module = self.comps[comp].module;
        Some(self.new_cell(comp, cell, CellInfo::done(module)))
    }

    // Layouts, drawings and platform views

    fn primitive_signature(
        &mut self,
        id: OtherId,
        ast: &'a ast::Primitive,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let is_layout = matches!(self.others[id].item.kind, ItemKind::Layout(_));
        let (node, wanted) = match is_layout {
            true => (NodeKind::Custom, "arrange"),
            false => (NodeKind::Canvas, "paint"),
        };
        let scope = TypeScope::module(module);
        let names = TypeParams::from([]);
        // Its function is known after the others, which it can call.
        let nowhere = mosaic_ir::FuncId(u32::MAX);
        let kind = match is_layout {
            true => CompKind::Layout(nowhere),
            false => CompKind::Draw(nowhere),
        };
        let env = Env::module(module);
        let comp = self.new_comp(ast.name, module, Sort::Primitive, kind, env, names);
        self.comps[comp].def = Some(def);
        self.program.comps[comp].exported = self.is_exported(module, ast.name.name, Def::Other(id));
        self.comps[comp].specs = &ast.specs;
        let mut members = Members::default();
        let mut declared = Declared::default();
        self.declare_params(comp, &ast.params, def, &mut members, &mut declared);
        let (mut main, mut shader) = (None, None);
        let pixel = pixel_of(ast).filter(|_| !is_layout);
        for ast in &ast.funcs {
            let of = self.index.define(
                ast.name.name,
                DefinitionKind::Func,
                ast.name.span,
                ast.docs.as_deref(),
                Some(def),
            );
            let info = FuncInfo::written(ast, module, Owner::Component(comp), of, false);
            let full = format!("{}.{}", self.comps[comp].name, ast.name.name);
            let func = self.new_func(Symbol::new(&full), ast.name.span, info);
            self.index.definitions[of].meaning = Meaning::Func(func);
            let is_pixel = pixel.is_some_and(|pixel| std::ptr::eq(pixel, ast));
            self.function(func, &scope, &[], None);
            self.program.funcs[func].owner = Some((comp, BlockId(0)));
            self.program.comps[comp].funcs.push((ast.name.name, func));
            if ast.name.name == wanted {
                main = Some(func);
            }
            if is_pixel {
                shader = Some(func);
            }
            let kind = InstanceKind::Func(func);
            self.add_member(comp, ast.name, InstanceName::new(of, kind), &mut members);
        }
        if let Some(func) = shader {
            main = self.paint_of_shader(comp, func);
            self.program.comps[comp].pixel = Some(mosaic_ir::Pixel {
                func,
                behind: self.program.funcs[func].params == 3,
            });
            self.comps[comp].used.insert(Symbol::new("pixel"));
        }
        if main.is_some() {
            self.comps[comp].used.insert(Symbol::new(wanted));
        }
        // Without it, which is a mistake, there is one that does nothing: other checks can follow it like any other.
        let main = main.unwrap_or_else(|| {
            let owner = Owner::Component(comp);
            let info = FuncInfo::made(module, owner, TypeParams::from([]));
            let full = format!("{}.{wanted}", self.comps[comp].name);
            let func = self.new_func(Symbol::new(&full), ast.name.span, info);
            let nothing = ExprKind::Block(Vec::new(), None);
            let nothing = Expr::new(nothing, TypeTable::VOID, ast.name.span);
            self.program.funcs[func].body = FuncBody::Expr(nothing);
            self.program.funcs[func].owner = Some((comp, BlockId(0)));
            func
        });
        self.program.comps[comp].kind = match is_layout {
            true => CompKind::Layout(main),
            false => CompKind::Draw(main),
        };
        let names = members.into_iter().map(|(name, (what, _))| (name, what));
        self.comps[comp].members = Arc::new(names.collect());
        ViewSig {
            sig: view_sig(ViewKind::Flat, ast.name.name, Vec::new(), declared.params),
            prop_defs: declared.prop_defs,
            cells: declared.cells,
            events: Vec::new(),
            def,
            target: ViewTarget::Canvas(comp, node),
        }
    }

    /// The parameters of a layout, drawing or gesture, which are its properties.
    pub(super) fn declare_params(
        &mut self,
        comp: CompId,
        params: &'a [ast::Param],
        parent: DefinitionId,
        members: &mut Members,
        declared: &mut Declared,
    ) {
        let module = self.comps[comp].module;
        let scope = TypeScope::module(module);
        for param in params {
            let ty = self.declared_type(param, &scope, "a parameter");
            let cell_def = self.define_member(param.name, None, parent, ty);
            let cell = Cell {
                name: param.name.name,
                ty,
                kind: CellKind::Prop,
                block: None,
                span: param.name.span,
            };
            let info = CellInfo {
                state: match param.default {
                    Some(_) => CellState::New,
                    None => CellState::Done,
                },
                value: param.default.as_ref(),
                def: Some(cell_def),
                ..CellInfo::done(module)
            };
            let cell = self.new_cell(comp, cell, info);
            let default = param.default.as_ref().map(|d| no_code(d.span));
            self.program.comps[comp].props.push(Prop { cell, default });
            declared.prop_defs.push(cell_def);
            declared.cells.push(cell);
            declared.params.push(ParamSig {
                name: param.name.name,
                ty,
                is_mutating: false,
                has_default: param.default.is_some(),
                span: param.name.span,
            });
            let kind = InstanceKind::Cell(cell, Change::Property);
            let what = InstanceName::new(cell_def, kind);
            self.add_member(comp, param.name, what, members);
        }
    }

    /// Says that a member that is only read inside of a component is never used.
    pub(super) fn unused_member(&mut self, comp: CompId, name: Ident, what: &str) {
        let of = self.comps[comp].name;
        let member = self.comps[comp].written.iter().find(|w| {
            w.member.span.file == name.span.file && {
                let span = w.member.span;
                span.start <= name.span.start && name.span.end <= span.end
            }
        });
        let Some(member) = member else {
            return;
        };
        let line = self.whole_line(member.member.span);
        self.report(
            Diagnostic::warning(
                "name.unused",
                name.span,
                format!("nothing in `{of}` uses the {what} `{}`", name.name),
            )
            .fix(FixStatus::Likely, "remove it", line, ""),
        );
    }
}

/// What [`Checker::declare_members`] finds for callers.
#[derive(Default)]
pub(super) struct Declared {
    pub params: Vec<ParamSig>,
    pub prop_defs: Vec<DefinitionId>,
    pub cells: Vec<CellId>,
    pub events: Vec<EventSig>,
}

/// `carry` and `drop` of every view are for values of any type that is `Equatable`, which no type says. The handler or the value does.
fn is_anything(ty: &ast::Type) -> bool {
    match &ty.kind {
        ast::TypeKind::Optional(inner) => is_anything(inner),
        ast::TypeKind::Named(path, args) => {
            matches!(&path.parts[..], [only] if only.name == "Equatable") && args.is_empty()
        }
        _ => false,
    }
}

pub(super) fn view_sig(
    kind: ViewKind,
    name: Symbol,
    generics: Vec<mosaic_ir::GenericParam>,
    params: Vec<ParamSig>,
) -> Arc<Sig> {
    Arc::new(Sig {
        name,
        generics,
        params,
        this: None,
        ret: kind.ty(),
        is_async: false,
    })
}
