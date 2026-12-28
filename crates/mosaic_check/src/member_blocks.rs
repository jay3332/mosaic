//! The signatures of members, in types and in what extends them.

use crate::checker::{Checker, GlobalInfo, GlobalState};
use crate::decl::{
    Def, Extend, ExtendId, FuncInfo, Head, Member, MemberKind, ModuleId, Owner, Sig, Source,
    Visibility,
};
use crate::functions::intrinsic_name;
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::signatures::{has_self, ids};
use crate::syms::sym;
use crate::trait_types::ExtendHead;
use crate::types::TypeScope;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, FuncBody, FuncId, GenericParam, Local, StructId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, ItemKind, TypeKind, TypeMember};
use std::sync::Arc;

impl<'a> Checker<'a> {
    pub(crate) fn blocks(&mut self) {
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
            self.block_members(block, &ast.made, Some(place.def), place.exported);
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

    /// What stands in front of the `{` of an `extend`, except for the trait.
    pub(crate) fn extend_head(&mut self, module: ModuleId, ast: &'a ast::Extend) -> ExtendHead {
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
        ExtendHead {
            generics,
            names,
            ty,
        }
    }

    pub(crate) fn extend(&mut self, module: ModuleId, ast: &'a ast::Extend, exported: bool) {
        let from = self.obligations.len();
        let giver = self.giver_at(ast);
        let head = match giver {
            // Its types were needed before, so its head was looked at then.
            Some(at) => self.head_of_giver(at),
            None => Some(self.extend_head(module, ast)),
        };
        let Some(ExtendHead {
            mut generics,
            names,
            ty,
        }) = head
        else {
            return;
        };
        let implements = match (giver, &ast.implements) {
            (_, None) => None,
            (Some(at), Some(_)) => {
                let args = self.args_of_giver(at);
                // Its bounds can say more now.
                if let Some(head) = self.head_of_giver(at) {
                    generics = head.generics;
                }
                let duties = std::mem::take(&mut self.trait_types.givers[at].duties);
                self.obligations.extend(duties);
                Some(Some((self.trait_types.givers[at].of, args)))
            }
            (None, Some(implements)) => {
                let scope = TypeScope {
                    this: Some(ty),
                    ..self.declared_scope(module, &names)
                };
                let implements = self.trait_ref(implements, &scope, Some(ty));
                self.settle(from, &mut generics);
                Some(implements)
            }
        };
        if ast.implements.is_none() {
            self.settle(from, &mut generics);
        }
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
                TypeMember::Computed { name, .. } | TypeMember::Type { name, .. } => name.name,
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
            .filter(|p| p.is_written())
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
    fn type_definition(&self, ty: TyId) -> Option<DefinitionId> {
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
            of: extend.implements.as_ref().map(|(of, _)| *of),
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
                    let of_trait = self.extends[block].ast;
                    let of_trait = of_trait.is_some_and(|ast| ast.implements.is_some());
                    if generics.is_empty() && !of_trait {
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
                    let from = self.obligations.len();
                    let ret = match &ast.ty {
                        Some(ty) => self.written(ty, &scope),
                        None if of_trait => self.type_from_trait(block, ast.name.name),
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
                    let mut generics = generics.clone();
                    self.settle(from, &mut generics);
                    let func = self.value_func(
                        Symbol::new(&type_name),
                        ast.name,
                        block,
                        def,
                        exported,
                        Source::Value(&ast.value),
                        generics,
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
                TypeMember::Type { .. } => {}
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
}
