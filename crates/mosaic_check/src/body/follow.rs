//! Type arguments that follow from another one: in `func ending<P, S: Puzzle<P>>(of: S)`, `P` is `int` if `S` is a type whose only
//! `Puzzle<…>` is `Puzzle<int>`.

use mosaic_base::Diagnostic;
use mosaic_ir::{GenericParam, TraitId, Ty, TyId};

use super::Body;
use super::infer::Given;
use crate::decl::Sig;
use crate::text::list_of_names;

impl<'a> Body<'_, 'a> {
    /// Finds type arguments that the traits of others say, and gives the numbers of those that are new or another type now.
    /// What is `fixed` stays, such as what is written.
    pub(super) fn follow(
        &mut self,
        generics: &[GenericParam],
        unknowns: &[TyId],
        known: &mut [Option<TyId>],
        fixed: &[bool],
    ) -> Vec<usize> {
        let mut changed = Vec::new();
        if known.len() < 2 {
            return changed;
        }
        // One can follow from another that follows itself, and not from more than there are.
        for _ in 0..known.len() {
            let before = changed.len();
            for (i, param) in generics.iter().enumerate() {
                let Some(ty) = known[i].filter(|ty| !self.c.is_open(*ty)) else {
                    continue;
                };
                for (of, args) in &param.bounds {
                    if args.is_empty() {
                        continue;
                    }
                    // With several, such as `Multiply<float>` and `Multiply<Rate>`, those that are known say which one.
                    let only = self.only_implementation(ty, *of).or_else(|| {
                        let sure = known.iter().zip(unknowns).map(|(known, unknown)| {
                            known.filter(|ty| !self.c.is_open(*ty)).unwrap_or(*unknown)
                        });
                        let sure: Vec<TyId> = sure.collect();
                        let sure = self.c.subst_all(args, &sure, None);
                        self.only_fitting(ty, *of, &sure, known.len())
                    });
                    let Some(only) = only else {
                        continue;
                    };
                    let args = self.c.subst_all(args, unknowns, None);
                    let mut found = vec![None; known.len()];
                    let mut pairs = args.iter().zip(&only);
                    if !pairs.all(|(arg, only)| self.c.unify_call(*arg, *only, &mut found)) {
                        continue;
                    }
                    for (j, found) in found.into_iter().enumerate() {
                        if found.is_some() && j != i && !fixed[j] && known[j] != found {
                            known[j] = found;
                            changed.push(j);
                        }
                    }
                }
            }
            if changed.len() == before {
                break;
            }
        }
        changed
    }

    /// The type arguments of a trait that a type has only once.
    fn only_implementation(&mut self, ty: TyId, of: TraitId) -> Option<Vec<TyId>> {
        let mut all = self.c.every_implementation(ty, of, &self.env);
        let only = all.pop()?;
        let is_known = !only.iter().any(|ty| self.c.has_error(*ty));
        (all.is_empty() && is_known).then_some(only)
    }

    /// The type arguments of the only implementation that these can be, where [`Ty::Infer`] stands for what isn't known yet.
    fn only_fitting(
        &mut self,
        ty: TyId,
        of: TraitId,
        args: &[TyId],
        count: usize,
    ) -> Option<Vec<TyId>> {
        let mut all = self.c.every_implementation(ty, of, &self.env);
        all.retain(|theirs| {
            let mut found = vec![None; count];
            let mut pairs = args.iter().zip(theirs);
            pairs.all(|(arg, their)| self.c.unify_call(*arg, *their, &mut found))
        });
        let only = all.pop()?;
        let is_known = !only.iter().any(|ty| self.c.has_error(*ty));
        (all.is_empty() && is_known).then_some(only)
    }

    /// Reports that a type parameter would follow from the trait of another, if the type had this trait, and only once.
    /// Gives false if it is in no such trait.
    pub(super) fn does_not_follow(
        &mut self,
        sig: &Sig,
        missing: usize,
        known: &[Option<TyId>],
        given: Given<'a>,
    ) -> bool {
        let name = sig.generics[missing].name;
        for (param, ty) in sig.generics.iter().zip(known) {
            let Some(ty) = *ty else {
                continue;
            };
            for (of, args) in &param.bounds {
                if !args.iter().any(|arg| self.mentions(*arg, missing)) || self.c.has_error(ty) {
                    continue;
                }
                let all = self.c.every_implementation(ty, *of, &self.env);
                let shown = self.show(ty);
                if all.is_empty() {
                    let wanted = self.c.show_trait(*of, args);
                    let diagnostic = Diagnostic::error(
                        "generic.bound",
                        given.name,
                        format!(
                            "`{}` needs a type with the trait `{wanted}` for `{}`, and `{shown}` doesn't have it",
                            sig.name, param.name
                        ),
                    );
                    self.report(diagnostic);
                    return true;
                }
                if all.len() > 1 {
                    let all = all.iter().map(|args| self.c.show_trait(*of, args));
                    let all: Vec<String> = all.collect();
                    let diagnostic = Diagnostic::error(
                        "type.unknown",
                        given.name,
                        format!("nothing in this call says what `{name}` is"),
                    );
                    self.report(diagnostic.note(format!(
                        "`{shown}` has {}, so `{name}` doesn't follow from it",
                        list_of_names(all.iter())
                    )));
                    return true;
                }
            }
        }
        false
    }

    /// Whether a type of a declaration has its type parameter with this number in it.
    fn mentions(&mut self, ty: TyId, param: usize) -> bool {
        if let Ty::Param(i, _) = self.c.kind(ty) {
            return *i as usize == param;
        }
        let kind = self.c.kind(ty).clone();
        let mut parts = Vec::new();
        crate::checker::each_part(&kind, &mut |part| parts.push(part));
        parts.into_iter().any(|part| self.mentions(part, param))
    }
}
