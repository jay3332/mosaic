//! What every declaration looks like from outside: type parameters, fields, parameters and results.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Case, ContextId, EnumId, Field, FuncBody, FuncId, GenericParam, GlobalId, Local, ServiceId, StructId,
    TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, TypeMember};

use crate::checker::{Checker, GlobalInfo, GlobalState, ServiceMember};
use crate::decl::{
    AliasId, Def, Extend, ExtendId, FuncInfo, Head, Member, MemberKind, ModuleId, Need, Needed, OpaqueDeclId, Owner,
    ParamSig, Sig, Source, TypeParams, Visibility,
};
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::syms::sym;
use crate::types::{TypeScope, Wanted};

macro_rules! ids {
    ($table:expr, $id:ident) => {
        (0..$table.len()).map(|i| $id(i as u32))
    };
}

impl<'a> Checker<'a> {
    /// Resolves everything but code.
    pub fn signatures(&mut self) {
        self.all_generics();
        for id in ids!(self.aliases, AliasId) {
            self.alias(id);
        }
        for id in ids!(self.structs, StructId) {
            self.fields(id);
        }
        for id in ids!(self.enums, EnumId) {
            self.cases(id);
        }
        for id in ids!(self.contexts, ContextId) {
            let place = self.contexts[id];
            let ty = self.written(&place.ast.ty, &TypeScope::module(place.module));
            self.program.contexts[id].ty = ty;
            self.index.definitions[place.def].meaning = Meaning::Type(ty);
        }
        for id in ids!(self.traits, TraitId) {
            self.trait_functions(id);
        }
        self.blocks();
        let functions = ids!(self.funcs, FuncId).filter(|f| {
            self.funcs[*f].owner == Owner::Module && self.funcs[*f].source.func().is_some()
        });
        for id in functions.collect::<Vec<_>>() {
            let module = self.funcs[id].module;
            self.function(id, &TypeScope::module(module), &[], None);
        }
        for id in ids!(self.services, ServiceId) {
            self.service(id);
        }
        for id in ids!(self.globals, GlobalId) {
            let info = &self.globals[id];
            let (ast, module, owner) = (info.ast, info.module, info.owner);
            if let Some(ty) = &ast.ty {
                let this = owner.map(|o| self.extends[o].ty);
                let scope = TypeScope {
                    this,
                    ..TypeScope::module(module)
                };
                let ty = self.written(ty, &scope);
                self.program.globals[id].ty = ty;
            }
        }
    }

    // Type parameters of types

    fn all_generics(&mut self) {
        // Names first, because bounds can mention any type.
        let mut waiting: Vec<(GenericsOf, &'a [ast::Generic], TypeScope)> = Vec::new();
        for id in ids!(self.structs, StructId) {
            let place = self.structs[id];
            let outer = TypeScope::module(place.module);
            let (params, names) = self.generics(&place.ast.generics, &outer);
            self.program.structs[id].generics = params;
            self.struct_names.push(names.clone());
            let scope = self.declared_scope(place.module, &names);
            waiting.push((GenericsOf::Struct(id), &place.ast.generics, scope));
        }
        for id in ids!(self.enums, EnumId) {
            let place = self.enums[id];
            let outer = TypeScope::module(place.module);
            let (params, names) = self.generics(&place.ast.generics, &outer);
            self.program.enums[id].generics = params;
            self.enum_names.push(names.clone());
            let scope = self.declared_scope(place.module, &names);
            waiting.push((GenericsOf::Enum(id), &place.ast.generics, scope));
        }
        for id in ids!(self.traits, TraitId) {
            let Some(place) = self.traits[id] else {
                self.trait_names.push(TypeParams::from([]));
                continue;
            };
            let outer = TypeScope::module(place.module);
            let (params, names) = self.generics(&place.ast.generics, &outer);
            self.program.traits[id].generics = params;
            self.trait_names.push(names.clone());
            let scope = self.declared_scope(place.module, &names);
            waiting.push((GenericsOf::Trait(id), &place.ast.generics, scope));
        }
        for id in ids!(self.opaque_decls, OpaqueDeclId) {
            let decl = &self.opaque_decls[id];
            let Some(ItemKind::IntrinsicType(_, generics)) = decl.item.map(|i| &i.kind) else {
                continue;
            };
            let module = decl.module;
            let (params, names) = self.generics(generics, &TypeScope::module(module));
            self.opaque_decls[id].generics = params;
            let scope = self.declared_scope(module, &names);
            waiting.push((GenericsOf::Opaque(id), generics, scope));
        }
        for (of, generics, scope) in waiting {
            if generics.iter().all(|g| g.bounds.is_empty()) {
                continue;
            }
            let mut params = std::mem::take(self.generics_of(of));
            self.bounds(generics, &mut params, &scope);
            *self.generics_of(of) = params;
        }
    }

    fn generics_of(&mut self, of: GenericsOf) -> &mut Vec<GenericParam> {
        match of {
            GenericsOf::Struct(id) => &mut self.program.structs[id].generics,
            GenericsOf::Enum(id) => &mut self.program.enums[id].generics,
            GenericsOf::Trait(id) => &mut self.program.traits[id].generics,
            GenericsOf::Opaque(id) => &mut self.opaque_decls[id].generics,
        }
    }

    // Fields and cases

    fn fields(&mut self, id: StructId) {
        let place = self.structs[id];
        let scope = self.declared_scope(place.module, &self.struct_names[id].clone());
        let from = self.obligations.len();
        let mut fields = Vec::with_capacity(place.ast.fields.len());
        for field in &place.ast.fields {
            let mut ty = self.written(&field.ty, &scope);
            if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
                self.no_value(field.ty.span, ty, "a field");
                ty = TypeTable::ERROR;
            }
            fields.push(Field {
                name: field.name.name,
                ty,
                default: None,
            });
        }
        let mut generics = std::mem::take(&mut self.program.structs[id].generics);
        self.settle(from, &mut generics);
        self.program.structs[id].fields = fields;
        self.program.structs[id].generics = generics;
    }

    /// Reports `void` or `never` for something that needs values.
    pub fn no_value(&mut self, span: Span, ty: TyId, what: &str) {
        let name = self.show(ty);
        self.report(Diagnostic::error(
            "type.void",
            span,
            format!("`{name}` has no values, so {what} can't have it"),
        ));
    }

    fn cases(&mut self, id: EnumId) {
        let place = self.enums[id];
        let scope = self.declared_scope(place.module, &self.enum_names[id].clone());
        let from = self.obligations.len();
        let mut cases = Vec::with_capacity(place.ast.cases.len());
        for case in &place.ast.cases {
            let payload = case
                .payload
                .iter()
                .map(|(name, ty)| (name.map(|n| n.name), self.written(ty, &scope)))
                .collect();
            cases.push(Case {
                name: case.name.name,
                payload,
            });
        }
        let mut generics = std::mem::take(&mut self.program.enums[id].generics);
        self.settle(from, &mut generics);
        self.program.enums[id].cases = cases;
        self.program.enums[id].generics = generics;
    }

    // Traits

    fn trait_functions(&mut self, id: TraitId) {
        let Some(place) = self.traits[id] else {
            return;
        };
        let names = self.trait_names[id].clone();
        let this = self.ty(Ty::SelfTy);
        let scope = TypeScope {
            module: place.module,
            names,
            this: Some(this),
        };
        let generics = self.program.traits[id].generics.clone();
        let mut methods: Vec<FuncId> = Vec::new();
        for ast in &place.ast.funcs {
            let def = self.index.define(
                ast.name.name,
                DefinitionKind::Func,
                ast.name.span,
                ast.docs.as_deref(),
                Some(place.def),
            );
            let info = FuncInfo::written(ast, place.module, Owner::Trait(id), def, place.exported);
            let name = Symbol::new(&format!("{}.{}", place.ast.name.name, ast.name.name));
            let func = self.new_func(name, ast.name.span, info);
            self.index.definitions[def].meaning = Meaning::Func(func);
            self.function(func, &scope, &generics, has_self(ast).then_some(this));
            let same = methods
                .iter()
                .find(|m| self.sig(**m).name == ast.name.name)
                .copied();
            if let Some(same) = same {
                let first = self.program.funcs[same].span;
                self.duplicate_member(ast.name, first);
                continue;
            }
            self.trait_methods
                .entry(ast.name.name)
                .or_default()
                .push((id, methods.len() as u32));
            methods.push(func);
        }
        self.program.traits[id].methods = methods;
    }

    pub fn duplicate_member(&mut self, name: Ident, first: Span) {
        self.report(
            Diagnostic::error(
                "type.duplicate_member",
                name.span,
                format!("there is already a member with the name `{}`", name.name),
            )
            .label(first, "the first one is here"),
        );
    }

    // Blocks with members

    fn blocks(&mut self) {
        for id in ids!(self.structs, StructId) {
            let place = self.structs[id];
            let ty = self.struct_type(id);
            let block = self.extends.push(Extend {
                module: place.module,
                seen: Visibility::Everywhere,
                generics: self.program.structs[id].generics.clone(),
                ty,
                implements: None,
                own: true,
                ast: None,
                span: place.ast.name.span,
                names: self.struct_names[id].clone(),
            });
            for (i, field) in place.ast.fields.iter().enumerate() {
                let def = self.index.define(
                    field.name.name,
                    DefinitionKind::Field,
                    field.name.span,
                    field.docs.as_deref(),
                    Some(place.def),
                );
                let ty = self.program.structs[id].fields[i].ty;
                self.index.definitions[def].meaning = Meaning::Type(ty);
                self.member(block, field.name, MemberKind::Field(i as u32), def);
            }
            self.block_members(block, &place.ast.members, Some(place.def), place.exported);
        }
        for id in ids!(self.enums, EnumId) {
            let place = self.enums[id];
            let ty = self.enum_type(id);
            let block = self.extends.push(Extend {
                module: place.module,
                seen: Visibility::Everywhere,
                generics: self.program.enums[id].generics.clone(),
                ty,
                implements: None,
                own: true,
                ast: None,
                span: place.ast.name.span,
                names: self.enum_names[id].clone(),
            });
            for (i, case) in place.ast.cases.iter().enumerate() {
                let def = self.index.define(
                    case.name.name,
                    DefinitionKind::Case,
                    case.name.span,
                    case.docs.as_deref(),
                    Some(place.def),
                );
                self.member(block, case.name, MemberKind::Case(i as u32), def);
            }
            self.block_members(block, &place.ast.members, Some(place.def), place.exported);
        }
        for module in ids!(self.modules, ModuleId) {
            let ast = self.modules[module].ast;
            for item in &ast.items {
                if let ItemKind::Extend(extend) = &item.kind {
                    self.extend(module, extend, item.exported);
                }
            }
        }
    }

    fn extend(&mut self, module: ModuleId, ast: &'a ast::Extend, exported: bool) {
        let from = self.obligations.len();
        let (mut generics, names) = self.generics(&ast.generics, &TypeScope::module(module));
        let scope = self.declared_scope(module, &names);
        self.bounds(&ast.generics, &mut generics, &scope);
        let mut ty = self.written(&ast.ty, &scope);
        if ty != TypeTable::ERROR && self.head(ty).is_none_or(|h| h == Head::View) {
            let shown = self.show(ty);
            let mut diagnostic = Diagnostic::error(
                "extend.type",
                ast.ty.span,
                format!("`{shown}` can't be extended"),
            );
            diagnostic = match self.kind(ty) {
                Ty::Param(..) => diagnostic.note("a trait with a function that has a body gives a member to many types"),
                _ => diagnostic.note("structs, enums, named types such as `string` and `List<int>`, and optionals can be"),
            };
            self.report(diagnostic);
            ty = TypeTable::ERROR;
        }
        let scope = TypeScope {
            this: Some(ty),
            ..scope
        };
        let implements = ast.implements.as_ref().map(|t| self.trait_ref(t, &scope));
        self.settle(from, &mut generics);
        let seen = if ast.implements.is_some() {
            Visibility::Everywhere
        } else if !exported {
            Visibility::Module(module)
        } else {
            let package = self.modules[module].package;
            match self.package_of(ty) {
                Some(own) if own == package => Visibility::Everywhere,
                _ => Visibility::Package(package),
            }
        };
        // Extensions in the library are part of the library's types.
        let seen = match seen {
            Visibility::Package(p) if p == crate::project::STD_PACKAGE => Visibility::Everywhere,
            other => other,
        };
        if ty == TypeTable::ERROR {
            return;
        }
        let is_impl = implements.is_some();
        let block = self.extends.push(Extend {
            module,
            seen,
            generics,
            ty,
            implements: implements.flatten(),
            own: false,
            ast: Some(ast),
            span: ast.ty.span,
            names,
        });
        let parent = self.type_definition(ty);
        self.block_members(block, &ast.members, parent, exported || is_impl);
    }

    /// The package that declares a type, if one does.
    pub fn package_of(&self, ty: TyId) -> Option<crate::project::PackageId> {
        let module = match self.head(ty)? {
            Head::Struct(id) => self.structs[id].module,
            Head::Enum(id) => self.enums[id].module,
            Head::Refined(id) => self.refined[id].module,
            Head::Opaque(id) => self.opaque_decls[id].module,
            _ => return None,
        };
        Some(self.modules[module].package)
    }

    /// The definition of a declared type.
    pub fn type_definition(&self, ty: TyId) -> Option<DefinitionId> {
        Some(match self.head(ty)? {
            Head::Struct(id) => self.structs[id].def,
            Head::Enum(id) => self.enums[id].def,
            Head::Refined(id) => self.refined[id].def,
            Head::Opaque(id) => self.opaque_decls[id].def,
            _ => return None,
        })
    }

    /// Puts a member into the tables.
    fn member(&mut self, of: ExtendId, name: Ident, kind: MemberKind, def: DefinitionId) {
        if name.name == Symbol::EMPTY {
            return;
        }
        let Some(head) = self.head(self.extends[of].ty) else {
            return;
        };
        let id = self.members.push(Member {
            name: name.name,
            span: name.span,
            of,
            kind,
            def,
        });
        self.by_name.entry((head, name.name)).or_default().push(id);
        self.by_head.entry(head).or_default().push(id);
    }

    fn block_members(
        &mut self,
        block: ExtendId,
        members: &'a [TypeMember],
        parent: Option<DefinitionId>,
        exported: bool,
    ) {
        if members.is_empty() {
            return;
        }
        let extend = &self.extends[block];
        let (module, this, generics) = (extend.module, extend.ty, extend.generics.clone());
        let scope = TypeScope {
            module,
            names: extend.names.clone(),
            this: Some(this),
        };
        let mut type_name = match self.head(this) {
            Some(Head::List) => "List".to_string(),
            Some(Head::Map) => "Map".to_string(),
            Some(Head::Set) => "Set".to_string(),
            Some(Head::Optional) => "optional".to_string(),
            Some(Head::Struct(id)) => self.program.structs[id].name.to_string(),
            Some(Head::Enum(id)) => self.program.enums[id].name.to_string(),
            Some(Head::Opaque(id)) => self.opaque_decls[id].name.to_string(),
            _ => self.show(this),
        };
        type_name.push('.');
        let prefix = type_name.len();
        for member in members {
            type_name.truncate(prefix);
            match member {
                TypeMember::Func(ast) => {
                    type_name.push_str(ast.name.name.as_str());
                    let def = self.index.define(
                        ast.name.name,
                        DefinitionKind::Func,
                        ast.name.span,
                        ast.docs.as_deref(),
                        parent,
                    );
                    let info = FuncInfo::written(ast, module, Owner::Extend(block), def, exported);
                    let func = self.new_func(Symbol::new(&type_name), ast.name.span, info);
                    self.index.definitions[def].meaning = Meaning::Func(func);
                    let this = has_self(ast).then_some(this);
                    self.function(func, &scope, &generics, this);
                    let kind = if ast.is_static {
                        MemberKind::Static(func)
                    } else if ast.is_mutating {
                        MemberKind::Mutating(func)
                    } else {
                        MemberKind::Func(func)
                    };
                    self.member(block, ast.name, kind, def);
                }
                TypeMember::Computed {
                    docs,
                    is_intrinsic,
                    name,
                    ty,
                    value,
                } => {
                    type_name.push_str(name.name.as_str());
                    let def = self.index.define(
                        name.name,
                        DefinitionKind::Computed,
                        name.span,
                        docs.as_deref(),
                        parent,
                    );
                    let from = self.obligations.len();
                    let mut ret = self.written(ty, &scope);
                    if matches!(ret, TypeTable::VOID | TypeTable::NEVER) {
                        self.no_value(ty.span, ret, "a computed value");
                        ret = TypeTable::ERROR;
                    }
                    let mut generics = generics.clone();
                    self.settle(from, &mut generics);
                    if *is_intrinsic && !self.modules[module].is_std {
                        self.modifier_place(name.span, "intrinsic", "the standard library");
                    }
                    let source = match value {
                        Some(value) => Source::Value(value),
                        None => Source::Intrinsic,
                    };
                    let func = self.value_func(
                        Symbol::new(&type_name),
                        *name,
                        block,
                        def,
                        exported,
                        source,
                        generics,
                        Some(this),
                        ret,
                    );
                    self.index.definitions[def].meaning = Meaning::Func(func);
                    self.member(block, *name, MemberKind::Computed(func), def);
                }
                TypeMember::Const(docs, ast) => {
                    type_name.push_str(ast.name.name.as_str());
                    let def = self.index.define(
                        ast.name.name,
                        DefinitionKind::Const,
                        ast.name.span,
                        docs.as_deref(),
                        parent,
                    );
                    if generics.is_empty() {
                        let id = self.new_global(
                            Symbol::new(&type_name),
                            GlobalInfo {
                                ast,
                                module,
                                owner: Some(block),
                                state: GlobalState::New,
                                effects: Vec::new(),
                                uses: Vec::new(),
                                def,
                            },
                        );
                        self.member(block, ast.name, MemberKind::Const(id), def);
                        continue;
                    }
                    // The IR has no constants with type parameters, but functions with them.
                    let ret = match &ast.ty {
                        Some(ty) => self.written(ty, &scope),
                        None => {
                            self.report(
                                Diagnostic::error(
                                    "type.unknown",
                                    ast.name.span,
                                    format!("`{}` needs a type, because the type it belongs to has type parameters", ast.name.name),
                                )
                            );
                            TypeTable::ERROR
                        }
                    };
                    let func = self.value_func(
                        Symbol::new(&type_name),
                        ast.name,
                        block,
                        def,
                        exported,
                        Source::Value(&ast.value),
                        generics.clone(),
                        None,
                        ret,
                    );
                    self.index.definitions[def].meaning = Meaning::Type(ret);
                    self.member(block, ast.name, MemberKind::GenericConst(func), def);
                }
            }
        }
    }

    /// A function without parameters besides `self`, for something that isn't written as one.
    #[allow(clippy::too_many_arguments)]
    fn value_func(
        &mut self,
        full_name: Symbol,
        name: Ident,
        block: ExtendId,
        def: DefinitionId,
        exported: bool,
        source: Source<'a>,
        generics: Vec<GenericParam>,
        this: Option<TyId>,
        ret: TyId,
    ) -> FuncId {
        let extend = &self.extends[block];
        let mut info = FuncInfo::made(extend.module, Owner::Extend(block), extend.names.clone());
        info.source = source;
        info.def = Some(def);
        info.exported = exported;
        info.sig = Some(Rc::new(Sig {
            name: name.name,
            generics: generics.clone(),
            params: Vec::new(),
            this,
            ret,
            is_async: false,
        }));
        let id = self.new_func(full_name, name.span, info);
        let func = &mut self.program.funcs[id];
        func.generics = generics;
        func.ret = ret;
        if let Some(this) = this {
            func.locals.push(Local {
                name: sym().self_,
                ty: this,
                mutable: false,
                span: name.span,
            });
            func.params = 1;
            func.defaults = vec![None];
        }
        if matches!(source, Source::Intrinsic) {
            func.body = FuncBody::Intrinsic(intrinsic_name(full_name));
        }
        id
    }

    // Functions

    /// Resolves the head of a function. `outer` are the type parameters that it gets from its type, trait or service, and
    /// `this` is the type of `self`.
    fn function(
        &mut self,
        id: FuncId,
        scope: &TypeScope,
        outer: &[GenericParam],
        this: Option<TyId>,
    ) {
        let info = &self.funcs[id];
        let ast = info.source.func().expect("written as a function");
        self.modifiers(id, ast);
        let from = self.obligations.len();
        let (own, names) = self.generics(&ast.generics, scope);
        let mut generics = outer.to_vec();
        generics.extend(own);
        let scope = TypeScope {
            module: scope.module,
            names: names.clone(),
            this: scope.this,
        };
        self.bounds(&ast.generics, &mut generics, &scope);

        let func = &mut self.program.funcs[id];
        if let Some(this) = this {
            func.locals.push(Local {
                name: sym().self_,
                ty: this,
                mutable: ast.is_mutating,
                span: ast.name.span,
            });
            func.inout_self = ast.is_mutating;
        }
        let mut params = Vec::with_capacity(ast.params.len());
        for (i, param) in ast.params.iter().enumerate() {
            self.param_name(&ast.params[..i], &ast.generics, param.name);
            let mut ty = match &param.ty {
                Some(ty) => self.written(ty, &scope),
                None => TypeTable::ERROR,
            };
            if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
                self.no_value(param.name.span, ty, "a parameter");
                ty = TypeTable::ERROR;
            }
            self.program.funcs[id].locals.push(Local {
                name: param.name.name,
                ty,
                mutable: false,
                span: param.name.span,
            });
            params.push(ParamSig {
                name: if param.name.name == sym().underscore {
                    Symbol::EMPTY
                } else {
                    param.name.name
                },
                ty,
                has_default: param.default.is_some(),
                span: param.name.span,
            });
        }
        let ret = match &ast.ret {
            Some(ty) => self.written(ty, &scope),
            None => TypeTable::VOID,
        };
        self.settle(from, &mut generics);
        let needs = ast
            .needs_span
            .is_some()
            .then(|| self.needs(&ast.needs, scope.module));

        let full_name = self.program.funcs[id].name;
        let func = &mut self.program.funcs[id];
        func.params = func.locals.len() as u32;
        func.defaults = vec![None; func.locals.len()];
        func.generics = generics.clone();
        func.ret = ret;
        func.is_async = ast.is_async;
        if ast.is_intrinsic {
            func.body = FuncBody::Intrinsic(intrinsic_name(full_name));
        }
        let info = &mut self.funcs[id];
        info.needs = needs;
        // The intermediate representation has no contexts outside of components, so their values are arguments.
        if !matches!(info.owner, Owner::Service(_)) {
            for context in info.contexts() {
                let of = &self.program.contexts[context];
                let (name, ty) = (of.name, of.ty);
                let func = &mut self.program.funcs[id];
                func.locals.push(Local {
                    name,
                    ty,
                    mutable: false,
                    span: ast.name.span,
                });
                func.params += 1;
                func.defaults.push(None);
            }
        }
        let info = &mut self.funcs[id];
        info.names = names;
        info.sig = Some(Rc::new(Sig {
            name: ast.name.name,
            generics,
            params,
            this,
            ret,
            is_async: ast.is_async,
        }));
    }

    fn param_name(&mut self, before: &[ast::Param], generics: &[ast::Generic], name: Ident) {
        if name.name == sym().underscore || name.name == Symbol::EMPTY {
            return;
        }
        self.check_reserved(name);
        let params = before.iter().map(|p| p.name);
        let first = params
            .chain(generics.iter().map(|g| g.name))
            .find(|other| other.name == name.name);
        if let Some(first) = first {
            self.report(
                Diagnostic::error(
                    "function.duplicate_parameter",
                    name.span,
                    format!("there are two parameters with the name `{}`", name.name),
                )
                .label(first.span, "the first one is here"),
            );
        }
    }

    /// The services and contexts in `needs { … }`.
    pub fn needs(&mut self, names: &[Ident], module: ModuleId) -> Vec<Need> {
        let mut needs: Vec<Need> = Vec::with_capacity(names.len());
        for name in names {
            if let Some(first) = needs.iter().find(|n| n.name.name == name.name) {
                let first = first.name.span;
                self.report(
                    Diagnostic::error(
                        "name.duplicate",
                        name.span,
                        format!("`{}` is needed twice", name.name),
                    )
                    .label(first, "the first time here"),
                );
                continue;
            }
            let what = match self.lookup(module, name.name) {
                None => {
                    self.unknown_name(*name, module, Wanted::Need, &[]);
                    Needed::Error
                }
                Some(entry) => {
                    if let Some(def) = self.definition_of(entry.def) {
                        self.index.refer(name.span, def);
                    }
                    match entry.def {
                        Def::Service(id) => Needed::Service(id),
                        Def::Context(id) => Needed::Context(id),
                        Def::Error => Needed::Error,
                        other => {
                            let what = self.what(other);
                            self.report(
                                Diagnostic::error(
                                    "name.unknown",
                                    name.span,
                                    format!("`{}` is {what}, and `needs` lists services and contexts", name.name),
                                )
                                .label(entry.span, "declared here"),
                            );
                            Needed::Error
                        }
                    }
                }
            };
            needs.push(Need {
                name: *name,
                what,
                used: what == Needed::Error,
            });
        }
        needs
    }

    fn modifier_place(&mut self, span: Span, word: &str, place: &str) {
        self.report(Diagnostic::error(
            "function.modifier",
            span,
            format!("`{word}` is only allowed in {place}"),
        ));
    }

    fn modifiers(&mut self, id: FuncId, ast: &'a ast::Func) {
        let info = &self.funcs[id];
        let of_type = matches!(info.owner, Owner::Extend(_) | Owner::Trait(_));
        let is_std = self.modules[info.module].is_std;
        let word = |word: &str| self.modifier_span(ast, word);
        let mut wrong: Vec<(Span, String)> = Vec::new();
        let place = match info.owner {
            Owner::Service(_) => "a function of a service",
            _ => "a function of a module",
        };
        if ast.is_static && !of_type {
            wrong.push((
                word("static"),
                format!("`static` is for functions of a type, and this is {place}"),
            ));
        }
        if ast.is_mutating && !of_type {
            wrong.push((
                word("mutating"),
                format!("`mutating` is for functions of a type, and this is {place}"),
            ));
        }
        if ast.is_mutating && of_type {
            if ast.is_static {
                wrong.push((
                    word("static"),
                    "a `static` function has no `self` that it could change".into(),
                ));
            }
            if ast.is_async {
                wrong.push((
                    word("async"),
                    "a `mutating` function can't wait, because its value could be changed by others meanwhile".into(),
                ));
            }
            if let Some(needs) = ast.needs_span {
                wrong.push((needs, "a `mutating` function only changes its value, so it can't have `needs`".into()));
            }
        }
        if ast.is_pure {
            wrong.push((
                word("pure"),
                "`pure` is for functions of an `extern` block; every other function without `needs` is pure anyway".into(),
            ));
        }
        if ast.is_intrinsic && !is_std {
            wrong.push((
                word("intrinsic"),
                "`intrinsic` functions are part of the compiler, so only the standard library has them".into(),
            ));
        }
        for (span, message) in wrong {
            let text = &self.project.sources.file(span.file).text;
            let after = &text[span.end as usize..];
            let space = after.len() - after.trim_start_matches(' ').len();
            let whole = Span::new(span.file, span.start, span.end + space as u32);
            let shown = self.text(span).split(' ').next().unwrap_or("").to_string();
            self.report(
                Diagnostic::error("function.modifier", span, message).fix(
                    FixStatus::Likely,
                    format!("remove `{shown}`"),
                    whole,
                    "",
                ),
            );
        }
    }

    /// Where a modifier of a function stands.
    fn modifier_span(&self, ast: &ast::Func, word: &str) -> Span {
        let head = Span::new(ast.span.file, ast.span.start, ast.name.span.start);
        let text = self.text(head);
        let mut from = 0;
        while let Some(at) = text[from..].find(word) {
            let start = from + at;
            let end = start + word.len();
            let separate = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
            if separate(text[..start].chars().next_back()) && separate(text[end..].chars().next()) {
                return Span::new(
                    head.file,
                    head.start + start as u32,
                    head.start + end as u32,
                );
            }
            from = end;
        }
        ast.name.span
    }

    // Services

    fn service(&mut self, id: ServiceId) {
        let place = self.services[id].place;
        let scope = TypeScope::module(place.module);
        for member in &place.ast.members {
            let (name, new) = match &member.kind {
                ast::MemberKind::Func(ast) => {
                    let def = self.index.define(
                        ast.name.name,
                        DefinitionKind::Func,
                        ast.name.span,
                        member.docs.as_deref().or(ast.docs.as_deref()),
                        Some(place.def),
                    );
                    let info = FuncInfo::written(
                        ast,
                        place.module,
                        Owner::Service(id),
                        def,
                        place.exported,
                    );
                    let full = format!("{}.{}", place.ast.name.name, ast.name.name);
                    let func = self.new_func(Symbol::new(&full), ast.name.span, info);
                    self.index.definitions[def].meaning = Meaning::Func(func);
                    self.function(func, &scope, &[], None);
                    // What it does is up to each implementation.
                    self.program.funcs[func].body = FuncBody::None;
                    let methods = &mut self.program.services[id].methods;
                    methods.push(func);
                    (ast.name, ServiceMember::Method(methods.len() as u32 - 1))
                }
                ast::MemberKind::State(decl) | ast::MemberKind::Computed { decl, .. } => {
                    let def = self.index.define(
                        decl.name.name,
                        DefinitionKind::Cell,
                        decl.name.span,
                        member.docs.as_deref(),
                        Some(place.def),
                    );
                    let ty = match &decl.ty {
                        Some(ty) => self.written(ty, &scope),
                        // Found with the value, by the checks for components.
                        None => TypeTable::ERROR,
                    };
                    self.index.definitions[def].meaning = Meaning::Type(ty);
                    self.service_cells.insert((id, decl.name.name), def);
                    let cells = &mut self.program.services[id].cells;
                    cells.push((decl.name.name, ty));
                    (decl.name, ServiceMember::Cell(cells.len() as u32 - 1))
                }
                _ => continue,
            };
            if self.services[id].members.contains_key(&name.name) {
                let first = place.ast.members.iter().find_map(|m| match &m.kind {
                    ast::MemberKind::Func(f) if f.name.name == name.name => Some(f.name.span),
                    ast::MemberKind::State(d) | ast::MemberKind::Computed { decl: d, .. }
                        if d.name.name == name.name =>
                    {
                        Some(d.name.span)
                    }
                    _ => None,
                });
                self.duplicate_member(name, first.unwrap_or(name.span));
            } else {
                self.services[id].members.insert(name.name, new);
            }
        }
    }

    // Constructing

    /// How a struct is made.
    pub fn struct_sig(&mut self, id: StructId) -> Rc<Sig> {
        if let Some(sig) = self.struct_sigs.get(&id) {
            return sig.clone();
        }
        let ast = self.structs[id].ast;
        let ret = self.struct_type(id);
        let declared = &self.program.structs[id];
        let params = declared.fields.iter().zip(&ast.fields);
        let sig = Rc::new(Sig {
            name: declared.name,
            generics: declared.generics.clone(),
            params: params
                .map(|(field, ast)| ParamSig {
                    name: field.name,
                    ty: field.ty,
                    has_default: ast.default.is_some(),
                    span: ast.name.span,
                })
                .collect(),
            this: None,
            ret,
            is_async: false,
        });
        self.struct_sigs.insert(id, sig.clone());
        sig
    }

    /// How a case of an enum is made.
    pub fn case_sig(&mut self, id: EnumId, case: u32) -> Rc<Sig> {
        if let Some(sig) = self.case_sigs.get(&(id, case)) {
            return sig.clone();
        }
        let ast = &self.enums[id].ast.cases[case as usize];
        let ret = self.enum_type(id);
        let declared = &self.program.enums[id];
        let payload = declared.cases[case as usize].payload.iter();
        let sig = Rc::new(Sig {
            name: ast.name.name,
            generics: declared.generics.clone(),
            params: payload
                .zip(&ast.payload)
                .map(|((name, ty), (_, written))| ParamSig {
                    name: name.unwrap_or(Symbol::EMPTY),
                    ty: *ty,
                    has_default: false,
                    span: written.span,
                })
                .collect(),
            this: None,
            ret,
            is_async: false,
        });
        self.case_sigs.insert((id, case), sig.clone());
        sig
    }
}

#[derive(Clone, Copy)]
enum GenericsOf {
    Struct(StructId),
    Enum(EnumId),
    Trait(TraitId),
    Opaque(OpaqueDeclId),
}

/// `list.push` for `List.push`
fn intrinsic_name(full: Symbol) -> Symbol {
    Symbol::new(&full.as_str().to_ascii_lowercase())
}

/// Whether a function of a type is called on a value. One that is `static mutating` is meant to be.
fn has_self(ast: &ast::Func) -> bool {
    !ast.is_static || ast.is_mutating
}
