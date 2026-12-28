//! `Binary` of `std.binary`: which types have a fixed size in bytes. They have it by themselves, and `mono` makes their functions.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{TraitId, Ty, TyId};

use crate::checker::Checker;
use crate::members::Env;

impl Checker<'_> {
    /// Whether a struct, a tuple or an enum consists of what has a fixed size. The library says it of numbers and `bool`.
    pub(crate) fn is_binary(&mut self, ty: TyId, of: TraitId, env: &Env) -> bool {
        match self.kind(ty) {
            Ty::Struct(id, _) if self.structs[*id].ast.fields.iter().any(|f| f.is_private) => false,
            Ty::Struct(..) | Ty::Tuple(_) => {
                let parts = self.parts_of(ty);
                !parts.is_empty()
                    && parts
                        .iter()
                        .all(|part| self.implements(*part, of, &[], env))
            }
            Ty::Enum(id, _) => self.program.enums[*id].numbers.is_some(),
            _ => false,
        }
    }

    /// The error for a type that has no fixed size in bytes, with the reason. `None` if something else is the matter.
    pub(crate) fn not_binary(
        &mut self,
        ty: TyId,
        of: TraitId,
        at: Span,
        env: &Env,
    ) -> Option<Diagnostic> {
        if self.lang.binary != Some(of) {
            return None;
        }
        // The innermost part that has none.
        let mut part = ty;
        let mut field = None;
        let mut private = None;
        while let Ty::Struct(..) | Ty::Tuple(_) = self.kind(part) {
            if let Ty::Struct(id, _) = self.kind(part) {
                let fields = &self.structs[*id].ast.fields;
                if let Some(hidden) = fields.iter().find(|f| f.is_private) {
                    private = Some(hidden.name.name);
                    break;
                }
            }
            let parts = self.parts_of(part);
            let wrong = |p: &TyId| !self.implements(*p, of, &[], env);
            let Some(index) = parts.iter().position(wrong) else {
                break;
            };
            field = match self.kind(part) {
                Ty::Struct(id, _) => Some(self.program.structs[*id].fields[index].name),
                _ => None,
            };
            part = parts[index];
        }
        if matches!(self.kind(part), Ty::Param(..) | Ty::SelfTy) || self.has_error(part) {
            return None;
        }
        let (shown, inner) = (self.show(ty), self.show(part));
        let mut message = format!("a `{shown}` has no fixed size in bytes");
        if part != ty {
            message.push_str(&match field {
                Some(field) => format!(", because `{field}` is a `{inner}`"),
                None => format!(", because of the `{inner}` in it"),
            });
        }
        if let Some(private) = private {
            let note = format!(
                "`{private}` of a `{inner}` is private, so bytes from somewhere else can't say what it is"
            );
            return Some(Diagnostic::error("binary.type", at, message).note(note));
        }
        let note = match self.kind(part).clone() {
            Ty::Enum(id, _)
                if self.program.enums[id]
                    .cases
                    .iter()
                    .all(|c| c.payload.is_empty()) =>
            {
                format!("its cases need numbers: `enum {inner}: uint8 {{ case a = 0, … }}`")
            }
            Ty::Struct(..) => "it has no fields".to_owned(),
            Ty::Str => {
                "write the number of its bytes and then `text.to_bytes()`, as most formats do"
                    .to_owned()
            }
            Ty::List(_) => {
                "write how many there are, and read them with `items` of a `Reader`".to_owned()
            }
            Ty::Refined(id) => {
                let base = self.show(self.program.refined[id].base);
                format!("bytes can hold any `{base}`: read that, and check it with `{inner}.from`")
            }
            _ => "numbers, `bool`, enums with numbers, and structs and tuples of these have one"
                .to_owned(),
        };
        Some(Diagnostic::error("binary.type", at, message).note(note))
    }
}
