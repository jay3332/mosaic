//! `Binary` of `std.binary`: which types have a fixed size in bytes. They have it by themselves, and `mono` makes their functions.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{IntTy, TraitId, Ty, TyId};

use crate::checker::Checker;
use crate::finite::Finite;
use crate::members::Env;

impl Checker<'_> {
    /// Whether a struct, a tuple or an enum consists of what has a fixed size, and isn't too large. The library says it of
    /// numbers and `bool`.
    pub(crate) fn is_binary(&mut self, ty: TyId, of: TraitId, env: &Env) -> bool {
        if !matches!(
            self.kind(ty),
            Ty::Struct(..) | Ty::Tuple(_) | Ty::Enum(..) | Ty::Refined(_)
        ) {
            return false;
        }
        // A type that contains itself is reported, and nothing more follows from that.
        if !Finite::default().has_values(&self.program, ty) {
            return true;
        }
        let (_, largest) = IntTy::I32.range();
        self.known_bytes(ty, of, env)
            .is_some_and(|bytes| bytes <= largest)
    }

    /// How many bytes a value of a type takes, if all values take the same. It counts up to one more than the largest
    /// `int`, and what stands for a type or is reported counts as one byte.
    fn bytes_of(&mut self, ty: TyId, of: TraitId, env: &Env) -> Option<i128> {
        let (_, largest) = IntTy::I32.range();
        match self.known_bytes(ty, of, env) {
            Some(bytes) => Some(bytes.min(largest + 1)),
            None => self.may_have_more(ty, env).then_some(1),
        }
    }

    fn known_bytes(&mut self, ty: TyId, of: TraitId, env: &Env) -> Option<i128> {
        match self.kind(ty) {
            Ty::Bool => Some(1),
            Ty::Int(kind) => Some(i128::from(kind.bits() / 8)),
            Ty::Float32 => Some(4),
            Ty::Float => Some(8),
            Ty::Struct(id, _) if self.structs[*id].ast.fields.iter().any(|f| f.is_private) => None,
            Ty::Struct(..) | Ty::Tuple(_) => {
                let parts = self.parts_of(ty);
                let mut all: i128 = 0;
                for part in &parts {
                    all = all.saturating_add(self.bytes_of(*part, of, env)?);
                }
                (!parts.is_empty()).then_some(all)
            }
            Ty::Enum(id, _) => {
                let (kind, _) = self.program.enums[*id].numbers.as_ref()?;
                Some(i128::from(kind.bits() / 8))
            }
            // `uint8[4]`
            Ty::Refined(id) => {
                let refined = &self.program.refined[*id];
                let (Ty::List(item), Some(count @ 1..)) = (self.kind(refined.base), refined.count)
                else {
                    return None;
                };
                let item = self.bytes_of(*item, of, env)?;
                Some(item.saturating_mul(count.into()))
            }
            _ => self.implements(ty, of, &[], env).then_some(1),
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
        if self.known_bytes(ty, of, env).is_some() {
            let (_, largest) = IntTy::I32.range();
            let message = format!(
                "a value of `{}` takes more than {largest} bytes",
                self.show(ty)
            );
            let note = "the number of its bytes has to be an `int`: write large data in parts, one after the other";
            return Some(Diagnostic::error("binary.type", at, message).note(note));
        }
        // The innermost part that has none.
        let mut part = ty;
        // `best.title`
        let mut path = String::new();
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
            let wrong = |p: &TyId| self.bytes_of(*p, of, env).is_none();
            let Some(index) = parts.iter().position(wrong) else {
                break;
            };
            if !path.is_empty() {
                path.push('.');
            }
            match self.kind(part) {
                Ty::Struct(id, _) => {
                    path.push_str(self.program.structs[*id].fields[index].name.as_str())
                }
                _ => path.push_str(&index.to_string()),
            }
            part = parts[index];
        }
        if matches!(self.kind(part), Ty::Param(..) | Ty::SelfTy) || self.has_error(part) {
            return None;
        }
        let (shown, inner) = (self.show(ty), self.show(part));
        let mut message = format!("a `{shown}` has no fixed size in bytes");
        if part != ty {
            message.push_str(&if path.starts_with(|c: char| c.is_ascii_digit()) {
                format!(", because of the `{inner}` in it")
            } else {
                format!(", because `{path}` is a `{inner}`")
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
                let first = self.program.enums[id].cases.first();
                let first = first.map_or("a", |case| case.name.as_str());
                format!("its cases need numbers: `enum {inner}: uint8 {{ case {first} = 0, … }}`")
            }
            Ty::Enum(..) => "a case that holds something is as long as what it holds: write a number for the case, and then what is in it".to_owned(),
            Ty::Optional(_) => "write a `bool` that says whether it is there, and then the value if it is".to_owned(),
            Ty::Struct(..) => "it has no fields".to_owned(),
            Ty::Str => {
                "write the number of its bytes and then `text.to_bytes()`, as most formats do"
                    .to_owned()
            }
            Ty::List(_) => {
                "write how many there are and then `encode_items(…)`, and read them with `items` of a `Reader`".to_owned()
            }
            Ty::Refined(id) if self.program.refined[id].count.is_some() => {
                "its items have none, or there are no items".to_owned()
            }
            Ty::Refined(id) => {
                let base = self.show(self.program.refined[id].base);
                format!("bytes can hold any `{base}`: read that, and check it with `{inner}.from`")
            }
            _ => "numbers, `bool`, enums with numbers, and structs, tuples and lists of a fixed length of these have one"
                .to_owned(),
        };
        Some(Diagnostic::error("binary.type", at, message).note(note))
    }
}
