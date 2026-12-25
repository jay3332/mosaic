//! Functions of text and characters. Like those of numbers, they share their code with the compiler.

use mosaic_ir::const_intrinsics as c;
use mosaic_scene::Str;
use mosaic_text::count_cells;
use mosaic_text::unicode::{Graphemes, Props};

use super::Intrinsic::Now;
use super::Table;
use crate::value::room_for;
use crate::{Cx, List, Trap, Value};

pub(super) const TABLE: &Table = &[
    (
        "char.code",
        Now(|_, a| Ok(Value::Int(u32::from(a[0].as_char()).into()))),
    ),
    ("char.from_code", Now(|_, a| Ok(from_code(a[0].as_int())))),
    (
        "char.is_letter",
        Now(|_, a| Ok(c::is_letter(a[0].as_char()).into())),
    ),
    (
        "char.is_space",
        Now(|_, a| Ok(c::is_space(a[0].as_char()).into())),
    ),
    (
        "string.cells",
        Now(|_, a| Ok(Value::Int(count_cells(a[0].as_str()) as i64))),
    ),
    ("string.chars", Now(chars)),
    (
        "string.count",
        Now(|_, a| Ok(Value::Int(a[0].as_str().char_count() as i64))),
    ),
    ("string.from_bytes", Now(from_bytes)),
    ("string.from_chars", Now(from_chars)),
    ("string.graphemes", Now(graphemes)),
    ("string.index_of", Now(index_of)),
    (
        "string.lower",
        Now(|_, a| Ok(cased(a[0].as_str(), char::is_ascii_uppercase, c::lower))),
    ),
    ("string.replace", Now(replace)),
    ("string.slice", Now(slice)),
    ("string.split", Now(split)),
    (
        "string.to_bytes",
        Now(|_, a| Ok(Value::bytes(a[0].as_str().as_bytes().to_vec()))),
    ),
    (
        "string.trim",
        Now(|_, a| Ok(part(a[0].as_str(), c::trim(a[0].as_str())))),
    ),
    (
        "string.upper",
        Now(|_, a| Ok(cased(a[0].as_str(), char::is_ascii_lowercase, c::upper))),
    ),
];

fn from_code(code: i64) -> Value {
    u32::try_from(code)
        .ok()
        .and_then(char::from_u32)
        .map(Value::Char)
        .into()
}

/// A part of a text, or the text itself if it is all of it, which copies nothing.
fn part(whole: &Str, part: &str) -> Value {
    if part.len() == whole.len() {
        Value::Str(whole.clone())
    } else {
        Value::str(part)
    }
}

/// Changes the case of a text. `changes` tells which ASCII characters do.
fn cased(text: &Str, changes: fn(&char) -> bool, change: fn(&str) -> String) -> Value {
    if text.is_ascii() && !text.chars().any(|ch| changes(&ch)) {
        return Value::Str(text.clone());
    }
    change(text).into()
}

fn chars(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let text = args[0].as_str();
    room_for(text.char_count(), size_of::<Value>())?;
    Ok(Value::list(text.chars().map(Value::Char).collect()))
}

fn from_chars(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let text: String = args[0].as_list().iter().map(|ch| ch.as_char()).collect();
    room_for(text.len(), 1)?;
    Ok(text.into())
}

fn from_bytes(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let bytes = args[0].as_list().to_bytes();
    Ok(std::str::from_utf8(&bytes).ok().map(Value::str).into())
}

/// The pieces of a text that people see as one character each.
pub(crate) fn clusters(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut rules = Graphemes::new();
        let mut starts = rest
            .char_indices()
            .filter(|(_, ch)| rules.starts_cluster(Props::of(*ch)));
        starts.next()?;
        let end = starts.next().map_or(rest.len(), |(at, _)| at);
        let (cluster, after) = rest.split_at(end);
        rest = after;
        Some(cluster)
    })
}

fn graphemes(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let text = args[0].as_str();
    room_for(text.char_count(), size_of::<Value>())?;
    Ok(Value::list(clusters(text).map(Value::str).collect()))
}

fn slice(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let text = args[0].as_str();
    Ok(part(
        text,
        c::slice(text, args[1].as_int() as i32, args[2].as_int() as i32),
    ))
}

fn index_of(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let found = c::index_of(args[0].as_str(), args[1].as_str(), args[2].as_int() as i32);
    Ok(found.map(|at| Value::Int(at as i64)).into())
}

fn replace(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let [text, part, with] = [&args[0], &args[1], &args[2]].map(Value::as_str);
    if part.is_empty() || part.len() > text.len() {
        return Ok(Value::Str(text.clone()));
    }
    // Before anything is copied: a short text can become very long.
    let count = text.matches(part.as_str()).count();
    if count == 0 {
        return Ok(Value::Str(text.clone()));
    }
    let left = text.len() - count * part.len();
    room_for(left.saturating_add(count.saturating_mul(with.len())), 1)?;
    Ok(c::replace(text, part, with).into())
}

fn split(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (text, separator) = (args[0].as_str(), args[1].as_str());
    let pieces = c::split(text, separator);
    room_for(pieces.len(), size_of::<Value>())?;
    Ok(Value::list(pieces.into_iter().map(Value::from).collect()))
}

/// `list.join`
pub(super) fn join(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (list, separator): (&List, &Str) = (args[0].as_list(), args[1].as_str());
    let parts = list.as_values().unwrap_or_default();
    if let [one] = parts {
        return Ok(one.clone());
    }
    let mut length = separator
        .len()
        .saturating_mul(parts.len().saturating_sub(1));
    for part in parts {
        length = length.saturating_add(part.as_str().len());
    }
    room_for(length, 1)?;
    Ok(c::join(parts.iter().map(|part| part.as_str().as_str()), separator).into())
}
