//! Making values of JSON.

use std::borrow::Cow;
use std::collections::HashMap;

use mosaic_ir::const_intrinsics::{
    JsonNames, json_name, parse_color, parse_date, parse_instant, parse_int, parse_time,
    parse_whole,
};
use mosaic_ir::json::tape::{Kind, Tape};
use mosaic_ir::json::{JsonCase, JsonForm, JsonForms};
use mosaic_ir::{Dim, EnumId, IntTy, RefinedId, StructId, Ty, TyId, TypeTable};

use crate::foreign::holds;
use crate::{Code, Cx, Fields, Map, Set, Trap, Value};

/// What is wrong with a text that no `string` can be.
const HALF: &str = "the text has half of a character in it";

pub(super) fn decode(
    cx: &mut Cx<'_>,
    ty: TyId,
    text: &str,
    names: JsonNames,
) -> Result<Value, Trap> {
    let read = match Tape::new(text) {
        Ok(tape) => Reader {
            tape: &tape,
            names,
            forms: JsonForms::of(cx.program()),
            cx,
        }
        .value(ty, 0),
        Err(wrong) => bad(wrong.message),
    };
    match read {
        Ok(value) => Ok(Value::ok(value)),
        Err(Problem::Stop(trap)) => Err(trap),
        Err(Problem::Bad(bad)) => {
            let mut path = String::new();
            for step in bad.steps.iter().rev() {
                if !path.is_empty() {
                    path.push('.');
                }
                path.push_str(step);
            }
            Ok(Value::error(Value::structure([
                bad.message.into(),
                path.into(),
            ])))
        }
    }
}

/// Why there is no value.
enum Problem {
    /// The text is wrong.
    Bad(Box<Bad>),
    /// The program stops.
    Stop(Trap),
}

struct Bad {
    message: String,
    /// The way there, innermost first.
    steps: Vec<String>,
}

impl From<Trap> for Problem {
    fn from(trap: Trap) -> Self {
        Self::Stop(trap)
    }
}

type Read<T = Value> = Result<T, Problem>;

#[cold]
fn bad<T>(message: impl Into<String>) -> Read<T> {
    Err(Problem::Bad(Box::new(Bad {
        message: message.into(),
        steps: Vec::new(),
    })))
}

trait At {
    /// Says that a problem is in this part.
    fn at(self, step: impl FnOnce() -> String) -> Self;
}

impl<T> At for Read<T> {
    fn at(mut self, step: impl FnOnce() -> String) -> Self {
        if let Err(Problem::Bad(bad)) = &mut self {
            bad.steps.push(step());
        }
        self
    }
}

struct Reader<'a, 'c, 't> {
    cx: &'a mut Cx<'c>,
    tape: &'a Tape<'t>,
    names: JsonNames,
    forms: JsonForms,
}

impl Reader<'_, '_, '_> {
    /// The value of the type `ty` that a part of the text stands for.
    fn value(&mut self, ty: TyId, part: usize) -> Read {
        match *self.cx.ty(ty) {
            Ty::Bool => match self.tape.kind(part) {
                Kind::True => Ok(Value::Bool(true)),
                Kind::False => Ok(Value::Bool(false)),
                _ => self.expected("a boolean", part),
            },
            Ty::Int(ty) => self.int(ty, part),
            Ty::Dim(Dim::Bytes) => self.int(IntTy::I64, part),
            Ty::Float | Ty::Dim(_) => self.float(part).map(Value::Float),
            Ty::Float32 => self
                .float(part)
                .map(|value| Value::Float(f64::from(value as f32))),
            Ty::Char | Ty::Str | Ty::Color => self.text(ty, part),
            Ty::Optional(inner) => match self.tape.kind(part) {
                // A `Json` can be `null` itself.
                Kind::Null if self.form(inner) != JsonForm::Any => Ok(Value::None),
                _ => self.value(inner, part).map(Value::some),
            },
            Ty::Refined(id) => self.refined(id, part),
            Ty::Tuple(_) => self.tuple(ty, part),
            Ty::List(item) => self.list(item, part),
            Ty::Set(item) => {
                let items = self.list(item, part)?;
                Ok(items.as_list().iter().collect::<Set>().into())
            }
            Ty::Map(key, item) => self.map(key, item, part),
            Ty::Struct(id, _) => match self.form(ty) {
                JsonForm::Parts => self.structure(id, part),
                JsonForm::Rest => {
                    let values = self.cx.program().structs[id].fields[0].ty;
                    Ok(Value::structure([self.value(values, part)?]))
                }
                form => self.moment(form, part),
            },
            Ty::Enum(id, _) if self.form(ty) == JsonForm::Any => self.any(id, part),
            Ty::Enum(id, _) => self.variant(id, part),
            _ => Err(Trap::new(Code::Unsupported, "a type that can't be read from JSON").into()),
        }
    }

    fn form(&self, ty: TyId) -> JsonForm {
        self.forms.form(self.cx.ty(ty))
    }

    /// A `Json`.
    fn any(&mut self, id: EnumId, part: usize) -> Read {
        let case = match self.tape.kind(part) {
            Kind::Null => return Ok(Value::Enum(JsonCase::Null as u32, Fields::default())),
            Kind::True | Kind::False => JsonCase::Bool,
            Kind::Number => JsonCase::Number,
            Kind::Text(_) => JsonCase::Text,
            Kind::List => JsonCase::List,
            Kind::Object => JsonCase::Object,
        } as u32;
        let ty = self.cx.program().enums[id].cases[case as usize].payload[0].1;
        let value = self.value(ty, part)?;
        Ok(Value::Enum(case, vec![value].into()))
    }

    /// An `Instant`, a `Date` or a `Time`.
    fn moment(&self, form: JsonForm, part: usize) -> Read {
        let text = self.string(part)?;
        let small = |value: i32| Value::Int(value.into());
        let value = match form {
            JsonForm::Instant => {
                parse_instant(&text).map(|ms| Value::structure([Value::Float(ms)]))
            }
            JsonForm::Date => parse_date(&text)
                .map(|(year, month, day)| Value::structure([year, month, day].map(small))),
            _ => parse_time(&text)
                .map(|s| Value::structure([s / 3600, s / 60 % 60, s % 60].map(small))),
        };
        value.map_or_else(|| bad(form.expected()), Ok)
    }

    #[cold]
    fn expected<T>(&self, wanted: &str, part: usize) -> Read<T> {
        bad(format!(
            "expected {wanted} but found {}",
            self.tape.kind(part).name()
        ))
    }

    fn int(&self, ty: IntTy, part: usize) -> Read {
        if self.tape.kind(part) != Kind::Number {
            return self.expected("a number", part);
        }
        let written = self.tape.number(part);
        let (least, greatest) = ty.range();
        match parse_whole(written).filter(|value| (least..=greatest).contains(value)) {
            // Only a `uint64` can be greater than an `i64`.
            Some(value) if ty == IntTy::U64 => Ok(Value::UInt64(value as u64)),
            Some(value) => Ok(Value::Int(value as i64)),
            None => bad(format!("{written} isn't a whole number that fits")),
        }
    }

    fn float(&self, part: usize) -> Read<f64> {
        if self.tape.kind(part) != Kind::Number {
            return self.expected("a number", part);
        }
        Ok(self
            .tape
            .number(part)
            .parse()
            .expect("JSON has a part of Rust's numbers"))
    }

    /// The characters of a text.
    fn string(&self, part: usize) -> Read<std::borrow::Cow<'_, str>> {
        if !matches!(self.tape.kind(part), Kind::Text(_)) {
            return self.expected("a text", part);
        }
        match self.tape.string(part) {
            Some(text) => Ok(text),
            None => bad(HALF),
        }
    }

    fn text(&self, ty: TyId, part: usize) -> Read {
        let text = self.string(part)?;
        match self.cx.ty(ty) {
            Ty::Str => Ok(Value::str(&text)),
            Ty::Color => match parse_color(&text) {
                Some(color) => Ok(Value::Color(color)),
                None => bad(format!("{text:?} isn't a color such as \"#ff8000\"")),
            },
            _ => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(one), None) => Ok(Value::Char(one)),
                    _ => bad("expected one character"),
                }
            }
        }
    }

    fn refined(&mut self, id: RefinedId, part: usize) -> Read {
        let base = self.cx.program().refined[id].base;
        let value = self.value(base, part)?;
        self.check(id, value)
    }

    /// Runs the condition of a refinement type.
    fn check(&mut self, id: RefinedId, value: Value) -> Read {
        let refined = &self.cx.program().refined[id];
        let (name, condition) = (refined.name, refined.condition);
        if holds(self.cx, condition, &value)? {
            Ok(value)
        } else {
            bad(format!("the value isn't a `{}`", name.as_str()))
        }
    }

    fn list(&mut self, item: TyId, part: usize) -> Read {
        if self.tape.kind(part) != Kind::List {
            return self.expected("a list", part);
        }
        if matches!(self.cx.ty(item), Ty::Int(IntTy::U8)) {
            let bytes = self.tape.inside(part).enumerate().map(|(i, part)| {
                let byte = self.int(IntTy::U8, part).at(|| i.to_string())?;
                Ok(byte.as_int() as u8)
            });
            return Ok(Value::bytes(bytes.collect::<Read<Vec<u8>>>()?));
        }
        let tape = self.tape;
        let items = tape
            .inside(part)
            .enumerate()
            .map(|(i, part)| self.value(item, part).at(|| i.to_string()));
        Ok(items.collect::<Read<Vec<Value>>>()?.into())
    }

    fn tuple(&mut self, ty: TyId, part: usize) -> Read {
        if self.tape.kind(part) != Kind::List {
            return self.expected("a list", part);
        }
        let tape = self.tape;
        let mut parts = tape.inside(part);
        let mut values = Vec::new();
        loop {
            let i = values.len();
            let Ty::Tuple(types) = self.cx.ty(ty) else {
                unreachable!("the type doesn't change")
            };
            let Some(&ty) = types.get(i) else { break };
            let Some(part) = parts.next() else {
                return bad("too few items").at(|| i.to_string());
            };
            values.push(self.value(ty, part).at(|| i.to_string())?);
        }
        Ok(Value::Struct(values.into()))
    }

    fn map(&mut self, key: TyId, item: TyId, part: usize) -> Read {
        if self.tape.kind(part) != Kind::Object {
            return self.expected("an object", part);
        }
        // The last entry with a key counts, but the first one says where the key is in the order.
        let mut last = Map::default();
        let mut keys = Vec::new();
        let mut wrong = None;
        for (name, value) in self.tape.entries(part) {
            match self.key(key, name) {
                Ok(key) => {
                    last.insert(key.clone(), Value::Int(value as i64));
                    keys.push((key, value));
                }
                Err(problem) => {
                    // Entries before this one can be wrong too, and come first.
                    wrong = Some(problem);
                    break;
                }
            }
        }
        for (key, value) in keys {
            let place = last.get_mut(&key).expect("every key was inserted");
            if matches!(place, Value::Int(last) if *last == value as i64) {
                let read = self.value(item, value).at(|| self.name(value - 1));
                *last.get_mut(&key).expect("every key was inserted") = read?;
            }
        }
        match wrong {
            Some(problem) => Err(problem),
            None => Ok(last.into()),
        }
    }

    /// A key as it stands in a path.
    fn name(&self, key: usize) -> String {
        self.tape
            .string(key)
            .map_or_else(String::new, |name| name.into_owned())
    }

    fn key(&mut self, ty: TyId, part: usize) -> Read {
        match *self.cx.ty(ty) {
            Ty::Refined(id) => {
                let base = self.cx.program().refined[id].base;
                let key = self.key(base, part)?;
                self.check(id, key).at(|| self.name(part))
            }
            Ty::Str => Ok(Value::str(&self.string(part)?)),
            Ty::Int(ty) => {
                let name = self.string(part)?;
                let (least, greatest) = ty.range();
                let key = if ty == IntTy::U64 {
                    name.parse().ok().map(Value::UInt64)
                } else {
                    parse_int(&name, least as i64, greatest as i64).map(Value::Int)
                };
                match key {
                    Some(key) => Ok(key),
                    None => bad(format!("the key {name:?} isn't a whole number that fits"))
                        .at(|| name.into_owned()),
                }
            }
            Ty::Enum(id, _) => {
                let case = self.case(id, part).at(|| self.name(part))?;
                Ok(Value::Enum(case, Fields::default()))
            }
            _ => Err(Trap::new(Code::Unsupported, "a type that can't be a key in JSON").into()),
        }
    }

    fn structure(&mut self, id: StructId, part: usize) -> Read {
        if self.tape.kind(part) != Kind::Object {
            return self.expected("an object", part);
        }
        let tape = self.tape;
        let fields = &self.cx.program().structs[id].fields;
        let names: Vec<(Cow<'_, str>, TyId)> = fields
            .iter()
            .map(|field| (json_name(field.name.as_str(), self.names), field.ty))
            .collect();
        let mut values = vec![None; names.len()];
        if let Some(rest) = self.forms.rest_of(self.cx.program(), id) {
            self.fields_and_rest(part, &names, rest, &mut values)?;
        } else {
            for (field, value) in entries_by_name(tape, part, &names) {
                let (name, ty) = &names[field];
                values[field] = Some(self.value(*ty, value).at(|| name.to_string())?);
            }
        }
        let mut fields = Vec::with_capacity(names.len());
        for (i, value) in values.into_iter().enumerate() {
            fields.push(match value {
                Some(value) => value,
                None if self.cx.program().structs[id].fields[i].default.is_some() => {
                    self.cx.field_default(id, i)?
                }
                None => self.missing(&names[i])?,
            });
        }
        Ok(Value::Struct(fields.into()))
    }

    /// Reads the fields of a struct that are there. The field `rest` is a `Rest`, and gets the entries that no other field has.
    fn fields_and_rest(
        &mut self,
        object: usize,
        names: &[(Cow<'_, str>, TyId)],
        rest: usize,
        values: &mut [Option<Value>],
    ) -> Read<()> {
        let program = self.cx.program();
        let Ty::Struct(id, _) = *self.cx.ty(names[rest].1) else {
            unreachable!("a `Rest` is a struct")
        };
        let Ty::Map(_, item) = *self.cx.ty(program.structs[id].fields[0].ty) else {
            unreachable!("it holds a map")
        };
        let tape = self.tape;
        // The last entry with a name counts.
        let entries = tape.entries(object);
        let last: HashMap<_, _> = entries
            .filter_map(|(key, value)| Some((tape.string(key)?, value)))
            .collect();
        let mut others = Map::default();
        for (key, value) in tape.entries(object) {
            let Some(name) = tape.string(key) else {
                return bad(HALF);
            };
            let counts = last.get(&name) == Some(&value);
            let mut fields = names.iter().enumerate();
            let field = fields.position(|(i, (other, _))| i != rest && *other == name);
            match field {
                Some(field) if counts => {
                    let read = self.value(names[field].1, value);
                    values[field] = Some(read.at(|| name.into_owned())?);
                }
                Some(_) => {}
                None => {
                    // The first one says where the name is in the order.
                    let read = if counts {
                        self.value(item, value).at(|| name.to_string())?
                    } else {
                        Value::None
                    };
                    others.insert(Value::str(&name), read);
                }
            }
        }
        values[rest] = Some(Value::structure([others.into()]));
        Ok(())
    }

    /// What an entry that isn't there gives.
    fn missing(&self, (name, ty): &(Cow<'_, str>, TyId)) -> Read {
        match self.cx.ty(*ty) {
            Ty::Optional(_) => Ok(Value::None),
            _ => bad(format!("there is no {name:?}")).at(|| name.to_string()),
        }
    }

    /// The case whose name a text is.
    fn case(&self, id: EnumId, part: usize) -> Read<u32> {
        let name = self.string(part)?;
        let cases = &self.cx.program().enums[id].cases;
        match (cases.iter()).position(|case| json_name(case.name.as_str(), self.names) == name) {
            Some(case) => Ok(case as u32),
            None => bad(format!("there is no case {name:?}")),
        }
    }

    fn variant(&mut self, id: EnumId, part: usize) -> Read {
        let kind = self.tape.kind(part);
        if matches!(kind, Kind::Text(_)) {
            let case = self.case(id, part)?;
            let declared = &self.cx.program().enums[id].cases[case as usize];
            if !declared.payload.is_empty() {
                let name = json_name(declared.name.as_str(), self.names);
                return bad(format!("\"{name}\" needs values"));
            }
            return Ok(Value::Enum(case, Fields::default()));
        }
        if kind != Kind::Object {
            let plain = self.cx.program().enums[id]
                .cases
                .iter()
                .all(|case| case.payload.is_empty());
            return self.expected(
                if plain {
                    "a text"
                } else {
                    "a text or an object"
                },
                part,
            );
        }
        let Some((key, _)) = self.tape.entries(part).next() else {
            return bad("the object is empty");
        };
        let case = self.case(id, key)?;
        let declared = &self.cx.program().enums[id].cases[case as usize];
        let name = json_name(declared.name.as_str(), self.names);
        if declared.payload.is_empty() {
            return bad(format!(
                "\"{name}\" has no values, so it is written as a text"
            ));
        }
        let entries = entries_by_name(self.tape, part, &[(name.clone(), TypeTable::VOID)]);
        let (_, value) = entries[0];
        let payload = declared.payload.clone();
        let parts = match &*payload {
            [(None, ty)] => vec![self.value(*ty, value).at(|| name.to_string())?],
            _ => {
                let parts = self.payload(id, case, &payload, value);
                parts.at(|| name.to_string())?
            }
        };
        Ok(Value::Enum(case, parts.into()))
    }

    fn payload(
        &mut self,
        id: EnumId,
        case: u32,
        payload: &[(Option<mosaic_base::Symbol>, TyId)],
        part: usize,
    ) -> Read<Vec<Value>> {
        if self.tape.kind(part) != Kind::Object {
            return self.expected("an object", part);
        }
        let positions: Vec<String> = (0..payload.len()).map(|i| i.to_string()).collect();
        let named = payload.iter().zip(&positions);
        let names: Vec<(Cow<'_, str>, TyId)> = named
            .map(|((name, ty), position)| match name {
                Some(name) => (json_name(name.as_str(), self.names), *ty),
                None => (position.as_str().into(), *ty),
            })
            .collect();
        let mut values = vec![None; names.len()];
        for (i, value) in entries_by_name(self.tape, part, &names) {
            let (name, ty) = &names[i];
            values[i] = Some(self.value(*ty, value).at(|| name.to_string())?);
        }
        let has_default = |cx: &Cx<'_>, i| {
            let case = &cx.program().enums[id].cases[case as usize];
            case.default_of(i).is_some()
        };
        let mut parts = Vec::with_capacity(names.len());
        for (i, value) in values.into_iter().enumerate() {
            parts.push(match value {
                Some(value) => value,
                None if has_default(self.cx, i) => self.cx.part_default(id, case, i)?,
                None => self.missing(&names[i])?,
            });
        }
        Ok(parts)
    }
}

/// The parts with the values for the names, with the positions of those, in the order of the text. The last entry with a name counts, and
/// entries with other names are left out.
fn entries_by_name(
    tape: &Tape<'_>,
    object: usize,
    names: &[(Cow<'_, str>, TyId)],
) -> Vec<(usize, usize)> {
    const NONE: usize = usize::MAX;
    let mut last = vec![NONE; names.len()];
    let mut entries = Vec::with_capacity(names.len());
    let mut likely = 0;
    for (key, value) in tape.entries(object) {
        let Some(name) = tape.string(key) else {
            continue;
        };
        // Usually they are in the order of the declaration.
        let place = match names.get(likely) {
            Some((likely_name, _)) if *likely_name == name => Some(likely),
            _ => names.iter().position(|(other, _)| *other == name),
        };
        if let Some(place) = place {
            likely = place + 1;
            last[place] = value;
            entries.push((place, value));
        }
    }
    entries.retain(|(place, value)| last[*place] == *value);
    entries
}
