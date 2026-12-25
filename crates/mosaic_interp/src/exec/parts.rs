//! Parts of values: reading and changing them, and texts made of them.

use std::cmp::Ordering;

use mosaic_ir::const_intrinsics as shared;
use mosaic_ir::{BinaryOp, Dim};
use mosaic_scene::Str;

use crate::code::{Step, Text, V};
use crate::value::{compare, room_for};
use crate::{List, Trap, Value};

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

pub(super) fn concat(parts: &mut [Value]) -> Result<Value, Trap> {
    let size = parts.iter().map(|part| part.as_str().len()).sum();
    room_for(size, 1)?;
    let mut text = String::with_capacity(size);
    for part in parts {
        text.push_str(part.take().as_str());
    }
    Ok(Value::Str(Str::new(&text)))
}

pub(super) fn to_text(how: Text, bits: u64) -> Value {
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

pub(super) fn set_item(list: &mut List, index: i64, value: Value) -> Result<(), Trap> {
    if index < 0 || index as usize >= list.len() {
        return Err(Trap::index(index, list.len()));
    }
    list.set(index as usize, value);
    Ok(())
}

/// A field of a struct or tuple for changing it.
pub(super) fn field_mut(value: &mut Value, field: u32) -> &mut Value {
    match value {
        Value::Struct(parts) => &mut parts.make_mut()[field as usize],
        other => panic!("{} instead of a struct", other.kind()),
    }
}

/// Reads along a path.
pub(super) fn get(from: &Value, steps: &[Step], n: &[u64], v: &[Value]) -> Result<Value, Trap> {
    let mut at = from.clone();
    for step in steps {
        at = match step {
            Step::Field(field) => at.as_struct()[*field as usize].clone(),
            Step::Index(i) => {
                let (index, list) = (n[*i as usize] as i64, at.as_list());
                let item = usize::try_from(index).ok().and_then(|i| list.get(i));
                item.ok_or_else(|| Trap::index(index, list.len()))?
            }
            Step::Key(key) => Value::option(at.as_map().get(&v[*key as usize]).cloned()),
        };
    }
    Ok(at)
}

/// Writes along a path. A key that isn't there is added at the end of the path.
pub(super) fn set(v: &mut [Value], n: &[u64], target: V, s: V, steps: &[Step]) -> Result<(), Trap> {
    let value = v[s as usize].take();
    let mut root = v[target as usize].take();
    let result = change(&mut root, steps, n, v, &mut |place| {
        *place = value.clone();
    });
    v[target as usize] = root;
    result
}

/// Takes a value out along a path, and leaves nothing there.
pub(super) fn take(
    v: &mut [Value],
    n: &[u64],
    target: V,
    d: V,
    steps: &[Step],
) -> Result<(), Trap> {
    let mut root = v[target as usize].take();
    let mut taken = Value::Void;
    let result = change(&mut root, steps, n, v, &mut |place| taken = place.take());
    v[target as usize] = root;
    v[d as usize] = taken;
    result
}

fn change(
    root: &mut Value,
    steps: &[Step],
    n: &[u64],
    v: &mut [Value],
    f: &mut dyn FnMut(&mut Value),
) -> Result<(), Trap> {
    let Some((step, rest)) = steps.split_first() else {
        f(root);
        return Ok(());
    };
    match step {
        Step::Field(field) => change(field_mut(root, *field), rest, n, v, f),
        Step::Index(i) => {
            let index = n[*i as usize] as i64;
            let list = root.list_mut();
            let count = list.len();
            if index < 0 || index as usize >= count {
                return Err(Trap::index(index, count));
            }
            let index = index as usize;
            if list.as_bytes().is_some() {
                let mut item = list.get(index).unwrap_or_default();
                change(&mut item, rest, n, v, f)?;
                // What was taken out is written back later.
                if !matches!(item, Value::Void) {
                    list.set(index, item);
                }
                return Ok(());
            }
            match list.get_mut(index) {
                Some(item) => change(item, rest, n, v, f),
                None => Err(Trap::index(index as i64, count)),
            }
        }
        Step::Key(key) => {
            let key = v[*key as usize].clone();
            let map = root.map_mut();
            if let Some(value) = map.get_mut(&key) {
                return change(value, rest, n, v, f);
            }
            let mut value = Value::Void;
            change(&mut value, rest, n, v, f)?;
            map.insert(key, value);
            Ok(())
        }
    }
}
