//! Finding members of types.

use std::sync::Arc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{EnumId, FuncId, GenericParam, StructId, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{Ident, is_sign};

use crate::checker::Checker;
use crate::decl::{Head, Member, MemberId, MemberKind, ModuleId, TypeDef, Visibility};
use crate::syms::sym;

/// Where code stands, as far as types and members are concerned.
#[derive(Clone, Debug)]
pub(crate) struct Env {
    pub module: ModuleId,
    /// Type parameters around the code, whose bounds say what they can do.
    pub generics: Arc<[GenericParam]>,
    /// In a trait, that trait: `Self` has its functions.
    pub this_trait: Option<TraitId>,
}

impl Env {
    pub fn module(module: ModuleId) -> Self {
        Self {
            module,
            generics: Arc::from([]),
            this_trait: None,
        }
    }
}

/// How a member is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Written {
    /// `value.name`, `Type.name`
    Dotted,
    /// `name`, in a function of the type
    Alone,
}

/// A member that a name can mean.
#[derive(Clone, Debug)]
pub(crate) enum Candidate {
    Member {
        id: MemberId,
        /// What the type parameters of its block are, as far as the type says.
        args: Vec<Option<TyId>>,
        /// The type it was found for: `T`, or a base of it.
        on: TyId,
    },
    /// A function of a trait that the type has.
    Trait {
        of: TraitId,
        args: Vec<TyId>,
        method: u32,
        on: TyId,
    },
    /// `value.with(…)`
    With(StructId, TyId),
    /// `E.cases`
    AllCases(EnumId),
    /// `value.name`
    CaseName(EnumId, TyId),
}

/// The type that a type member is looked up in.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TypeOrName {
    Type(TyId),
    /// The name of a type with type parameters, without arguments: `Set` in `Set.from(xs)`.
    Name(TypeDef),
}

impl<'a> Checker<'a> {
    pub fn is_visible(&self, seen: Visibility, from: ModuleId) -> bool {
        match seen {
            Visibility::Everywhere => true,
            Visibility::Users(package) => {
                let own = self.modules[from].package;
                own == package || self.project.depends_on(own, package)
            }
            Visibility::Package(package) => self.modules[from].package == package,
            Visibility::Module(module) => module == from,
        }
    }

    /// A function of the library for values of a type, by its name.
    pub fn func_named(&self, ty: TyId, name: &str) -> Option<FuncId> {
        let found = self.by_name.get(&(self.head(ty)?, Symbol::new(name)))?;
        found.iter().find_map(|m| match self.members[*m].kind {
            MemberKind::Func(func) | MemberKind::Mutating(func) | MemberKind::Computed(func)
                if self.is_std_func(func) =>
            {
                Some(func)
            }
            _ => None,
        })
    }

    /// Whether an enum has no payloads, so that it has `all` and `name`.
    pub fn is_plain_enum(&self, id: EnumId) -> bool {
        let cases = &self.program.enums[id].cases;
        cases.iter().all(|c| c.payload.is_empty())
    }

    /// Members for values, as in `e.name`. Several only if they are functions of the same name.
    pub fn value_members(&mut self, ty: TyId, name: Symbol, env: &Env) -> Vec<Candidate> {
        self.members_for_values(ty, name, Written::Dotted, env)
    }

    /// Members of `self` that a name means by itself. What an extension that the module doesn't see gives needs `self.`, so
    /// that no other file changes what a name means.
    pub fn members_alone(&mut self, this: TyId, name: Symbol, env: &Env) -> Vec<Candidate> {
        self.members_for_values(this, name, Written::Alone, env)
    }

    fn members_for_values(
        &mut self,
        mut ty: TyId,
        name: Symbol,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        loop {
            let found = self.members_on(ty, name, true, written, env);
            if !found.is_empty() {
                return found;
            }
            ty = match self.kind(ty) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ if ty == TypeTable::RATIO => TypeTable::FLOAT,
                _ => return found,
            };
        }
    }

    fn members_on(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        match *self.kind(ty) {
            Ty::Struct(id, _) if values && name == sym().with => {
                return vec![Candidate::With(id, ty)];
            }
            Ty::Enum(id, _) if values && name == sym().name && self.is_plain_enum(id) => {
                return vec![Candidate::CaseName(id, ty)];
            }
            Ty::Enum(id, _) if !values && name == sym().cases && self.is_plain_enum(id) => {
                return vec![Candidate::AllCases(id)];
            }
            _ => {}
        }
        let mut found = Vec::new();
        if let Some(head) = self.head(ty) {
            for id in self.by_name.get(&(head, name)).cloned().unwrap_or_default() {
                let member = self.members[id];
                if member.kind.is_for_values() != values {
                    continue;
                }
                if let Ok(args) = self.applies(&member, Some(ty), written, env) {
                    let on = self.applies_to(&member, &args, ty);
                    found.push(Candidate::Member { id, args, on });
                }
            }
            self.keep_most_specific(&mut found);
        }
        if found.is_empty() {
            found = self.trait_members(ty, name, values, written, env);
        }
        found
    }

    /// Of `extend List<string>` and `extend<T> List<T>`, the first one is meant for a `List<string>`.
    fn keep_most_specific(&self, found: &mut Vec<Candidate>) {
        if found.len() < 2 {
            return;
        }
        let params = |c: &Candidate| match c {
            Candidate::Member { id, .. } => {
                let generics = &self.extends[self.members[*id].of].generics;
                generics.iter().filter(|g| g.is_written()).count()
            }
            _ => 0,
        };
        // Blocks for the same types, with other bounds, give functions that the arguments tell apart.
        let least = found.iter().map(params).min().unwrap_or(0);
        found.retain(|c| params(c) == least);
    }

    /// Whether a member can be used on a type in some code: gives what the type parameters of its block are.
    pub(crate) fn applies(
        &mut self,
        member: &Member,
        ty: Option<TyId>,
        written: Written,
        env: &Env,
    ) -> Result<Vec<Option<TyId>>, Unfit> {
        let extend = &self.extends[member.of];
        let seen = match written {
            Written::Dotted => extend.seen,
            Written::Alone => extend.seen_alone,
        };
        // A sign means the same in every file.
        if !self.is_visible(seen, env.module) && !is_sign(member.name.as_str()) {
            return Err(Unfit::Hidden);
        }
        if member.is_private && extend.module != env.module {
            return Err(Unfit::Private);
        }
        let mut args = vec![None; extend.generics.len()];
        let Some(ty) = ty else {
            return Ok(args);
        };
        if !self.unify(extend.ty, ty, &mut args) {
            return Err(Unfit::OtherArguments);
        }
        if self.has_error(self.extends[member.of].ty) {
            // A part of `extend<T> Cache<Wrong>` that nobody knows could have been the one with `T`.
            for arg in &mut args {
                arg.get_or_insert(TypeTable::ERROR);
            }
        }
        let extend = &self.extends[member.of];
        if extend.own || extend.generics.iter().all(|g| g.bounds.is_empty()) {
            return Ok(args);
        }
        let generics = extend.generics.clone();
        self.fill_params(&generics, &mut args, env);
        let bounds: Vec<_> = generics.into_iter().map(|g| g.bounds).collect();
        let mut known: Vec<TyId> = args.iter().map(|a| a.unwrap_or(TypeTable::ERROR)).collect();
        if self.is_for_lists(member)
            && let Some(base) = self.base_with(known[0], &bounds[0], &known, env)
        {
            // `sum` of percents adds them as numbers.
            args[0] = Some(base);
            known[0] = base;
        }
        for (arg, bounds) in known.iter().zip(&bounds) {
            for (of, trait_args) in bounds {
                let trait_args = self.subst_all(trait_args, &known, None);
                if !self.implements(*arg, *of, &trait_args, env) {
                    return Err(Unfit::Bound(*arg, *of));
                }
            }
        }
        Ok(args)
    }

    /// Whether a member is a function in an `extend<T: …> List<T>` that changes nothing.
    fn is_for_lists(&self, member: &Member) -> bool {
        let extend = &self.extends[member.of];
        extend.generics.len() == 1
            && matches!(member.kind, MemberKind::Func(_) | MemberKind::Computed(_))
            && matches!(self.kind(extend.ty), Ty::List(item) if matches!(self.kind(*item), Ty::Param(..)))
    }

    /// The type of the value that a member is called on, for one that applies to `ty`: a list of refined values can count as one of
    /// their base.
    fn applies_to(&mut self, member: &Member, args: &[Option<TyId>], ty: TyId) -> TyId {
        match (self.kind(ty), args) {
            (&Ty::List(item), [Some(arg)])
                if matches!(self.kind(item), Ty::Refined(_)) && self.is_for_lists(member) =>
            {
                self.list(*arg)
            }
            _ => ty,
        }
    }

    /// Functions that a type has from a trait: by the bounds of a type parameter, by a default, or built in.
    fn trait_members(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        let mut found = Vec::new();
        for (of, method) in self.trait_methods.get(&name).cloned().unwrap_or_default() {
            let func = self.program.traits[of].methods[method as usize];
            if self.sig(func).this.is_some() != values {
                continue;
            }
            if !self.is_trait_known(ty, of, written, env) {
                continue;
            }
            for args in self.trait_args(ty, of, env) {
                found.push(Candidate::Trait {
                    of,
                    args,
                    method,
                    on: ty,
                });
            }
        }
        found
    }

    /// Whether code can see that a type has a trait, if it has it. By a bound or built in, it always can.
    pub fn is_trait_known(&self, ty: TyId, of: TraitId, written: Written, env: &Env) -> bool {
        if matches!(self.kind(ty), Ty::Param(..) | Ty::SelfTy) {
            return true;
        }
        let mut is_written = false;
        for extend in &self.extends {
            let of_it = extend.implements.as_ref().map(|(of, _)| *of);
            let mut args = vec![None; extend.generics.len()];
            if of_it != Some(of) || !self.unify(extend.ty, ty, &mut args) {
                continue;
            }
            let seen = match written {
                Written::Dotted => extend.seen,
                Written::Alone => extend.seen_alone,
            };
            if self.is_visible(seen, env.module) {
                return true;
            }
            is_written = true;
        }
        !is_written
    }

    /// The type arguments of a trait for each time that a type has it, by itself or by the base of a refinement type.
    pub fn every_implementation(&mut self, ty: TyId, of: TraitId, env: &Env) -> Vec<Vec<TyId>> {
        let mut all = Vec::new();
        let mut at = Some(ty);
        while let Some(ty) = at {
            for args in self.trait_args(ty, of, env) {
                if !all.contains(&args) && self.implements(ty, of, &args, env) {
                    all.push(args);
                }
            }
            at = match self.kind(ty) {
                Ty::Refined(id) => Some(self.program.refined[*id].base),
                _ => None,
            };
        }
        all
    }

    /// The type arguments with which a type has a trait: none if it doesn't have it.
    pub fn trait_args(&mut self, ty: TyId, of: TraitId, env: &Env) -> Vec<Vec<TyId>> {
        match *self.kind(ty) {
            Ty::Param(i, _) => {
                let bounds = env.generics.get(i as usize).map(|g| &g.bounds[..]);
                let bounds = bounds.unwrap_or_default().iter();
                if self.lang.hashed == Some(of) && self.implements(ty, of, &[], env) {
                    return vec![Vec::new()];
                }
                let all = bounds.filter(|(id, _)| *id == of);
                let all = all.map(|(_, args)| args.clone()).collect();
                return self.once_each(ty, of, all);
            }
            Ty::SelfTy => {
                if env.this_trait != Some(of) {
                    let above = env.this_trait.map(|own| self.traits_above(own));
                    let above = above.unwrap_or_default().into_iter();
                    let above = above.filter(|(id, _)| *id == of);
                    let all = above.map(|(_, args)| args).collect();
                    return self.once_each(ty, of, all);
                }
                let own = crate::types::params_of(&self.program.traits[of].generics);
                return vec![own.into_iter().map(|t| self.ty(t)).collect()];
            }
            Ty::Error | Ty::Never => return Vec::new(),
            _ => {}
        }
        if self.program.traits[of].generics.is_empty() {
            return if self.implements(ty, of, &[], env) {
                vec![Vec::new()]
            } else {
                Vec::new()
            };
        }
        let mut all = Vec::new();
        for index in self.impls.get(&of).cloned().unwrap_or_default() {
            let implementation = &self.program.impls[index as usize];
            let (generics, args) = (implementation.generics.clone(), implementation.args.clone());
            let mut found = vec![None; generics.len()];
            if !self.unify(implementation.ty, ty, &mut found) {
                continue;
            }
            self.fill_params(&generics, &mut found, env);
            if let Some(params) = found.into_iter().collect::<Option<Vec<_>>>() {
                all.push(self.subst_all(&args, &params, None));
            }
        }
        all
    }

    /// Members of the type itself, as in `T.name`.
    pub fn type_members(&mut self, of: TypeOrName, name: Symbol, env: &Env) -> Vec<Candidate> {
        let mut ty = match of {
            TypeOrName::Type(ty) => ty,
            TypeOrName::Name(def) => return self.members_of_name(def, name, env),
        };
        loop {
            let found = self.members_on(ty, name, false, Written::Dotted, env);
            if !found.is_empty() {
                return found;
            }
            ty = match self.kind(ty) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ => return found,
            };
        }
    }

    fn members_of_name(&mut self, def: TypeDef, name: Symbol, env: &Env) -> Vec<Candidate> {
        let Some(head) = self.head_of_name(def) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for id in self.by_name.get(&(head, name)).cloned().unwrap_or_default() {
            let member = self.members[id];
            if !member.kind.is_for_values()
                && let Ok(args) = self.applies(&member, None, Written::Dotted, env)
            {
                let on = self.extends[member.of].ty;
                found.push(Candidate::Member { id, args, on });
            }
        }
        found
    }

    /// The head that a name without type arguments stands for.
    pub fn head_of_name(&mut self, def: TypeDef) -> Option<Head> {
        Some(match def {
            TypeDef::Struct(id) => Head::Struct(id),
            TypeDef::Enum(id) => Head::Enum(id),
            TypeDef::Opaque(id) => Head::Opaque(id),
            TypeDef::List => Head::List,
            TypeDef::Map => Head::Map,
            TypeDef::Set => Head::Set,
            TypeDef::Component => return None,
            TypeDef::Plain(ty) => return self.head(ty),
            TypeDef::Alias(id) => {
                let (_, ty) = self.alias(id);
                return self.head(ty);
            }
        })
    }

    /// Whether a member is a mutating function.
    pub fn changes_value(&self, member: &Candidate) -> bool {
        match member {
            Candidate::Member { id, .. } => {
                matches!(self.members[*id].kind, MemberKind::Mutating(_))
            }
            Candidate::Trait { of, method, .. } => {
                let func = self.program.traits[*of].methods[*method as usize];
                self.program.funcs[func].inout_self
            }
            _ => false,
        }
    }

    pub(crate) fn members_in_group(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        env: &Env,
    ) -> Vec<Candidate> {
        if values {
            self.value_members(ty, name, env)
        } else {
            self.type_members(TypeOrName::Type(ty), name, env)
        }
    }

    /// The `.` or `?.` before a member.
    pub fn dot_before(&self, name: Ident) -> Span {
        let text = &self.project.sources.file(name.span.file).text;
        let before = &text[..name.span.start as usize];
        let start = before.rfind('.').unwrap_or(before.len());
        Span::new(name.span.file, start as u32, name.span.start)
    }

    /// Every name that could stand after the dot, or alone, for suggestions and completion.
    pub fn member_names(
        &mut self,
        ty: TyId,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Symbol> {
        let mut names = Vec::new();
        let mut at = ty;
        // Only `std.binary` calls the functions of `Binary`, so nobody is told of them.
        let inside = self.lang.binary;
        let file = inside.map(|id| self.program.traits[id].span.file);
        loop {
            if let Some(head) = self.head(at) {
                for id in self.by_head.get(&head).cloned().unwrap_or_default() {
                    let member = self.members[id];
                    if member.kind.is_for_values() != values
                        || Some(member.span.file) == file
                        || is_sign(member.name.as_str())
                    {
                        continue;
                    }
                    let is_for = match self.applies(&member, Some(at), written, env) {
                        Ok(_) => true,
                        // `Map` alone says nothing about its keys.
                        Err(Unfit::Bound(arg, _)) => {
                            !values && matches!(self.kind(arg), Ty::Param(..))
                        }
                        Err(_) => false,
                    };
                    if is_for {
                        names.push(member.name);
                        self.used.lacks_icons |= self.is_part(member.span.file);
                    }
                }
            }
            match *self.kind(at) {
                Ty::Struct(..) if values => names.push(sym().with),
                Ty::Enum(id, _) if self.is_plain_enum(id) => {
                    names.push(if values { sym().name } else { sym().cases });
                }
                Ty::Param(i, _) => {
                    let bounds = env.generics.get(i as usize).map(|g| g.bounds.clone());
                    let bounds = bounds.unwrap_or_default().into_iter();
                    for (of, _) in bounds.filter(|(of, _)| Some(*of) != inside) {
                        for func in self.program.traits[of].methods.clone() {
                            let sig = self.sig(func);
                            if sig.this.is_some() == values && !is_sign(sig.name.as_str()) {
                                names.push(sig.name);
                            }
                        }
                    }
                }
                _ => {}
            }
            at = match self.kind(at) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ if at == TypeTable::RATIO && values => TypeTable::FLOAT,
                _ => break,
            };
        }
        names.sort_unstable_by_key(|n| n.as_str());
        names.dedup();
        names
    }
}

/// Why a member isn't for a type.
pub(crate) enum Unfit {
    /// Its block is for another module or package.
    Hidden,
    /// The member itself is for another module.
    Private,
    /// It is for other type arguments: `extend List<string>`.
    OtherArguments,
    /// This type argument lacks a trait.
    Bound(TyId, TraitId),
}
