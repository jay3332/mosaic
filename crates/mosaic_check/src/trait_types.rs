//! Types that belong to a trait: `type Item` in the trait, `type Item = string` in the `extend`, and `S.Item` for a type
//! parameter `S: Source`.
//!
//! For the rest of the compiler they are type parameters that nobody writes. A trait has one for each of its types, behind the
//! written ones, and a bound `S: Source` gives `S.Item` to the declaration that has it, behind its own. So
//! `func first<S: Source>(of: S) -> S.Item?` is what `func first<S: Source<I>, I>(of: S) -> I?` would be, and what `S.Item` is
//! follows from `S`. The name of such a parameter has a dot in it, which no written one has.

use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{GenericParam, Origin, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, ItemKind, TraitMember, TypeKind, TypeMember};

use crate::checker::{Checker, each_part};
use crate::decl::{Def, ExtendId, ModuleId, Source, TypeParams};
use crate::hash::Set;
use crate::index::{DefinitionId, DefinitionKind};
use crate::look::{Choice, ChoiceKind};
use crate::members::Env;
use crate::shared::added;
use crate::text::{is_inside, list_of_names};
use crate::types::{Obligation, TypeScope};

/// How deep types that are given may lead to others. What is deeper can't be made anyway.
const DEEP: usize = 60;

/// A type that a trait has, also through the traits of its types: `Item`, and `Item.Key` if `Item` has a trait with a `Key`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TraitType {
    pub path: Symbol,
    pub def: DefinitionId,
    /// Which type it belongs to, of which trait, and its place among the type arguments of that trait. Nothing for the trait's
    /// own types.
    pub from: Option<(Parent, TraitId, u32)>,
    /// It belongs to a type parameter of the trait: `S.Item` in `trait Convert<S: Source>`.
    pub of_param: bool,
}

/// The type that another one belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Parent {
    /// `Self`, for the types of a trait above.
    This,
    /// A type parameter that is written, by its number.
    Param(u32),
    /// Another one of the same list.
    Type(usize),
}

/// What is known of the types of a trait.
#[derive(Clone)]
pub(crate) enum TraitTypes {
    /// They are being looked for. A trait that asks for itself comes back here.
    Open,
    Known(Arc<[TraitType]>),
}

/// An `extend` with a trait that has types.
#[derive(Clone)]
pub(crate) struct Giver<'a> {
    pub module: ModuleId,
    pub ast: &'a ast::Extend,
    pub of: TraitId,
    head: Option<ExtendHead>,
    is_open: bool,
    args: GiverArgs,
    /// What its types must have, for when everything is known.
    pub duties: Vec<Obligation>,
}

#[derive(Clone)]
enum GiverArgs {
    New,
    Open,
    Known(Vec<TyId>),
}

/// What stands in front of the `{` of an `extend`, except for the trait.
#[derive(Clone)]
pub(crate) struct ExtendHead {
    pub generics: Vec<GenericParam>,
    pub names: TypeParams,
    pub ty: TyId,
}

/// Everything about the types of traits that is found on the way.
#[derive(Clone, Default)]
pub(crate) struct TypesOfTraits<'a> {
    known: crate::hash::Map<TraitId, TraitTypes>,
    /// What a bound says about a type, `S: Source<Item = int>`: by the definition of the type parameter or trait, and the path behind it.
    /// Each with the definition in the trait, as two traits can have a type with the same name.
    given: crate::hash::Map<(DefinitionId, Symbol), Vec<(TyId, DefinitionId)>>,
    /// The paths of [`Self::given`] for each definition.
    paths: crate::hash::Map<DefinitionId, Vec<Symbol>>,
    pub givers: Vec<Giver<'a>>,
    of_trait: crate::hash::Map<TraitId, Vec<usize>>,
    by_place: crate::hash::Map<Span, usize>,
    /// What a trait says that its type parameters and types are when nobody else does, by the place of the type.
    defaults: crate::hash::Map<Span, TyId>,
    /// Traits whose bounds are done, or being done.
    bounded: crate::hash::Set<TraitId>,
    /// The traits that a trait needs, with their type arguments.
    pub above: crate::hash::Map<TraitId, Vec<(TraitId, Vec<TyId>)>>,
}

fn first_of(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}

fn joined(before: &str, path: &str) -> Symbol {
    match before.is_empty() {
        true => Symbol::new(path),
        false => Symbol::new(&format!("{before}.{path}")),
    }
}

/// What a bound says about the types of its trait.
struct Said<'a> {
    given: Vec<(Ident, &'a ast::Type)>,
    asked: Vec<(Ident, &'a [ast::Type])>,
}

fn said(bound: &ast::Type) -> Said<'_> {
    let (mut given, mut asked) = (Vec::new(), Vec::new());
    if let TypeKind::Named(_, args) = &bound.kind {
        for arg in args {
            match &arg.kind {
                TypeKind::Given(name, ty) => given.push((*name, &**ty)),
                TypeKind::Asked(name, bounds) => asked.push((*name, &bounds[..])),
                _ => {}
            }
        }
    }
    Said { given, asked }
}

impl<'a> Checker<'a> {
    /// The trait that a path names, if there is one. Reports nothing.
    fn quiet_trait(&mut self, bound: &ast::Type, module: ModuleId) -> Option<TraitId> {
        let TypeKind::Named(path, _) = &bound.kind else {
            return None;
        };
        let (first, rest) = path.parts.split_first()?;
        let mut def = self.lookup(module, first.name)?.def;
        for part in rest {
            def = self.names_in(def.inside()?).get(&part.name)?.def;
        }
        match def {
            Def::Trait(id) => Some(id),
            _ => None,
        }
    }

    /// How many type parameters of a trait are written.
    pub fn written_params(&self, of: TraitId) -> usize {
        self.traits[of].map_or(0, |place| place.ast.generics.len())
    }

    /// The types of a trait, in the order of its type parameters.
    pub fn types_of_trait(&mut self, of: TraitId) -> Arc<[TraitType]> {
        let Some(place) = self.traits[of] else {
            return Arc::from([]);
        };
        match self.trait_types.known.get(&of) {
            Some(TraitTypes::Known(types)) => return types.clone(),
            Some(TraitTypes::Open) => {
                let name = place.ast.name;
                self.report(
                    Diagnostic::error(
                        "trait.cycle",
                        name.span,
                        format!("the trait `{}` asks for itself", name.name),
                    )
                    .note("neither a trait above it nor a trait of its types can lead back to it, because then nothing could have it"),
                );
                let none: Arc<[TraitType]> = Arc::from([]);
                self.trait_types
                    .known
                    .insert(of, TraitTypes::Known(none.clone()));
                return none;
            }
            None => {}
        }
        self.trait_types.known.insert(of, TraitTypes::Open);
        let mut out = Vec::new();
        for member in &place.ast.members {
            let TraitMember::Type(ast) = member else {
                continue;
            };
            let def = self.index.define(
                ast.name.name,
                DefinitionKind::TypeParam,
                ast.name.span,
                ast.docs.as_deref(),
                Some(place.def),
            );
            if out.iter().any(|t: &TraitType| t.path == ast.name.name) {
                let mut names = place.ast.members.iter().map(TraitMember::name);
                let first = names.find(|n| n.name == ast.name.name);
                self.duplicate_member(ast.name, first.map_or(ast.name.span, |n| n.span));
                continue;
            }
            let at = out.len();
            out.push(TraitType {
                path: ast.name.name,
                def,
                from: None,
                of_param: false,
            });
            let name = ast.name.name;
            self.types_of_bounds(
                &mut out,
                Parent::Type(at),
                name.as_str(),
                &ast.bounds,
                place.module,
            );
        }
        self.types_of_bounds(&mut out, Parent::This, "", &place.ast.above, place.module);
        for (i, param) in place.ast.generics.iter().enumerate() {
            let (parent, name) = (Parent::Param(i as u32), param.name.name);
            self.types_of_bounds(&mut out, parent, name.as_str(), &param.bounds, place.module);
        }
        if let Some(TraitTypes::Known(_)) = self.trait_types.known.get(&of) {
            // It has asked for itself, which is said. Its own types are there all the same, so that nothing more is said about their names.
            out.retain(|ty: &TraitType| ty.from.is_none());
        }
        let types: Arc<[TraitType]> = out.into();
        self.trait_types
            .known
            .insert(of, TraitTypes::Known(types.clone()));
        types
    }

    /// Adds the types that something has through its bounds.
    fn types_of_bounds(
        &mut self,
        out: &mut Vec<TraitType>,
        parent: Parent,
        before: &str,
        bounds: &'a [ast::Type],
        module: ModuleId,
    ) {
        for bound in bounds {
            self.types_of_bound(out, parent, before, bound, module);
        }
    }

    fn types_of_bound(
        &mut self,
        out: &mut Vec<TraitType>,
        parent: Parent,
        before: &str,
        bound: &'a ast::Type,
        module: ModuleId,
    ) {
        let Some(of) = self.quiet_trait(bound, module) else {
            return;
        };
        // `trait Add<T: Add<T>>`: nothing follows from it that isn't known.
        let is_open = matches!(self.trait_types.known.get(&of), Some(TraitTypes::Open));
        if is_open && matches!(parent, Parent::Param(_)) {
            return;
        }
        let types = self.types_of_trait(of);
        let written = self.written_params(of) as u32;
        let said = said(bound);
        let of_param = match parent {
            Parent::This => false,
            Parent::Param(_) => true,
            Parent::Type(at) => out[at].of_param,
        };
        for (i, ty) in types.iter().enumerate().filter(|(_, t)| !t.of_param) {
            let first = first_of(ty.path.as_str());
            if said.given.iter().any(|(name, _)| name.name == *first) {
                continue;
            }
            let path = joined(before, ty.path.as_str());
            // `T: Ranked + Named`, where `Ranked` needs `Named` itself.
            let has_it = |t: &TraitType| t.path == path && t.def == ty.def;
            if written == 0 && out.iter().any(has_it) {
                continue;
            }
            let at = out.len();
            out.push(TraitType {
                path,
                def: ty.def,
                from: Some((parent, of, written + i as u32)),
                of_param,
            });
            for (name, bounds) in said.asked.iter().copied() {
                if name.name == ty.path {
                    self.types_of_bounds(out, Parent::Type(at), path.as_str(), bounds, module);
                }
            }
        }
    }

    /// The type parameters that follow from the bounds of the written ones, which are those from `first` on.
    pub fn hidden_params(
        &mut self,
        generics: &'a [ast::Generic],
        first: usize,
        module: ModuleId,
    ) -> Vec<(GenericParam, DefinitionId)> {
        let mut all = Vec::new();
        for (i, param) in generics.iter().enumerate() {
            let parent = Parent::Param((first + i) as u32);
            self.types_of_bounds(
                &mut all,
                parent,
                param.name.name.as_str(),
                &param.bounds,
                module,
            );
        }
        self.as_params(&all, first + generics.len())
    }

    /// The type parameters of a trait for its types, which stand behind the written ones.
    pub fn params_of_trait(&mut self, of: TraitId) -> Vec<(GenericParam, DefinitionId)> {
        let types = self.types_of_trait(of);
        let types: Vec<TraitType> = types
            .iter()
            .map(|ty| match ty.of_param {
                true => *ty,
                false => TraitType {
                    path: joined("Self", ty.path.as_str()),
                    ..*ty
                },
            })
            .collect();
        self.as_params(&types, self.written_params(of))
    }

    fn as_params(&self, types: &[TraitType], first: usize) -> Vec<(GenericParam, DefinitionId)> {
        let params = types.iter().map(|ty| {
            let origin = match ty.from {
                Some((Parent::Param(param), of, index)) => Origin::Of { param, of, index },
                Some((Parent::Type(at), of, index)) => Origin::Of {
                    param: (first + at) as u32,
                    of,
                    index,
                },
                Some((Parent::This, ..)) | None => Origin::Own,
            };
            let param = GenericParam {
                name: ty.path,
                bounds: Vec::new(),
                origin,
            };
            (param, ty.def)
        });
        params.collect()
    }

    // Bounds

    /// Finds the bounds of the types of a trait, and what the traits above it are given.
    pub fn bounds_of_trait(&mut self, of: TraitId) {
        let Some(place) = self.traits[of] else {
            return;
        };
        if !self.trait_types.bounded.insert(of) {
            return;
        }
        let mut params = self.program.traits[of].generics.clone();
        let this = self.ty(Ty::SelfTy);
        let scope = TypeScope {
            module: place.module,
            names: self.trait_names[of].clone(),
            this: Some(this),
            of: Some(of),
        };
        self.bounds(&place.ast.generics, &mut params, &scope);
        for at in 0..place.ast.generics.len() {
            self.default_param(of, at);
        }
        for member in &place.ast.members {
            let TraitMember::Type(ast) = member else {
                continue;
            };
            let name = joined("Self", ast.name.name.as_str());
            let Some(at) = scope.names.iter().position(|(n, _)| *n == name) else {
                continue;
            };
            if let Some(default) = &ast.default {
                self.default_of(of, default, at);
            }
            let root = (place.def, "Self");
            self.bounds_at(at, root, name, &ast.bounds, &mut params, &scope);
        }
        let mut above = Vec::new();
        for bound in &place.ast.above {
            let root = (place.def, "Self");
            if let Some((id, args)) =
                self.bound(None, root, Symbol::new("Self"), bound, &mut params, &scope)
            {
                above.push((id, args));
            }
        }
        // Those above these, too.
        let mut at = 0;
        while let Some((id, args)) = above.get(at).cloned() {
            for (next, theirs) in self.traits_above(id) {
                let next = (next, self.subst_all(&theirs, &args, Some(this)));
                if !above.contains(&next) {
                    above.push(next);
                }
            }
            at += 1;
        }
        self.trait_types.above.insert(of, above);
        self.program.traits[of].generics = params;
    }

    /// The traits that a type needs to have a trait, for its own type parameters.
    pub fn traits_above(&self, of: TraitId) -> Vec<(TraitId, Vec<TyId>)> {
        let above = self.trait_types.above.get(&of);
        above.cloned().unwrap_or_default()
    }

    /// Adds the bounds of the type parameter with the number `at`. `root` is the definition of the written one that it belongs
    /// to, with its name, and `name` the whole name.
    pub fn bounds_at(
        &mut self,
        at: usize,
        root: (DefinitionId, &str),
        name: Symbol,
        bounds: &'a [ast::Type],
        params: &mut [GenericParam],
        scope: &TypeScope,
    ) {
        for bound in bounds {
            match self.bound(Some(at), root, name, bound, params, scope) {
                Some((id, args)) => {
                    let own = self.ty(Ty::Param(at as u32, name));
                    let mut all = vec![(id, args.clone())];
                    for (above, theirs) in self.traits_above(id) {
                        all.push((above, self.subst_all(&theirs, &args, Some(own))));
                    }
                    for one in all {
                        if !params[at].bounds.contains(&one) {
                            params[at].bounds.push(one);
                        }
                    }
                }
                None => {
                    self.unbound.insert((scope.module, name));
                }
            }
        }
    }

    /// The trait of a bound with all its type arguments. `at` is the type parameter that has the bound, or nothing for `Self`.
    fn bound(
        &mut self,
        at: Option<usize>,
        root: (DefinitionId, &str),
        name: Symbol,
        bound: &'a ast::Type,
        params: &mut [GenericParam],
        scope: &TypeScope,
    ) -> Option<(TraitId, Vec<TyId>)> {
        let own = match at {
            Some(at) => self.ty(Ty::Param(at as u32, name)),
            None => self.ty(Ty::SelfTy),
        };
        let (id, mut args) = self.trait_ref(bound, scope, Some(own))?;
        let types = self.types_of_trait(id);
        let said = said(bound);
        self.are_types_of(id, &said, &types);
        // Also one without open types can say what a type of the traits above is.
        self.bounds_of_trait(id);
        let written = args.len();
        // The path behind the name of the written one: `Item` of `S.Item`.
        let before = name.as_str().strip_prefix(root.1).unwrap_or_default();
        let before = before.trim_start_matches('.').to_owned();
        // The same trait can be there for other operands: `T: Multiply<float> + Multiply<Rate>`.
        let nth = at.map_or(0, |at| {
            let same = params[at].bounds.iter().filter(|(of, _)| *of == id);
            same.count()
        });
        for ty in types.iter() {
            let path = ty.path.as_str();
            let here = joined(&before, path);
            let mut given = said.given.iter().copied();
            let given = given.find(|(n, _)| n.name == *first_of(path));
            if ty.of_param {
                let arg = self.behind_arg(ty, written, &args, scope);
                args.push(arg.unwrap_or(TypeTable::ERROR));
                continue;
            }
            let arg = match given {
                Some((n, written)) if n.name == ty.path => Some(self.written(written, scope)),
                Some(_) => match ty.from {
                    Some((Parent::Type(parent), of, index)) => {
                        let parent = args[written + parent];
                        let theirs = self.types_given(parent, of, scope, 0);
                        theirs.and_then(|args| args.get(index as usize).copied())
                    }
                    _ => None,
                },
                None => {
                    let full = joined(name.as_str(), path);
                    let same = scope.names.iter().enumerate();
                    let mut same = same.filter(|(_, (n, def))| *n == full && *def == ty.def);
                    let found = same.clone().nth(nth).or_else(|| same.next());
                    found
                        .map(|(i, _)| i)
                        .map(|i| self.ty(Ty::Param(i as u32, full)))
                }
            };
            if given.is_some() {
                self.give(root.0, here, arg.unwrap_or(TypeTable::ERROR), ty.def);
            }
            args.push(arg.unwrap_or(TypeTable::ERROR));
        }
        // What the trait says about its types holds for these.
        let theirs = self.program.traits[id].generics.clone();
        for (param, arg) in theirs.iter().zip(args.clone()).skip(written) {
            let Ty::Param(i, _) = *self.kind(arg) else {
                continue;
            };
            for (of, bound_args) in &param.bounds {
                let bound = (*of, self.subst_all(bound_args, &args, Some(own)));
                let bounds = &mut params[i as usize].bounds;
                if !bounds.contains(&bound) {
                    bounds.push(bound);
                }
            }
        }
        if let Some(place) = self.traits[id] {
            let paths = self.trait_types.paths.get(&place.def);
            for path in paths.cloned().unwrap_or_default() {
                let given = self.trait_types.given.get(&(place.def, path)).cloned();
                for (ty, def) in given.unwrap_or_default() {
                    let ty = self.subst(ty, &args, Some(own));
                    self.give(root.0, joined(&before, path.as_str()), ty, def);
                }
            }
        }
        for (n, bounds) in said.asked.iter().copied() {
            let which = types.iter().position(|ty| ty.path == n.name);
            let Some(which) = which else {
                continue;
            };
            if let Ty::Param(i, full) = *self.kind(args[written + which]) {
                self.bounds_at(i as usize, root, full, bounds, params, scope);
            }
        }
        Some((id, args))
    }

    /// The bounds of a type with the same trait, where those that only differ in what they say about its types are one:
    /// `S: Source + Lines` asks for `Source` twice if `Lines` is a `Source<Item = string>`, and `S.Item` is a string.
    pub fn once_each(&mut self, own: TyId, of: TraitId, all: Vec<Vec<TyId>>) -> Vec<Vec<TyId>> {
        if all.len() < 2 {
            return all;
        }
        let written = self.written_params(of);
        let types = self.types_of_trait(of);
        let name = match self.kind(own) {
            Ty::Param(_, name) => *name,
            _ => Symbol::new("Self"),
        };
        let is_open = |this: &Self, at: usize, ty: TyId| {
            let path = types
                .get(at)
                .map(|ty| joined(name.as_str(), ty.path.as_str()));
            matches!(this.kind(ty), Ty::Param(_, n) if Some(*n) == path)
        };
        let mut kept: Vec<Vec<TyId>> = Vec::new();
        for args in all {
            let same = kept.iter_mut().find(|other| {
                let hidden = other[written..].iter().zip(&args[written..]).enumerate();
                let mut hidden = hidden
                    .map(|(at, (a, b))| a == b || is_open(self, at, *a) || is_open(self, at, *b));
                other[..written] == args[..written] && hidden.all(|fits| fits)
            });
            let Some(same) = same else {
                kept.push(args);
                continue;
            };
            for (at, (old, new)) in same.iter_mut().zip(args).skip(written).enumerate() {
                if is_open(self, at, *old) {
                    *old = new;
                }
            }
        }
        kept
    }

    /// `S.Item` of a trait with a type parameter `S`, from its type arguments so far.
    fn behind_arg(
        &mut self,
        ty: &TraitType,
        written: usize,
        args: &[TyId],
        scope: &TypeScope,
    ) -> Option<TyId> {
        let (parent, of, index) = ty.from?;
        let parent = match parent {
            Parent::Param(at) => *args.get(at as usize)?,
            Parent::Type(at) => *args.get(written + at)?,
            Parent::This => return None,
        };
        let theirs = self.types_given(parent, of, scope, 0)?;
        theirs.get(index as usize).copied()
    }

    fn give(&mut self, root: DefinitionId, path: Symbol, ty: TyId, def: DefinitionId) {
        let all = self.trait_types.given.entry((root, path)).or_default();
        if all.is_empty() {
            self.trait_types.paths.entry(root).or_default().push(path);
        }
        // The bounds of a declaration can be read again, and know more then.
        let missing = TypeTable::ERROR;
        if ty == missing && all.iter().any(|(_, of)| *of == def) {
            return;
        }
        all.retain(|(known, of)| *of != def || *known != missing);
        if !all.contains(&(ty, def)) {
            all.push((ty, def));
        }
    }

    /// Reports names in the `< >` of a trait that aren't those of its types.
    fn are_types_of(&mut self, of: TraitId, said: &Said<'a>, types: &[TraitType]) {
        let names = said.given.iter().map(|(name, _)| *name);
        for name in names.chain(said.asked.iter().map(|(name, _)| *name)) {
            match types.iter().find(|ty| ty.path == name.name) {
                Some(ty) => self.index.refer(name.span, ty.def),
                None => self.no_such_type(of, name),
            }
        }
    }

    /// Reports `Source<int>` for a trait that has one type and no type parameters. False if it is something else.
    pub fn names_its_type(&mut self, of: TraitId, bound: &ast::Type) -> bool {
        let types = self.types_of_trait(of);
        let own: Vec<&TraitType> = types.iter().filter(|t| t.from.is_none()).collect();
        let (TypeKind::Named(_, args), [only]) = (&bound.kind, &own[..]) else {
            return false;
        };
        let [arg] = &args[..] else {
            return false;
        };
        let trait_name = self.program.traits[of].name;
        self.report(
            Diagnostic::error(
                "type.arguments",
                arg.span,
                format!(
                    "`{trait_name}` has no type parameters, and its type `{}` is named",
                    only.path
                ),
            )
            .fix(
                FixStatus::Certain,
                format!("write `{} =` in front of it", only.path),
                Span::new(arg.span.file, arg.span.start, arg.span.start),
                format!("{} = ", only.path),
            ),
        );
        true
    }

    fn no_such_type(&mut self, of: TraitId, name: Ident) {
        let types = self.types_of_trait(of);
        let own = types.iter().filter(|ty| !ty.path.as_str().contains('.'));
        let own: Vec<Symbol> = own.map(|ty| ty.path).collect();
        let trait_name = self.program.traits[of].name;
        let mut diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("the trait `{trait_name}` has no type `{}`", name.name),
        );
        if !own.is_empty() {
            diagnostic = diagnostic.note(format!("it has {}", list_of_names(own.iter())));
        }
        self.report(diagnostic);
    }

    /// Warns of `trait Source<T>` with a function that has a name: a type can have it only once, so `T` follows from the type.
    pub fn follows_from_type(&mut self, of: TraitId) {
        let Some(place) = self.traits[of] else {
            return;
        };
        let named = place.ast.members.iter().find(|member| match member {
            TraitMember::Func(func) => !ast::is_sign(func.name.name.as_str()),
            TraitMember::Const(_) => true,
            TraitMember::Type(_) => false,
        });
        let Some(named) = named.map(TraitMember::name) else {
            return;
        };
        for param in &place.ast.generics {
            let (name, trait_name) = (param.name, place.ast.name.name);
            self.report(
                Diagnostic::warning(
                    "trait.parameter",
                    name.span,
                    format!(
                        "a type can have `{trait_name}` only once, so `{}` follows from it",
                        name.name
                    ),
                )
                .label(named.span, "no type can have two members with this name")
                .note(format!(
                    "write `type {0}` in the trait and `type {0} = …` in each `extend`; for `T: {trait_name}` it is `T.{0}` then",
                    name.name
                )),
            );
        }
    }

    // What types give

    /// Finds every `extend` that gives types for a trait, before anything needs them.
    pub fn find_givers(&mut self) {
        for module in added!(self.modules) {
            let ast = self.modules[module].ast;
            for item in &ast.items {
                let ItemKind::Extend(extend) = &item.kind else {
                    continue;
                };
                let Some(bound) = &extend.implements else {
                    continue;
                };
                let Some(of) = self.quiet_trait(bound, module) else {
                    continue;
                };
                if self.types_of_trait(of).is_empty() {
                    continue;
                }
                let at = self.trait_types.givers.len();
                self.trait_types.givers.push(Giver {
                    module,
                    ast: extend,
                    of,
                    head: None,
                    is_open: false,
                    args: GiverArgs::New,
                    duties: Vec::new(),
                });
                self.trait_types.of_trait.entry(of).or_default().push(at);
                self.trait_types.by_place.insert(extend.ty.span, at);
            }
        }
    }

    /// The number of an `extend` among those that give types.
    pub fn giver_at(&self, extend: &ast::Extend) -> Option<usize> {
        self.trait_types.by_place.get(&extend.ty.span).copied()
    }

    /// What stands in front of the `{` of one of them. Nothing while it is being looked for.
    pub fn head_of_giver(&mut self, at: usize) -> Option<ExtendHead> {
        let giver = &mut self.trait_types.givers[at];
        if let Some(head) = &giver.head {
            return Some(head.clone());
        }
        if std::mem::replace(&mut giver.is_open, true) {
            return None;
        }
        let (module, ast) = (giver.module, giver.ast);
        let outer = std::mem::take(&mut self.obligations);
        let mut head = self.extend_head(module, ast);
        self.settle(0, &mut head.generics);
        let duties = std::mem::replace(&mut self.obligations, outer);
        let giver = &mut self.trait_types.givers[at];
        giver.duties.extend(duties);
        giver.head = Some(head.clone());
        giver.is_open = false;
        Some(head)
    }

    /// The type arguments that one of them gives its trait: the written ones, and then the types.
    pub fn args_of_giver(&mut self, at: usize) -> Vec<TyId> {
        let giver = &mut self.trait_types.givers[at];
        let (module, ast, of) = (giver.module, giver.ast, giver.of);
        let types = self.types_of_trait(of);
        let written = self.written_params(of);
        let nothing = vec![TypeTable::ERROR; written + types.len()];
        let giver = &mut self.trait_types.givers[at];
        match &giver.args {
            GiverArgs::Known(args) => return args.clone(),
            GiverArgs::Open => {
                giver.args = GiverArgs::Known(nothing.clone());
                let trait_name = self.program.traits[of].name;
                let shown = self.text(ast.ty.span).to_owned();
                self.report(Diagnostic::error(
                    "trait.cycle",
                    ast.ty.span,
                    format!("what `{shown}` gives for the trait `{trait_name}` needs itself"),
                ));
                return nothing;
            }
            GiverArgs::New => giver.args = GiverArgs::Open,
        }
        let Some(head) = self.head_of_giver(at) else {
            return nothing;
        };
        let outer = std::mem::take(&mut self.obligations);
        let scope = TypeScope {
            module,
            names: head.names.clone(),
            this: Some(head.ty),
            of: None,
        };
        let implements = ast.implements.as_ref().expect("it gives types for it");
        let args = self
            .trait_ref(implements, &scope, Some(head.ty))
            .map(|(_, args)| args);
        let mut args = args.unwrap_or_else(|| vec![TypeTable::ERROR; written]);
        let given = said(implements);
        for name in given
            .given
            .iter()
            .map(|(n, _)| *n)
            .chain(given.asked.iter().map(|(n, _)| *n))
        {
            self.report(
                Diagnostic::error(
                    "syntax.misplaced",
                    name.span,
                    format!("what `{}` is stands in the braces", name.name),
                )
                .note(format!("write `type {} = …` between them", name.name)),
            );
        }
        for ty in types.iter() {
            let arg = match ty.from {
                None => self.given_type(ast, of, ty, &args, &scope),
                Some((Parent::Type(parent), of, index)) => {
                    let parent = args[written + parent];
                    let theirs = self.types_given(parent, of, &scope, 0);
                    theirs.and_then(|args| args.get(index as usize).copied())
                }
                Some((Parent::Param(_), ..)) => self.behind_arg(ty, written, &args, &scope),
                Some((Parent::This, above, index)) => {
                    let theirs = self.types_given(head.ty, above, &scope, 0);
                    theirs.and_then(|args| args.get(index as usize).copied())
                }
            };
            args.push(arg.unwrap_or(TypeTable::ERROR));
        }
        let mut generics = head.generics;
        self.settle(0, &mut generics);
        let duties = std::mem::replace(&mut self.obligations, outer);
        let giver = &mut self.trait_types.givers[at];
        giver.duties.extend(duties);
        if let Some(head) = &mut giver.head {
            head.generics = generics;
        }
        if !matches!(giver.args, GiverArgs::Known(_)) {
            giver.args = GiverArgs::Known(args.clone());
        }
        args
    }

    /// What an `extend` says that a type of its trait is, or the default of the trait.
    fn given_type(
        &mut self,
        ast: &'a ast::Extend,
        of: TraitId,
        ty: &TraitType,
        args: &[TyId],
        scope: &TypeScope,
    ) -> Option<TyId> {
        let written = ast.members.iter().find_map(|member| match member {
            TypeMember::Type {
                name, ty: given, ..
            } if name.name == ty.path => Some((*name, given)),
            _ => None,
        });
        if let Some((name, given)) = written {
            self.index.refer(name.span, ty.def);
            return Some(self.written(given, scope));
        }
        let place = self.traits[of]?;
        let default = place.ast.members.iter().find_map(|member| match member {
            TraitMember::Type(own) if own.name.name == ty.path => own.default.as_ref(),
            _ => None,
        })?;
        let known = args.len();
        let default = self.default_of(of, default, known);
        Some(self.subst(default, args, scope.this))
    }

    /// What a type parameter of a trait is when nobody writes it, with the type parameters in front of it and `Self`.
    pub fn default_param(&mut self, of: TraitId, at: usize) -> Option<TyId> {
        let default = self.traits[of]?.ast.generics.get(at)?.default.as_ref()?;
        Some(self.default_of(of, default, at))
    }

    /// A type that a trait gives itself. It can name the first `known` type parameters.
    fn default_of(&mut self, of: TraitId, default: &'a ast::Type, known: usize) -> TyId {
        if let Some(ty) = self.trait_types.defaults.get(&default.span) {
            return *ty;
        }
        self.trait_types
            .defaults
            .insert(default.span, TypeTable::ERROR);
        let place = self.traits[of].expect("it is written");
        let this = self.ty(Ty::SelfTy);
        let names = &self.trait_names[of];
        let scope = TypeScope {
            module: place.module,
            names: TypeParams::from(&names[..known.min(names.len())]),
            this: Some(this),
            of: Some(of),
        };
        let text = self.text(default.span);
        let is_later =
            |(name, _): &(Symbol, DefinitionId)| name.as_str().trim_start_matches("Self.") == text;
        if names.iter().skip(known).any(is_later) {
            let message = format!("`{text}` stands behind this, so nothing is known about it here");
            self.report(
                Diagnostic::error("name.unknown", default.span, message)
                    .note("what is there when nobody says it can only name what stands before it"),
            );
            return TypeTable::ERROR;
        }
        let outer = std::mem::take(&mut self.obligations);
        let ty = self.written(default, &scope);
        self.obligations = outer;
        self.trait_types.defaults.insert(default.span, ty);
        ty
    }

    /// The type arguments with which a type has a trait, the types of the trait last. For the heads of declarations, where the
    /// implementations aren't known yet: `scope` says what the type parameters around have.
    pub fn types_given(
        &mut self,
        ty: TyId,
        of: TraitId,
        scope: &TypeScope,
        depth: usize,
    ) -> Option<Vec<TyId>> {
        let types = self.types_of_trait(of);
        let written = self.written_params(of);
        if depth > DEEP {
            return None;
        }
        match *self.kind(ty) {
            Ty::Error => return Some(vec![ty; written + types.len()]),
            Ty::Param(_, name) => {
                let parts = types.iter().map(|ty| {
                    let found = self.part_of_param(name, ty.path.as_str(), scope);
                    found
                        .into_iter()
                        .find(|(_, def)| def.is_none_or(|def| def == ty.def))
                });
                let parts: Option<Vec<TyId>> = parts.map(|p| p.map(|(ty, _)| ty)).collect();
                let mut args = vec![TypeTable::ERROR; written];
                args.extend(parts?);
                return Some(args);
            }
            Ty::SelfTy => {
                let name = crate::syms::sym().self_type;
                let parts = types.iter().map(|ty| {
                    let found = self.part_of_param(name, ty.path.as_str(), scope);
                    found.into_iter().next().map(|(ty, _)| ty)
                });
                let parts: Option<Vec<TyId>> = parts.collect();
                let mut args = vec![TypeTable::ERROR; written];
                args.extend(parts?);
                return Some(args);
            }
            _ => {}
        }
        for at in self
            .trait_types
            .of_trait
            .get(&of)
            .cloned()
            .unwrap_or_default()
        {
            let Some(head) = self.head_of_giver(at) else {
                continue;
            };
            let mut found = vec![None; head.generics.len()];
            if head.ty == TypeTable::ERROR || !self.unify(head.ty, ty, &mut found) {
                continue;
            }
            let args = self.args_of_giver(at);
            self.fill_types(&head.generics, &mut found, scope, depth + 1);
            let found: Vec<TyId> = found
                .into_iter()
                .map(|ty| ty.unwrap_or(TypeTable::ERROR))
                .collect();
            return Some(self.subst_all(&args, &found, None));
        }
        match self.kind(ty) {
            Ty::Refined(id) => {
                let base = self.program.refined[*id].base;
                self.types_given(base, of, scope, depth + 1)
            }
            _ => None,
        }
    }

    /// Finds the type parameters that follow from others, in the heads of declarations.
    pub fn fill_types(
        &mut self,
        generics: &[GenericParam],
        found: &mut [Option<TyId>],
        scope: &TypeScope,
        depth: usize,
    ) {
        for i in 0..generics.len() {
            if let (Origin::Of { param, of, index }, None) = (generics[i].origin, found[i])
                && let Some(ty) = found[param as usize]
                && let Some(args) = self.types_given(ty, of, scope, depth)
            {
                found[i] = args.get(index as usize).copied();
            }
        }
    }

    /// The same in code, where the implementations are known.
    pub fn fill_params(
        &mut self,
        generics: &[GenericParam],
        found: &mut [Option<TyId>],
        env: &Env,
    ) {
        for i in 0..generics.len() {
            if let (Origin::Of { param, of, index }, None) = (generics[i].origin, found[i])
                && let Some(ty) = found[param as usize]
            {
                let ways = match self.has_error(ty) {
                    true => Vec::new(),
                    false => self.every_implementation(ty, of, env),
                };
                // Its written type arguments say which one, if there are several.
                let bounds = generics[param as usize].bounds.iter();
                let wanted = bounds.filter(|(id, args)| {
                    let own = args.get(index as usize).map(|arg| self.kind(*arg));
                    *id == of && matches!(own, Some(Ty::Param(n, _)) if *n as usize == i)
                });
                let wanted = wanted.map(|(_, args)| args.clone()).next();
                let known: Vec<TyId> = found
                    .iter()
                    .map(|ty| ty.unwrap_or(TypeTable::ERROR))
                    .collect();
                let written = self.written_params(of);
                let mut ways = ways.into_iter();
                let way = match wanted {
                    Some(wanted) => {
                        let wanted = self.subst_all(&wanted[..written], &known, None);
                        ways.find(|way| {
                            let mut pairs = wanted.iter().zip(way);
                            pairs.all(|(a, b)| a == b || *a == TypeTable::ERROR)
                        })
                    }
                    None => ways.next(),
                };
                found[i] = way.and_then(|way| way.get(index as usize).copied());
            }
        }
    }

    // Names

    /// The type `path` of a type parameter or of `Self`, for each trait that has one. Without a definition if a bound says what it is.
    fn part_of_param(
        &mut self,
        name: Symbol,
        path: &str,
        scope: &TypeScope,
    ) -> Vec<(TyId, Option<DefinitionId>)> {
        let full = joined(name.as_str(), path);
        let mut found = Vec::new();
        for (i, (n, def)) in scope.names.iter().enumerate() {
            if *n == full {
                found.push((i as u32, *def));
            }
        }
        let mut found: Vec<(TyId, Option<DefinitionId>)> = found
            .into_iter()
            .map(|(i, def)| (self.ty(Ty::Param(i, full)), Some(def)))
            .collect();
        let whole = full.as_str();
        let first = first_of(whole);
        let root = match first == crate::syms::sym().self_type.as_str() {
            true => scope
                .of
                .and_then(|of| self.traits[of])
                .map(|place| place.def),
            false => {
                let mut names = scope.names.iter().rev();
                names.find(|(n, _)| *n == *first).map(|(_, def)| *def)
            }
        };
        if let (Some(root), Some((_, behind))) = (root, whole.split_once('.')) {
            let key = (root, Symbol::new(behind));
            let given = self.trait_types.given.get(&key).cloned();
            let given = given.unwrap_or_default();
            // `L: Lines + Source`, where `Lines` is a `Source<Item = int>`: the same type, and one of both says what it is.
            found.retain(|(_, def)| !given.iter().any(|(_, of)| Some(*of) == *def));
            found.extend(given.into_iter().map(|(ty, def)| (ty, Some(def))));
        }
        found
    }

    /// The types that a type has under a name, by its traits, with the definitions.
    pub fn types_named(
        &mut self,
        ty: TyId,
        name: Symbol,
        scope: &TypeScope,
    ) -> Vec<(TyId, Option<DefinitionId>)> {
        match *self.kind(ty) {
            Ty::Param(_, param) => return self.part_of_param(param, name.as_str(), scope),
            Ty::SelfTy => {
                let this = crate::syms::sym().self_type;
                return self.part_of_param(this, name.as_str(), scope);
            }
            Ty::Error => return vec![(ty, None)],
            _ => {}
        }
        let mut found = Vec::new();
        let mut traits: Vec<TraitId> = self.trait_types.of_trait.keys().copied().collect();
        traits.sort_unstable_by_key(|of| of.0);
        for of in traits {
            let types = self.types_of_trait(of);
            let Some(at) = types
                .iter()
                .position(|t| t.path == name && t.from.is_none())
            else {
                continue;
            };
            let written = self.written_params(of);
            if let Some(args) = self.types_given(ty, of, scope, 0) {
                found.push((args[written + at], Some(types[at].def)));
            }
        }
        found
    }

    /// `Item` alone, in a trait that has it or in an `extend` with this trait.
    pub fn type_alone(&mut self, name: Symbol, scope: &TypeScope) -> Option<(TyId, DefinitionId)> {
        let (this, of) = (scope.this?, scope.of?);
        let types = self.types_of_trait(of);
        let own = types.iter().find(|t| t.path == name && t.from.is_none())?;
        let found = self.types_named(this, name, scope);
        let (ty, _) = found
            .into_iter()
            .find(|(_, def)| def.is_none_or(|def| def == own.def))?;
        Some((ty, own.def))
    }

    /// `S.Item`, `Words.Item` and `S.Item.Key`: nothing if the path begins with something else.
    pub fn type_behind(&mut self, path: &ast::Path, scope: &TypeScope) -> Option<Option<TyId>> {
        let (first, rest) = path.parts.split_first()?;
        if rest.is_empty() {
            return None;
        }
        let param = scope.names.iter().rposition(|(n, _)| *n == first.name);
        let mut at = if first.name == crate::syms::sym().self_type {
            scope.this?
        } else if let Some(i) = param {
            self.index.refer(first.span, scope.names[i].1);
            self.ty(Ty::Param(i as u32, first.name))
        } else if let Some((alone, def)) = self.type_alone(first.name, scope) {
            self.index.refer(first.span, def);
            alone
        } else {
            let Some(Def::Type(def)) = self.lookup(scope.module, first.name).map(|e| e.def) else {
                return None;
            };
            if !self.type_params(def).is_empty() {
                return None;
            }
            if let Some(def) = self.definition_of(Def::Type(def)) {
                self.index.refer(first.span, def);
            }
            self.applied(def, Vec::new())
        };
        for name in rest {
            match self.one_type_named(at, *name, scope) {
                Some(ty) => at = ty,
                None => return Some(None),
            }
        }
        Some(Some(at))
    }

    /// The type that a type has under a name. Reports it if there is none, or more than one.
    fn one_type_named(&mut self, ty: TyId, name: Ident, scope: &TypeScope) -> Option<TyId> {
        if self.is_here(name.span) {
            self.types_behind_here(ty, scope);
        }
        if name.name == Symbol::EMPTY {
            return None;
        }
        let found = self.types_named(ty, name.name, scope);
        if let Some((found, def)) = found.first().copied() {
            if let Some(def) = def {
                self.index.refer(name.span, def);
            }
            if found_twice(&found_types(&self.types_named(ty, name.name, scope))) {
                let shown = self.show(ty);
                self.report(
                    Diagnostic::error(
                        "trait.unclear_type",
                        name.span,
                        format!("`{shown}` has two types with the name `{}`", name.name),
                    )
                    .note(format!(
                        "a type parameter of its own says which one is meant: `<K, T: Stored<{} = K> + …>`",
                        name.name
                    )),
                );
                return None;
            }
            return (found != TypeTable::ERROR).then_some(found);
        }
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("`{shown}` has no type `{}`", name.name),
        );
        let others = self.type_names(ty, scope);
        if let [only] = others[..] {
            diagnostic = diagnostic.note(format!("it has `{only}`")).fix(
                FixStatus::Likely,
                format!("use `{only}`"),
                name.span,
                only.as_str(),
            );
        } else if !others.is_empty() {
            diagnostic = diagnostic.note(format!("it has {}", list_of_names(others.iter())));
        } else if matches!(self.kind(ty), Ty::Param(..)) {
            diagnostic = diagnostic.note(format!(
                "a type parameter has the types of its traits: `trait Source {{ type {} }}` and `<{shown}: Source>`",
                name.name
            ));
        }
        self.report(diagnostic);
        None
    }

    /// The types behind a type, when an editor asks what can follow its dot.
    fn types_behind_here(&mut self, ty: TyId, scope: &TypeScope) {
        let mut choices = Vec::new();
        for name in self.type_names(ty, scope) {
            if let Some((found, definition)) = self.types_named(ty, name, scope).first().copied() {
                choices.push(Choice {
                    name,
                    kind: ChoiceKind::Type,
                    ty: Some(found),
                    definition,
                    origin: crate::look::Origin::Member,
                });
            }
        }
        self.found_here(None, choices);
    }

    /// The names of the types that a type has by its traits.
    pub fn type_names(&mut self, ty: TyId, scope: &TypeScope) -> Vec<Symbol> {
        let mut names: Vec<Symbol> = Vec::new();
        let prefix = match *self.kind(ty) {
            Ty::Param(_, param) => param,
            Ty::SelfTy => crate::syms::sym().self_type,
            _ => {
                let mut traits: Vec<TraitId> = self.trait_types.of_trait.keys().copied().collect();
                traits.sort_unstable_by_key(|of| of.0);
                for of in traits {
                    if self.types_given(ty, of, scope, 0).is_some() {
                        let types = self.types_of_trait(of);
                        for own in types.iter().filter(|t| t.from.is_none()) {
                            // `Add` and `Subtract` both have an `Output`.
                            if !names.contains(&own.path) {
                                names.push(own.path);
                            }
                        }
                    }
                }
                return names;
            }
        };
        for (name, _) in scope.names.iter() {
            let behind = name.as_str().strip_prefix(prefix.as_str());
            if let Some(behind) = behind.and_then(|b| b.strip_prefix('.'))
                && !behind.contains('.')
            {
                names.push(Symbol::new(behind));
            }
        }
        names
    }

    // Whether everything is there

    /// Checks what an `extend` gives for the types of its trait, and whether the type has the traits above.
    pub fn given_types_fit(&mut self, block: ExtendId, wrong: &Set<ExtendId>) {
        let extend = &self.extends[block];
        let (Some((of, args)), Some(ast)) = (extend.implements.clone(), extend.ast) else {
            return;
        };
        let (this, args) = (extend.ty, &args[..]);
        let env = &Env {
            module: extend.module,
            generics: extend.generics.clone().into(),
            this_trait: None,
        };
        if wrong.contains(&block) {
            return;
        }
        let types = self.types_of_trait(of);
        let written = self.written_params(of);
        let trait_name = self.program.traits[of].name;
        let shown = self.show(this);
        for member in &ast.members {
            if let TypeMember::Type { name, .. } = member {
                let is_own = |t: &TraitType| t.path == name.name && t.from.is_none();
                if !types.iter().any(is_own) {
                    self.no_such_type(of, *name);
                }
            }
        }
        let theirs = self.program.traits[of].generics.clone();
        for (i, ty) in types.iter().enumerate().filter(|(_, t)| t.from.is_none()) {
            let mut members = ast.members.iter();
            let place = members.find_map(|member| match member {
                TypeMember::Type {
                    name, ty: given, ..
                } if name.name == ty.path => Some(given.span),
                _ => None,
            });
            let arg = args[written + i];
            if place.is_none() && !self.has_default_type(of, ty.path) {
                self.missing_type(ast, of, (written + i, ty), args, this);
                continue;
            }
            if self.has_error(arg) {
                continue;
            }
            for (bound, bound_args) in &theirs[written + i].bounds {
                let bound_args = self.subst_all(bound_args, args, Some(this));
                if self.implements(arg, *bound, &bound_args, env) {
                    continue;
                }
                let at = place.unwrap_or(ast.ty.span);
                let name = self.show_trait(*bound, &bound_args);
                let given = self.show(arg);
                let diagnostic = Diagnostic::error(
                    "generic.bound",
                    at,
                    format!(
                        "`{}` must have the trait `{name}`, and `{given}` doesn't",
                        ty.path
                    ),
                )
                .label(
                    self.index.definitions[ty.def].span,
                    format!("`{trait_name}` asks for it here"),
                );
                let how = self.how_to_have(diagnostic, arg, (*bound, &bound_args), at, env);
                self.report(how);
            }
        }
        for (above, above_args) in self.traits_above(of) {
            let above_args = self.subst_all(&above_args, args, Some(this));
            if above_args.iter().any(|arg| self.has_error(*arg))
                || self.implements(this, above, &above_args, env)
            {
                continue;
            }
            let at = ast.implements.as_ref().map_or(ast.ty.span, |t| t.span);
            let name = self.show_trait(above, &above_args);
            let diagnostic = Diagnostic::error(
                "generic.bound",
                at,
                format!(
                    "`{trait_name}` asks for the trait `{name}`, and `{shown}` doesn't have it"
                ),
            );
            let line = match ast.generics.is_empty()
                && self.has_all_of(this, above, &above_args, env)
            {
                true => self.extend_beside(ast, above, format!("extend {shown}: {name} {{}}"), env),
                false => None,
            };
            self.report(match line {
                Some((line, edits)) => {
                    diagnostic.fix_edits(FixStatus::Certain, format!("write `{line}`"), edits)
                }
                None => diagnostic.note(format!(
                    "it is given apart from this one: `extend {shown}: {name} {{ … }}`"
                )),
            });
        }
    }

    /// Whether a type has everything that a trait asks for already, so that an empty `extend` gives it.
    fn has_all_of(&mut self, ty: TyId, of: TraitId, args: &[TyId], env: &Env) -> bool {
        if !self.types_of_trait(of).is_empty() {
            return false;
        }
        let methods = self.program.traits[of].methods.clone();
        methods.into_iter().all(|method| {
            let is_there = match self.funcs[method].source {
                Source::Func(ast) => ast.body.is_some(),
                Source::Value(_) => true,
                _ => false,
            };
            let want = self.sig(method);
            if is_there || !ast::is_sign(want.name.as_str()) {
                return is_there;
            }
            let operand = want.params.first().map(|p| p.ty);
            let operand = operand.map(|o| self.subst(o, args, Some(ty)));
            let ret = self.subst(want.ret, args, Some(ty));
            let signs = self.sign_funcs(ty, want.name, want.params.len(), false, env);
            signs.iter().any(|s| s.operand == operand && s.ret == ret)
        })
    }

    /// The changes that write a line behind an `extend` and import the trait in it.
    fn extend_beside(
        &mut self,
        ast: &ast::Extend,
        of: TraitId,
        line: String,
        env: &Env,
    ) -> Option<(String, Vec<Edit>)> {
        let place = self.definition_of(Def::Trait(of))?;
        let mut edits = self.reach(env.module, self.program.traits[of].name, place)?;
        let items = &self.project.parsed(ast.ty.span.file).module.items;
        let item = items.iter().find(|i| is_inside(ast.ty.span, i.span))?;
        edits.push(Edit {
            span: item.span.at_end(),
            text: format!("\n{line}"),
        });
        Some((line, edits))
    }

    /// Why a function of an `extend` must have a type that the trait writes with types of its own.
    pub fn because_of_types(
        &self,
        params: &[GenericParam],
        ty: TyId,
        args: &[TyId],
    ) -> Option<String> {
        let mut said = Vec::new();
        for (i, param) in params.iter().enumerate() {
            if param.origin == Origin::Own && self.names_param(ty, i) {
                let shown = self.show(*args.get(i)?);
                let name = param.name.as_str().trim_start_matches("Self.");
                said.push(format!("`{name}` is `{shown}` here"));
            }
        }
        (!said.is_empty()).then(|| said.join(", and "))
    }

    /// Whether a type of a declaration has its type parameter with this number in it.
    pub fn names_param(&self, ty: TyId, param: usize) -> bool {
        if let Ty::Param(i, _) = self.kind(ty) {
            return *i as usize == param;
        }
        let mut found = false;
        each_part(self.kind(ty), &mut |part| {
            found = found || self.names_param(part, param);
        });
        found
    }

    fn has_default_type(&self, of: TraitId, name: Symbol) -> bool {
        self.traits[of].is_some_and(|place| {
            place.ast.members.iter().any(|member| {
                matches!(member, TraitMember::Type(own) if own.name.name == name && own.default.is_some())
            })
        })
    }

    /// Reports a type that an `extend` doesn't give, with what its functions say about it.
    fn missing_type(
        &mut self,
        ast: &'a ast::Extend,
        of: TraitId,
        (param, ty): (usize, &TraitType),
        args: &[TyId],
        this: TyId,
    ) {
        let shown = self.show(this);
        let trait_name = self.program.traits[of].name;
        let mut diagnostic = Diagnostic::error(
            "trait.missing_member",
            ast.ty.span,
            format!("`{shown}` doesn't say what `{}` is", ty.path),
        )
        .label(
            self.index.definitions[ty.def].span,
            format!("`{trait_name}` asks for it here"),
        );
        if let Some(found) = self.said_by_functions(of, param, args, this) {
            let found = self.show(found);
            diagnostic = self.with_given(diagnostic, FixStatus::Certain, ast, ty.path, &found);
        }
        self.report(diagnostic);
    }

    /// Offers `type Item = int` in an `extend`, behind the brace that opens it.
    pub fn with_given(
        &self,
        diagnostic: Diagnostic,
        status: FixStatus,
        ast: &ast::Extend,
        name: Symbol,
        found: &str,
    ) -> Diagnostic {
        let file = ast.ty.span.file;
        let from = ast
            .implements
            .as_ref()
            .map_or(ast.ty.span.end, |t| t.span.end);
        let text = &self.project.sources.file(file).text;
        let Some(brace) = text[from as usize..].find('{') else {
            return diagnostic;
        };
        let at = from + brace as u32 + 1;
        let rest = text[at as usize..].lines().next();
        let rest = rest.unwrap_or_default().trim();
        let given = format!("type {name} = {found}");
        let line = match rest {
            "" => format!("\n  {given}"),
            "}" => format!(" {given}"),
            _ if rest.starts_with("//") => format!("\n  {given}\n "),
            _ => format!(" {given};"),
        };
        diagnostic.fix(
            status,
            format!("write `{given}`"),
            Span::new(file, at, at),
            line,
        )
    }

    /// What the functions of a type say that a type of the trait is.
    fn said_by_functions(
        &mut self,
        of: TraitId,
        param: usize,
        args: &[TyId],
        this: TyId,
    ) -> Option<TyId> {
        let head = self.head(this)?;
        for method in self.program.traits[of].methods.clone() {
            let want = self.sig(method);
            let members = self.by_name.get(&(head, want.name)).cloned();
            for member in members.unwrap_or_default() {
                let Some(func) = self.members[member].kind.func() else {
                    continue;
                };
                let have = self.sig(func);
                if have.params.len() != want.params.len() {
                    continue;
                }
                // What is unknown stays a type parameter, and the rest is what is given.
                let mut known = Vec::with_capacity(args.len());
                for (i, arg) in args.iter().enumerate() {
                    known.push(match *arg == TypeTable::ERROR {
                        true => self.ty(Ty::Param(i as u32, Symbol::EMPTY)),
                        false => *arg,
                    });
                }
                let mut found = vec![None; args.len().max(want.generics.len())];
                let theirs = want.params.iter().map(|p| p.ty).chain([want.ret]);
                let own = have.params.iter().map(|p| p.ty).chain([have.ret]);
                for (their, own) in theirs.zip(own).collect::<Vec<_>>() {
                    let their = self.subst(their, &known, Some(this));
                    self.unify(their, own, &mut found);
                }
                if let Some(ty) = found[param]
                    && !self.has_error(ty)
                {
                    return Some(ty);
                }
            }
        }
        None
    }
}

fn found_types(found: &[(TyId, Option<DefinitionId>)]) -> Vec<TyId> {
    found.iter().map(|(ty, _)| *ty).collect()
}

fn found_twice(found: &[TyId]) -> bool {
    found.iter().any(|ty| *ty != found[0])
}
