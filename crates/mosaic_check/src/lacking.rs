//! What to do where a type lacks a trait: this package gives it one, or something else that the type has takes its place.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{TraitId, Ty, TyId, TypeTable};

use crate::checker::Checker;
use crate::decl::{MemberKind, Structural};
use crate::members::{Candidate, Env, Written};
use crate::text::list_of_names;

/// How many members a note names.
const MOST: usize = 4;

impl Checker<'_> {
    /// Says how a type gets a trait that it lacks at a place, or which of its parts have it if this package can't give it one.
    pub fn how_to_have(
        &mut self,
        diagnostic: Diagnostic,
        ty: TyId,
        (of, args): (TraitId, &[TyId]),
        at: Span,
        env: &Env,
    ) -> Diagnostic {
        if let Ty::Refined(id) = *self.kind(ty)
            && let base = self.program.refined[id].base
            && self.implements(base, of, args, env)
        {
            let (base, shown) = (self.show(base), self.show(ty));
            return diagnostic.note(format!(
                "`{base}` has it, but what its functions give there may be no `{shown}`: use a value of the type `{base}`"
            ));
        }
        if self.can_give(ty, of, at) {
            return self.with_trait(diagnostic, ty, (of, args), at, env);
        }
        let parts = self.parts_with(ty, (of, args), at, env);
        diagnostic.note(match parts.is_empty() {
            true => self.why_foreign(ty, of),
            false => format!("{} it", self.which_have(ty, &parts)),
        })
    }

    /// Whether code at a place may give a type a trait, which `trait.foreign` says otherwise. What a type has by itself, and what
    /// a bound asks for, are for [`Checker::with_trait`] to explain.
    pub fn can_give(&self, ty: TyId, of: TraitId, at: Span) -> bool {
        if Structural::of(of).is_some()
            || matches!(self.kind(ty), Ty::Param(..))
            || self.show(ty).starts_with("Lanes<")
        {
            return true;
        }
        let here = self.modules.iter().find(|m| m.file == at.file);
        let Some(package) = here.map(|m| m.package) else {
            return true;
        };
        let owner = self.traits[of]
            .as_ref()
            .map(|t| self.modules[t.module].package);
        owner == Some(package) || self.package_of(ty) == Some(package)
    }

    /// Why a package can't give a type a trait, and what it can do.
    pub fn why_foreign(&self, ty: TyId, of: TraitId) -> String {
        let (shown, name) = (self.show(ty), self.program.traits[of].name);
        format!(
            "neither `{shown}` nor `{name}` is declared in this package, so it can't give one to the other; a struct of your own around `{shown}` can have the trait"
        )
    }

    /// The fields of a struct whose types have a trait, as far as code at a place knows them.
    pub fn parts_with(
        &mut self,
        ty: TyId,
        (of, args): (TraitId, &[TyId]),
        at: Span,
        env: &Env,
    ) -> Vec<Symbol> {
        let Ty::Struct(id, _) = *self.kind(ty) else {
            return Vec::new();
        };
        let hidden: Vec<usize> = match self
            .modules
            .iter_enumerated()
            .find(|(_, m)| m.file == at.file)
        {
            Some((module, _)) => self.hidden_fields(id, module).map(|(i, _)| i).collect(),
            None => Vec::new(),
        };
        let names: Vec<Symbol> = self.program.structs[id]
            .fields
            .iter()
            .map(|f| f.name)
            .collect();
        let types = self.parts_of(ty);
        let mut found = Vec::new();
        for (i, (name, ty)) in names.into_iter().zip(types).enumerate() {
            if !hidden.contains(&i) && self.implements(ty, of, args, env) {
                found.push(name);
            }
        }
        found
    }

    /// `` `x` and `y` of a `Point` have ``
    pub fn which_have(&self, ty: TyId, parts: &[Symbol]) -> String {
        let shown = self.show(ty);
        let have = if parts.len() == 1 { "has" } else { "have" };
        format!("{} of a `{shown}` {have}", list_of_names(parts.iter()))
    }

    /// The members of a type that give a text without being told more: `iso`, `text()`, and the `name` of a case.
    pub fn texts_of(&mut self, ty: TyId, env: &Env) -> Vec<String> {
        let mut found = Vec::new();
        for name in self.member_names(ty, true, Written::Dotted, env) {
            let members = self.value_members(ty, name, env);
            let (id, on) = match members.first() {
                Some(Candidate::Member { id, on, .. }) => (id, on),
                Some(Candidate::CaseName(..)) => {
                    found.push(name.to_string());
                    continue;
                }
                _ => continue,
            };
            let (is_text, end) = match (self.members[*id].kind, self.kind(*on)) {
                (MemberKind::Field(at), Ty::Struct(of, _)) => {
                    let ty = self.program.structs[*of].fields[at as usize].ty;
                    (ty == TypeTable::STR, "")
                }
                (MemberKind::Computed(func), _) => {
                    (self.program.funcs[func].ret == TypeTable::STR, "")
                }
                (MemberKind::Func(func), _) => {
                    let sig = self.sig(func);
                    let is_enough = sig.params.iter().all(|p| p.has_default);
                    (sig.ret == TypeTable::STR && is_enough, "()")
                }
                _ => continue,
            };
            if is_text {
                found.push(format!("{name}{end}"));
            }
        }
        found.truncate(MOST);
        found
    }
}
