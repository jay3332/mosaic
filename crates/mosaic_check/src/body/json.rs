//! What `json.encode` and `json.decode` need from a type.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::const_intrinsics::{JsonNames, json_name};
use mosaic_ir::{Expr, ExprKind, Ty, TyId};

use super::Body;
use crate::checker::Mention;

/// Two names of a type that are one in JSON: the type, both names, and what they become.
type Same = (Symbol, [Symbol; 2], String);

impl Body<'_, '_> {
    /// Two fields, or two cases, that have the same name in JSON can't be told apart when it is read.
    ///
    /// In a generic function the types aren't known, so nothing is said there.
    pub(super) fn must_have_different_names(&mut self, ty: TyId, names: Option<&Expr>) {
        let Some(names) = names else {
            return;
        };
        // Names that are only known when the program runs can be any.
        let chosen = match names.kind {
            ExprKind::Variant(case, _) => &JsonNames::ALL[case as usize..][..1],
            _ => &JsonNames::ALL[..],
        };
        let found = chosen
            .iter()
            .find_map(|names| self.same_in(ty, *names, &mut Vec::new()));
        if let Some((of, [a, b], name)) = found {
            self.report(same_name(names.span, of, [a, b], &name));
        }
    }

    /// Reading a value of a refinement type evaluates its condition, so the code around it uses that.
    pub(super) fn tests_conditions(&mut self, ty: TyId, at: Span, seen: &mut Vec<TyId>) {
        /// A generic type that contains itself with ever larger types never ends. That is reported elsewhere.
        const MOST: usize = 1000;
        if seen.contains(&ty) || seen.len() >= MOST {
            return;
        }
        seen.push(ty);
        if let Ty::Refined(id) = *self.c.kind(ty) {
            let condition = self.c.program.refined[id].condition;
            self.mention(Mention::Func(condition), at);
        }
        for part in self.c.parts_of(ty) {
            self.tests_conditions(part, at, seen);
        }
    }

    fn same_in(&mut self, ty: TyId, names: JsonNames, seen: &mut Vec<TyId>) -> Option<Same> {
        if seen.contains(&ty) {
            return None;
        }
        seen.push(ty);
        let found = match *self.c.kind(ty) {
            Ty::Struct(id, _) => {
                let of = &self.c.program.structs[id];
                same_of(of.fields.iter().map(|f| f.name), names).map(|same| (of.name, same))
            }
            Ty::Enum(id, _) => {
                let of = &self.c.program.enums[id];
                let parts = of.cases.iter();
                let mut parts = parts.map(|c| same_of(c.payload.iter().filter_map(|p| p.0), names));
                same_of(of.cases.iter().map(|c| c.name), names)
                    .or_else(|| parts.find_map(|same| same))
                    .map(|same| (of.name, same))
            }
            _ => None,
        };
        if let Some((of, (both, name))) = found {
            return Some((of, both, name));
        }
        let parts = self.c.parts_of(ty);
        parts.into_iter().find_map(|p| self.same_in(p, names, seen))
    }
}

/// The first two that are written in the same way.
fn same_of(all: impl Iterator<Item = Symbol>, names: JsonNames) -> Option<([Symbol; 2], String)> {
    let mut before: Vec<(Symbol, String)> = Vec::new();
    for name in all {
        let written = json_name(name.as_str(), names).into_owned();
        if let Some((other, _)) = before.iter().find(|(_, w)| *w == written) {
            return Some(([*other, name], written));
        }
        before.push((name, written));
    }
    None
}

fn same_name(span: Span, of: Symbol, [a, b]: [Symbol; 2], name: &str) -> Diagnostic {
    Diagnostic::error(
        "json.same_name",
        span,
        format!("`{a}` and `{b}` of `{of}` would both be `{name}` in JSON"),
    )
    .note("rename one of them, or leave out `names`")
}
