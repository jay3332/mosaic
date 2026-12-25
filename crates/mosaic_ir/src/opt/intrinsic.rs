//! Pure intrinsics on known values.
//!
//! What gives different results on different backends, such as the case of letters outside of ASCII (which depends on the version of
//! Unicode), is left to the program.

use std::sync::Arc;

use super::eval::{Eval, Result, Stop};
use super::evaluate::Why;
use super::value::Value;
use crate::{IntTy, Ty, const_intrinsics as c, intrinsics::normalized};

/// Longest text and list made while compiling. Whoever has less time stops before that, because every item is work.
pub(super) const LONGEST: usize = 10_000_000;

fn i32_of(value: i128) -> Result<i32> {
    i32::try_from(value).map_err(|_| Stop::Unknown)
}

/// Clamps a position to `0..=count`.
fn position(at: i128, count: usize) -> usize {
    at.clamp(0, count as i128) as usize
}

/// The number, unless it is out of range for `ty`.
fn narrowed(ty: IntTy, value: i128) -> Value {
    let (least, greatest) = ty.range();
    Value::option(
        (least..=greatest)
            .contains(&value)
            .then_some(Value::Int(value)),
    )
}

fn channel(color: u32, shift: u32) -> Value {
    Value::Int(i128::from(color >> shift & 0xff))
}

/// Calls an intrinsic that doesn't change its arguments. `ret` is the type of its result.
pub(super) fn call(eval: &mut Eval<'_>, name: &str, args: Vec<Value>, ret: &Ty) -> Result {
    use Value::{Char, Color, Float, Int, List, Map, Set, Str};
    let name = normalized(name);
    let int = |i: usize| Ok(Int(i as i128));
    let text = |s: String| {
        if s.len() <= LONGEST {
            Ok(Value::text(s))
        } else {
            Err(Stop::Unknown)
        }
    };
    let whole = |value: Option<i32>| Ok(Int(value.ok_or(Stop::Trap)?.into()));
    for arg in &args {
        if let Str(s) = arg {
            eval.go_through(s.len() / 16)?;
        }
    }
    match (name.as_str(), args.as_slice()) {
        ("panic", [Str(message)]) => {
            eval.why = Some(Why::Panic(message.to_string()));
            Err(Stop::Trap)
        }

        (
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "saturating_add" | "saturating_sub",
            [Int(a), Int(b)],
        ) => {
            let Ty::Int(ty) = ret else {
                return Err(Stop::Unknown);
            };
            // The product of two `uint64` has at most 128 bits, and the upper ones don't count.
            let exact = match &*name {
                "wrapping_mul" => a.wrapping_mul(*b),
                "wrapping_sub" | "saturating_sub" => a - b,
                _ => a + b,
            };
            let (least, greatest) = ty.range();
            Ok(Int(if name.starts_with("wrapping") {
                c::arithmetic::wrap(*ty, exact)
            } else {
                exact.clamp(least, greatest)
            }))
        }
        ("uint8.clamped", [Int(a)]) => Ok(Int((*a).clamp(0, 255))),
        ("int.from", [Float(f)]) => {
            let value = c::int_from_float(*f);
            Ok(Value::option(value.map(|v| Int(v.into()))))
        }
        ("int64.from", [Float(f)]) => {
            let value = c::int64_from_float(*f);
            Ok(Value::option(value.map(|v| Int(v.into()))))
        }
        ("int8.from", [Int(a)]) => Ok(narrowed(IntTy::I8, *a)),
        ("int16.from", [Int(a)]) => Ok(narrowed(IntTy::I16, *a)),
        ("uint8.from", [Int(a)]) => Ok(narrowed(IntTy::U8, *a)),
        ("uint16.from", [Int(a)]) => Ok(narrowed(IntTy::U16, *a)),
        ("uint32.from", [Int(a)]) => Ok(narrowed(IntTy::U32, *a)),
        ("uint64.from", [Int(a)]) => Ok(narrowed(IntTy::U64, *a)),
        ("uint64.to_int64", [Int(a)]) => Ok(narrowed(IntTy::I64, *a)),
        ("int.parse", [Str(s)]) => {
            let value = c::parse_int(s, i32::MIN.into(), i32::MAX.into());
            Ok(Value::option(value.map(|v| Int(v.into()))))
        }
        ("int64.parse", [Str(s)]) => {
            let value = c::parse_int(s, i64::MIN, i64::MAX);
            Ok(Value::option(value.map(|v| Int(v.into()))))
        }
        ("int64.to_int", [Int(a)]) => Ok(narrowed(IntTy::I32, *a)),
        ("int64.to_float", [Int(a)]) => Ok(Float(*a as f64)),
        ("float.parse", [Str(s)]) => Ok(Value::option(c::parse_float(s).map(Float))),
        ("float.round", [Float(f)]) => whole(c::round(*f)),
        ("float.floor", [Float(f)]) => whole(c::floor(*f)),
        ("float.ceil", [Float(f)]) => whole(c::ceil(*f)),
        ("float.truncate", [Float(f)]) => whole(c::truncate(*f)),
        ("float.floored", [Float(f)]) => Ok(Float(f.floor())),
        ("float.sqrt", [Float(f)]) => Ok(Float(f.sqrt())),
        ("float.to_float32", [Float(f)]) => Ok(Float(f64::from(*f as f32))),
        ("float.fixed", [Float(f), Int(digits)]) => {
            text(c::fixed(*f, i32_of(*digits)?).ok_or(Stop::Trap)?)
        }

        ("oklch", [Float(l), Float(ch), Float(h), Float(a)]) => {
            Ok(Color(c::oklch(*l, *ch, *h, *a)))
        }
        ("color.from_channels", [Int(r), Int(g), Int(b), Int(a)]) => Ok(Color(
            c::color_from_channels(i32_of(*r)?, i32_of(*g)?, i32_of(*b)?, i32_of(*a)?),
        )),
        ("color.red", [Color(a)]) => Ok(channel(*a, 24)),
        ("color.green", [Color(a)]) => Ok(channel(*a, 16)),
        ("color.blue", [Color(a)]) => Ok(channel(*a, 8)),
        ("color.alpha", [Color(a)]) => Ok(channel(*a, 0)),
        ("color.lightness", [Color(a)]) => Ok(Float(c::lightness(*a))),
        ("color.chroma", [Color(a)]) => Ok(Float(c::chroma(*a))),
        ("color.hue", [Color(a)]) => Ok(Float(c::hue(*a))),
        ("color.covered", [Color(a), Color(b)]) => Ok(Color(c::covered(*a, *b))),
        ("color.mix", [Color(a), Color(b), Float(amount)]) => Ok(Color(c::mix(*a, *b, *amount))),
        ("color.contrast", [Color(a), Color(b)]) => Ok(Float(c::contrast(*a, *b))),
        ("color.hex", [Color(a)]) => text(c::color_hex(*a)),
        ("color.parse", [Str(s)]) => Ok(Value::option(c::parse_color(s).map(Color))),

        ("char.code", [Char(a)]) => Ok(Int(i128::from(u32::from(*a)))),
        ("char.from_code", [Int(a)]) => {
            let value = u32::try_from(*a).ok().and_then(char::from_u32);
            Ok(Value::option(value.map(Char)))
        }
        ("char.is_space", [Char(a)]) => Ok(Value::Bool(c::is_space(*a))),
        ("char.is_letter", [Char(a)]) if a.is_ascii() => Ok(Value::Bool(c::is_letter(*a))),

        ("string.count", [Str(s)]) => int(c::count(s)),
        ("string.to_bytes", [Str(s)]) => {
            eval.go_through(s.len())?;
            Ok(Value::list(s.bytes().map(|b| Int(b.into())).collect()))
        }
        ("string.from_bytes", [List(items)]) => {
            eval.go_through(items.len())?;
            let bytes = items.iter().map(|item| match item {
                Int(byte) => u8::try_from(*byte).map_err(|_| Stop::Unknown),
                _ => Err(Stop::Unknown),
            });
            let text = String::from_utf8(bytes.collect::<Result<_>>()?);
            Ok(Value::option(text.ok().map(Value::text)))
        }
        // Which other characters belong together depends on the version of Unicode.
        ("string.graphemes", [Str(s)]) if s.is_ascii() && !s.contains('\r') => {
            eval.go_through(s.len())?;
            let letters = s.chars().map(|c| Value::text(c.encode_utf8(&mut [0; 4])));
            Ok(Value::list(letters.collect()))
        }
        ("string.chars", [Str(s)]) => {
            eval.go_through(s.len())?;
            Ok(Value::list(s.chars().map(Char).collect()))
        }
        ("string.from_chars", [List(chars)]) => {
            eval.go_through(chars.len())?;
            let one = |v: &Value| if let Char(ch) = v { Some(*ch) } else { None };
            let joined: Option<String> = chars.iter().map(one).collect();
            text(joined.ok_or(Stop::Unknown)?)
        }
        ("string.slice", [Str(s), Int(a), Int(b)]) => {
            Ok(Value::text(c::slice(s, i32_of(*a)?, i32_of(*b)?)))
        }
        ("string.index_of", [Str(s), Str(part), Int(from)]) => {
            let found = c::index_of(s, part, i32_of(*from)?);
            Ok(Value::option(found.map(|i| Int(i as i128))))
        }
        ("string.upper", [Str(s)]) if s.is_ascii() => Ok(Value::text(c::upper(s))),
        ("string.lower", [Str(s)]) if s.is_ascii() => Ok(Value::text(c::lower(s))),
        ("string.replace", [Str(s), Str(part), Str(with)]) => {
            // Never more pieces than characters, each at most as long as `with`.
            if s.len().saturating_mul(with.len().max(1)) > LONGEST * 16 {
                return Err(Stop::Unknown);
            }
            text(c::replace(s, part, with))
        }
        ("string.split", [Str(s), Str(separator)]) => {
            let pieces = c::split(s, separator);
            eval.go_through(pieces.len())?;
            Ok(Value::list(pieces.into_iter().map(Value::text).collect()))
        }
        ("string.trim", [Str(s)]) => Ok(Value::text(c::trim(s))),

        ("list.count", [List(items)]) => int(items.len()),
        ("set.count", [Set(items)]) => int(items.len()),
        ("map.count", [Map(entries)]) => int(entries.len()),
        ("list.at", [List(items), Int(at)]) => {
            let at = usize::try_from(*at).map_err(|_| Stop::Trap)?;
            items.get(at).cloned().ok_or(Stop::Trap)
        }
        ("list.get", [List(items), Int(at)]) => {
            let found = usize::try_from(*at).ok().and_then(|at| items.get(at));
            Ok(Value::option(found.cloned()))
        }
        ("list.slice", [List(items), Int(from), Int(to)]) => {
            let (from, to) = (position(*from, items.len()), position(*to, items.len()));
            eval.go_through(to.saturating_sub(from))?;
            let part = items.get(from..to).unwrap_or_default();
            Ok(Value::list(part.to_vec()))
        }
        ("list.concat", [List(a), List(b)]) => {
            eval.go_through(a.len() + b.len())?;
            Ok(Value::list(a.iter().chain(b.iter()).cloned().collect()))
        }
        // There are none if the number is negative.
        ("list.filled", [Int(count), value]) if *count <= LONGEST as i128 => {
            let count = (*count).max(0) as usize;
            eval.go_through(count)?;
            Ok(Value::list(vec![value.clone(); count]))
        }
        ("list.join", [List(items), Str(separator)]) => {
            let parts: Option<Vec<&str>> = items
                .iter()
                .map(|v| if let Str(s) = v { Some(&**s) } else { None })
                .collect();
            let parts = parts.ok_or(Stop::Unknown)?;
            let length: usize = parts.iter().map(|p| p.len() + separator.len()).sum();
            eval.go_through(parts.len() + length / 16)?;
            if length > LONGEST {
                return Err(Stop::Unknown);
            }
            text(c::join(parts, separator))
        }

        ("map.get", [Map(entries), key]) => Ok(Value::option(entries.get(key).cloned())),
        ("map.keys", [Map(entries)]) => {
            eval.go_through(entries.len())?;
            Ok(Value::list(
                entries.iter().map(|(k, _)| k.clone()).collect(),
            ))
        }
        ("map.values", [Map(entries)]) => {
            eval.go_through(entries.len())?;
            Ok(Value::list(
                entries.iter().map(|(_, v)| v.clone()).collect(),
            ))
        }
        ("set.from", [List(items)]) => {
            eval.go_through(items.len())?;
            Ok(Value::set(items.iter().cloned()))
        }
        ("set.to_list", [Set(items)]) => {
            eval.go_through(items.len())?;
            Ok(Value::list(items.iter().map(|(k, ())| k.clone()).collect()))
        }
        ("set.contains", [Set(items), item]) => Ok(Value::Bool(items.find(item).is_some())),

        ("date_parse", [Str(s)]) => {
            let day = c::parse_day(s);
            Ok(Value::option(day.map(|day| Int(day.into()))))
        }
        ("time_parse", [Str(s)]) => {
            let seconds = c::parse_time(s);
            Ok(Value::option(seconds.map(|seconds| Int(seconds.into()))))
        }
        ("instant_parse", [Str(s)]) => Ok(Value::option(c::parse_instant(s).map(Float))),
        ("date_iso", [Int(year), Int(month), Int(day)]) => {
            let [year, month, day] = [i32_of(*year)?, i32_of(*month)?, i32_of(*day)?];
            Ok(Value::text(c::date_iso(year, month, day)))
        }
        ("time_iso", [Int(hour), Int(minute), Int(second)]) => {
            let [hour, minute, second] = [i32_of(*hour)?, i32_of(*minute)?, i32_of(*second)?];
            Ok(Value::text(c::time_iso(hour, minute, second)))
        }
        ("instant_iso", [Float(ms)]) => Ok(Value::text(c::instant_iso(*ms))),
        _ => Err(Stop::Unknown),
    }
}

/// Calls an intrinsic that changes its first argument. Gives that and the result.
pub(super) fn call_mut(
    eval: &mut Eval<'_>,
    name: &str,
    mut this: Value,
    args: Vec<Value>,
) -> Result<(Value, Value)> {
    use Value::{Int, List, Map, Set};
    let name = normalized(name);
    let result = match (name.as_str(), &mut this, args.as_slice()) {
        ("list.push", List(items), [item]) => {
            eval.own(items)?;
            if items.len() >= LONGEST {
                return Err(Stop::Unknown);
            }
            items.change().push(item.clone());
            Value::Void
        }
        ("list.insert", List(items), [item, Int(at)]) => {
            eval.go_through(items.len())?;
            let at = usize::try_from(*at).map_err(|_| Stop::Trap)?;
            if at > items.len() {
                return Err(Stop::Trap);
            }
            items.change().insert(at, item.clone());
            Value::Void
        }
        ("list.remove", List(items), [Int(at)]) => {
            eval.go_through(items.len())?;
            let at = usize::try_from(*at).map_err(|_| Stop::Trap)?;
            if at >= items.len() {
                return Err(Stop::Trap);
            }
            items.change().remove(at)
        }
        ("map.remove", Map(entries), [key]) => {
            eval.go_through(entries.len())?;
            let entries = Arc::make_mut(entries);
            Value::option(entries.find(key).map(|at| entries.remove(at)))
        }
        ("set.insert", Set(items), [item]) => {
            let is_new = items.find(item).is_none();
            if is_new {
                eval.own_keys(items)?.insert(item.clone(), ());
            }
            Value::Bool(is_new)
        }
        ("set.remove", Set(items), [item]) => {
            let found = items.find(item);
            if let Some(at) = found {
                eval.go_through(items.len())?;
                Arc::make_mut(items).remove(at);
            }
            Value::Bool(found.is_some())
        }
        _ => return Err(Stop::Unknown),
    };
    Ok((this, result))
}
