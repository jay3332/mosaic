//! `json.decode` on known texts.
//!
//! How an error is worded is up to each backend, so a text with an error in it is left for the program to read.

use super::super::eval::{Eval, Result, Stop};
use super::super::value::{Keyed, Value};
use crate::const_intrinsics::{
    parse_color, parse_date, parse_instant, parse_int, parse_time, parse_whole,
};
use crate::json::{JsonCase, JsonForm, JsonForms};
use crate::{Case, Code, Dim, EnumId, IntTy, RefinedId, StructId, Ty, TyId};

/// A text that is JSON.
enum Json<'t> {
    Null,
    Bool(bool),
    Number(&'t str),
    /// `None` if half of a surrogate pair is in it, which is no character.
    Text(Option<String>),
    List(Vec<Self>),
    Object(Vec<(Option<String>, Self)>),
}

/// The value of the type `ty` in a text, in which lists and objects may be nested so deep. `None` if they are deeper.
pub(in crate::opt) fn decode(
    eval: &mut Eval<'_>,
    ty: TyId,
    text: &str,
    deepest: usize,
) -> Result<Option<Value>> {
    eval.go_through(text.len())?;
    let mut parser = Parser {
        rest: text,
        room: deepest,
        is_too_deep: false,
    };
    let json = parser.value();
    parser.blank();
    match json {
        _ if parser.is_too_deep => Ok(None),
        Some(json) if parser.rest.is_empty() => {
            let forms = JsonForms::of(eval.program);
            Reader { eval, forms }.value(ty, &json).map(Some)
        }
        _ => Err(Stop::Unknown),
    }
}

/// Its functions give `None` for what isn't JSON.
struct Parser<'t> {
    rest: &'t str,
    /// How many lists and objects may still be inside of the current one.
    room: usize,
    is_too_deep: bool,
}

impl<'t> Parser<'t> {
    fn blank(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\n', '\r', '\t']);
    }

    fn eat(&mut self, what: &str) -> Option<()> {
        self.rest = self.rest.strip_prefix(what)?;
        Some(())
    }

    /// A value and the white space before it.
    fn value(&mut self) -> Option<Json<'t>> {
        self.blank();
        Some(match self.rest.bytes().next()? {
            b'n' => self.eat("null").map(|()| Json::Null)?,
            b't' => self.eat("true").map(|()| Json::Bool(true))?,
            b'f' => self.eat("false").map(|()| Json::Bool(false))?,
            b'"' => Json::Text(self.string()?),
            b'[' => Json::List(self.items("[", "]", Self::value)?),
            b'{' => Json::Object(self.items("{", "}", |this| {
                this.blank();
                let key = this.string()?;
                this.blank();
                this.eat(":")?;
                Some((key, this.value()?))
            })?),
            _ => Json::Number(self.number()?),
        })
    }

    fn items<T>(
        &mut self,
        open: &str,
        close: &str,
        mut item: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        self.eat(open)?;
        self.blank();
        let mut items = Vec::new();
        if self.eat(close).is_some() {
            return Some(items);
        }
        if self.room == 0 {
            self.is_too_deep = true;
            return None;
        }
        self.room -= 1;
        loop {
            items.push(item(self)?);
            self.blank();
            if self.eat(close).is_some() {
                self.room += 1;
                return Some(items);
            }
            self.eat(",")?;
        }
    }

    fn number(&mut self) -> Option<&'t str> {
        let from = self.rest;
        _ = self.eat("-");
        if self.eat("0").is_none() {
            self.digits()?;
        }
        if self.eat(".").is_some() {
            self.digits()?;
        }
        if self.eat("e").or_else(|| self.eat("E")).is_some() {
            _ = self.eat("+").or_else(|| self.eat("-"));
            self.digits()?;
        }
        Some(&from[..from.len() - self.rest.len()])
    }

    fn digits(&mut self) -> Option<()> {
        let rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let is_empty = rest.len() == self.rest.len();
        self.rest = rest;
        (!is_empty).then_some(())
    }

    /// A text with its quotes.
    fn string(&mut self) -> Option<Option<String>> {
        self.eat("\"")?;
        let mut out = String::new();
        let mut is_whole = true;
        loop {
            let special = |c: char| c == '"' || c == '\\' || c < ' ';
            let at = self.rest.find(special)?;
            out.push_str(&self.rest[..at]);
            self.rest = &self.rest[at..];
            if self.eat("\"").is_some() {
                return Some(is_whole.then_some(out));
            }
            self.eat("\\")?;
            match self.escape()? {
                Some(c) => out.push(c),
                None => is_whole = false,
            }
        }
    }

    /// What stands behind a `\`. `None` inside for half of a pair.
    fn escape(&mut self) -> Option<Option<char>> {
        let kind = self.rest.chars().next()?;
        self.rest = &self.rest[kind.len_utf8()..];
        Some(Some(match kind {
            '"' | '\\' | '/' => kind,
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let first = self.unit()?;
                if !(0xd800..0xdc00).contains(&first) {
                    return Some(char::from_u32(first));
                }
                let before = self.rest;
                if self.eat("\\u").is_none() {
                    return Some(None);
                }
                let second = self.unit()?;
                if !(0xdc00..0xe000).contains(&second) {
                    // It stands for itself.
                    self.rest = before;
                    return Some(None);
                }
                return Some(char::from_u32(
                    0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00),
                ));
            }
            _ => return None,
        }))
    }

    /// Four hexadecimal digits.
    fn unit(&mut self) -> Option<u32> {
        let digits = self.rest.get(..4)?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.rest = &self.rest[4..];
        u32::from_str_radix(digits, 16).ok()
    }
}

struct Reader<'e, 'p> {
    eval: &'e mut Eval<'p>,
    forms: JsonForms,
}

impl Reader<'_, '_> {
    fn value(&mut self, ty: TyId, json: &Json) -> Result {
        self.eval.work(1)?;
        let program = self.eval.program;
        match (program.types.get(ty), json) {
            (Ty::Refined(id), _) => {
                let value = self.value(program.refined[*id].base, json)?;
                self.refined(*id, value)
            }
            // A `Json` can be `null` itself.
            (Ty::Optional(inner), Json::Null) if self.form(*inner) != JsonForm::Any => {
                Ok(Value::None)
            }
            (Ty::Optional(inner), _) => Ok(Value::option(Some(self.value(*inner, json)?))),
            (Ty::Bool, Json::Bool(value)) => Ok(Value::Bool(*value)),
            (Ty::Int(ty), Json::Number(written)) => whole(*ty, written),
            (Ty::Dim(Dim::Bytes), Json::Number(written)) => whole(IntTy::I64, written),
            (Ty::Float | Ty::Dim(_), Json::Number(written)) => Ok(Value::Float(float(written)?)),
            (Ty::Float32, Json::Number(written)) => {
                Ok(Value::Float(f64::from(float(written)? as f32)))
            }
            (Ty::Str, Json::Text(Some(text))) => Ok(Value::text(text)),
            (Ty::Char, Json::Text(Some(text))) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(one), None) => Ok(Value::Char(one)),
                    _ => Err(Stop::Unknown),
                }
            }
            (Ty::Color, Json::Text(Some(text))) => {
                parse_color(text).map(Value::Color).ok_or(Stop::Unknown)
            }
            (Ty::List(item), Json::List(items)) => Ok(Value::list(self.all(*item, items)?)),
            (Ty::Set(item), Json::List(items)) => Ok(Value::set(self.all(*item, items)?)),
            (Ty::Tuple(types), Json::List(items)) if types.len() <= items.len() => {
                let parts = types.iter().zip(items);
                let parts = parts.map(|(ty, json)| self.value(*ty, json));
                Ok(Value::Parts(parts.collect::<Result<Vec<_>>>()?.into()))
            }
            (Ty::Map(key, item), Json::Object(entries)) => self.map(*key, *item, entries, |_| true),
            (Ty::Enum(id, _), _) if self.form(ty) == JsonForm::Any => self.any(*id, json),
            (Ty::Struct(id, _), Json::Object(entries)) if self.form(ty) == JsonForm::Rest => {
                self.rest(*id, entries, |_| true)
            }
            (Ty::Struct(..), Json::Text(Some(text))) => {
                moment(self.form(ty), text).ok_or(Stop::Unknown)
            }
            (Ty::Struct(..), _) if self.form(ty) != JsonForm::Parts => Err(Stop::Unknown),
            (Ty::Struct(id, _), Json::Object(entries)) => self.structure(*id, entries),
            (Ty::Enum(id, _), _) => self.variant(*id, json),
            _ => Err(Stop::Unknown),
        }
    }

    fn form(&self, ty: TyId) -> JsonForm {
        self.forms.form(self.eval.program.types.get(ty))
    }

    fn all(&mut self, item: TyId, items: &[Json]) -> Result<Vec<Value>> {
        items.iter().map(|json| self.value(item, json)).collect()
    }

    /// The entries whose names are wanted, as a map.
    fn map(
        &mut self,
        key: TyId,
        item: TyId,
        entries: &[(Option<String>, Json)],
        is_wanted: impl Fn(&str) -> bool,
    ) -> Result {
        // Only the last entry with a key counts, but the first one says where it is in the order.
        let mut last: Keyed<&Json> = Keyed::default();
        for (name, value) in entries {
            let name = name.as_deref().ok_or(Stop::Unknown)?;
            if is_wanted(name) {
                last.insert(self.key(key, name)?, value);
            }
        }
        let mut map = Keyed::default();
        for (key, json) in last.iter() {
            map.insert(key.clone(), self.value(item, json)?);
        }
        Ok(Value::Map(map.into()))
    }

    /// The same as a `Rest`, which is the struct with this number.
    fn rest(
        &mut self,
        id: StructId,
        entries: &[(Option<String>, Json)],
        is_wanted: impl Fn(&str) -> bool,
    ) -> Result {
        let program = self.eval.program;
        let Ty::Map(key, item) = program.types.get(program.structs[id].fields[0].ty) else {
            return Err(Stop::Unknown);
        };
        let map = self.map(*key, *item, entries, is_wanted)?;
        Ok(Value::Parts(vec![map].into()))
    }

    fn refined(&mut self, id: RefinedId, value: Value) -> Result {
        let condition = self.eval.program.refined[id].condition;
        if self.eval.holds(condition, value.clone())? {
            Ok(value)
        } else {
            Err(Stop::Unknown)
        }
    }

    fn key(&mut self, ty: TyId, name: &str) -> Result {
        let program = self.eval.program;
        match program.types.get(ty) {
            Ty::Refined(id) => {
                let key = self.key(program.refined[*id].base, name)?;
                self.refined(*id, key)
            }
            Ty::Str => Ok(Value::text(name)),
            Ty::Int(IntTy::U64) => {
                let key = name.parse::<u64>().map_err(|_| Stop::Unknown)?;
                Ok(Value::Int(key.into()))
            }
            Ty::Int(ty) => {
                let (least, greatest) = ty.range();
                let key = parse_int(name, least as i64, greatest as i64).ok_or(Stop::Unknown)?;
                Ok(Value::Int(key.into()))
            }
            Ty::Enum(id, _) => Ok(Value::Variant(self.case(*id, name)?, Vec::new().into())),
            _ => Err(Stop::Unknown),
        }
    }

    fn structure(&mut self, id: StructId, entries: &[(Option<String>, Json)]) -> Result {
        let program = self.eval.program;
        let all = &program.structs[id].fields;
        let rest = self.forms.rest_of(program, id);
        let fields = all.iter().enumerate().map(|(i, field)| {
            if Some(i) == rest
                && let Ty::Struct(id, _) = program.types.get(field.ty)
            {
                let is_other = |name: &str| {
                    let mut others = all.iter().enumerate();
                    others.all(|(j, other)| j == i || other.name.as_str() != name)
                };
                return self.rest(*id, entries, is_other);
            }
            match (last(entries, field.name.as_str()), &field.default) {
                (Some(json), _) => self.value(field.ty, json),
                (None, Some(code)) => self.default(code),
                (None, None) => self.missing(field.ty),
            }
        });
        Ok(Value::Parts(fields.collect::<Result<Vec<_>>>()?.into()))
    }

    /// A value as `Json`, whose cases say what it is.
    fn any(&mut self, id: EnumId, json: &Json) -> Result {
        let case = match json {
            Json::Null => return Ok(Value::Variant(JsonCase::Null as u32, Vec::new().into())),
            Json::Bool(_) => JsonCase::Bool,
            Json::Number(_) => JsonCase::Number,
            Json::Text(_) => JsonCase::Text,
            Json::List(_) => JsonCase::List,
            Json::Object(_) => JsonCase::Object,
        };
        let (_, ty) = self.eval.program.enums[id].cases[case as usize].payload[0];
        Ok(Value::Variant(
            case as u32,
            vec![self.value(ty, json)?].into(),
        ))
    }

    fn default(&mut self, code: &Code) -> Result {
        self.eval
            .run(&code.expr, &mut vec![None; code.locals.len()])
    }

    /// What an entry that isn't there gives.
    fn missing(&self, ty: TyId) -> Result {
        match self.eval.program.types.get(ty) {
            Ty::Optional(_) => Ok(Value::None),
            _ => Err(Stop::Unknown),
        }
    }

    fn case(&self, id: EnumId, name: &str) -> Result<u32> {
        let mut cases = self.eval.program.enums[id].cases.iter();
        let found = cases.position(|case| case.name.as_str() == name);
        found.map(|case| case as u32).ok_or(Stop::Unknown)
    }

    fn variant(&mut self, id: EnumId, json: &Json) -> Result {
        let program = self.eval.program;
        let (name, entries) = match json {
            Json::Text(Some(name)) => (name, None),
            Json::Object(entries) => match entries.first() {
                Some((Some(name), _)) => (name, Some(entries)),
                _ => return Err(Stop::Unknown),
            },
            _ => return Err(Stop::Unknown),
        };
        let case = self.case(id, name)?;
        let of = &program.enums[id].cases[case as usize];
        let json = entries.and_then(|entries| last(entries, name));
        let parts = match (&*of.payload, json) {
            ([], None) => Vec::new(),
            ([(None, ty)], Some(json)) => vec![self.value(*ty, json)?],
            ([_, ..], Some(Json::Object(entries))) => self.payload(of, entries)?,
            _ => return Err(Stop::Unknown),
        };
        Ok(Value::Variant(case, parts.into()))
    }

    fn payload(&mut self, case: &Case, entries: &[(Option<String>, Json)]) -> Result<Vec<Value>> {
        let parts = case.payload.iter().enumerate().map(|(i, (name, ty))| {
            let json = match name {
                Some(name) => last(entries, name.as_str()),
                None => last(entries, &i.to_string()),
            };
            match (json, case.default_of(i)) {
                (Some(json), _) => self.value(*ty, json),
                (None, Some(code)) => self.default(code),
                (None, None) => self.missing(*ty),
            }
        });
        parts.collect()
    }
}

/// The parts of an instant, a date or a time, which are texts in JSON.
fn moment(form: JsonForm, text: &str) -> Option<Value> {
    let numbers = |all: [i32; 3]| all.map(|one| Value::Int(one.into())).to_vec();
    let parts = match form {
        JsonForm::Instant => vec![Value::Float(parse_instant(text)?)],
        JsonForm::Date => {
            let (year, month, day) = parse_date(text)?;
            numbers([year, month, day])
        }
        JsonForm::Time => {
            let seconds = parse_time(text)?;
            numbers([seconds / 3600, seconds / 60 % 60, seconds % 60])
        }
        JsonForm::Parts | JsonForm::Any | JsonForm::Rest => return None,
    };
    Some(Value::Parts(parts.into()))
}

/// The value of the last entry with this name, which is the one that counts.
fn last<'j, 't>(entries: &'j [(Option<String>, Json<'t>)], name: &str) -> Option<&'j Json<'t>> {
    let mut entries = entries.iter().rev();
    let found = entries.find(|(other, _)| other.as_deref() == Some(name));
    found.map(|(_, json)| json)
}

fn whole(ty: IntTy, written: &str) -> Result {
    let (least, greatest) = ty.range();
    let value = parse_whole(written).filter(|value| (least..=greatest).contains(value));
    value.map(Value::Int).ok_or(Stop::Unknown)
}

fn float(written: &str) -> Result<f64> {
    written.parse().map_err(|_| Stop::Unknown)
}
