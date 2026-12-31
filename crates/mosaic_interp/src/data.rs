//! Values that don't need the program they came from.
//!
//! A [`Value`] has numbers in place of names, which mean something else as soon as the program is changed. [`Data`] has the names, so
//! it can be kept while a program is edited, and written down. Functions, views, tasks and instances have no form outside of a program.

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_base::{Symbol, obj};
use mosaic_ir::{IntTy, Program, Ty, TyId};
use mosaic_scene::Str;

use crate::foreign::holds;
use crate::runtime::HIDDEN;
use crate::value::{Image, Theme, float_bits};
use crate::{Cx, Fields, List, Map, Set, Value};

/// A value by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    /// `void`
    Void,
    /// `none`
    None,
    /// An optional with something in it.
    Some(Box<Data>),
    /// `bool`
    Bool(bool),
    /// Every integer type except `uint64`, and `ByteSize`.
    Int(i64),
    /// `uint64`
    UInt64(u64),
    /// `float`, `float32` and the other dimensions.
    Float(f64),
    /// `char`
    Char(char),
    /// `0xRRGGBBAA`
    Color(u32),
    /// `string`
    Str(Str),
    /// A struct: its name, and its fields with their names.
    Struct(Symbol, Vec<(Symbol, Data)>),
    /// A tuple.
    Tuple(Vec<Data>),
    /// An enum: its name, the name of the case, and the payload.
    Enum(Symbol, Symbol, Vec<Data>),
    /// `List<T>`
    List(Vec<Data>),
    /// `Bytes`
    Bytes(Vec<u8>),
    /// `Map<K, V>`
    Map(Vec<(Data, Data)>),
    /// `Set<T>`
    Set(Vec<Data>),
    /// `image`
    Image(Kept),
    /// A theme by its name, and whether it is seen as dark.
    Theme(Symbol, Option<bool>),
}

/// Where a picture comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    /// `image.url`
    Url(Str),
    /// `image.bytes`
    Bytes(Vec<u8>),
    /// `image.pixels`
    Pixels(i32, Vec<u8>),
    /// `image.values`, each number as four bytes, the lowest first.
    Values(i32, Vec<u8>),
    /// `asset`
    Asset(Str),
}

impl Data {
    /// A value of a type of a program. Nothing if there is something in it that has no form outside.
    pub fn of(program: &Program, ty: TyId, value: &Value) -> Option<Self> {
        let of = |ty: TyId, value: &Value| Self::of(program, ty, value);
        Some(match (program.types.get(ty), value) {
            (Ty::Refined(id), _) => return of(program.refined[*id].base, value),
            (Ty::Optional(inner), _) => match value.clone().into_option() {
                None => Self::None,
                Some(value) => Self::Some(Box::new(of(*inner, &value)?)),
            },
            (Ty::Tuple(types), Value::Struct(parts)) => Self::Tuple(
                types
                    .iter()
                    .zip(parts.as_slice())
                    .map(|(ty, part)| of(*ty, part))
                    .collect::<Option<_>>()?,
            ),
            (Ty::Struct(id, _), Value::Struct(parts)) => {
                let decl = &program.structs[*id];
                let fields = decl.fields.iter().zip(parts.as_slice());
                let fields = fields.map(|(field, part)| Some((field.name, of(field.ty, part)?)));
                Self::Struct(decl.name, fields.collect::<Option<_>>()?)
            }
            // See `Value::hidden`.
            (Ty::Struct(..), Value::Enum(..)) => Self::Str(HIDDEN.into()),
            (Ty::Enum(id, _), Value::Enum(case, parts)) => {
                let decl = &program.enums[*id];
                let case = decl.cases.get(*case as usize)?;
                let parts = case.payload.iter().zip(parts.as_slice());
                let parts = parts.map(|((_, ty), part)| of(*ty, part));
                Self::Enum(decl.name, case.name, parts.collect::<Option<_>>()?)
            }
            // An empty list doesn't know what it is a list of.
            (Ty::List(item), Value::List(list)) => match program.types.get(*item) {
                Ty::Int(IntTy::U8) => Self::Bytes(list.to_bytes().into_owned()),
                _ => Self::List(
                    list.iter()
                        .map(|value| of(*item, &value))
                        .collect::<Option<_>>()?,
                ),
            },
            (Ty::Set(item), Value::Set(set)) => Self::Set(
                set.iter()
                    .map(|value| of(*item, value))
                    .collect::<Option<_>>()?,
            ),
            (Ty::Map(key, item), Value::Map(map)) => Self::Map(
                map.iter()
                    .map(|(k, v)| Some((of(*key, k)?, of(*item, v)?)))
                    .collect::<Option<_>>()?,
            ),
            (_, Value::Theme(theme)) => Self::Theme(program.themes.get(theme.id)?.name, theme.dark),
            _ => return Self::simple(value),
        })
    }

    /// A value whose type nobody knows. Structs become tuples, and cases have numbers in place of names.
    pub(crate) fn untyped(value: &Value) -> Option<Self> {
        let all = |parts: &[Value]| parts.iter().map(Self::untyped).collect::<Option<Vec<_>>>();
        Some(match value {
            Value::None => Self::None,
            Value::Some(value) => Self::Some(Box::new(Self::untyped(value)?)),
            Value::Struct(parts) => Self::Tuple(all(parts.as_slice())?),
            Value::Enum(case, parts) => Self::Enum(
                Symbol::new(""),
                Symbol::new(&case.to_string()),
                all(parts.as_slice())?,
            ),
            Value::List(list) => match list.as_bytes() {
                Some(bytes) => Self::Bytes(bytes.to_vec()),
                None => Self::List(
                    list.iter()
                        .map(|value| Self::untyped(&value))
                        .collect::<Option<_>>()?,
                ),
            },
            Value::Set(set) => Self::Set(set.iter().map(Self::untyped).collect::<Option<_>>()?),
            Value::Map(map) => Self::Map(
                map.iter()
                    .map(|(k, v)| Some((Self::untyped(k)?, Self::untyped(v)?)))
                    .collect::<Option<_>>()?,
            ),
            _ => return Self::simple(value),
        })
    }

    fn simple(value: &Value) -> Option<Self> {
        Some(match value {
            Value::Void => Self::Void,
            Value::None => Self::None,
            Value::Bool(value) => Self::Bool(*value),
            Value::Int(value) => Self::Int(*value),
            Value::UInt64(value) => Self::UInt64(*value),
            Value::Float(value) => Self::Float(*value),
            Value::Char(value) => Self::Char(*value),
            Value::Color(value) => Self::Color(*value),
            Value::Str(value) => Self::Str(value.clone()),
            Value::Image(image) => Self::Image(match &**image {
                Image::Url(url) => Kept::Url(url.clone()),
                Image::Asset(path) => Kept::Asset(path.clone()),
                // What was seen isn't kept.
                Image::Live(_) => Kept::Pixels(1, vec![128, 128, 128, 255]),
                Image::Bytes(bytes) => Kept::Bytes(bytes.to_bytes().into_owned()),
                Image::Pixels(width, colors) => {
                    Kept::Pixels(*width, colors.to_bytes().into_owned())
                }
                Image::Values(width, values) => Kept::Values(
                    *width,
                    float_bits(values).flat_map(u32::to_le_bytes).collect(),
                ),
            }),
            _ => return None,
        })
    }

    /// The other way round for [`untyped`](Self::untyped).
    pub(crate) fn to_untyped(&self) -> Option<Value> {
        let all = |parts: &[Self]| {
            parts
                .iter()
                .map(Self::to_untyped)
                .collect::<Option<Vec<_>>>()
        };
        Some(match self {
            Self::Some(value) => Value::Some(Rc::new(value.to_untyped()?)),
            Self::Tuple(parts) => Value::Struct(Fields::from(all(parts)?)),
            Self::Enum(_, case, parts) => {
                Value::Enum(case.as_str().parse().ok()?, Fields::from(all(parts)?))
            }
            Self::List(items) => Value::list(all(items)?),
            Self::Set(items) => Value::Set(set(all(items)?)),
            Self::Map(entries) => {
                let mut map = Map::default();
                for (key, value) in entries {
                    map.insert(key.to_untyped()?, value.to_untyped()?);
                }
                Value::Map(map)
            }
            Self::Struct(..) | Self::Theme(..) => return None,
            simple => return simple.to_simple(),
        })
    }

    fn to_simple(&self) -> Option<Value> {
        Some(match self {
            Self::Void => Value::Void,
            Self::None => Value::None,
            Self::Bool(value) => Value::Bool(*value),
            Self::Int(value) => Value::Int(*value),
            Self::UInt64(value) => Value::UInt64(*value),
            Self::Float(value) => Value::Float(*value),
            Self::Char(value) => Value::Char(*value),
            Self::Color(value) => Value::Color(*value),
            Self::Str(value) => Value::Str(value.clone()),
            Self::Bytes(bytes) => Value::bytes(bytes.clone()),
            Self::Image(image) => Value::Image(Rc::new(match image {
                Kept::Url(url) => Image::Url(url.clone()),
                Kept::Asset(path) => Image::Asset(path.clone()),
                Kept::Bytes(bytes) => Image::Bytes(bytes.clone().into()),
                Kept::Pixels(width, colors) => Image::Pixels(*width, colors.clone().into()),
                Kept::Values(width, bytes) => {
                    let (values, _) = bytes.as_chunks();
                    let values = values
                        .iter()
                        .map(|v| Value::Float(f32::from_le_bytes(*v).into()));
                    Image::Values(*width, values.collect::<Vec<_>>().into())
                }
            })),
            _ => return None,
        })
    }

    /// The value for a type of a program, which can be another one than it came from. New fields of structs get their defaults.
    ///
    /// # Errors
    /// Says what doesn't fit.
    pub(crate) fn to_value(&self, cx: &mut Cx<'_>, ty: TyId) -> Result<Value, String> {
        let wrong = |cx: &Cx<'_>| {
            Err(format!(
                "{self} isn't a `{}`",
                mosaic_ir::print::ty(cx.program(), ty)
            ))
        };
        let all = |cx: &mut Cx<'_>, ty: TyId, items: &[Self]| {
            items
                .iter()
                .map(|item| item.to_value(cx, ty))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(match (cx.ty(ty).clone(), self) {
            (Ty::Refined(id), _) => {
                let (base, condition) = {
                    let refined = &cx.program().refined[id];
                    (refined.base, refined.condition)
                };
                let value = self.to_value(cx, base)?;
                match holds(cx, condition, &value) {
                    Ok(true) => value,
                    Ok(false) => return wrong(cx),
                    Err(trap) => return Err(trap.to_string()),
                }
            }
            (Ty::Optional(_), Self::None) => Value::None,
            (Ty::Optional(inner), Self::Some(value)) => Value::some(value.to_value(cx, inner)?),
            (Ty::Tuple(types), Self::Tuple(parts)) if types.len() == parts.len() => {
                let parts = types.iter().zip(parts);
                let parts = parts.map(|(ty, part)| part.to_value(cx, *ty));
                Value::Struct(Fields::from(parts.collect::<Result<Vec<_>, _>>()?))
            }
            (Ty::Struct(id, _), Self::Struct(name, fields)) => {
                let decl = &cx.program().structs[id];
                if decl.name != *name {
                    return wrong(cx);
                }
                let wanted: Vec<_> = decl
                    .fields
                    .iter()
                    .map(|field| (field.name, field.ty, field.default.is_some()))
                    .collect();
                let mut parts = Vec::with_capacity(wanted.len());
                for (at, (field, ty, has_default)) in wanted.into_iter().enumerate() {
                    parts.push(match fields.iter().find(|(name, _)| *name == field) {
                        Some((_, value)) => value.to_value(cx, ty)?,
                        None if has_default => {
                            cx.field_default(id, at).map_err(|trap| trap.to_string())?
                        }
                        None => return Err(format!("`{name}` has a new field `{field}`")),
                    });
                }
                Value::Struct(Fields::from(parts))
            }
            (Ty::Enum(id, _), Self::Enum(name, case, parts)) => {
                let decl = &cx.program().enums[id];
                if decl.name != *name {
                    return wrong(cx);
                }
                let found = decl.cases.iter().position(|c| c.name == *case);
                let Some(number) = found else {
                    return Err(format!("`{name}` has no case `{case}` any more"));
                };
                let types: Vec<TyId> = decl.cases[number].payload.iter().map(|p| p.1).collect();
                let can_be_missing = |at: usize| decl.cases[number].default_of(at).is_some();
                if parts.len() > types.len() || !(parts.len()..types.len()).all(can_be_missing) {
                    return Err(format!("the case `{case}` of `{name}` has other values"));
                }
                let mut values = Vec::with_capacity(types.len());
                for (at, ty) in types.iter().enumerate() {
                    values.push(match parts.get(at) {
                        Some(part) => part.to_value(cx, *ty)?,
                        None => cx
                            .part_default(id, number as u32, at)
                            .map_err(|trap| trap.to_string())?,
                    });
                }
                Value::Enum(number as u32, Fields::from(values))
            }
            (Ty::List(item), Self::List(items)) => {
                let values = all(cx, item, items)?;
                match cx.ty(item) {
                    // These are kept in another way.
                    Ty::Int(IntTy::U8) => Value::bytes(
                        values
                            .iter()
                            .map(|value| value.as_int() as u8)
                            .collect::<Vec<_>>(),
                    ),
                    _ => Value::List(List::from(values)),
                }
            }
            (Ty::List(item), Self::Bytes(bytes)) if matches!(cx.ty(item), Ty::Int(IntTy::U8)) => {
                Value::bytes(bytes.clone())
            }
            (Ty::Set(item), Self::Set(items)) => Value::Set(set(all(cx, item, items)?)),
            (Ty::Map(key, item), Self::Map(entries)) => {
                let mut map = Map::default();
                for (k, v) in entries {
                    let k = k.to_value(cx, key)?;
                    map.insert(k, v.to_value(cx, item)?);
                }
                Value::Map(map)
            }
            (Ty::Int(ty), Self::Int(value)) if ty != IntTy::U64 => {
                let (least, most) = ty.range();
                if !(least..=most).contains(&i128::from(*value)) {
                    return wrong(cx);
                }
                Value::Int(*value)
            }
            (Ty::Int(IntTy::U64), Self::UInt64(value)) => Value::UInt64(*value),
            (Ty::Float32, Self::Float(value)) => Value::Float(f64::from(*value as f32)),
            (Ty::Dim(mosaic_ir::Dim::Bytes), Self::Int(value)) => Value::Int(*value),
            (Ty::Dim(dim), Self::Float(value)) if dim != mosaic_ir::Dim::Bytes => {
                Value::Float(*value)
            }
            (Ty::Void, Self::Void)
            | (Ty::Bool, Self::Bool(_))
            | (Ty::Float, Self::Float(_))
            | (Ty::Char, Self::Char(_))
            | (Ty::Color, Self::Color(_))
            | (Ty::Str, Self::Str(_)) => self.to_simple().expect("these are simple"),
            (Ty::Opaque(id), Self::Image(_))
                if cx.program().opaques[id].name.as_str() == "image" =>
            {
                self.to_simple().expect("these are simple")
            }
            (Ty::Opaque(id), Self::Theme(name, dark))
                if cx.program().opaques[id].name.as_str() == "Theme" =>
            {
                let themes = &cx.program().themes;
                match themes
                    .iter_enumerated()
                    .find(|(_, theme)| theme.name == *name)
                {
                    Some((id, _)) => Value::Theme(Theme { id, dark: *dark }),
                    None => return Err(format!("there is no theme `{name}` any more")),
                }
            }
            _ => return wrong(cx),
        })
    }

    /// As JSON, for files. [`from_json`](Self::from_json) gives exactly the same again.
    pub fn to_json(&self) -> Json {
        let tagged = |tag: &str, rest: Vec<Json>| {
            let mut all = vec![Json::from(tag)];
            all.extend(rest);
            Json::Arr(all)
        };
        let list = |items: &[Self]| items.iter().map(Self::to_json).collect::<Vec<_>>();
        match self {
            Self::Void => tagged("void", Vec::new()),
            Self::None => Json::Null,
            Self::Some(value) => tagged("some", vec![value.to_json()]),
            Self::Bool(value) => (*value).into(),
            Self::Int(value) => tagged("int", vec![value.to_string().into()]),
            Self::UInt64(value) => tagged("uint64", vec![value.to_string().into()]),
            // The bits, so that every NaN and zero is the same again. The number is for people.
            Self::Float(value) => tagged(
                "float",
                vec![
                    format!("{:016x}", value.to_bits()).into(),
                    value.to_string().into(),
                ],
            ),
            Self::Char(value) => tagged("char", vec![value.to_string().into()]),
            Self::Color(value) => tagged("color", vec![format!("{value:08x}").into()]),
            Self::Str(text) => (&**text).into(),
            Self::Struct(name, fields) => obj! {
                "struct" => name.as_str(),
                "fields" => Json::Obj(
                    fields.iter().map(|(name, value)| (name.to_string(), value.to_json())).collect()
                ),
            },
            Self::Tuple(parts) => tagged("tuple", list(parts)),
            Self::Enum(name, case, parts) => obj! {
                "enum" => name.as_str(),
                "case" => case.as_str(),
                "values" => list(parts),
            },
            Self::List(items) => tagged("list", list(items)),
            Self::Bytes(bytes) => tagged("bytes", vec![hex(bytes).into()]),
            Self::Map(entries) => tagged(
                "map",
                entries
                    .iter()
                    .map(|(key, value)| Json::Arr(vec![key.to_json(), value.to_json()]))
                    .collect(),
            ),
            Self::Set(items) => tagged("set", list(items)),
            Self::Image(Kept::Url(url)) => tagged("image.url", vec![(&**url).into()]),
            Self::Image(Kept::Asset(path)) => tagged("image.asset", vec![(&**path).into()]),
            Self::Image(Kept::Bytes(bytes)) => tagged("image.bytes", vec![hex(bytes).into()]),
            Self::Image(Kept::Pixels(width, colors)) => tagged(
                "image.pixels",
                vec![width.to_string().into(), hex(colors).into()],
            ),
            Self::Image(Kept::Values(width, bytes)) => tagged(
                "image.values",
                vec![width.to_string().into(), hex(bytes).into()],
            ),
            Self::Theme(name, dark) => tagged("theme", vec![name.as_str().into(), (*dark).into()]),
        }
    }

    /// What [`to_json`](Self::to_json) has written.
    pub fn from_json(json: &Json) -> Option<Self> {
        let list = |items: &[Json]| {
            items
                .iter()
                .map(Self::from_json)
                .collect::<Option<Vec<_>>>()
        };
        Some(match json {
            Json::Null => Self::None,
            Json::Bool(value) => Self::Bool(*value),
            Json::Str(text) => Self::Str(Str::new(text)),
            Json::Num(_) => return None,
            Json::Obj(entries) if json.get("struct").is_some() => {
                let Some(Json::Obj(fields)) = json.get("fields") else {
                    return None;
                };
                debug_assert_eq!(entries.len(), 2);
                let fields = fields
                    .iter()
                    .map(|(name, value)| Some((Symbol::new(name), Self::from_json(value)?)));
                Self::Struct(
                    Symbol::new(json.get("struct")?.as_str()?),
                    fields.collect::<Option<_>>()?,
                )
            }
            Json::Obj(_) => Self::Enum(
                Symbol::new(json.get("enum")?.as_str()?),
                Symbol::new(json.get("case")?.as_str()?),
                list(json.get("values")?.as_arr()?)?,
            ),
            Json::Arr(items) => {
                let (tag, rest) = items.split_first()?;
                let first = || rest.first()?.as_str();
                match tag.as_str()? {
                    "void" => Self::Void,
                    "some" => Self::Some(Box::new(Self::from_json(rest.first()?)?)),
                    "int" => Self::Int(first()?.parse().ok()?),
                    "uint64" => Self::UInt64(first()?.parse().ok()?),
                    "float" => Self::Float(f64::from_bits(u64::from_str_radix(first()?, 16).ok()?)),
                    "char" => Self::Char(first()?.chars().next()?),
                    "color" => Self::Color(u32::from_str_radix(first()?, 16).ok()?),
                    "tuple" => Self::Tuple(list(rest)?),
                    "list" => Self::List(list(rest)?),
                    "set" => Self::Set(list(rest)?),
                    "bytes" => Self::Bytes(from_hex(first()?)?),
                    "map" => {
                        let entry = |entry: &Json| match entry.as_arr()? {
                            [key, value] => Some((Self::from_json(key)?, Self::from_json(value)?)),
                            _ => None,
                        };
                        Self::Map(rest.iter().map(entry).collect::<Option<_>>()?)
                    }
                    "image.url" => Self::Image(Kept::Url(Str::new(first()?))),
                    "image.asset" => Self::Image(Kept::Asset(Str::new(first()?))),
                    "image.bytes" => Self::Image(Kept::Bytes(from_hex(first()?)?)),
                    kind @ ("image.pixels" | "image.values") => {
                        let bytes = from_hex(rest.get(1)?.as_str()?)?;
                        let width = first()?.parse().ok()?;
                        Self::Image(match kind {
                            "image.pixels" => Kept::Pixels(width, bytes),
                            _ => Kept::Values(width, bytes),
                        })
                    }
                    "theme" => Self::Theme(
                        Symbol::new(first()?),
                        match rest.get(1)? {
                            Json::Bool(dark) => Some(*dark),
                            _ => None,
                        },
                    ),
                    _ => return None,
                }
            }
        })
    }
}

fn set(items: Vec<Value>) -> Set {
    let mut set = Set::default();
    for item in items {
        set.insert(item);
    }
    set
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |byte: u8| char::from(byte).to_digit(16);
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[high, low]| Some((digit(high)? * 16 + digit(low)?) as u8))
        .collect()
}

impl std::fmt::Display for Data {
    /// As in a program, with less detail for long ones.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let all = |f: &mut std::fmt::Formatter<'_>, items: &[Self]| {
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    f.write_str(", ")?;
                }
                if at == 20 {
                    return f.write_str("…");
                }
                item.fmt(f)?;
            }
            Ok(())
        };
        match self {
            Self::Some(value) => value.fmt(f),
            Self::Struct(name, fields) => {
                write!(f, "{name}(")?;
                for (at, (name, value)) in fields.iter().enumerate() {
                    let comma = if at > 0 { ", " } else { "" };
                    write!(f, "{comma}{name}: {value}")?;
                }
                f.write_str(")")
            }
            Self::Enum(_, case, parts) => {
                write!(f, ".{case}")?;
                if parts.is_empty() {
                    return Ok(());
                }
                f.write_str("(")?;
                all(f, parts)?;
                f.write_str(")")
            }
            Self::Tuple(parts) => {
                f.write_str("(")?;
                all(f, parts)?;
                f.write_str(")")
            }
            Self::List(items) | Self::Set(items) => {
                f.write_str("[")?;
                all(f, items)?;
                f.write_str("]")
            }
            Self::Map(entries) => write!(f, "a map with {} entries", entries.len()),
            Self::Bytes(bytes) => write!(f, "{} bytes", bytes.len()),
            Self::Theme(name, _) => write!(f, "{name}"),
            simple => write!(f, "{:?}", simple.to_simple().unwrap_or_default()),
        }
    }
}
