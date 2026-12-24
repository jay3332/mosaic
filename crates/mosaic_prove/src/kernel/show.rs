//! Values as they are written in source.

use std::fmt::Write as _;

use mosaic_ir::{Dim, Program, Ty, TyId, const_intrinsics as c};

use super::graph::Graph;
use super::op::Scalar;
use super::value::Value;

/// A known value of a type.
pub(crate) fn value(program: &Program, g: &Graph, ty: TyId, value: &Value) -> String {
    let mut text = String::new();
    write(program, g, ty, value, &mut text);
    text
}

fn write(program: &Program, g: &Graph, ty: TyId, value: &Value, out: &mut String) {
    let ty = match program.types.get(ty) {
        Ty::Refined(id) => return write(program, g, program.refined[*id].base, value, out),
        ty => ty,
    };
    let known = |id| g.constant(id);
    let mut list = |open: &str,
                    items: &mut dyn Iterator<Item = (Option<String>, TyId, &Value)>,
                    close: &str| {
        out.push_str(open);
        for (i, (name, ty, value)) in items.enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            if let Some(name) = name {
                out.push_str(&name);
                out.push_str(": ");
            }
            write(program, g, ty, value, out);
        }
        out.push_str(close);
    };
    match (value, ty) {
        (Value::Void, _) => out.push_str("nothing"),
        (Value::Num(id), ty) => match known(*id) {
            Some(number) => out.push_str(&scalar(number, ty)),
            None => out.push('?'),
        },
        (Value::Str(text), _) => write!(out, "{text:?}").expect("strings don't fail"),
        (Value::Parts(parts), Ty::Struct(id, _)) => {
            let def = &program.structs[*id];
            let fields = def.fields.iter().zip(parts.iter());
            let mut fields = fields.map(|(f, value)| (Some(f.name.to_string()), f.ty, value));
            list(&format!("{}(", def.name), &mut fields, ")");
        }
        (Value::Parts(parts), Ty::Tuple(types)) => {
            let parts = types.iter().zip(parts.iter());
            list("(", &mut parts.map(|(ty, value)| (None, *ty, value)), ")");
        }
        (Value::Case(case, parts), Ty::Enum(id, _)) => {
            let case = known(*case).map_or(0, |case| case.int() as usize);
            let Some(def) = program.enums[*id].cases.get(case) else {
                return out.push('?');
            };
            let parts = parts.get(case).and_then(Option::as_ref);
            let parts = parts.map(Vec::as_slice).unwrap_or_default();
            if parts.is_empty() {
                write!(out, ".{}", def.name).expect("strings don't fail");
                return;
            }
            let parts = def.payload.iter().zip(parts);
            let mut parts =
                parts.map(|((name, ty), value)| (name.map(|name| name.to_string()), *ty, value));
            list(&format!(".{}(", def.name), &mut parts, ")");
        }
        (Value::Option(has, inner), Ty::Optional(ty)) => match inner {
            Some(inner) if g.is_true(*has) => write(program, g, *ty, inner, out),
            _ => out.push_str("none"),
        },
        (Value::List(items), Ty::List(ty) | Ty::Set(ty)) => {
            list("[", &mut items.iter().map(|value| (None, *ty, value)), "]");
        }
        (Value::Map(entries), Ty::Map(key, item)) if entries.is_empty() => {
            let _ = (key, item);
            out.push_str("[:]");
        }
        (Value::Map(entries), Ty::Map(key, item)) => {
            let mut entries = entries
                .iter()
                .map(|(k, v)| (Some(self::value(program, g, *key, k)), *item, v));
            list("[", &mut entries, "]");
        }
        _ => out.push('?'),
    }
}

fn scalar(value: Scalar, ty: &Ty) -> String {
    match (value, ty) {
        (Scalar::Int(value), Ty::Bool) => (value != 0).to_string(),
        (Scalar::Int(value), Ty::Char) => {
            let ch = char::from_u32(value as u32).unwrap_or_default();
            format!("{ch:?}")
        }
        (Scalar::Int(value), Ty::Color) => c::color_hex(value as u32),
        (Scalar::Int(value), Ty::Dim(Dim::Bytes)) => format!("{value}b"),
        (Scalar::Int(value), _) => value.to_string(),
        (Scalar::Real(value), Ty::Dim(dim)) => c::dimension_to_string(*dim, value),
        (Scalar::Real(value), ty) => {
            let text = match ty {
                Ty::Float32 => single_to_string(value),
                _ => c::float_to_string(value),
            };
            // A whole number would be an `int`, and the sign of zero isn't written.
            match value {
                0.0 if value.is_sign_negative() => "-0.0".into(),
                _ if value.is_finite() && text.bytes().all(|b| b.is_ascii_digit() || b == b'-') => {
                    text + ".0"
                }
                _ => text,
            }
        }
    }
}

/// Whether a float is one of `float32`.
pub(super) fn is_single(value: f64) -> bool {
    value.is_nan() || f64::from(value as f32) == value
}

/// A `float32` with as few digits as tell it from the others.
pub(super) fn single_to_string(value: f64) -> String {
    let shortest = (value as f32).to_string().parse();
    c::float_to_string(shortest.unwrap_or(value))
}
