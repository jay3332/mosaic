//! What `json.encode` and `json.decode` need from a type.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::const_intrinsics::{JsonNames, json_name};
use mosaic_ir::json::{JsonForm, JsonForms};
use mosaic_ir::{Expr, ExprKind, Ty, TyId};

use super::Body;

/// Two names of a type that are one in JSON: the type, both names, and what they become.
type Same = (Symbol, [Symbol; 2], String);

/// How many parts of a type are looked at. A type can have others in it without an end.
const MANY: usize = 1000;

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

    fn same_in(&mut self, ty: TyId, names: JsonNames, seen: &mut Vec<TyId>) -> Option<Same> {
        if seen.contains(&ty) {
            return None;
        }
        seen.push(ty);
        let found = match *self.c.kind(ty) {
            Ty::Struct(id, _) => {
                let of = &self.c.program.structs[id];
                // What a `Rest` is called doesn't stand in JSON.
                let rest = JsonForms::of(&self.c.program).rest_of(&self.c.program, id);
                let fields = of.fields.iter().enumerate();
                let fields = fields.filter(|(i, _)| Some(*i) != rest);
                same_of(fields.map(|(_, f)| f.name), names).map(|same| (of.name, same))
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

    /// A struct has one field at most that gets what the others don't know. Gives `false` if it, or one in it, has two, which is reported.
    pub(super) fn must_have_one_rest(&mut self, ty: TyId, place: Span) -> bool {
        let forms = JsonForms::of(&self.c.program);
        let (mut seen, mut waiting) = (Vec::new(), vec![ty]);
        while let Some(ty) = waiting.pop() {
            if seen.contains(&ty) || seen.len() >= MANY {
                continue;
            }
            seen.push(ty);
            let parts = self.c.parts_of(ty);
            if let Ty::Struct(id, _) = *self.c.kind(ty) {
                let is_rest = |ty: TyId| forms.form(self.c.kind(ty)) == JsonForm::Rest;
                let of = &self.c.program.structs[id];
                let mut rests = of.fields.iter().zip(&parts).filter(|(_, ty)| is_rest(**ty));
                if let (Some((a, _)), Some((b, _))) = (rests.next(), rests.next()) {
                    let problem = two_rests(place, of.name, [a.name, b.name]);
                    self.report(problem);
                    return false;
                }
            }
            waiting.extend(parts);
        }
        true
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

fn two_rests(span: Span, of: Symbol, [a, b]: [Symbol; 2]) -> Diagnostic {
    Diagnostic::error(
        "json.two_rests",
        span,
        format!("`{a}` and `{b}` of `{of}` would both get the names that no field has"),
    )
    .note("remove one of them, or give it the type `Map<string, json.Json>` to have an object with its name")
}
