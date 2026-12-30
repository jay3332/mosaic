//! Values as text for people, as they would be written in a program.

use std::fmt::Write;

use mosaic_ir::{Program, Struct, Ty, TyId, const_intrinsics};

use super::Value;
use crate::runtime::HIDDEN;

/// The most that is shown of a value, in bytes, more or less.
const MOST: usize = 2000;

/// Writes a value the way a program would, with the names of cases and fields.
pub fn show(program: &Program, ty: TyId, value: &Value) -> String {
    let mut out = String::new();
    write(program, ty, value, &mut out);
    out
}

/// Parts with commas between them, until there is enough.
fn all<T>(
    out: &mut String,
    (open, close): (&str, &str),
    parts: impl Iterator<Item = T>,
    mut part: impl FnMut(&mut String, T),
) {
    out.push_str(open);
    for (at, value) in parts.enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        if out.len() > MOST {
            out.push('…');
            break;
        }
        part(out, value);
    }
    out.push_str(close);
}

/// Whether this is the `Snapshot` of std/core/camera.mos. There can be people in it, and what is shown here ends in logs.
fn is_photo(decl: &Struct) -> bool {
    let fields = decl.fields.iter().map(|field| field.name.as_str());
    decl.name.as_str() == "Snapshot" && fields.eq(["data", "size"])
}

fn write(program: &Program, ty: TyId, value: &Value, out: &mut String) {
    match (program.types.get(ty), value) {
        (Ty::Refined(id), _) => write(program, program.refined[*id].base, value, out),
        (Ty::Dim(dim), Value::Float(v)) => {
            out.push_str(&const_intrinsics::dimension_to_string(*dim, *v))
        }
        (Ty::Dim(dim), Value::Int(v)) => {
            out.push_str(&const_intrinsics::dimension_to_string(*dim, *v as f64))
        }
        (Ty::Optional(_), Value::None) => out.push_str("none"),
        (Ty::Optional(inner), _) => match value.clone().into_option() {
            Some(some) if matches!(some, Value::None) => {
                out.push_str("some(");
                write(program, *inner, &some, out);
                out.push(')');
            }
            Some(some) => write(program, *inner, &some, out),
            None => out.push_str("none"),
        },
        (Ty::Tuple(parts), Value::Struct(values)) => {
            all(
                out,
                ("(", ")"),
                parts.iter().zip(values.as_slice()),
                |out, (ty, value)| write(program, *ty, value, out),
            );
        }
        (Ty::List(item), Value::List(list)) => {
            all(out, ("[", "]"), list.iter(), |out, value| {
                write(program, *item, &value, out)
            });
        }
        (Ty::Set(item), Value::Set(set)) => {
            all(out, ("Set([", "])"), set.iter(), |out, value| {
                write(program, *item, value, out)
            });
        }
        (Ty::Map(_, _), Value::Map(map)) if map.is_empty() => out.push_str("[:]"),
        (Ty::Map(key, item), Value::Map(map)) => all(out, ("[", "]"), map.iter(), |out, (k, v)| {
            write(program, *key, k, out);
            out.push_str(": ");
            write(program, *item, v, out);
        }),
        (Ty::Struct(id, _), Value::Struct(values)) => {
            let decl = &program.structs[*id];
            out.push_str(decl.name.as_str());
            if is_photo(decl) {
                return out.extend(["(", HIDDEN, ")"]);
            }
            let fields = decl.fields.iter().zip(values.as_slice());
            // What only a module knows may be a secret. One sign stands for all of it.
            let shown = fields.filter(|(field, _)| !field.is_private).map(Some);
            let has_private = decl.fields.iter().any(|field| field.is_private);
            let shown = shown.chain(has_private.then_some(None));
            all(out, ("(", ")"), shown, |out, part| {
                let Some((field, value)) = part else {
                    return out.push('…');
                };
                let _ = write!(out, "{}: ", field.name);
                write(program, field.ty, value, out);
            });
        }
        (Ty::Enum(id, _), Value::Enum(case, values)) => {
            let Some(case) = program.enums[*id].cases.get(*case as usize) else {
                return out.push('?');
            };
            let _ = write!(out, ".{}", case.name);
            if !values.is_empty() {
                all(
                    out,
                    ("(", ")"),
                    case.payload.iter().zip(values.as_slice()),
                    |out, ((_, ty), value)| {
                        write(program, *ty, value, out);
                    },
                );
            }
        }
        // See `Value::hidden`.
        (Ty::Struct(..), Value::Enum(..)) => out.push_str(HIDDEN),
        (Ty::Service(service, _), _) => out.push_str(program.services[*service].name.as_str()),
        _ => {
            let _ = write!(out, "{value:?}");
        }
    }
}
