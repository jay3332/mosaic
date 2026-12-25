//! `json.encode` and `json.decode` on known values, as chapter 4 of the specification describes them.
//!
//! The interpreter does the same with its own values.

mod read;

use std::fmt::Write;

use super::value::Value;
use crate::const_intrinsics::{
    JsonNames, color_hex, date_iso, float_to_string, float32_to_string, instant_iso, json_name,
    time_iso,
};
use crate::json::{JsonForm, JsonForms};
use crate::{Program, Ty, TyId};
pub(super) use read::decode;

/// How deep lists and objects can be nested.
pub(super) const DEEPEST: usize = 1000;

/// Why there is no text.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// The value is nested deeper than what was allowed.
    TooDeep,
    /// The text is longer than what was allowed.
    TooLong,
    /// There is something in it that has no text.
    Unknown,
}

type Done = Result<(), Failure>;

/// A value of the type `ty` as JSON, which may be nested so deep, and so long.
pub(super) fn encode(
    program: &Program,
    ty: TyId,
    value: &Value,
    pretty: bool,
    names: JsonNames,
    deepest: usize,
    longest: usize,
) -> Result<String, Failure> {
    let mut writer = Writer {
        program,
        forms: JsonForms::of(program),
        out: String::new(),
        depth: 0,
        pretty,
        names,
        deepest,
        longest,
    };
    writer.value(ty, value)?;
    Ok(writer.out)
}

struct Writer<'p> {
    program: &'p Program,
    forms: JsonForms,
    out: String,
    depth: usize,
    pretty: bool,
    names: JsonNames,
    deepest: usize,
    longest: usize,
}

impl Writer<'_> {
    fn value(&mut self, ty: TyId, value: &Value) -> Done {
        match (self.program.types.get(ty), value) {
            (Ty::Refined(id), _) => return self.value(self.program.refined[*id].base, value),
            (Ty::Optional(_), Value::None) => self.out.push_str("null"),
            (Ty::Optional(inner), Value::Some(value)) => return self.value(*inner, value),
            (Ty::Bool, Value::Bool(value)) => self.display(value),
            (Ty::Int(_) | Ty::Dim(_), Value::Int(value)) => self.display(value),
            (Ty::Float | Ty::Float32 | Ty::Dim(_), Value::Float(value)) => {
                let text = match self.program.types.get(ty) {
                    _ if !value.is_finite() => "null",
                    Ty::Float32 => &float32_to_string(*value as f32),
                    _ => &float_to_string(*value),
                };
                self.out.push_str(text);
            }
            (Ty::Char, Value::Char(value)) => self.string(value.encode_utf8(&mut [0; 4])),
            (Ty::Str, Value::Str(value)) => self.string(value),
            (Ty::Color, Value::Color(value)) => self.string(&color_hex(*value)),
            _ => return self.nested(ty, value),
        }
        Ok(())
    }

    /// Something with parts.
    fn nested(&mut self, ty: TyId, value: &Value) -> Done {
        let program = self.program;
        match (program.types.get(ty), value) {
            (Ty::Tuple(types), Value::Parts(parts)) => {
                self.array(types.iter().copied().zip(parts.iter()))
            }
            (Ty::List(item), Value::List(items)) => self.array(items.iter().map(|v| (*item, v))),
            (Ty::Set(item), Value::Set(set)) => self.array(set.iter().map(|(v, ())| (*item, v))),
            (Ty::Map(key, item), Value::Map(map)) => {
                self.entries('{', '}', map.iter(), |this, (name, value)| {
                    this.key(&key_text(program, *key, name, this.names)?);
                    this.value(*item, value)
                })
            }
            (of @ Ty::Struct(..), Value::Parts(parts))
                if self.forms.form(of) != JsonForm::Parts =>
            {
                let int = |i: usize| match parts.get(i) {
                    Some(Value::Int(value)) => i32::try_from(*value).ok(),
                    _ => None,
                };
                let written =
                    |write: fn(i32, i32, i32) -> String| Some(write(int(0)?, int(1)?, int(2)?));
                let text = match (self.forms.form(of), parts.as_slice()) {
                    (JsonForm::Instant, [Value::Float(ms)]) => Some(instant_iso(*ms)),
                    (JsonForm::Date, _) => written(date_iso),
                    (JsonForm::Time, _) => written(time_iso),
                    _ => None,
                };
                self.string(&text.ok_or(Failure::Unknown)?);
                Ok(())
            }
            (Ty::Struct(id, _), Value::Parts(parts)) => {
                let fields = program.structs[*id].fields.iter().zip(parts.iter());
                let forms = self.forms;
                let fields = fields.filter(|(field, value)| {
                    !matches!(value, Value::None) || !forms.leaves_out_none(program, field)
                });
                self.entries('{', '}', fields, |this, (field, value)| {
                    this.name(field.name.as_str());
                    this.value(field.ty, value)
                })
            }
            (of @ Ty::Enum(id, _), Value::Variant(case, payload)) => {
                let case = &program.enums[*id].cases[*case as usize];
                if self.forms.form(of) == JsonForm::Any {
                    return match (&*case.payload, payload.as_slice()) {
                        ([(_, ty)], [value]) => self.value(*ty, value),
                        _ => {
                            self.out.push_str("null");
                            Ok(())
                        }
                    };
                }
                if payload.is_empty() {
                    self.string(&json_name(case.name.as_str(), self.names));
                    return Ok(());
                }
                self.entries('{', '}', std::iter::once(()), |this, ()| {
                    this.name(case.name.as_str());
                    if let ([(None, ty)], [value]) = (&*case.payload, payload.as_slice()) {
                        return this.value(*ty, value);
                    }
                    let parts = case.payload.iter().zip(payload.iter()).enumerate();
                    this.entries('{', '}', parts, |this, (i, ((name, ty), value))| {
                        match name {
                            Some(name) => this.name(name.as_str()),
                            None => this.key(&i.to_string()),
                        }
                        this.value(*ty, value)
                    })
                })
            }
            _ => Err(Failure::Unknown),
        }
    }

    fn array<'v>(&mut self, items: impl Iterator<Item = (TyId, &'v Value)>) -> Done {
        self.entries('[', ']', items, |this, (ty, value)| this.value(ty, value))
    }

    fn entries<T>(
        &mut self,
        open: char,
        close: char,
        items: impl Iterator<Item = T>,
        mut write: impl FnMut(&mut Self, T) -> Done,
    ) -> Done {
        if self.depth == self.deepest {
            return Err(Failure::TooDeep);
        }
        self.out.push(open);
        self.depth += 1;
        let mut empty = true;
        for item in items {
            if !empty {
                self.out.push(',');
            }
            empty = false;
            self.line();
            write(self, item)?;
            if self.out.len() > self.longest {
                return Err(Failure::TooLong);
            }
        }
        self.depth -= 1;
        if !empty {
            self.line();
        }
        self.out.push(close);
        Ok(())
    }

    fn line(&mut self) {
        if self.pretty {
            self.out.push('\n');
            self.out.extend(std::iter::repeat_n("  ", self.depth));
        }
    }

    /// The name of a field or a case.
    fn name(&mut self, name: &str) {
        self.key(&json_name(name, self.names));
    }

    fn key(&mut self, name: &str) {
        self.string(name);
        self.out.push_str(if self.pretty { ": " } else { ":" });
    }

    fn display(&mut self, value: &impl std::fmt::Display) {
        write!(self.out, "{value}").expect("writing to a string always works");
    }

    fn string(&mut self, text: &str) {
        self.out.push('"');
        for c in text.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if c < ' ' => write!(self.out, "\\u{:04x}", u32::from(c))
                    .expect("writing to a string always works"),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}

/// A key of a map as text.
fn key_text(program: &Program, ty: TyId, key: &Value, names: JsonNames) -> Result<String, Failure> {
    Ok(match (program.types.get(ty), key) {
        (Ty::Refined(id), _) => return key_text(program, program.refined[*id].base, key, names),
        (_, Value::Str(text)) => text.to_string(),
        (_, Value::Int(number)) => number.to_string(),
        (Ty::Enum(id, _), Value::Variant(case, _)) => {
            let case = &program.enums[*id].cases[*case as usize];
            json_name(case.name.as_str(), names).into_owned()
        }
        _ => return Err(Failure::Unknown),
    })
}
