//! What every declaration looks like from outside: type parameters, fields, parameters and results.

use std::collections::hash_map::Entry;
use std::sync::Arc;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    Case, ContextId, EnumId, Field, FuncBody, FuncId, GenericParam, GlobalId, ServiceId, StructId,
    TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind};

use crate::checker::{Checker, ServiceMember};
use crate::comps::second_member;
use crate::comps::services::member_name;
use crate::decl::{AliasId, FuncInfo, OpaqueDeclId, Owner, ParamSig, Sig, TypeParams};
use crate::index::{DefinitionKind, Meaning};
use crate::types::TypeScope;

macro_rules! ids {
    ($table:expr, $id:ident) => {
        (0..$table.len()).map(|i| $id(i as u32))
    };
}
pub(crate) use ids;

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
        self.kinds_of_components();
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
            let (mut params, names) = self.written_generics(&place.ast.generics, &outer);
            let mut names = names.to_vec();
            for (param, def) in self.params_of_trait(id) {
                names.push((param.name, def));
                params.push(param);
            }
            self.program.traits[id].generics = params;
            self.trait_names.push(TypeParams::from(names));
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
        self.find_givers();
        // Those of traits come first, because every other bound says what the types of its trait have.
        for id in ids!(self.traits, TraitId) {
            self.bounds_of_trait(id);
        }
        for (of, generics, scope) in waiting {
            if generics.iter().all(|g| g.bounds.is_empty()) {
                continue;
            }
            let mut params = self.generics_of(of).clone();
            self.bounds(generics, &mut params, &scope);
            *self.generics_of(of) = params;
        }
    }

    fn generics_of(&mut self, of: GenericsOf) -> &mut Vec<GenericParam> {
        match of {
            GenericsOf::Struct(id) => &mut self.program.structs[id].generics,
            GenericsOf::Enum(id) => &mut self.program.enums[id].generics,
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
        let ty = ast.number_type.as_ref().map(|ty| self.written(ty, &scope));
        self.program.enums[id].numbers = self.numbers_of(ast, ty);
        let mut generics = std::mem::take(&mut self.program.enums[id].generics);
        self.settle(from, &mut generics);
        self.program.enums[id].cases = cases;
        self.program.enums[id].generics = generics;
        // Those of a header get their numbers from there, and what is wrong with them is said there.
        if self.program.enums[id].foreign.is_none() {
            self.case_numbers(ast, ty);
        }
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
            of: Some(id),
        };
        let generics = self.program.traits[id].generics.clone();
        let mut methods: Vec<FuncId> = Vec::new();
        for member in &place.ast.members {
            let ast = match member {
                ast::TraitMember::Func(ast) => ast,
                ast::TraitMember::Const(ast) => {
                    let func = self.trait_const(id, ast, &scope, &generics);
                    self.trait_member(id, &mut methods, func, ast.name);
                    continue;
                }
                ast::TraitMember::Type(_) => continue,
            };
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
            let is_sign = ast::is_sign(ast.name.name.as_str());
            let sig = self.sig(func);
            let same = methods.iter().copied().find(|m| {
                let other = self.sig(*m);
                let on = (this, generics.len());
                other.name == ast.name.name
                    && (!is_sign || self.signs_overlap((&other, on.0, on.1), (&sig, on.0, on.1)))
            });
            if let Some(same) = same {
                let first = self.program.funcs[same].span;
                if is_sign {
                    let there = self.sig(same);
                    let twice =
                        self.twice(place.ast.name.name.as_str(), &there, ast.name.span, first);
                    self.report(twice);
                    continue;
                }
                self.duplicate_member(ast.name, first);
                continue;
            }
            self.trait_method(id, &mut methods, func, ast.name.name);
        }
        self.program.traits[id].methods = methods;
        self.follows_from_type(id);
    }

    /// Adds something with a name of its own to a trait.
    fn trait_member(&mut self, of: TraitId, methods: &mut Vec<FuncId>, func: FuncId, name: Ident) {
        let same = methods.iter().find(|m| self.sig(**m).name == name.name);
        match same {
            Some(same) => {
                let first = self.program.funcs[*same].span;
                self.duplicate_member(name, first);
            }
            None => self.trait_method(of, methods, func, name.name),
        }
    }

    fn trait_method(&mut self, of: TraitId, methods: &mut Vec<FuncId>, func: FuncId, name: Symbol) {
        let place = (of, methods.len() as u32);
        self.trait_methods.entry(name).or_default().push(place);
        methods.push(func);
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
                let mut names = place.ast.members.iter().filter_map(member_name);
                let first = names.find(|n| n.name == name.name).unwrap_or(name);
                self.report(second_member("service", name, first.span));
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
                    is_mutating: false,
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
                    is_mutating: false,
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
    Opaque(OpaqueDeclId),
}

/// Whether a function of a type is called on a value. One that is `static mutating` is meant to be.
pub(crate) fn has_self(ast: &ast::Func) -> bool {
    !ast.is_static || ast.is_mutating
}
