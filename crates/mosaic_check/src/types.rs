//! Types as they are written.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{GenericParam, Origin, RefinedId, StructId, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, TypeKind};

use crate::checker::Checker;
use crate::decl::{
    AliasId, AliasState, Def, Entry, FuncInfo, Inside, ModuleId, Owner, Place, Structural, TypeDef,
    TypeParams,
};
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::suggest::{Use, foreign};
use crate::syms::sym;
use crate::text::{count_of, similar};

/// What the names in a type can mean, besides the names of the module.
#[derive(Clone)]
pub(crate) struct TypeScope {
    pub module: ModuleId,
    /// Type parameters by position.
    pub names: TypeParams,
    /// What `Self` is.
    pub this: Option<TyId>,
    /// The trait around it, whose types can be named alone: in the trait itself, and in an `extend` with it.
    pub of: Option<TraitId>,
}

impl TypeScope {
    pub fn module(module: ModuleId) -> Self {
        Self {
            module,
            names: TypeParams::from([]),
            this: None,
            of: None,
        }
    }
}

/// Type arguments that must have traits. Looked at when all implementations are known.
#[derive(Clone)]
pub(crate) struct Obligation {
    pub duty: Duty,
    /// The type parameters around it, which say what their traits are.
    pub generics: Vec<GenericParam>,
    /// The trait around it, which `Self` has.
    pub this_trait: Option<TraitId>,
}

#[derive(Clone)]
pub(crate) enum Duty {
    /// The key of a map.
    Key(TyId, Span),
    /// The item of a set.
    Item(TyId, Span),
    /// The arguments of a declared type, with their places.
    Applied(TypeDef, Vec<TyId>, Vec<Span>),
}

impl<'a> Checker<'a> {
    /// The type that is written, or [`TypeTable::ERROR`] after a report.
    pub fn written(&mut self, ty: &'a ast::Type, scope: &TypeScope) -> TyId {
        let id = self.written_kind(ty, scope);
        self.report_too_large(ty.span);
        self.notes.written(ty, scope.module, &scope.names);
        id
    }

    fn written_kind(&mut self, ty: &'a ast::Type, scope: &TypeScope) -> TyId {
        match &ty.kind {
            TypeKind::Error => TypeTable::ERROR,
            TypeKind::Optional(inner) => {
                let id = self.written(inner, scope);
                match id {
                    TypeTable::ERROR => id,
                    TypeTable::VOID | TypeTable::NEVER => {
                        self.void_part(inner.span, id, "an optional");
                        TypeTable::ERROR
                    }
                    _ => self.optional(id),
                }
            }
            TypeKind::Tuple(parts) => {
                let mut ids = Vec::with_capacity(parts.len());
                for part in parts {
                    let id = self.written(part, scope);
                    if matches!(id, TypeTable::VOID | TypeTable::NEVER) {
                        self.void_part(part.span, id, "a tuple");
                        ids.push(TypeTable::ERROR);
                    } else {
                        ids.push(id);
                    }
                }
                self.ty(Ty::Tuple(ids))
            }
            TypeKind::Func {
                is_async,
                params,
                ret,
                ..
            } => {
                let params = params.iter().map(|p| self.written(p, scope)).collect();
                let ret = self.written(ret, scope);
                self.ty(Ty::Func {
                    is_async: *is_async,
                    params,
                    ret,
                })
            }
            TypeKind::Fixed(of) => {
                let item = self.written(&of.item, scope);
                let count = of.count.whole_number().unwrap_or_default();
                self.fixed(item, of.item.span, count, &of.alias, scope.module)
            }
            TypeKind::Named(path, args) => self.named(ty.span, path, args, scope),
            TypeKind::Given(name, _) | TypeKind::Asked(name, _) => {
                self.report(
                    Diagnostic::error(
                        "type.not_a_type",
                        ty.span,
                        format!("only a trait can be told what its type `{}` is", name.name),
                    )
                    .note("in the bound of a type parameter: `<S: Source<Item = int>>`"),
                );
                TypeTable::ERROR
            }
        }
    }

    /// `T[4]`: `List<T> where self.count == 4`, the same type wherever it is written.
    fn fixed(
        &mut self,
        item: TyId,
        at: Span,
        count: i128,
        alias: &'a ast::Alias,
        module: ModuleId,
    ) -> TyId {
        if item == TypeTable::ERROR {
            return item;
        }
        if matches!(item, TypeTable::VOID | TypeTable::NEVER) {
            self.void_part(at, item, "a list");
            return TypeTable::ERROR;
        }
        if let Some(known) = self.fixed_lists.get(&(item, count)) {
            return *known;
        }
        if self.has_params(item) {
            let shown = self.show(item);
            self.report(
                Diagnostic::error(
                    "type.fixed",
                    at,
                    format!("a list of `{shown}` can't have a fixed length, because `{shown}` stands for different types"),
                )
                .note(format!(
                    "`List<{shown}>` can have any length, and `T[{count}]` a type that is known, such as `float32[{count}]`"
                )),
            );
            return TypeTable::ERROR;
        }
        let name = self.fixed_name(item, count);
        let base = self.ty(Ty::List(item));
        let place = Place {
            ast: alias,
            module,
            exported: true,
            def: self.index.define(
                name,
                DefinitionKind::Refinement,
                alias.name.span,
                None,
                None,
            ),
        };
        let condition = alias.condition.as_ref().map_or(at, |c| c.span);
        let ty = self.push_refined(place, name, base, condition, u32::try_from(count).ok());
        self.fixed_lists.insert((item, count), ty);
        ty
    }

    /// `T[4]` as it is written. The number of the outer list stands first: `T[4][3]` is four lists of three.
    fn fixed_name(&self, item: TyId, count: i128) -> Symbol {
        let mut inner = item;
        let mut counts = format!("[{count}]");
        while let Ty::Refined(id) = self.kind(inner) {
            let refined = &self.program.refined[*id];
            let (Some(count), Ty::List(item)) = (refined.count, self.kind(refined.base)) else {
                break;
            };
            counts = format!("{counts}[{count}]");
            inner = *item;
        }
        let shown = self.show(inner);
        Symbol::new(&match self.kind(inner) {
            Ty::Func { .. } => format!("({shown}){counts}"),
            _ => format!("{shown}{counts}"),
        })
    }

    /// How many items the lists of a type have, if the type says it: 4 for `int[4]`, also below other conditions.
    pub fn fixed_count(&self, mut ty: TyId) -> Option<i128> {
        while let Ty::Refined(id) = self.kind(ty) {
            let refined = &self.program.refined[*id];
            if let Some(count) = refined.count {
                return Some(count.into());
            }
            ty = refined.base;
        }
        None
    }

    /// The condition of a refinement type as text.
    pub fn condition_text(&self, id: RefinedId) -> String {
        let condition = self.refined[id].ast.condition.as_ref();
        let text = condition.map_or("", |c| self.text(c.span));
        match self.program.refined[id].count {
            Some(count) => format!("self.count == {count}"),
            None => text.to_owned(),
        }
    }

    fn void_part(&mut self, span: Span, ty: TyId, of: &str) {
        let name = self.show(ty);
        self.report(Diagnostic::error(
            "type.void",
            span,
            format!("`{name}` has no values, so it can't be part of {of}"),
        ));
    }

    fn named(
        &mut self,
        span: Span,
        path: &'a ast::Path,
        args: &'a [ast::Type],
        scope: &TypeScope,
    ) -> TyId {
        let Some(def) = self.type_name(path, scope) else {
            for arg in args {
                self.written(arg, scope);
            }
            return TypeTable::ERROR;
        };
        let name = path.parts[path.parts.len() - 1];
        let def = match def {
            TypeName::Param(ty) => {
                if !args.is_empty() {
                    self.wrong_args(span, name, 0, args.len());
                }
                return ty;
            }
            TypeName::Def(def) => def,
        };
        let mut ids: Vec<TyId> = args.iter().map(|a| self.written(a, scope)).collect();
        let params = self.type_params(def);
        let written = params.iter().filter(|p| p.is_written()).count();
        if written != ids.len() {
            self.wrong_args(span, name, written, ids.len());
            return TypeTable::ERROR;
        }
        if written < params.len() {
            let mut found: Vec<Option<TyId>> = ids.iter().copied().map(Some).collect();
            found.resize(params.len(), None);
            self.fill_types(&params, &mut found, scope, 0);
            ids = found
                .into_iter()
                .map(|ty| ty.unwrap_or(TypeTable::ERROR))
                .collect();
        }
        if matches!(def, TypeDef::List | TypeDef::Map | TypeDef::Set) {
            for (id, arg) in ids.iter().zip(args) {
                if matches!(*id, TypeTable::VOID | TypeTable::NEVER) {
                    self.void_part(arg.span, *id, "a collection");
                    return TypeTable::ERROR;
                }
            }
        }
        if matches!(
            def,
            TypeDef::Component | TypeDef::Plain(TypeTable::VIEW_REF)
        ) && !self.allows_views
        {
            let mut diagnostic = Diagnostic::error(
                "spec.outside",
                span,
                format!("only parameters of functions for specs can be a `{}`", name.name),
            )
            .note("it stands for something finished on the screen, which a `spec` makes statements about");
            if let TypeDef::Component = def {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "use `View`, which is what a component shows",
                    span,
                    "View",
                );
            }
            self.report(diagnostic);
            return TypeTable::ERROR;
        }
        if matches!(def, TypeDef::Plain(TypeTable::VIEW))
            && name.name.as_str() == crate::body::TEXT_PART
            && self.allows_part != Some(span)
        {
            self.report(
                Diagnostic::error(
                    "text.children",
                    span,
                    "only a property of a component can be a `TextPart`",
                )
                .fix(FixStatus::Likely, "use `View`", span, "View")
                .note("it is what stands in the braces of a `Text`: strings and `Span`s"),
            );
            return TypeTable::ERROR;
        }
        let duty = match def {
            TypeDef::Map => Some(Duty::Key(ids[0], args[0].span)),
            TypeDef::Set => Some(Duty::Item(ids[0], args[0].span)),
            TypeDef::List | TypeDef::Plain(_) | TypeDef::Component => None,
            _ if ids.is_empty() => None,
            _ => {
                let mut spans: Vec<Span> = args.iter().map(|a| a.span).collect();
                for param in &params[spans.len()..] {
                    // What is wrong with `S.Item` is wrong with what is given for `S`.
                    spans.push(match param.origin {
                        Origin::Of { param, .. } => spans[param as usize],
                        _ => span,
                    });
                }
                Some(Duty::Applied(def, ids.clone(), spans))
            }
        };
        if let Some(duty) = duty {
            let is_self = scope
                .this
                .is_some_and(|this| *self.kind(this) == Ty::SelfTy);
            self.obligations.push(Obligation {
                duty,
                generics: Vec::new(),
                this_trait: scope.of.filter(|_| is_self),
            });
        }
        self.applied(def, ids)
    }

    fn wrong_args(&mut self, span: Span, name: Ident, wanted: usize, given: usize) {
        let message = if wanted == 0 {
            format!("`{}` has no type parameters", name.name)
        } else if given == 0 {
            let example = match wanted {
                // Its events have a type that nobody can write.
                _ if name.name == "TestView" => "E",
                1 => "int",
                _ => "string, int",
            };
            format!(
                "`{}` needs {} in `< >`, as in `{}<{example}>`",
                name.name,
                count_of(wanted, "type"),
                name.name
            )
        } else {
            format!(
                "`{}` has {}, and is given {}",
                name.name,
                count_of(wanted, "type parameter"),
                given
            )
        };
        let mut diagnostic = Diagnostic::error("type.arguments", span, message);
        if given == 0 && name.name == "TestView" {
            diagnostic = diagnostic.note(
                "a view has the events of its component, so a function that takes any of them has a type parameter: `func save<E>(view: TestView<E>)`",
            );
        } else if name.name == sym().self_type {
            diagnostic = diagnostic.note(
                "a trait can't say \"the same type with other items\", so each type has a function of its own for that",
            );
        } else if wanted == 0 && given > 0 {
            let args = Span::new(span.file, name.span.end, span.end);
            diagnostic = diagnostic.fix(FixStatus::Likely, "remove the types in `< >`", args, "");
        }
        self.report(diagnostic);
    }

    /// The type parameters of a declaration.
    pub fn type_params(&mut self, def: TypeDef) -> Vec<GenericParam> {
        let hashable = vec![(Structural::Hashable.id(), Vec::new())];
        let param = |name: &str, bounds: Vec<(TraitId, Vec<TyId>)>| {
            GenericParam::written(Symbol::new(name), bounds)
        };
        match def {
            TypeDef::Struct(id) => self.program.structs[id].generics.clone(),
            TypeDef::Enum(id) => self.program.enums[id].generics.clone(),
            TypeDef::Opaque(id) => self.opaque_decls[id].generics.clone(),
            TypeDef::Alias(id) => self.alias(id).0,
            TypeDef::Plain(_) | TypeDef::Component => Vec::new(),
            TypeDef::List => vec![param("T", Vec::new())],
            TypeDef::Set => vec![param("T", hashable)],
            TypeDef::Map => vec![param("K", hashable), param("V", Vec::new())],
        }
    }

    /// The type that a declaration gives with type arguments, as many as it has parameters.
    pub fn applied(&mut self, def: TypeDef, args: Vec<TyId>) -> TyId {
        let ty = match def {
            TypeDef::Struct(id) => Ty::Struct(id, args),
            TypeDef::Enum(id) => Ty::Enum(id, args),
            TypeDef::Opaque(id) => return self.opaque(id, args),
            TypeDef::Plain(ty) => return ty,
            TypeDef::Component => return TypeTable::VIEW_REF,
            TypeDef::List => Ty::List(args[0]),
            TypeDef::Set => Ty::Set(args[0]),
            TypeDef::Map => Ty::Map(args[0], args[1]),
            TypeDef::Alias(id) => {
                let (_, ty) = self.alias(id);
                return self.subst(ty, &args, None);
            }
        };
        self.ty(ty)
    }

    /// Follows an alias or the base of a refinement type.
    pub fn alias(&mut self, id: AliasId) -> (Vec<GenericParam>, TyId) {
        let decl = &self.aliases[id];
        let (ast, module, def) = (decl.ast, decl.module, decl.def);
        match &decl.state {
            AliasState::Known(generics, ty) => return (generics.clone(), *ty),
            AliasState::Open => {
                self.report(
                    Diagnostic::error(
                        "type.alias_cycle",
                        ast.name.span,
                        format!("`{}` stands for itself", ast.name.name),
                    )
                    .note("follow what it is defined by: it leads back here"),
                );
                self.aliases[id].state = AliasState::Known(Vec::new(), TypeTable::ERROR);
                return (Vec::new(), TypeTable::ERROR);
            }
            AliasState::New => {}
        }
        self.aliases[id].state = AliasState::Open;
        let from = self.obligations.len();
        let (mut generics, names) = self.generics(&ast.generics, &TypeScope::module(module));
        let scope = self.declared_scope(module, &names);
        self.bounds(&ast.generics, &mut generics, &scope);
        let mut ty = match &ast.ty {
            Some(ty) => self.written(ty, &scope),
            None => TypeTable::ERROR,
        };
        if let AliasState::Known(generics, ty) = &self.aliases[id].state {
            // It was found to be a circle on the way.
            return (generics.clone(), *ty);
        }
        self.settle(from, &mut generics);
        if let Some(condition) = &ast.condition {
            if let Some(first) = ast.generics.first() {
                self.report(Diagnostic::error(
                    "type.arguments",
                    first.name.span,
                    format!(
                        "`{}` has a condition, so it can't have type parameters",
                        ast.name.name
                    ),
                ));
                generics.clear();
            }
            if ty != TypeTable::ERROR {
                ty = self.new_refined(id, ty, condition);
            }
        }
        self.index.definitions[def].meaning = Meaning::Type(ty);
        self.aliases[id].state = AliasState::Known(generics.clone(), ty);
        (generics, ty)
    }

    fn new_refined(&mut self, alias: AliasId, base: TyId, condition: &'a ast::Expr) -> TyId {
        let decl = &self.aliases[alias];
        let place = Place {
            ast: decl.ast,
            module: decl.module,
            exported: decl.exported,
            def: decl.def,
        };
        self.push_refined(place, place.ast.name.name, base, condition.span, None)
    }

    fn push_refined(
        &mut self,
        place: Place<&'a ast::Alias>,
        name: Symbol,
        base: TyId,
        condition: Span,
        count: Option<u32>,
    ) -> TyId {
        self.follow_facts = true;
        let next = RefinedId(self.program.refined.len() as u32);
        let func = self.new_func(
            Symbol::new(&format!("{name}.condition")),
            condition,
            FuncInfo::made(place.module, Owner::Condition(next), TypeParams::from([])),
        );
        let refined = self.program.refined.push(mosaic_ir::Refined {
            name,
            base,
            condition: func,
            count,
            span: place.ast.name.span,
        });
        assert_eq!(refined, next);
        self.refined.push(place);
        self.ty(Ty::Refined(refined))
    }

    // Names

    /// What a path in a type means. `None` after a report.
    pub fn type_name(&mut self, path: &ast::Path, scope: &TypeScope) -> Option<TypeName> {
        let name = *path.parts.last()?;
        if path.parts.len() == 1 {
            self.types_here(name.span, scope);
            if name.name == sym().self_type {
                if let Some(this) = scope.this {
                    return Some(TypeName::Param(this));
                }
                self.report(Diagnostic::error(
                    "name.self",
                    name.span,
                    "`Self` is only known in a trait and in an `extend`",
                ));
                return None;
            }
            let params = scope.names.iter().enumerate().rev();
            for (i, (param, def)) in params {
                if *param == name.name {
                    self.index.refer(name.span, *def);
                    return Some(TypeName::Param(self.ty(Ty::Param(i as u32, *param))));
                }
            }
            if let Some((ty, def)) = self.type_alone(name.name, scope) {
                self.index.refer(name.span, def);
                return Some(TypeName::Param(ty));
            }
        } else if let Some(found) = self.type_behind(path, scope) {
            return found.map(TypeName::Param);
        }
        let entry = self.path_entry(path, scope.module, Wanted::Type)?;
        match entry.def {
            Def::Type(def) => Some(TypeName::Def(def)),
            Def::Error => None,
            other => {
                if let Some(behind) = self.behind(name.span, other) {
                    return Some(TypeName::Param(behind));
                }
                if let Some(diagnostic) = self.no_layer_here(other, name.span) {
                    self.report(diagnostic);
                    return None;
                }
                let what = self.what(other);
                let mut diagnostic = Diagnostic::error(
                    "type.not_a_type",
                    name.span,
                    format!("`{}` is {what}, not a type", name.name),
                );
                match other {
                    Def::Trait(_) => {
                        diagnostic = diagnostic.note(format!(
                            "to take every type that has the trait, use a type parameter: `func f<T: {}>(value: T)`",
                            name.name
                        ));
                        // `List<Shape>`
                        let text = &self.project.sources.file(name.span.file).text;
                        let is_item = text[..name.span.start as usize].ends_with('<')
                            && text[name.span.end as usize..].starts_with('>');
                        if is_item {
                            diagnostic = diagnostic.note("for values of several types side by side, declare an enum with a case for each: `case circle(Circle)`");
                        }
                    }
                    Def::Other(id) if self.others[id].is_view() => {
                        let text = &self.project.sources.file(name.span.file).text;
                        let before = text[..name.span.start as usize].trim_end();
                        diagnostic = if before.ends_with("extend") {
                            diagnostic.note("only types can be extended; the functions of a component are among its members")
                        } else {
                            diagnostic
                                .note("components are used as values of the type `View`")
                                .fix(FixStatus::Likely, "use `View`", name.span, "View")
                        };
                    }
                    Def::Other(id) if self.others[id].is_service() => {
                        diagnostic = diagnostic.note(format!(
                            "no function takes or gives one: a test makes its own, as in `let made = {}(…)`, and a function or `const` can give what stands in the parentheses",
                            name.name
                        ));
                    }
                    _ => {}
                }
                self.report(diagnostic);
                None
            }
        }
    }

    /// Looks up `a.b.C` in the modules, for types, traits, services and so on. Reports what isn't found.
    pub fn path_entry(
        &mut self,
        path: &ast::Path,
        module: ModuleId,
        wanted: Wanted,
    ) -> Option<Entry> {
        let (first, rest) = path.parts.split_first()?;
        if wanted != Wanted::Type || !rest.is_empty() {
            self.names_here(first.span, module, wanted);
        }
        let found = match wanted {
            Wanted::Need => self.need(module, first.name),
            Wanted::Type if rest.is_empty() => self.lookup_type(module, first.name),
            _ => self.lookup(module, first.name),
        };
        let Some(mut entry) = found else {
            self.unknown_name(*first, module, wanted, &[], None);
            return None;
        };
        if let Some(def) = self.definition_of(entry.def) {
            self.index.refer(first.span, def);
        }
        for part in rest {
            if let Def::Other(id) = entry.def
                && self.is_event_type(id, part.name)
                && let Some(events) = self.event_enum(id)
            {
                self.index.refer(part.span, self.enums[events].def);
                entry.def = Def::Type(TypeDef::Enum(events));
                continue;
            }
            let Some(inside) = entry.def.inside() else {
                if entry.def == Def::Error {
                    return None;
                }
                let what = self.what(entry.def);
                self.report(Diagnostic::error(
                    "type.unknown_member",
                    part.span,
                    format!(
                        "`{}` is {what}, and has nothing named `{}` that could stand here",
                        self.text(first.span),
                        part.name
                    ),
                ));
                return None;
            };
            entry = self.module_item(inside, *part, module)?;
        }
        Some(entry)
    }

    /// `module.item`, reported if it doesn't exist or isn't exported.
    pub fn module_item(&mut self, inside: Inside, name: Ident, from: ModuleId) -> Option<Entry> {
        self.items_here(inside, name.span, from);
        let found = self.item_in(inside, name.name);
        let found = found.or_else(|| self.renamed_item(inside, name.name));
        let Some(entry) = found else {
            let path = self.path_of(inside);
            let mut diagnostic = Diagnostic::error(
                "import.unknown_item",
                name.span,
                format!("the module `{path}` has no item `{}`", name.name),
            );
            if let Inside::Public(_) = inside
                && let Some((note, now)) = self.known_as_now(inside, name.name)
            {
                diagnostic = diagnostic.note(note);
                if let Some(now) = now {
                    let title = format!("use `{now}`");
                    diagnostic = diagnostic.fix(FixStatus::Certain, title, name.span, now);
                }
            } else if let Some(better) = self.meant_item(inside, name.name.as_str()) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    name.span,
                    better,
                );
            }
            self.report(diagnostic);
            return None;
        };
        if let Inside::Module(owner) = inside
            && owner != from
            && !entry.exported
        {
            self.not_exported(name, owner, entry);
        } else if let Some(def) = self.definition_of(entry.def) {
            self.index.refer(name.span, def);
        }
        Some(entry)
    }

    /// The item of a module that is meant by a name which none of them has.
    fn meant_item(&self, inside: Inside, name: &str) -> Option<&'static str> {
        let names = self.exported_names(inside);
        // `paths.basename(p)` is `paths.name(p)`.
        let elsewhere = foreign(name, Use::Value).and_then(|found| {
            let (_, write) = found.write.split_once('.').unwrap_or(("", found.write));
            let called = write.split('(').next()?;
            names.iter().copied().find(|name| *name == called)
        });
        similar(name, names.iter().copied()).or(elsewhere)
    }

    /// The service or context that a name means where one has to stand: one that the module has, or else one of the library. Other things
    /// with this name only count if there is none.
    pub fn need(&mut self, module: ModuleId, name: Symbol) -> Option<Entry> {
        if !self.is_strict() {
            return self.lookup(module, name);
        }
        let is_need = |def: Def| matches!(def, Def::Service(_) | Def::Context(_));
        let library = self.behind_words.get(&name).copied();
        let library = library.or_else(|| self.known_in(module).get(&name).copied());
        self.lookup_what(module, name, library, is_need)
    }

    /// The same for a type.
    fn lookup_type(&mut self, module: ModuleId, name: Symbol) -> Option<Entry> {
        if !self.is_strict() {
            return self.lookup(module, name);
        }
        let library = self.known_in(module).get(&name).copied();
        self.lookup_what(module, name, library, |def| matches!(def, Def::Type(_)))
    }

    /// Looks up a name, but takes `library` if only that is what is wanted.
    fn lookup_what(
        &mut self,
        module: ModuleId,
        name: Symbol,
        library: Option<Entry>,
        is_it: impl Fn(Def) -> bool,
    ) -> Option<Entry> {
        let own = self.modules[module].names.get(&name);
        let is_own = own.is_none_or(|own| is_it(own.def) || own.def == Def::Error);
        let library = library.filter(|library| is_it(library.def));
        match library.filter(|_| !is_own) {
            Some(library) => Some(library),
            None => {
                let found = self.lookup(module, name);
                found.or(library)
            }
        }
    }

    /// Looks up a name in a module, and then among those that it knows without an import. An import with this name counts as used.
    pub fn lookup(&mut self, module: ModuleId, name: Symbol) -> Option<Entry> {
        let own = self.lookup_own(module, name);
        own.or_else(|| self.known_in(module).get(&name).copied())
    }

    /// Looks up a name among what a module declares and imports.
    pub fn lookup_own(&mut self, module: ModuleId, name: Symbol) -> Option<Entry> {
        if crate::collect::is_reserved(name, self.is_strict()) {
            return None;
        }
        let entry = self.modules[module].names.get(&name).copied()?;
        if let Some(import) = entry.import {
            self.modules[module].imports[import as usize].used = true;
        }
        Some(entry)
    }

    /// What something is, for messages: `a trait`.
    pub fn what(&self, def: Def) -> &'static str {
        match def {
            Def::Error => "something unknown",
            Def::Type(_) => "a type",
            Def::Trait(_) => "a trait",
            Def::Func(id) if self.is_foreign_const(id) => "a constant",
            Def::Func(_) => "a function",
            Def::Const(_) => "a constant",
            Def::Module(_) | Def::Public(_) => "a module",
            Def::Service(_) => "a service",
            Def::Context(_) => "a context",
            Def::Other(id) => self.others[id].what(),
        }
    }

    // Type parameters

    /// Declares the type parameters of a type or a module's function, without their bounds: those that are written, and those
    /// for the types of their traits.
    pub fn generics(
        &mut self,
        generics: &'a [ast::Generic],
        outer: &TypeScope,
    ) -> (Vec<GenericParam>, TypeParams) {
        let (mut params, names) = self.written_generics(generics, outer);
        let hidden = self.hidden_params(generics, outer.names.len(), outer.module);
        if hidden.is_empty() {
            return (params, names);
        }
        let mut names = names.to_vec();
        for (param, def) in hidden {
            names.push((param.name, def));
            params.push(param);
        }
        (params, TypeParams::from(names))
    }

    /// Only those that are written.
    pub fn written_generics(
        &mut self,
        generics: &'a [ast::Generic],
        outer: &TypeScope,
    ) -> (Vec<GenericParam>, TypeParams) {
        let mut names: Vec<(Symbol, DefinitionId)> = outer.names.to_vec();
        let mut params = Vec::new();
        for (i, param) in generics.iter().enumerate() {
            let name = param.name;
            if let Some(same) = generics[..i].iter().find(|p| p.name.name == name.name) {
                self.report(
                    Diagnostic::error(
                        "function.duplicate_parameter",
                        name.span,
                        format!(
                            "there are two type parameters with the name `{}`",
                            name.name
                        ),
                    )
                    .label(same.name.span, "the first one is here"),
                );
            }
            self.check_reserved(name);
            let kind = DefinitionKind::TypeParam;
            let def = self.index.define(name.name, kind, name.span, None, None);
            names.push((name.name, def));
            params.push(GenericParam::written(name.name, Vec::new()));
        }
        (params, TypeParams::from(names))
    }

    /// Finds the bounds of type parameters. `params` ends with those of `generics`, and then those for the types of their traits.
    pub fn bounds(
        &mut self,
        generics: &'a [ast::Generic],
        params: &mut [GenericParam],
        scope: &TypeScope,
    ) {
        if generics.iter().all(|g| g.bounds.is_empty()) {
            return;
        }
        let hidden = params.iter().rev().take_while(|p| !p.is_written());
        let from = params.len() - hidden.count() - generics.len();
        for (at, ast) in (from..).zip(generics) {
            let name = ast.name.name;
            let root = (scope.names[at].1, name.as_str());
            self.bounds_at(at, root, name, &ast.bounds, params, scope);
        }
    }

    /// `Comparable`, `Into<int>`: the trait with the type arguments that are written, without its types. `this` is what has the trait,
    /// for `By = Self`.
    pub fn trait_ref(
        &mut self,
        ty: &'a ast::Type,
        scope: &TypeScope,
        this: Option<TyId>,
    ) -> Option<(TraitId, Vec<TyId>)> {
        let TypeKind::Named(path, args) = &ty.kind else {
            if !matches!(ty.kind, TypeKind::Error) {
                self.report(Diagnostic::error(
                    "type.not_a_type",
                    ty.span,
                    "a trait is needed here, not a type",
                ));
            }
            return None;
        };
        let entry = self.path_entry(path, scope.module, Wanted::Trait)?;
        let name = *path.parts.last()?;
        let id = match entry.def {
            Def::Trait(id) => id,
            Def::Error => return None,
            other => {
                let what = self.what(other);
                self.report(
                    Diagnostic::error(
                        "type.not_a_type",
                        name.span,
                        format!("`{}` is {what}, and a trait is needed here", name.name),
                    )
                    .label(entry.span, "declared here"),
                );
                return None;
            }
        };
        let is_type =
            |ty: &&ast::Type| !matches!(ty.kind, TypeKind::Given(..) | TypeKind::Asked(..));
        let args = args.iter().filter(is_type);
        let mut args: Vec<TyId> = args.map(|a| self.written(a, scope)).collect();
        let wanted = self.written_params(id);
        while args.len() < wanted
            && let Some(default) = self.default_param(id, args.len())
        {
            args.push(self.subst(default, &args, this));
        }
        if wanted != args.len() {
            if !(wanted == 0 && self.names_its_type(id, ty)) {
                self.wrong_args(ty.span, name, wanted, args.len());
            }
            return None;
        }
        Some((id, args))
    }

    /// Gives the obligations that were found since `from` the type parameters around them. A type parameter that is
    /// the key of a map or in a set is hashable without saying so.
    pub fn settle(&mut self, from: usize, generics: &mut [GenericParam]) {
        if generics.is_empty() {
            return;
        }
        let hashable = Structural::Hashable.id();
        for obligation in &self.obligations[from..] {
            if let Duty::Key(ty, _) | Duty::Item(ty, _) = obligation.duty {
                self.hashed_params(ty, &mut |i| {
                    if let Some(param) = generics.get_mut(i as usize)
                        && !param.bounds.iter().any(|(of, _)| *of == hashable)
                    {
                        param.bounds.push((hashable, Vec::new()));
                    }
                });
            }
        }
        for obligation in &mut self.obligations[from..] {
            obligation.generics = generics.to_vec();
        }
    }

    /// Calls `f` for each type parameter that must be hashable for `ty` to be.
    fn hashed_params(&self, ty: TyId, f: &mut dyn FnMut(u32)) {
        match self.kind(ty) {
            Ty::Param(i, _) => f(*i),
            Ty::Optional(t) | Ty::List(t) | Ty::Set(t) => self.hashed_params(*t, f),
            Ty::Tuple(parts) => parts.iter().for_each(|p| self.hashed_params(*p, f)),
            Ty::Map(k, v) => {
                self.hashed_params(*k, f);
                self.hashed_params(*v, f);
            }
            _ => {}
        }
    }

    /// The scope of the inside of a type: its type parameters.
    pub fn declared_scope(&self, module: ModuleId, names: &TypeParams) -> TypeScope {
        TypeScope {
            module,
            names: names.clone(),
            this: None,
            of: None,
        }
    }

    /// `Self` for a struct.
    pub fn struct_type(&mut self, id: StructId) -> TyId {
        let args = params_of(&self.program.structs[id].generics);
        let args = args.into_iter().map(|t| self.ty(t)).collect();
        self.ty(Ty::Struct(id, args))
    }

    /// `Self` for an enum.
    pub fn enum_type(&mut self, id: mosaic_ir::EnumId) -> TyId {
        let args = params_of(&self.program.enums[id].generics);
        let args = args.into_iter().map(|t| self.ty(t)).collect();
        self.ty(Ty::Enum(id, args))
    }
}

/// Type parameters as types, by position.
pub(crate) fn params_of(generics: &[GenericParam]) -> Vec<Ty> {
    let params = generics.iter().enumerate();
    params.map(|(i, g)| Ty::Param(i as u32, g.name)).collect()
}

/// What a name in a type means.
pub enum TypeName {
    /// A type parameter or `Self`.
    Param(TyId),
    Def(TypeDef),
}

/// What kind of thing a name should be, for messages about unknown names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Wanted {
    Type,
    Trait,
    Value,
    /// Something to show: a component, or a function that gives one.
    View,
    Theme,
    /// A service or context.
    Need,
    /// A template or gesture.
    Used,
}
