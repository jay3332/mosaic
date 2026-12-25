//! Parts of values: reading and changing them, and texts made of them.

use std::cmp::Ordering;

use mosaic_ir::const_intrinsics as shared;
use mosaic_ir::{BinaryOp, Dim};

use crate::code::{Class, Path, Step, Text, V};
use crate::value::{compare, room_for};
use crate::{List, Map, Trap, Value};

/// Lists with fewer items than this always have room for one more.
pub(super) const CHECKED_ITEMS: usize = 1 << 24;

pub(super) fn compares(op: BinaryOp, a: &Value, b: &Value) -> bool {
    let order = compare(a, b);
    match op {
        BinaryOp::Lt => order == Some(Ordering::Less),
        BinaryOp::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        BinaryOp::Gt => order == Some(Ordering::Greater),
        BinaryOp::Ge => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
        _ => false,
    }
}

pub(super) fn extend(v: &mut [Value], list: V, at: V, count: u16) -> Result<(), Trap> {
    let mut to = v[list as usize].take();
    room_for(to.as_list().len() + count as usize, 1)?;
    for item in &mut v[at as usize..][..count as usize] {
        to.list_mut().push(item.take());
    }
    v[list as usize] = to;
    Ok(())
}

/// Joins texts, and integers as their digits. `text` is only for work, so that not every call needs memory for that.
pub(super) fn concat(parts: &mut [Value], text: &mut String) -> Result<Value, Trap> {
    let size = |part: &Value| match part {
        Value::Int(value) => {
            let digits = value.unsigned_abs().checked_ilog10().unwrap_or(0) + 1;
            digits as usize + usize::from(*value < 0)
        }
        other => other.as_str().len(),
    };
    let size = parts.iter().map(size).sum();
    room_for(size, 1)?;
    text.clear();
    text.reserve(size);
    for part in parts {
        match part {
            Value::Int(value) => text.push_str(decimal(&mut [0; 20], *value)),
            other => text.push_str(other.take().as_str()),
        }
    }
    let joined = Value::str(text);
    if size > MOST_KEPT {
        *text = String::new();
    }
    Ok(joined)
}

/// How long a text can be for which the memory stays with the runtime.
const MOST_KEPT: usize = 1 << 12;

pub(crate) fn to_text(how: Text, bits: u64) -> Value {
    let float = f64::from_bits(bits);
    let dimension = |dim| shared::dimension_to_string(dim, float);
    let mut digits = [0; 20];
    let text = match how {
        Text::Bool => return Value::str(if bits == 0 { "false" } else { "true" }),
        Text::Int => return Value::str(decimal(&mut digits, bits as i64)),
        Text::UInt64 => bits.to_string(),
        Text::Float => shared::float_to_string(float),
        Text::Float32 => shared::float32_to_string(float as f32),
        Text::Char => {
            let c = char::from_u32(bits as u32).unwrap_or('\u{fffd}');
            return Value::str(c.encode_utf8(&mut [0; 4]));
        }
        Text::Color => shared::color_hex(bits as u32),
        Text::Px => dimension(Dim::Px),
        Text::Fr => dimension(Dim::Fr),
        Text::Deg => dimension(Dim::Deg),
        Text::Duration => dimension(Dim::Duration),
        Text::Ratio => dimension(Dim::Ratio),
        // How many bytes, which the function for floats can't take exactly.
        Text::Bytes => shared::dimension_to_string(Dim::Bytes, bits as i64 as f64),
    };
    Value::str(&text)
}

/// Writes an integer without asking for memory.
fn decimal(digits: &mut [u8; 20], value: i64) -> &str {
    let (mut at, mut rest) = (digits.len(), value.unsigned_abs());
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if value < 0 {
        at -= 1;
        digits[at] = b'-';
    }
    str::from_utf8(&digits[at..]).unwrap_or_default()
}

/// Nothing without such an item.
#[cold]
#[inline(never)]
fn outside(list: &List, index: i64) -> Trap {
    Trap::index(index, list.len())
}

/// The item of a list, unless it is kept as a byte.
#[inline]
pub(super) fn item(list: &List, index: i64) -> Result<&Value, Trap> {
    // A negative position is far behind the end.
    list.item(index as usize)
        .ok_or_else(|| outside(list, index))
}

/// A number that isn't kept as a value: a byte, if there is one.
#[inline(never)]
pub(super) fn byte(list: &List, index: i64) -> Result<u64, Trap> {
    match list.as_bytes().and_then(|bytes| bytes.get(index as usize)) {
        Some(byte) => Ok(u64::from(*byte)),
        None => Err(outside(list, index)),
    }
}

/// An item for changing it.
#[inline]
pub(super) fn item_mut(list: &mut List, index: i64) -> Result<&mut Value, Trap> {
    list.item_mut(index as usize)
        .map_err(|count| Trap::index(index, count))
}

pub(super) fn set_item(list: &mut List, index: i64, value: Value) -> Result<(), Trap> {
    if index as usize >= list.len() {
        return Err(outside(list, index));
    }
    list.set(index as usize, value);
    Ok(())
}

/// Puts a number into a list.
#[inline]
pub(super) fn set_number(list: &mut List, index: i64, class: Class, bits: u64) -> Result<(), Trap> {
    match list.item_mut(index as usize) {
        Ok(item) => {
            class.write(bits, item);
            Ok(())
        }
        Err(_) => set_item(list, index, class.value(bits)),
    }
}

/// Goes along a path and shows `f` what is there.
#[inline]
pub(super) fn get<R>(
    from: &Value,
    path: &Path,
    n: &[u64],
    v: &[Value],
    f: impl FnOnce(&Value) -> R,
) -> Result<R, Trap> {
    // What isn't in memory as a value: a byte, or an optional of an optional.
    let mut made;
    let mut at = from;
    for (number, step) in path.steps.iter().enumerate() {
        at = match *step {
            Step::Field(field) => at.part(field as usize),
            Step::Index(i) => {
                let (index, list) = (n[i as usize] as i64, at.as_list());
                match list.item(index as usize) {
                    Some(item) => item,
                    None => match usize::try_from(index).ok().and_then(|i| list.get(i)) {
                        Some(byte) => {
                            made = byte;
                            &made
                        }
                        None => {
                            let trap = outside(list, index);
                            return Err(match path.spans.get(number) {
                                Some(span) => trap.at(*span),
                                None => trap,
                            });
                        }
                    },
                }
            }
            Step::Key(key) => {
                made = Value::option(at.as_map().get(&v[key as usize]).cloned());
                &made
            }
        };
    }
    Ok(f(at))
}

/// Writes along a path. A key that isn't there is added at the end of the path.
pub(super) fn set(
    v: &mut [Value],
    n: &[u64],
    target: V,
    value: Value,
    path: &Path,
) -> Result<(), Trap> {
    let mut root = v[target as usize].take();
    let result = change(&mut root, &path.steps, n, v, |place| place.put(value));
    v[target as usize].put(root);
    result
}

/// The same for a number.
pub(super) fn set_bits(
    v: &mut [Value],
    n: &[u64],
    target: V,
    (class, bits): (Class, u64),
    path: &Path,
) -> Result<(), Trap> {
    let mut root = v[target as usize].take();
    let result = change(&mut root, &path.steps, n, v, |place| {
        class.write(bits, place)
    });
    v[target as usize].put(root);
    result
}

/// Takes a value out along a path, and leaves nothing there.
pub(super) fn take(v: &mut [Value], n: &[u64], target: V, d: V, path: &Path) -> Result<(), Trap> {
    let mut root = v[target as usize].take();
    let mut taken = Value::Void;
    let result = change(&mut root, &path.steps, n, v, |place| taken = place.take());
    v[target as usize].put(root);
    v[d as usize].put(taken);
    result
}

#[inline]
fn change(
    root: &mut Value,
    steps: &[Step],
    n: &[u64],
    v: &[Value],
    f: impl FnOnce(&mut Value),
) -> Result<(), Trap> {
    let mut at = root;
    for (number, step) in steps.iter().enumerate() {
        match *step {
            Step::Field(field) => at = at.part_mut(field as usize),
            Step::Index(i) => {
                let index = n[i as usize] as i64;
                let list = at.list_mut();
                if index as usize >= list.len() {
                    return Err(outside(list, index));
                }
                if list.as_bytes().is_some() {
                    // The end of the path, because a byte has no parts.
                    let mut item = list.get(index as usize).unwrap_or_default();
                    f(&mut item);
                    // What was taken out is written back later.
                    if !matches!(item, Value::Void) {
                        list.set(index as usize, item);
                    }
                    return Ok(());
                }
                at = item_mut(list, index)?;
            }
            Step::Key(key) => {
                let (key, map) = (&v[key as usize], at.map_mut());
                let mut f = Some(f);
                return change_entry(map, key, &steps[number + 1..], n, v, &mut |place| {
                    if let Some(f) = f.take() {
                        f(place);
                    }
                });
            }
        }
    }
    f(at);
    Ok(())
}

/// Changes something in the value of a key, or in a new one.
fn change_entry(
    map: &mut Map,
    key: &Value,
    rest: &[Step],
    n: &[u64],
    v: &[Value],
    f: &mut dyn FnMut(&mut Value),
) -> Result<(), Trap> {
    if let Some(value) = map.get_mut(key) {
        return change(value, rest, n, v, f);
    }
    let mut value = Value::Void;
    change(&mut value, rest, n, v, f)?;
    map.insert(key.clone(), value);
    Ok(())
}
