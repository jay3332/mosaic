//! Writing values as JSON.

use std::borrow::Cow;
use std::fmt::Write;

use mosaic_ir::const_intrinsics::{
    JsonNames, color_hex, date_iso, float_to_string, float32_to_string, instant_iso, json_name,
    time_iso,
};
use mosaic_ir::json::{JsonForm, JsonForms};
use mosaic_ir::{Field, Program, Ty, TyId};

use super::DEEPEST;
use crate::value::room_for;
use crate::{Code, Trap, Value};

pub(super) fn encode(
    program: &Program,
    ty: TyId,
    value: &Value,
    pretty: bool,
    names: JsonNames,
) -> Result<String, Trap> {
    let mut writer = Writer {
        program,
        out: String::new(),
        depth: 0,
        pretty,
        names,
        forms: JsonForms::of(program),
    };
    writer.value(ty, value)?;
    room_for(writer.out.len(), 1)?;
    Ok(writer.out)
}

struct Writer<'p> {
    program: &'p Program,
    out: String,
    depth: usize,
    pretty: bool,
    names: JsonNames,
    forms: JsonForms,
}

type Done = Result<(), Trap>;

impl Writer<'_> {
    fn value(&mut self, ty: TyId, value: &Value) -> Done {
        match (self.program.types.get(ty), value) {
            (Ty::Refined(id), _) => return self.value(self.program.refined[*id].base, value),
            (Ty::Optional(_), Value::None) => self.out.push_str("null"),
            (Ty::Optional(inner), _) => {
                let inner = *inner;
                return match value {
                    Value::Some(value) => self.value(inner, value),
                    _ => self.value(inner, value),
                };
            }
            (Ty::Bool, Value::Bool(value)) => {
                self.out.push_str(if *value { "true" } else { "false" })
            }
            (Ty::Int(_) | Ty::Dim(_), Value::Int(value)) => self.display(value),
            (Ty::Int(_), Value::UInt64(value)) => self.display(value),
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
            (Ty::Tuple(types), Value::Struct(parts)) => {
                self.array(types.iter().copied().zip(parts.iter()))
            }
            (Ty::List(item), Value::List(list)) => match list.as_values() {
                Some(values) => self.array(values.iter().map(|value| (*item, value))),
                None => self.bytes(&list.to_bytes()),
            },
            (Ty::Set(item), Value::Set(set)) => self.array(set.iter().map(|value| (*item, value))),
            (Ty::Map(key, item), Value::Map(map)) => {
                self.entries('{', '}', map.iter(), |this, (name, value)| {
                    this.key(&key_text(program, *key, name, this.names)?);
                    this.value(*item, value)
                })
            }
            (of @ Ty::Struct(id, _), Value::Struct(parts))
                if self.forms.form(of) == JsonForm::Rest =>
            {
                self.value(program.structs[*id].fields[0].ty, &parts[0])
            }
            (of @ Ty::Struct(..), Value::Struct(parts))
                if self.forms.form(of) != JsonForm::Parts =>
            {
                let int = |i: usize| parts[i].as_int() as i32;
                let text = match self.forms.form(of) {
                    JsonForm::Instant => instant_iso(parts[0].as_float()),
                    JsonForm::Date => date_iso(int(0), int(1), int(2)),
                    _ => time_iso(int(0), int(1), int(2)),
                };
                self.string(&text);
                Ok(())
            }
            (Ty::Struct(id, _), Value::Struct(parts)) => {
                if let Some(rest) = self.forms.rest_of(program, *id) {
                    return self.fields_and_rest(&program.structs[*id].fields, rest, parts);
                }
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
            (of @ Ty::Enum(id, _), Value::Enum(case, payload)) => {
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
                if case.payload.is_empty() {
                    self.string(&json_name(case.name.as_str(), self.names));
                    return Ok(());
                }
                self.entries('{', '}', [()].into_iter(), |this, ()| {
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
            (_, value) => Err(Trap::new(
                Code::Unsupported,
                format!("{} can't be written as JSON", value.kind()),
            )),
        }
    }

    /// A struct whose field `rest` is a `Rest`. What that has under the name of another field isn't written, because the field counts.
    fn fields_and_rest(&mut self, fields: &[Field], rest: usize, parts: &[Value]) -> Done {
        let program = self.program;
        let mut names: Vec<Cow<'_, str>> = Vec::with_capacity(fields.len());
        let mut all: Vec<(Cow<'_, str>, TyId, &Value)> = Vec::with_capacity(fields.len());
        for (i, (field, value)) in fields.iter().zip(parts).enumerate() {
            if i == rest {
                continue;
            }
            let name = json_name(field.name.as_str(), self.names);
            if !matches!(value, Value::None) || !self.forms.leaves_out_none(program, field) {
                all.push((name.clone(), field.ty, value));
            }
            names.push(name);
        }
        let (Ty::Struct(id, _), Value::Struct(values)) =
            (program.types.get(fields[rest].ty), &parts[rest])
        else {
            unreachable!("a `Rest` is a struct")
        };
        let map = program.types.get(program.structs[*id].fields[0].ty);
        let (Ty::Map(_, item), Value::Map(others)) = (map, &values[0]) else {
            unreachable!("it holds a map")
        };
        for (name, value) in others.iter() {
            let name: &str = name.as_str();
            if !names.iter().any(|own| *own == name) {
                all.push((name.into(), *item, value));
            }
        }
        self.entries('{', '}', all.into_iter(), |this, (name, ty, value)| {
            this.key(&name);
            this.value(ty, value)
        })
    }

    fn array<'v>(&mut self, items: impl Iterator<Item = (TyId, &'v Value)>) -> Done {
        self.entries('[', ']', items, |this, (ty, value)| this.value(ty, value))
    }

    fn bytes(&mut self, bytes: &[u8]) -> Done {
        self.entries('[', ']', bytes.iter(), |this, byte| {
            this.display(byte);
            Ok(())
        })
    }

    fn entries<T>(
        &mut self,
        open: char,
        close: char,
        items: impl Iterator<Item = T>,
        mut write: impl FnMut(&mut Self, T) -> Done,
    ) -> Done {
        if self.depth == DEEPEST {
            return Err(Trap::new(
                Code::TooDeep,
                format!("a value nested more than {DEEPEST} deep can't be written as JSON"),
            ));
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
        let mut rest = text;
        while let Some(at) = rest
            .bytes()
            .position(|b| b < 0x20 || b == b'"' || b == b'\\')
        {
            self.out.push_str(&rest[..at]);
            match rest.as_bytes()[at] {
                b'"' => self.out.push_str("\\\""),
                b'\\' => self.out.push_str("\\\\"),
                b'\n' => self.out.push_str("\\n"),
                b'\r' => self.out.push_str("\\r"),
                b'\t' => self.out.push_str("\\t"),
                other => {
                    write!(self.out, "\\u{other:04x}").expect("writing to a string always works")
                }
            }
            rest = &rest[at + 1..];
        }
        self.out.push_str(rest);
        self.out.push('"');
    }
}

/// A key of a map as text.
fn key_text(program: &Program, ty: TyId, key: &Value, names: JsonNames) -> Result<String, Trap> {
    Ok(match (program.types.get(ty), key) {
        (Ty::Refined(id), _) => return key_text(program, program.refined[*id].base, key, names),
        (_, Value::Str(text)) => text.as_str().to_owned(),
        (_, Value::Int(number)) => number.to_string(),
        (_, Value::UInt64(number)) => number.to_string(),
        (Ty::Enum(id, _), Value::Enum(case, _)) => {
            let case = &program.enums[*id].cases[*case as usize];
            json_name(case.name.as_str(), names).into_owned()
        }
        (_, other) => {
            return Err(Trap::new(
                Code::Unsupported,
                format!("{} can't be a key in JSON", other.kind()),
            ));
        }
    })
}
