//! What gives a type a trait that it lacks: a bound, an `extend`, or other parts.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{TraitId, Ty, TyId};
use mosaic_syntax::ast::{self, Generic, ItemKind, TypeMember};

use crate::checker::Checker;
use crate::decl::{Def, Structural};
use crate::members::Env;
use crate::text::is_inside;

impl<'a> Checker<'a> {
    /// Says how a type gets a trait that it lacks at a place.
    pub fn with_trait(
        &mut self,
        diagnostic: Diagnostic,
        ty: TyId,
        (of, args): (TraitId, &[TyId]),
        at: Span,
        env: &Env,
    ) -> Diagnostic {
        let name = self.show_trait(of, args);
        let structural = Structural::of(of);
        // `List<T>` is `Equatable` when `T` is.
        let part = structural.and_then(|what| self.culprit(ty, what, env));
        let part = part.unwrap_or(ty);
        if let Ty::Param(..) = self.kind(part) {
            // `Summable` of `std.num` has to be imported for it.
            let known = self.program.traits[of].name;
            let place = self.definition_of(Def::Trait(of));
            let import = place.and_then(|place| self.reach(env.module, known, place));
            let import = import.unwrap_or_default();
            return self.with_bound_and(diagnostic, part, &name, at, import);
        }
        if structural == Some(Structural::Codable)
            && let Some(diagnostic) = self.with_codable(diagnostic.clone(), part)
        {
            return diagnostic;
        }
        if self.show(ty).starts_with("Lanes<") {
            return diagnostic.note(
                "lanes have functions of their own, which the functions for single values can't use: `a.min(b)`",
            );
        }
        diagnostic.note(if structural.is_some() {
            format!("a type has `{name}` when all its parts do; functions, views and handles don't")
        } else {
            format!("`extend {}: {name} {{ … }}` gives it", self.show(ty))
        })
    }

    /// Offers the bound that gives a type parameter a trait. Says nothing about other types.
    pub fn with_bound(
        &self,
        diagnostic: Diagnostic,
        ty: TyId,
        wanted: &str,
        at: Span,
    ) -> Diagnostic {
        self.with_bound_and(diagnostic, ty, wanted, at, Vec::new())
    }

    /// The same with changes that go with it, such as the import of the trait.
    pub fn with_bound_and(
        &self,
        diagnostic: Diagnostic,
        ty: TyId,
        wanted: &str,
        at: Span,
        mut edits: Vec<Edit>,
    ) -> Diagnostic {
        let Ty::Param(_, param) = *self.kind(ty) else {
            return diagnostic;
        };
        let Some(generic) = self.declared_around(param, at) else {
            return diagnostic.note(format!("a bound asks for it: `{param}: {wanted}`"));
        };
        let (after, text) = match generic.bounds.last() {
            Some(last) => (last.span, format!(" + {wanted}")),
            None => (generic.name.span, format!(": {wanted}")),
        };
        let edit = Edit {
            span: after.at_end(),
            text,
        };
        edits.push(edit);
        // Everything that uses the declaration has to have the trait then.
        diagnostic.fix_edits(
            FixStatus::Likely,
            format!("ask for it with the bound `{param}: {wanted}`"),
            edits,
        )
    }

    /// The type parameter with this name in the declarations around a place, the innermost first.
    fn declared_around(&self, name: Symbol, at: Span) -> Option<&'a Generic> {
        let items = &self.project.parsed(at.file).module.items;
        let item = items.iter().find(|item| is_inside(at, item.span))?;
        let (own, members): (&[Generic], &[TypeMember]) = match &item.kind {
            ItemKind::Func(func) => (&func.generics, &[]),
            ItemKind::Struct(of) => (&of.generics, &of.members),
            ItemKind::Enum(of) => (&of.generics, &of.members),
            ItemKind::Extend(of) => (&of.generics, &of.members),
            ItemKind::Alias(of) => (&of.generics, &[]),
            ItemKind::Trait(of) => {
                let func = of.funcs().find(|func| is_inside(at, func.span));
                (func.map_or(&[], |func| &func.generics), &[])
            }
            _ => return None,
        };
        let func = members.iter().find_map(|member| match member {
            TypeMember::Func(func) if is_inside(at, func.span) => Some(func),
            _ => None,
        });
        let inner = func.map_or(&[][..], |func: &ast::Func| &func.generics);
        inner.iter().chain(own).find(|g| g.name.name == name)
    }
}
