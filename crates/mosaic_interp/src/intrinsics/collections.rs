//! Functions of lists, maps and sets.

use mosaic_ir::{IntTy, Ty};

use super::Intrinsic::Now;
use super::{Table, text};
use crate::value::room_for;
use crate::{Cx, List, Set, Trap, Value};

pub(super) const TABLE: &Table = &[
    ("list.concat", Now(concat)),
    ("list.count", Now(|_, a| Ok(count(a[0].as_list().len())))),
    ("list.filled", Now(filled)),
    ("list.get", Now(get)),
    ("list.insert", Now(insert)),
    ("list.join", Now(text::join)),
    ("list.push", Now(push)),
    ("list.remove", Now(remove)),
    ("list.slice", Now(slice)),
    ("map.count", Now(|_, a| Ok(count(a[0].as_map().len())))),
    (
        "map.keys",
        Now(|_, a| {
            Ok(a[0]
                .as_map()
                .iter()
                .map(|(key, _)| key.clone())
                .collect::<List>()
                .into())
        }),
    ),
    ("map.remove", Now(|_, a| Ok(remove_key(a)))),
    (
        "map.values",
        Now(|_, a| {
            Ok(a[0]
                .as_map()
                .iter()
                .map(|(_, value)| value.clone())
                .collect::<List>()
                .into())
        }),
    ),
    (
        "set.contains",
        Now(|_, a| Ok(a[0].as_set().contains(&a[1]).into())),
    ),
    ("set.count", Now(|_, a| Ok(count(a[0].as_set().len())))),
    (
        "set.from",
        Now(|_, a| Ok(a[0].as_list().iter().collect::<Set>().into())),
    ),
    ("set.insert", Now(|_, a| Ok(insert_item(a)))),
    ("set.remove", Now(|_, a| Ok(remove_item(a)))),
    (
        "set.to_list",
        Now(|_, a| Ok(a[0].as_set().iter().cloned().collect::<List>().into())),
    ),
];

fn count(count: usize) -> Value {
    Value::Int(count as i64)
}

/// Memory for each item of a list.
fn size(list: &List) -> usize {
    if list.as_values().is_some() {
        size_of::<Value>()
    } else {
        1
    }
}

fn filled(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let count = args[0].as_int().max(0) as usize;
    let is_bytes = matches!(cx.ty(cx.func().ret), Ty::List(item) if matches!(cx.ty(*item), Ty::Int(IntTy::U8)));
    if is_bytes {
        room_for(count, 1)?;
        return Ok(Value::bytes(vec![args[1].as_int() as u8; count]));
    }
    room_for(count, size_of::<Value>())?;
    Ok(Value::list(vec![args[1].take(); count]))
}

fn get(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let at = usize::try_from(args[1].as_int()).ok();
    Ok(at.and_then(|at| args[0].as_list().get(at)).into())
}

fn slice(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let list = args[0].as_list();
    let position = |at: &Value| at.as_int().clamp(0, list.len() as i64) as usize;
    let (start, end) = (position(&args[1]), position(&args[2]));
    Ok(if start < end {
        list.slice(start, end)
    } else {
        List::new()
    }
    .into())
}

fn concat(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (Value::List(mut list), other) = (args[0].take(), args[1].as_list()) else {
        unreachable!("`concat` is a function of lists")
    };
    room_for(list.len() + other.len(), size(&list))?;
    list.append(other);
    Ok(list.into())
}

fn push(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let item = args[1].take();
    let list = args[0].list_mut();
    room_for(list.len() + 1, size(list))?;
    list.push(item);
    Ok(Value::Void)
}

fn insert(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (item, at) = (args[1].take(), args[2].as_int());
    let list = args[0].list_mut();
    let place = usize::try_from(at)
        .ok()
        .filter(|place| *place <= list.len());
    let Some(place) = place else {
        return Err(Trap::index(at, list.len()));
    };
    room_for(list.len() + 1, size(list))?;
    list.insert(place, item);
    Ok(Value::Void)
}

fn remove(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let at = args[1].as_int();
    let list = args[0].list_mut();
    match usize::try_from(at).ok().filter(|place| *place < list.len()) {
        Some(place) => Ok(list.remove(place)),
        None => Err(Trap::index(at, list.len())),
    }
}

fn remove_key(args: &mut [Value]) -> Value {
    let key = args[1].take();
    // `none` as a value isn't the same as no value, so this is `some(none)` then.
    args[0].map_mut().remove(&key).into()
}

fn insert_item(args: &mut [Value]) -> Value {
    let item = args[1].take();
    args[0].set_mut().insert(item).into()
}

fn remove_item(args: &mut [Value]) -> Value {
    let item = args[1].take();
    args[0].set_mut().remove(&item).into()
}
