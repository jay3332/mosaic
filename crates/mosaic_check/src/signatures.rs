//! What every declaration looks like from outside: type parameters, fields, parameters and results.

use std::collections::hash_map::Entry;
use std::sync::Arc;

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    Case, ContextId, EnumId, Field, FuncBody, FuncId, GenericParam, GlobalId, Local, ServiceId,
    StructId, TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, TypeKind, TypeMember};

use crate::checker::{Checker, GlobalInfo, GlobalState, ServiceMember};
use crate::decl::{
    AliasId, Def, Extend, ExtendId, FuncInfo, Head, Member, MemberKind, ModuleId, OpaqueDeclId,
    Owner, ParamSig, Sig, Source, TypeParams, Visibility,
};
use crate::functions::intrinsic_name;
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::syms::sym;
use crate::types::TypeScope;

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
        self.kernel_signatures();
        self.extern_signatures();
        for id in ids!(self.services, ServiceId) {
            self.service(id);
        }
        self.declare_tokens();
        self.component_signatures();
        self.platform_views();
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
            let generics = place.ast.map_or(&[][..], |ast| &ast.generics);
            let (params, names) = self.generics(generics, &outer);
            self.program.enums[id].generics = params;
            self.enum_names.push(names.clone());
            let scope = self.declared_scope(place.module, &names);
            waiting.push((GenericsOf::Enum(id), generics, scope));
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
            let Some(item) = decl.item else {
                continue;
            };
            let ItemKind::IntrinsicType(_, generics) = &item.kind else {
                continue;
            };
            let module = decl.module;
            if !self.modules[module].is_std {
                let start = item.span.start;
                let word = Span::new(item.span.file, start, start + "intrinsic".len() as u32);
                self.report(
                    Diagnostic::error(
                        "syntax.reserved",
                        word,
                        "an `intrinsic` type is part of the compiler, so only the standard library has them",
                    )
                    .note("`struct`, `enum` and `type` declare types"),
                );
            }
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
                has_other_default: false,
                is_private: field.is_private,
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
        let Some(ast) = place.ast else {
            return;
        };
        let scope = self.declared_scope(place.module, &self.enum_names[id].clone());
        let from = self.obligations.len();
        let mut cases = Vec::with_capacity(ast.cases.len());
        for case in &ast.cases {
            let payload = case
                .payload
                .iter()
                .map(|part| (part.name.map(|n| n.name), self.written(&part.ty, &scope)))
                .collect();
            cases.push(Case {
                name: case.name.name,
                payload,
                defaults: Vec::new(),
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
                seen_alone: Visibility::Everywhere,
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
                let kind = MemberKind::Field(i as u32);
                self.member(block, field.name, kind, def, field.is_private);
            }
            self.block_members(block, &place.ast.members, Some(place.def), place.exported);
        }
        for id in ids!(self.enums, EnumId) {
            let place = self.enums[id];
            let Some(ast) = place.ast else {
                continue;
            };
            let ty = self.enum_type(id);
            let block = self.extends.push(Extend {
                module: place.module,
                seen: Visibility::Everywhere,
                seen_alone: Visibility::Everywhere,
                generics: self.program.enums[id].generics.clone(),
                ty,
                implements: None,
                own: true,
                ast: None,
                span: ast.name.span,
                names: self.enum_names[id].clone(),
            });
            for (i, case) in ast.cases.iter().enumerate() {
                let def = self.index.define(
                    case.name.name,
                    DefinitionKind::Case,
                    case.name.span,
                    case.docs.as_deref(),
                    Some(place.def),
                );
                self.member(block, case.name, MemberKind::Case(i as u32), def, false);
                for (at, part) in case.payload.iter().enumerate() {
                    let ty = self.program.enums[id].cases[i].payload[at].1;
                    if let Some(name) = part.name {
                        self.index.define_param(name.name, name.span, ty, Some(def));
                    }
                }
            }
            self.block_members(block, &ast.members, Some(place.def), place.exported);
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
        let mut ty = match self.lacks_parameters(ast, &scope) {
            true => TypeTable::ERROR,
            false => self.written(&ast.ty, &scope),
        };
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
        let package = self.modules[module].package;
        let is_std = package == crate::project::STD_PACKAGE;
        let is_trait = ast.implements.is_some();
        let seen_alone = if is_std && (is_trait || exported) {
            // Extensions in the library are part of the library's types.
            Visibility::Everywhere
        } else if !exported {
            Visibility::Module(module)
        } else {
            match self.package_of(ty) {
                Some(own) if own == package => Visibility::Everywhere,
                _ => Visibility::Package(package),
            }
        };
        let seen = match is_trait {
            true if !is_std => Visibility::Users(package),
            _ => seen_alone,
        };
        if ty == TypeTable::ERROR {
            self.homeless.extend(ast.members.iter().map(|m| match m {
                TypeMember::Func(func) => func.name.name,
                TypeMember::Const { decl: of, .. } => of.name.name,
                TypeMember::Computed { name, .. } => name.name,
            }));
            return;
        }
        if implements == Some(None) {
            self.without_trait.push((ty, generics.len()));
        }
        let is_impl = implements.is_some();
        let block = self.extends.push(Extend {
            module,
            seen,
            seen_alone,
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

    /// Reports `extend Stack` for a `Stack<T>`: the parameters are written at the extension too.
    fn lacks_parameters(&mut self, ast: &ast::Extend, scope: &TypeScope) -> bool {
        let TypeKind::Named(path, args) = &ast.ty.kind else {
            return false;
        };
        if !args.is_empty() || !ast.generics.is_empty() || path.parts.len() != 1 {
            return false;
        }
        let name = path.parts[0];
        let Some(Def::Type(def)) = self.lookup(scope.module, name.name).map(|e| e.def) else {
            return false;
        };
        let params: Vec<String> = self
            .type_params(def)
            .iter()
            .map(|p| p.name.to_string())
            .collect();
        if params.is_empty() {
            return false;
        }
        // The editor learns which type is meant.
        self.type_name(path, scope);
        let params = format!("<{}>", params.join(", "));
        let file = name.span.file;
        let before = self
            .text(Span::new(file, 0, name.span.start))
            .trim_end()
            .len() as u32;
        self.report(
            Diagnostic::error(
                "type.arguments",
                ast.ty.span,
                format!(
                    "`{}` is generic, and an `extend` names its type parameters",
                    name.name
                ),
            )
            .fix_edits(
                FixStatus::Certain,
                format!("write `extend{params} {}{params}`", name.name),
                vec![
                    Edit {
                        span: Span::new(file, before, before),
                        text: params.clone(),
                    },
                    Edit {
                        span: name.span.at_end(),
                        text: params,
                    },
                ],
            ),
        );
        true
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
    pub fn member(
        &mut self,
        of: ExtendId,
        name: Ident,
        kind: MemberKind,
        def: DefinitionId,
        is_private: bool,
    ) {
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
            is_private,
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
                    self.member(block, ast.name, kind, def, ast.is_private);
                }
                TypeMember::Computed {
                    docs,
                    is_private,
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
                        self.is_reserved(name.span);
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
                    self.member(block, *name, MemberKind::Computed(func), def, *is_private);
                }
                TypeMember::Const {
                    docs,
                    is_private,
                    decl: ast,
                } => {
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
                        self.member(block, ast.name, MemberKind::Const(id), def, *is_private);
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
                    self.member(
                        block,
                        ast.name,
                        MemberKind::GenericConst(func),
                        def,
                        *is_private,
                    );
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
        info.sig = Some(Arc::new(Sig {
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
                    self.service_defs.insert(ast.name.span, def);
                    self.function(func, &scope, &[], None);
                    // What it does is up to each implementation.
                    self.program.funcs[func].body = FuncBody::None;
                    let methods = &mut self.program.services[id].methods;
                    methods.push(func);
                    (ast.name, ServiceMember::Method(methods.len() as u32 - 1))
                }
                ast::MemberKind::State(decl) | ast::MemberKind::Computed { decl, .. } => {
                    let of = (id, member, decl.name);
                    self.service_value(of, decl.ty.as_ref(), &scope)
                }
                ast::MemberKind::Open { name, ty, .. } => {
                    self.service_value((id, member, *name), Some(ty), &scope)
                }
                _ => continue,
            };
            let Entry::Vacant(free) = self.services[id].members.entry(name.name) else {
                let first = place.ast.members.iter().find_map(|m| match &m.kind {
                    ast::MemberKind::Func(f) if f.name.name == name.name => Some(f.name.span),
                    ast::MemberKind::State(d) | ast::MemberKind::Computed { decl: d, .. }
                        if d.name.name == name.name =>
                    {
                        Some(d.name.span)
                    }
                    ast::MemberKind::Open { name: n, .. } if n.name == name.name => Some(n.span),
                    _ => None,
                });
                self.duplicate_member(name, first.unwrap_or(name.span));
                continue;
            };
            free.insert(new);
        }
    }

    /// A state or computed value of a service.
    fn service_value(
        &mut self,
        (id, member, name): (ServiceId, &'a ast::Member, ast::Ident),
        ty: Option<&'a ast::Type>,
        scope: &TypeScope,
    ) -> (ast::Ident, ServiceMember) {
        let def = self.index.define(
            name.name,
            DefinitionKind::Cell,
            name.span,
            member.docs.as_deref(),
            Some(self.services[id].place.def),
        );
        let ty = match ty {
            Some(ty) => self.written(ty, scope),
            // Found with the value, by the checks for components.
            None => TypeTable::ERROR,
        };
        self.index.definitions[def].meaning = Meaning::Type(ty);
        self.service_cells.insert((id, name.name), def);
        self.service_defs.insert(name.span, def);
        let cells = &mut self.program.services[id].cells;
        cells.push((name.name, ty));
        (name, ServiceMember::Cell(cells.len() as u32 - 1))
    }

    // Constructing

    /// How a struct is made.
    pub fn struct_sig(&mut self, id: StructId) -> Arc<Sig> {
        if let Some(sig) = self.struct_sigs.get(&id) {
            return sig.clone();
        }
        let ast = self.structs[id].ast;
        let ret = self.struct_type(id);
        let declared = &self.program.structs[id];
        let params = declared.fields.iter().zip(&ast.fields);
        let sig = Arc::new(Sig {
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

    /// How a struct is made by an alias with type parameters of its own, such as `type Swap<A, B> = Pair<B, A>`.
    pub fn alias_sig(&mut self, alias: AliasId) -> Option<(StructId, Arc<Sig>)> {
        let (generics, ret) = self.alias(alias);
        let Ty::Struct(id, args) = self.kind(ret).clone() else {
            return None;
        };
        let declared = self.struct_sig(id);
        let types: Vec<TyId> = declared.params.iter().map(|p| p.ty).collect();
        let types = self.subst_all(&types, &args, None).into_iter();
        let sig = Sig {
            name: self.aliases[alias].ast.name.name,
            generics,
            params: types
                .zip(&declared.params)
                .map(|(ty, param)| ParamSig {
                    ty,
                    ..param.clone()
                })
                .collect(),
            this: None,
            ret,
            is_async: false,
        };
        Some((id, Arc::new(sig)))
    }

    /// How a case of an enum is made.
    pub fn case_sig(&mut self, id: EnumId, case: u32) -> Arc<Sig> {
        if let Some(sig) = self.case_sigs.get(&(id, case)) {
            return sig.clone();
        }
        let ast = self.enums[id].ast.map(|ast| &ast.cases[case as usize]);
        let ret = self.enum_type(id);
        let declared = &self.program.enums[id];
        let of = &declared.cases[case as usize];
        let params = of.payload.iter().enumerate();
        let sig = Arc::new(Sig {
            name: of.name,
            generics: declared.generics.clone(),
            params: params
                .map(|(i, (name, ty))| ParamSig {
                    name: name.unwrap_or(Symbol::EMPTY),
                    ty: *ty,
                    has_default: ast.is_some_and(|ast| ast.payload[i].default.is_some()),
                    span: ast.map_or(declared.span, |ast| {
                        let part = &ast.payload[i];
                        part.name.map_or(part.ty.span, |name| name.span)
                    }),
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

/// Whether a function of a type is called on a value. One that is `static mutating` is meant to be.
fn has_self(ast: &ast::Func) -> bool {
    !ast.is_static || ast.is_mutating
}
