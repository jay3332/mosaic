//! `json.encode` and `json.decode` on known values, as chapter 4 of the specification describes them.
//!
//! The interpreter does the same with its own values.

mod read;

use std::fmt::Write;

use super::value::Value;
use crate::const_intrinsics::{
    color_hex, date_iso, float_to_string, float32_to_string, instant_iso, time_iso,
};
use crate::json::{JsonForm, JsonForms};
use crate::{Field, Program, Ty, TyId};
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
    deepest: usize,
    longest: usize,
) -> Result<String, Failure> {
    let mut writer = Writer {
        program,
        forms: JsonForms::of(program),
        out: String::new(),
        depth: 0,
        pretty,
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
            (of, _) if self.forms.form(of) != JsonForm::Parts => return self.special(of, value),
            (Ty::Enum(id, _), Value::Variant(case, parts)) if parts.is_empty() => {
                self.string(self.program.enums[*id].cases[*case as usize].name.as_str())
            }
            _ => return self.nested(ty, value),
        }
        Ok(())
    }

    /// A type that isn't written by its parts.
    fn special(&mut self, ty: &Ty, value: &Value) -> Done {
        let text = match (self.forms.form(ty), ty, value) {
            (JsonForm::Any, Ty::Enum(id, _), Value::Variant(case, payload)) => {
                let case = &self.program.enums[*id].cases[*case as usize];
                return match (&*case.payload, &payload[..]) {
                    ([(_, ty)], [value]) => self.value(*ty, value),
                    _ => {
                        self.out.push_str("null");
                        Ok(())
                    }
                };
            }
            (JsonForm::Rest, Ty::Struct(id, _), Value::Parts(parts)) => {
                let field = &self.program.structs[*id].fields[0];
                return self.value(field.ty, &parts[0]);
            }
            (form, _, Value::Parts(parts)) => match (form, &parts[..]) {
                (JsonForm::Instant, [Value::Float(ms)]) => instant_iso(*ms),
                (JsonForm::Date, [Value::Int(year), Value::Int(month), Value::Int(day)]) => {
                    date_iso(*year as i32, *month as i32, *day as i32)
                }
                (JsonForm::Time, [Value::Int(hour), Value::Int(minute), Value::Int(second)]) => {
                    time_iso(*hour as i32, *minute as i32, *second as i32)
                }
                _ => return Err(Failure::Unknown),
            },
            _ => return Err(Failure::Unknown),
        };
        self.string(&text);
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
                    this.key(&key_text(program, *key, name)?);
                    this.value(*item, value)
                })
            }
            (Ty::Struct(id, _), Value::Parts(parts)) => {
                let all = &program.structs[*id].fields;
                let forms = self.forms;
                let rest = forms.rest_of(program, *id);
                let fields = all.iter().zip(parts.iter()).enumerate();
                let fields = fields.filter(|(i, (field, value))| {
                    Some(*i) != rest
                        && (!matches!(value, Value::None) || !forms.leaves_out_none(program, field))
                });
                let fields =
                    fields.map(|(_, (field, value))| (field.name.as_str(), field.ty, value));
                let others = match rest {
                    Some(rest) => self.others(all, rest, &parts[rest])?,
                    None => Vec::new(),
                };
                self.entries('{', '}', fields.chain(others), |this, (name, ty, value)| {
                    this.key(name);
                    this.value(ty, value)
                })
            }
            (Ty::Enum(id, _), Value::Variant(case, payload)) => {
                let case = &program.enums[*id].cases[*case as usize];
                self.entries('{', '}', std::iter::once(()), |this, ()| {
                    this.key(case.name.as_str());
                    if let ([(None, ty)], [value]) = (&*case.payload, payload.as_slice()) {
                        return this.value(*ty, value);
                    }
                    let parts = case.payload.iter().zip(payload.iter()).enumerate();
                    this.entries('{', '}', parts, |this, (i, ((name, ty), value))| {
                        match name {
                            Some(name) => this.key(name.as_str()),
                            None => this.key(&i.to_string()),
                        }
                        this.value(*ty, value)
                    })
                })
            }
            _ => Err(Failure::Unknown),
        }
    }

    /// The entries of a `Rest`, which is the field `rest` of a struct. What another field has by its name isn't among them.
    fn others<'v>(
        &self,
        fields: &[Field],
        rest: usize,
        value: &'v Value,
    ) -> Result<Vec<(&'v str, TyId, &'v Value)>, Failure> {
        let program = self.program;
        let Ty::Struct(id, _) = program.types.get(fields[rest].ty) else {
            return Err(Failure::Unknown);
        };
        let (Ty::Map(_, item), Value::Parts(parts)) =
            (program.types.get(program.structs[*id].fields[0].ty), value)
        else {
            return Err(Failure::Unknown);
        };
        let Value::Map(map) = &parts[0] else {
            return Err(Failure::Unknown);
        };
        let is_field = |name: &str| {
            let mut fields = fields.iter().enumerate();
            fields.any(|(i, field)| i != rest && field.name.as_str() == name)
        };
        let mut others = Vec::new();
        for (name, value) in map.iter() {
            let Value::Str(name) = name else {
                return Err(Failure::Unknown);
            };
            if !is_field(name) {
                others.push((&**name, *item, value));
            }
        }
        Ok(others)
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
fn key_text(program: &Program, ty: TyId, key: &Value) -> Result<String, Failure> {
    Ok(match (program.types.get(ty), key) {
        (Ty::Refined(id), _) => return key_text(program, program.refined[*id].base, key),
        (_, Value::Str(text)) => text.to_string(),
        (_, Value::Int(number)) => number.to_string(),
        (Ty::Enum(id, _), Value::Variant(case, _)) => {
            let case = &program.enums[*id].cases[*case as usize];
            case.name.as_str().to_owned()
        }
        _ => return Err(Failure::Unknown),
    })
}
