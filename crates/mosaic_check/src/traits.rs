//! Which types have which traits.

use mosaic_ir::{GenericParam, TraitId, Ty, TyId, TypeTable};

use crate::checker::Checker;
use crate::decl::Structural;
use crate::members::Env;

/// How deep types may nest before the search for a trait stops. What is deeper can't be made anyway.
const DEEP: usize = 60;

/// How many types are looked at for one answer. Only a type that needs itself with ever larger type arguments has more, and
/// that is a mistake of its own.
const MANY: usize = 10_000;

impl Checker<'_> {
    /// Whether a type has a trait, in code with these type parameters.
    pub fn implements(&mut self, ty: TyId, of: TraitId, args: &[TyId], env: &Env) -> bool {
        self.search(ty, of, args, env, 0)
    }

    /// Whether a type has an extension or a bound for a trait that doesn't exist. That was reported, and the trait was meant to
    /// be one that is missing now.
    pub fn may_have_more(&self, ty: TyId, env: &Env) -> bool {
        if let Ty::Param(_, name) = self.kind(ty) {
            return self.unbound.contains(&(env.module, *name));
        }
        let mut without = self.without_trait.iter();
        without.any(|(pattern, count)| self.unify(*pattern, ty, &mut vec![None; *count]))
    }

    fn search(&mut self, ty: TyId, of: TraitId, args: &[TyId], env: &Env, depth: usize) -> bool {
        if depth > DEEP {
            return true;
        }
        if let Some(structural) = Structural::of(of) {
            return self.has(ty, structural, env);
        }
        match self.kind(ty) {
            Ty::Error | Ty::Never => return true,
            Ty::Param(i, _) => {
                let param = env.generics.get(*i as usize);
                let hashable = Structural::Hashable.id();
                return param.is_some_and(|g| {
                    has_bound(g, of, args)
                        || self.lang.hashed == Some(of) && has_bound(g, hashable, &[])
                }) || self.may_have_more(ty, env);
            }
            Ty::SelfTy => {
                let Some(own) = env.this_trait else {
                    return false;
                };
                let mut above = self.traits_above(own).into_iter();
                return own == of || above.any(|(id, theirs)| id == of && theirs == args);
            }
            _ => {}
        }
        if self.lang.hashed == Some(of) {
            return self.has(ty, Structural::Hashable, env);
        }
        for index in self.impls.get(&of).cloned().unwrap_or_default() {
            let implementation = &self.program.impls[index as usize];
            let mut found = vec![None; implementation.generics.len()];
            let same = |a: &[TyId], b: &[TyId], found: &mut Vec<Option<TyId>>| {
                a.iter().zip(b).all(|(a, b)| self.unify(*a, *b, found))
            };
            if !self.unify(implementation.ty, ty, &mut found)
                || !same(&implementation.args, args, &mut found)
            {
                continue;
            }
            let generics = implementation.generics.clone();
            self.fill_params(&generics, &mut found, env);
            let bounds: Vec<_> = generics.into_iter().map(|g| g.bounds).collect();
            let known: Vec<TyId> = found
                .iter()
                .map(|a| a.unwrap_or(TypeTable::ERROR))
                .collect();
            let holds = known.iter().zip(&bounds).all(|(arg, bounds)| {
                bounds.iter().all(|(of, trait_args)| {
                    let trait_args = self.subst_all(trait_args, &known, None);
                    self.search(*arg, *of, &trait_args, env, depth + 1)
                })
            });
            if holds {
                return true;
            }
        }
        if self.lang.binary == Some(of) {
            return self.is_binary(ty, of, env) || self.may_have_more(ty, env);
        }
        let comparable = self.lang.comparable == Some(of);
        let describable = self.lang.describable == Some(of);
        match self.kind(ty).clone() {
            // What a function for the base gives may be outside of the refinement type.
            Ty::Refined(_) if self.gives_self(of) => false,
            Ty::Refined(id) => {
                let base = self.program.refined[id].base;
                self.search(base, of, args, env, depth + 1)
            }
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char | Ty::Str | Ty::Bool => {
                comparable || describable
            }
            Ty::Tuple(parts) if comparable => parts
                .iter()
                .all(|p| self.search(*p, of, args, env, depth + 1)),
            _ => self.may_have_more(ty, env),
        }
    }

    /// Whether functions of a trait make or change values of the type that has it.
    fn gives_self(&self, of: TraitId) -> bool {
        self.program.traits[of].methods.iter().any(|func| {
            let Some(sig) = &self.funcs[*func].sig else {
                return false;
            };
            let mut params = sig.params.iter().map(|param| param.ty);
            // A function that is passed gets them as arguments.
            let is_passed = |ty| matches!(self.kind(ty), Ty::Func { .. }) && self.mentions_self(ty);
            self.program.funcs[*func].inout_self
                || self.mentions_self(sig.ret)
                || params.any(is_passed)
        })
    }

    pub(crate) fn mentions_self(&self, ty: TyId) -> bool {
        let ty = self.kind(ty);
        let mut found = *ty == Ty::SelfTy;
        crate::checker::each_part(ty, &mut |part| found |= self.mentions_self(part));
        found
    }

    /// The type below a refinement type that has all the traits of these bounds, if the type itself lacks one of them.
    pub fn base_with(
        &mut self,
        ty: TyId,
        bounds: &[(TraitId, Vec<TyId>)],
        known: &[TyId],
        env: &Env,
    ) -> Option<TyId> {
        if !matches!(self.kind(ty), Ty::Refined(_)) {
            return None;
        }
        let mut at = ty;
        loop {
            let has_all = bounds.iter().all(|(of, args)| {
                let args = self.subst_all(args, known, None);
                self.implements(at, *of, &args, env)
            });
            if has_all {
                return (at != ty).then_some(at);
            }
            at = match self.kind(at) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ => return None,
            };
        }
    }

    /// Whether a type is equatable, hashable, or codable.
    pub fn has(&mut self, ty: TyId, what: Structural, env: &Env) -> bool {
        self.has_all_parts(ty, what, env, &mut Vec::new(), 0)
    }

    fn has_all_parts(
        &mut self,
        ty: TyId,
        what: Structural,
        env: &Env,
        seen: &mut Vec<TyId>,
        depth: usize,
    ) -> bool {
        if let Some(known) = self.structural.get(&(ty, what)) {
            return *known;
        }
        if depth > DEEP || seen.len() > MANY || seen.contains(&ty) {
            // A type that contains itself has a trait if the rest of it does. All parts have to have it, so what was
            // looked at in another place either has it, or the answer is no already.
            return true;
        }
        seen.push(ty);
        let inside = depth + 1;
        let codable = what == Structural::Codable;
        let result = match self.kind(ty).clone() {
            Ty::Error
            | Ty::Never
            | Ty::Bool
            | Ty::Int(_)
            | Ty::Float
            | Ty::Float32
            | Ty::Dim(_)
            | Ty::Char
            | Ty::Str
            | Ty::Color => true,
            // Specs tell them apart by which one they are.
            Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_) => what == Structural::Equatable,
            Ty::Param(i, _) => env.generics.get(i as usize).is_some_and(|g| {
                has_bound(g, what.id(), &[])
                    || what == Structural::Equatable && has_bound(g, Structural::Hashable.id(), &[])
            }),
            Ty::Optional(t) | Ty::List(t) | Ty::Set(t) => {
                self.has_all_parts(t, what, env, seen, inside)
            }
            Ty::Tuple(parts) => parts
                .iter()
                .all(|p| self.has_all_parts(*p, what, env, seen, inside)),
            Ty::Map(k, v) => {
                (!codable || self.is_json_key(k))
                    && self.has_all_parts(k, what, env, seen, inside)
                    && self.has_all_parts(v, what, env, seen, inside)
            }
            Ty::Refined(id) => {
                let base = self.program.refined[id].base;
                self.has_all_parts(base, what, env, seen, inside)
            }
            Ty::Struct(id, _) if codable && !self.says_codable(id) => false,
            Ty::Struct(id, args) => {
                if codable {
                    self.reads_struct(id);
                }
                let fields = &self.program.structs[id].fields;
                let parts: Vec<TyId> = fields.iter().map(|f| f.ty).collect();
                parts.iter().all(|p| {
                    let part = self.subst(*p, &args, None);
                    self.has_all_parts(part, what, env, seen, inside)
                })
            }
            Ty::Enum(id, args) => {
                if codable {
                    self.reads_enum(id);
                }
                let cases = &self.program.enums[id].cases;
                let parts: Vec<TyId> = cases
                    .iter()
                    .flat_map(|c| c.payload.iter().map(|(_, ty)| *ty))
                    .collect();
                parts.iter().all(|p| {
                    let part = self.subst(*p, &args, None);
                    part == TypeTable::VOID || self.has_all_parts(part, what, env, seen, inside)
                })
            }
            Ty::Opaque(id) => !codable && Some(self.opaques[id].0) == self.lang.image,
            _ => false,
        };
        // Inside of another type, an answer can depend on that one.
        if depth == 0 && !self.has_params(ty) {
            self.structural.insert((ty, what), result);
        }
        result
    }

    /// Whether JSON can have an object with these keys. A type parameter can be a type that isn't one.
    pub fn is_json_key(&self, ty: TyId) -> bool {
        match self.kind(self.underlying(ty)) {
            Ty::Str | Ty::Int(_) | Ty::Error => true,
            Ty::Enum(id, _) => self.is_plain_enum(*id),
            _ => false,
        }
    }

    /// Whether a value of a type can hold a function or view, which could keep a function that was passed.
    pub fn holds_function(&mut self, ty: TyId) -> bool {
        self.finds_function(ty, &mut Vec::new())
    }

    fn finds_function(&mut self, ty: TyId, seen: &mut Vec<TyId>) -> bool {
        if seen.contains(&ty) {
            return false;
        }
        seen.push(ty);
        if matches!(self.kind(ty), Ty::Func { .. }) || self.kind(ty).is_view() {
            return true;
        }
        let parts = self.parts_of(ty);
        parts.into_iter().any(|p| self.finds_function(p, seen))
    }

    /// The same without making new types. A type parameter may stand for a type with a function in it.
    pub fn may_hold_function(&self, ty: TyId) -> bool {
        self.may_find_function(ty, false, &mut Vec::new())
    }

    /// `is_field` is for the declared types of fields: their parameters stand for arguments that were looked at already.
    fn may_find_function(&self, ty: TyId, is_field: bool, seen: &mut Vec<(TyId, bool)>) -> bool {
        if seen.contains(&(ty, is_field)) {
            return false;
        }
        seen.push((ty, is_field));
        let kind = self.kind(ty);
        let mut fields: Vec<TyId> = Vec::new();
        match kind {
            Ty::Func { .. } | Ty::View | Ty::ScenePart => return true,
            Ty::Param(..) | Ty::SelfTy | Ty::Infer(_) => return !is_field,
            Ty::Struct(id, _) => {
                fields.extend(self.program.structs[*id].fields.iter().map(|f| f.ty));
            }
            Ty::Enum(id, _) => {
                let cases = self.program.enums[*id].cases.iter();
                fields.extend(cases.flat_map(|c| c.payload.iter().map(|(_, ty)| *ty)));
            }
            Ty::Refined(id) => fields.push(self.program.refined[*id].base),
            _ => {}
        }
        let mut parts: Vec<TyId> = Vec::new();
        crate::checker::each_part(kind, &mut |part| parts.push(part));
        if let Ty::Opaque(id) = kind {
            parts.extend(&self.opaques[*id].1);
        }
        let mut parts = parts.into_iter();
        parts.any(|part| self.may_find_function(part, is_field, seen))
            || (fields.into_iter()).any(|field| self.may_find_function(field, true, seen))
    }

    /// The types of everything that a value of a type is made of: its fields, the payloads of its cases, its items.
    pub fn parts_of(&mut self, ty: TyId) -> Vec<TyId> {
        match self.kind(ty).clone() {
            Ty::Struct(id, args) => {
                let fields = &self.program.structs[id].fields;
                let parts: Vec<TyId> = fields.iter().map(|f| f.ty).collect();
                self.subst_all(&parts, &args, None)
            }
            Ty::Enum(id, args) => {
                let cases = self.program.enums[id].cases.iter();
                let parts = cases.flat_map(|c| c.payload.iter().map(|(_, ty)| *ty));
                let parts: Vec<TyId> = parts.collect();
                self.subst_all(&parts, &args, None)
            }
            Ty::Opaque(id) => self.opaques[id].1.clone(),
            Ty::Refined(id) => vec![self.program.refined[id].base],
            other => {
                let mut parts = Vec::new();
                crate::checker::each_part(&other, &mut |p| parts.push(p));
                parts
            }
        }
    }

    pub fn is_comparable(&mut self, ty: TyId, env: &Env) -> bool {
        match self.lang.comparable {
            Some(of) => self.implements(ty, of, &[], env),
            None => false,
        }
    }

    pub fn is_describable(&mut self, ty: TyId, env: &Env) -> bool {
        match self.lang.describable {
            Some(of) => self.implements(ty, of, &[], env),
            None => false,
        }
    }

    /// Why a type lacks a structural trait: the innermost part that lacks it, if it isn't the type itself.
    pub fn culprit(&mut self, ty: TyId, what: Structural, env: &Env) -> Option<TyId> {
        let mut at = ty;
        for _ in 0..DEEP {
            let parts: Vec<TyId> = match self.kind(at).clone() {
                Ty::Optional(t) | Ty::List(t) | Ty::Set(t) => vec![t],
                Ty::Tuple(parts) => parts,
                Ty::Map(k, _) if what == Structural::Codable && !self.is_json_key(k) => break,
                Ty::Map(k, v) => vec![k, v],
                Ty::Struct(id, _) if what == Structural::Codable && !self.says_codable(id) => {
                    break;
                }
                Ty::Struct(id, args) => {
                    let fields = &self.program.structs[id].fields;
                    let parts: Vec<TyId> = fields.iter().map(|f| f.ty).collect();
                    self.subst_all(&parts, &args, None)
                }
                Ty::Enum(id, args) => {
                    let cases = self.program.enums[id].cases.iter();
                    let parts = cases.flat_map(|c| c.payload.iter().map(|(_, ty)| *ty));
                    let parts: Vec<TyId> = parts.collect();
                    self.subst_all(&parts, &args, None)
                }
                _ => break,
            };
            let bad = parts
                .into_iter()
                .find(|p| *p != TypeTable::VOID && !self.has(*p, what, env));
            match bad {
                Some(part) => at = part,
                None => break,
            }
        }
        (at != ty).then_some(at)
    }
}

fn has_bound(param: &GenericParam, of: TraitId, args: &[TyId]) -> bool {
    param.bounds.iter().any(|(id, a)| *id == of && a == args)
}
