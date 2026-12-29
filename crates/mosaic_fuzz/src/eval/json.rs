//! JSON, by the table in the chapter on types.

use std::fmt::Write;
use std::rc::Rc;

use super::{Eval, ops, put, set};
use crate::ast::{Field, Kind, Program, Shape, Type};
use crate::program::{ERROR, JSON, JSON_ERROR, OK, REST, RESULT};
use crate::value::{Value, color_text, float_text};

fn quoted(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Writer<'p> {
    program: &'p Program,
    out: String,
    /// How many levels deep, if each entry stands on its own line.
    depth: Option<usize>,
}

impl Writer<'_> {
    fn line(&mut self) {
        if let Some(depth) = self.depth {
            self.out.push('\n');
            self.out.push_str(&"  ".repeat(depth));
        }
    }

    fn group<T>(&mut self, brackets: [char; 2], items: Vec<T>, mut each: impl FnMut(&mut Self, T)) {
        self.out.push(brackets[0]);
        let is_empty = items.is_empty();
        self.depth = self.depth.map(|d| d + 1);
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            self.line();
            each(self, item);
        }
        self.depth = self.depth.map(|d| d - 1);
        if !is_empty {
            self.line();
        }
        self.out.push(brackets[1]);
    }

    fn object(&mut self, entries: Vec<(String, &Value)>) {
        self.group(['{', '}'], entries, |w, (key, value)| {
            w.key(&key);
            w.value(value);
        });
    }

    fn key(&mut self, key: &str) {
        quoted(key, &mut self.out);
        self.out.push(':');
        if self.depth.is_some() {
            self.out.push(' ');
        }
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Bool(_) | Value::Int(..) => {
                self.out.push_str(&value.describe().expect("it has a text"))
            }
            Value::Float(_) | Value::Float32(_) | Value::Dim(..) => {
                let x = value.as_float();
                self.out.push_str(&if x.is_finite() {
                    match value {
                        Value::Float32(_) => value.describe().expect("it has a text"),
                        _ => float_text(x),
                    }
                } else {
                    "null".into()
                });
            }
            Value::Bytes(n) => self.out.push_str(&n.to_string()),
            Value::Char(c) => quoted(&c.to_string(), &mut self.out),
            Value::Str(text) => quoted(text, &mut self.out),
            Value::Color(color) => quoted(&color_text(*color), &mut self.out),
            Value::None => self.out.push_str("null"),
            Value::Some(inner) => self.value(inner),
            Value::List(items) | Value::Set(items) | Value::Tuple(items) => {
                self.group(['[', ']'], items.iter().collect(), Self::value);
            }
            Value::Map(entries) => {
                let entries = entries.iter().map(|(k, v)| (self.key_text(k), v)).collect();
                self.object(entries);
            }
            Value::Struct(REST, parts) => self.value(&parts[0]),
            Value::Struct(def, parts) => {
                let rest = self.program.types[*def].shape.rest();
                let Shape::Struct(fields) = &self.program.types[*def].shape else {
                    panic!("not a struct")
                };
                // Without `null`, reading would give the default.
                let comes_back = |field: &Field| {
                    let default = field.default.as_ref();
                    default.is_none_or(|default| matches!(default.kind, Kind::None))
                };
                let mut names = Vec::new();
                let mut entries = Vec::new();
                for (i, (field, value)) in fields.iter().zip(parts.iter()).enumerate() {
                    if rest == Some(i) {
                        continue;
                    }
                    let name = self.program.name(field.name.expect("fields have names"));
                    names.push(name);
                    if !matches!(value, Value::None) || !comes_back(field) {
                        entries.push((name.to_string(), value));
                    }
                }
                // A field counts, also when it is left out.
                if let Some(rest) = rest
                    && let Value::Struct(_, values) = &parts[rest]
                    && let Value::Map(others) = &values[0]
                {
                    let others = others
                        .iter()
                        .map(|(name, value)| (self.key_text(name), value));
                    entries.extend(others.filter(|(name, _)| !names.contains(&&**name)));
                }
                self.object(entries);
            }
            Value::Enum(JSON, _, parts) => match &parts[..] {
                [] => self.out.push_str("null"),
                all => self.value(&all[0]),
            },
            Value::Enum(def, case, parts) => {
                let Shape::Enum(cases) = &self.program.types[*def].shape else {
                    panic!("not an enum")
                };
                let (name, fields) = &cases[*case];
                let name = self.program.name(*name).to_string();
                if parts.is_empty() {
                    quoted(&name, &mut self.out);
                    return;
                }
                self.group(['{', '}'], vec![()], |w, ()| {
                    w.key(&name);
                    if let ([part], [value]) = (&fields[..], &parts[..])
                        && part.name.is_none()
                    {
                        w.value(value);
                    } else {
                        let names = part_names(w.program, fields);
                        w.object(names.into_iter().zip(parts.iter()).collect());
                    }
                });
            }
            other => panic!("{other:?} can't be written as JSON"),
        }
    }

    fn key_text(&self, key: &Value) -> String {
        match key {
            Value::Enum(def, case, _) => {
                let Shape::Enum(cases) = &self.program.types[*def].shape else {
                    panic!("not an enum")
                };
                self.program.name(cases[*case].0).to_string()
            }
            _ => key.describe().expect("a key has a text"),
        }
    }
}

fn part_names(program: &Program, fields: &[crate::ast::Field]) -> Vec<String> {
    fields
        .iter()
        .enumerate()
        .map(|(i, field)| {
            field
                .name
                .map_or_else(|| i.to_string(), |id| program.name(id).to_string())
        })
        .collect()
}

/// `json.encode(value, pretty: pretty)`.
pub fn encode(program: &Program, value: &Value, pretty: bool) -> String {
    let mut writer = Writer {
        program,
        out: String::new(),
        depth: pretty.then_some(0),
    };
    writer.value(value);
    writer.out
}

/// What a text of JSON says.
#[derive(Clone, Debug)]
enum Json {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

/// The text isn't JSON.
struct NotJson;

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn space(&mut self) {
        self.at += self.rest().len()
            - self
                .rest()
                .trim_start_matches([' ', '\t', '\n', '\r'])
                .len();
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.at += text.len();
        }
        found
    }

    fn value(&mut self) -> Result<Json, NotJson> {
        self.space();
        let value = if self.eat("null") {
            Json::Null
        } else if self.eat("true") {
            Json::Bool(true)
        } else if self.eat("false") {
            Json::Bool(false)
        } else if self.rest().starts_with('"') {
            Json::Text(self.string()?)
        } else if self.eat("[") {
            let mut items = Vec::new();
            self.space();
            while !self.eat("]") {
                if !items.is_empty() && !self.eat(",") {
                    return Err(NotJson);
                }
                items.push(self.value()?);
            }
            Json::List(items)
        } else if self.eat("{") {
            let mut entries = Vec::new();
            self.space();
            while !self.eat("}") {
                if !entries.is_empty() && !self.eat(",") {
                    return Err(NotJson);
                }
                self.space();
                let key = self.string()?;
                self.space();
                if !self.eat(":") {
                    return Err(NotJson);
                }
                entries.push((key, self.value()?));
            }
            Json::Object(entries)
        } else {
            self.number()?
        };
        self.space();
        Ok(value)
    }

    fn digits(&mut self) -> usize {
        let count = self.rest().len()
            - self
                .rest()
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .len();
        self.at += count;
        count
    }

    fn number(&mut self) -> Result<Json, NotJson> {
        let start = self.at;
        self.eat("-");
        if !self.eat("0") && self.digits() == 0 {
            return Err(NotJson);
        }
        if self.eat(".") && self.digits() == 0 {
            return Err(NotJson);
        }
        if self.eat("e") || self.eat("E") {
            let _ = self.eat("+") || self.eat("-");
            if self.digits() == 0 {
                return Err(NotJson);
            }
        }
        Ok(Json::Number(self.text[start..self.at].to_string()))
    }

    fn string(&mut self) -> Result<String, NotJson> {
        if !self.eat("\"") {
            return Err(NotJson);
        }
        let mut units: Vec<u16> = Vec::new();
        loop {
            let c = self.rest().chars().next().ok_or(NotJson)?;
            self.at += c.len_utf8();
            match c {
                '"' => return String::from_utf16(&units).map_err(|_| NotJson),
                c if c < ' ' => return Err(NotJson),
                '\\' => {
                    let c = self.rest().chars().next().ok_or(NotJson)?;
                    self.at += c.len_utf8();
                    units.push(match c {
                        '"' | '\\' | '/' => c as u16,
                        'b' => 8,
                        'f' => 12,
                        'n' => 10,
                        'r' => 13,
                        't' => 9,
                        'u' => {
                            let digits = self
                                .rest()
                                .get(..4)
                                .filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
                            let unit = u16::from_str_radix(digits.ok_or(NotJson)?, 16)
                                .map_err(|_| NotJson)?;
                            self.at += 4;
                            unit
                        }
                        _ => return Err(NotJson),
                    });
                }
                c => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
            }
        }
    }
}

/// `json.decode<T>(text)`. The message of an error is left empty, because it isn't fixed.
pub fn decode(eval: &mut Eval<'_>, text: &str, ty: &Type) -> Value {
    let mut reader = Reader { text, at: 0 };
    let read = reader.value().and_then(|json| {
        if reader.at == text.len() {
            Ok(json)
        } else {
            Err(NotJson)
        }
    });
    let mut path = Vec::new();
    // A text that isn't JSON has its problem somewhere on the way, which only matters with types
    // that the generator avoids.
    let value = read
        .ok()
        .and_then(|json| from_json(eval, &json, ty, &mut path).ok());
    match value {
        Some(value) => Value::Enum(RESULT, OK, Rc::new(vec![value])),
        None => {
            let error = Value::Struct(
                JSON_ERROR,
                Rc::new(vec![Value::text(""), Value::text(&path.join("."))]),
            );
            Value::Enum(RESULT, ERROR, Rc::new(vec![error]))
        }
    }
}

/// Something doesn't fit. The path leads there.
struct Unfit;

fn from_json(
    eval: &mut Eval<'_>,
    json: &Json,
    ty: &Type,
    path: &mut Vec<String>,
) -> Result<Value, Unfit> {
    let program = eval.program;
    let mut inner =
        |eval: &mut Eval<'_>, step: String, json: &Json, ty: &Type| -> Result<Value, Unfit> {
            path.push(step);
            let value = from_json(eval, json, ty, path)?;
            path.pop();
            Ok(value)
        };
    let number = || match json {
        Json::Number(text) => text.parse::<f64>().map_err(|_| Unfit),
        _ => Err(Unfit),
    };
    Ok(match (ty, json) {
        (Type::Optional(_), Json::Null) => Value::None,
        (Type::Optional(ty), _) => Value::optional(Some(from_json(eval, json, ty, path)?)),
        (Type::Bool, Json::Bool(b)) => Value::Bool(*b),
        (Type::Int(_) | Type::Bytes, Json::Number(text)) => {
            let whole = whole(text).ok_or(Unfit)?;
            if let Type::Int(kind) = ty {
                ops::int(*kind, whole).map_err(|_| Unfit)?
            } else {
                Value::Bytes(i64::try_from(whole).map_err(|_| Unfit)?)
            }
        }
        (Type::Float, _) => Value::Float(number()?),
        (Type::Float32, _) => Value::Float32(number()? as f32),
        (Type::Dim(dim), _) => Value::Dim(*dim, number()?),
        (Type::Str, Json::Text(text)) => Value::text(text),
        (Type::Char, Json::Text(text)) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Value::Char(c),
                _ => return Err(Unfit),
            }
        }
        (Type::List(ty), Json::List(items)) => {
            let mut all = Vec::new();
            for (i, item) in items.iter().enumerate() {
                all.push(inner(eval, i.to_string(), item, ty)?);
            }
            Value::list(all)
        }
        (Type::Set(ty), Json::List(items)) => {
            let mut all = Vec::new();
            for (i, item) in items.iter().enumerate() {
                all.push(inner(eval, i.to_string(), item, ty)?);
            }
            set(all)
        }
        (Type::Tuple(types), Json::List(items)) if types.len() == items.len() => {
            let mut all = Vec::new();
            for (i, (item, ty)) in items.iter().zip(types).enumerate() {
                all.push(inner(eval, i.to_string(), item, ty)?);
            }
            Value::Tuple(Rc::new(all))
        }
        (Type::Map(key, value), Json::Object(entries)) => {
            let mut all = Vec::new();
            for (k, v) in entries {
                let key = match &**key {
                    Type::Str => Value::text(k),
                    Type::Int(kind) => k
                        .parse()
                        .ok()
                        .and_then(|n| ops::int(*kind, n).ok())
                        .ok_or(Unfit)?,
                    Type::Named(def, _) => {
                        let Shape::Enum(cases) = &program.types[*def].shape else {
                            return Err(Unfit);
                        };
                        let case = cases
                            .iter()
                            .position(|(name, _)| program.name(*name) == k)
                            .ok_or(Unfit)?;
                        Value::Enum(*def, case, Rc::new(Vec::new()))
                    }
                    _ => return Err(Unfit),
                };
                let value = inner(eval, k.clone(), v, value)?;
                put(&mut all, key, value);
            }
            Value::Map(Rc::new(all))
        }
        (Type::Named(JSON, _), _) => any(json).ok_or(Unfit)?,
        (Type::Named(REST, _), Json::Object(entries)) => rest(entries.iter()).ok_or(Unfit)?,
        (Type::Named(def, args), _) => {
            let of = &program.types[*def];
            let given: Vec<_> = of
                .params
                .iter()
                .copied()
                .zip(args.iter().cloned())
                .collect();
            match (&of.shape, json) {
                (Shape::Refined(base, ..), _) => {
                    let value = from_json(eval, json, base, path)?;
                    if !eval.fits(*def, &value) {
                        return Err(Unfit);
                    }
                    value
                }
                (Shape::Struct(fields), Json::Object(entries)) => {
                    let mut all = Vec::new();
                    let place = of.shape.rest();
                    for (i, field) in fields.iter().enumerate() {
                        if place == Some(i) {
                            let is_other = |name: &str| {
                                let mut fields = fields.iter().enumerate();
                                !fields.any(|(j, field)| {
                                    j != i && field.name.is_some_and(|id| program.name(id) == name)
                                })
                            };
                            let others = entries.iter().filter(|(name, _)| is_other(name));
                            all.push(rest(others).ok_or(Unfit)?);
                            continue;
                        }
                        let name = program.name(field.name.expect("fields have names"));
                        let ty = program.filled(&field.ty, &given);
                        all.push(
                            match (
                                entries.iter().rev().find(|(k, _)| k == name),
                                &field.default,
                            ) {
                                (Some((_, json)), _) => inner(eval, name.to_string(), json, &ty)?,
                                (None, Some(default)) => eval
                                    .eval(&mut super::Frame::default(), default)
                                    .map_err(|_| Unfit)?,
                                (None, None) if matches!(ty, Type::Optional(_)) => Value::None,
                                _ => return Err(Unfit),
                            },
                        );
                    }
                    Value::Struct(*def, Rc::new(all))
                }
                (Shape::Enum(cases), Json::Text(name)) => {
                    let case = cases
                        .iter()
                        .position(|(case, parts)| program.name(*case) == name && parts.is_empty())
                        .ok_or(Unfit)?;
                    Value::Enum(*def, case, Rc::new(Vec::new()))
                }
                (Shape::Enum(cases), Json::Object(entries)) if entries.len() == 1 => {
                    let (name, json) = &entries[0];
                    let case = cases
                        .iter()
                        .position(|(case, parts)| program.name(*case) == name && !parts.is_empty())
                        .ok_or(Unfit)?;
                    let fields = &cases[case].1;
                    let parts = match (&fields[..], json) {
                        ([part], _) if part.name.is_none() => {
                            vec![inner(
                                eval,
                                name.clone(),
                                json,
                                &program.filled(&part.ty, &given),
                            )?]
                        }
                        (_, Json::Object(parts)) => {
                            let mut all = Vec::new();
                            for (field, name) in fields.iter().zip(part_names(program, fields)) {
                                let (_, json) =
                                    parts.iter().rev().find(|(k, _)| *k == name).ok_or(Unfit)?;
                                all.push(inner(
                                    eval,
                                    name,
                                    json,
                                    &program.filled(&field.ty, &given),
                                )?);
                            }
                            all
                        }
                        _ => return Err(Unfit),
                    };
                    Value::Enum(*def, case, Rc::new(parts))
                }
                _ => return Err(Unfit),
            }
        }
        (Type::Color, Json::Text(text)) => {
            let digits = text.strip_prefix('#').ok_or(Unfit)?;
            let color = u32::from_str_radix(digits, 16).map_err(|_| Unfit)?;
            Value::Color(if digits.len() == 6 {
                color << 8 | 0xff
            } else {
                color
            })
        }
        _ => return Err(Unfit),
    })
}

/// What a text says, as a `Json`.
fn any(json: &Json) -> Option<Value> {
    let (case, value) = match json {
        Json::Null => return Some(Value::Enum(JSON, 0, Rc::new(Vec::new()))),
        Json::Bool(b) => (1, Value::Bool(*b)),
        Json::Number(text) => (2, Value::Float(text.parse().ok()?)),
        Json::Text(text) => (3, Value::text(text)),
        Json::List(items) => (
            4,
            Value::list(items.iter().map(any).collect::<Option<_>>()?),
        ),
        Json::Object(entries) => (5, by_name(entries.iter())?),
    };
    Some(Value::Enum(JSON, case, Rc::new(vec![value])))
}

fn by_name<'j>(entries: impl Iterator<Item = &'j (String, Json)>) -> Option<Value> {
    let mut all = Vec::new();
    for (name, value) in entries {
        put(&mut all, Value::text(name), any(value)?);
    }
    Some(Value::Map(Rc::new(all)))
}

/// These entries as a `Rest`.
fn rest<'j>(entries: impl Iterator<Item = &'j (String, Json)>) -> Option<Value> {
    Some(Value::Struct(REST, Rc::new(vec![by_name(entries)?])))
}

/// A whole number, however it is written: `1e3` and `5.0` are.
fn whole(text: &str) -> Option<i128> {
    let (sign, text) = text.strip_prefix('-').map_or((1, text), |t| (-1, t));
    let (number, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], text[at + 1..].parse::<i64>().ok()?),
        None => (text, 0),
    };
    let (head, tail) = number.split_once('.').unwrap_or((number, ""));
    let digits = format!("{head}{tail}");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    let point = exponent - tail.len() as i64;
    if point >= 0 {
        if digits.len() as i64 + point > 30 {
            return None;
        }
        return Some(sign * digits.parse::<i128>().ok()? * 10i128.pow(point as u32));
    }
    let cut = digits.len() as i64 + point;
    let is_whole = digits[cut.max(0) as usize..].bytes().all(|b| b == b'0');
    if cut <= 0 || !is_whole {
        return None;
    }
    digits[..cut as usize]
        .parse::<i128>()
        .ok()
        .map(|n| sign * n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Dim;

    #[test]
    fn numbers_are_whole_however_they_are_written() {
        assert_eq!(whole("1e3"), Some(1000));
        assert_eq!(whole("5.0"), Some(5));
        assert_eq!(whole("-120e-1"), Some(-12));
        assert_eq!(whole("5.5"), None);
        assert_eq!(whole("0.0e9"), Some(0));
    }

    #[test]
    fn values_are_written_by_the_table() {
        let program = Program::empty();
        let list = Value::list(vec![
            Value::Dim(Dim::Ratio, 0.5),
            Value::None,
            Value::text("a\"\u{1}"),
        ]);
        assert_eq!(encode(&program, &list, false), r#"[0.5,null,"a\"\u0001"]"#);
        assert_eq!(
            encode(&program, &list, true),
            "[\n  0.5,\n  null,\n  \"a\\\"\\u0001\"\n]"
        );
        assert_eq!(encode(&program, &Value::list(Vec::new()), true), "[]");
    }

    #[test]
    fn a_rest_has_the_names_that_no_field_has() {
        let mut program = Program::empty();
        let [name, own, maybe, others] =
            ["Kept", "own", "maybe", "others"].map(|name| program.add_name(name));
        let field = |name, ty| Field {
            lent: false,
            name: Some(name),
            ty,
            default: None,
        };
        let fields = vec![
            field(others, Type::Named(REST, Vec::new())),
            field(own, Type::Bool),
            field(maybe, Type::Bool.optional()),
        ];
        program.types.push(crate::ast::TypeDef {
            name,
            params: Vec::new(),
            shape: Shape::Struct(fields),
            is_library: false,
            members: Vec::new(),
        });
        let kept = |text: &str| {
            let read = Reader { text, at: 0 }
                .value()
                .ok()
                .and_then(|json| match json {
                    Json::Object(entries) => rest(entries.iter()),
                    _ => None,
                });
            let parts = vec![read.expect("an object"), Value::Bool(true), Value::None];
            encode(
                &program,
                &Value::Struct(crate::program::LIBRARY, Rc::new(parts)),
                false,
            )
        };
        assert_eq!(kept("{}"), r#"{"own":true}"#);
        assert_eq!(
            kept(
                r#"{"b": [null, 1.50], "own": 1, "others": "x", "maybe": 2, "b": {}, "1": false}"#
            ),
            r#"{"own":true,"b":{},"others":"x","1":false}"#
        );
    }
}
