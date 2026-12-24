//! Collections and places: reading and writing the value at the end of a path.

use std::rc::Rc;

use super::{Exit, Outcome, stop};
use crate::value::Value;

/// The position of a key.
pub fn find_key(entries: &[(Value, Value)], key: &Value) -> Option<usize> {
    entries.iter().position(|(k, _)| k.same_key(key))
}

/// Adds or replaces an entry.
pub fn put(entries: &mut Vec<(Value, Value)>, key: Value, value: Value) {
    match find_key(entries, &key) {
        Some(i) => entries[i].1 = value,
        None => entries.push((key, value)),
    }
}

/// The set made by adding values in order.
pub fn set(values: Vec<Value>) -> Value {
    let mut items: Vec<Value> = Vec::new();
    for value in values {
        if !items.iter().any(|x| x.same_key(&value)) {
            items.push(value);
        }
    }
    Value::Set(Rc::new(items))
}

/// The value at the end of a path.
pub fn read(value: &Value, steps: &[Value]) -> Outcome {
    let Some((step, rest)) = steps.split_first() else {
        return Ok(value.clone());
    };
    match value {
        Value::Struct(_, parts) | Value::Tuple(parts) => read(&parts[step.as_int() as usize], rest),
        Value::List(items) => match usize::try_from(step.as_int())
            .ok()
            .and_then(|i| items.get(i))
        {
            Some(item) => read(item, rest),
            None => stop("list.index"),
        },
        other => panic!("a step into {other:?}"),
    }
}

/// The value with another one at the end of a path.
pub fn write(value: &Value, steps: &[Value], new: Value) -> Outcome {
    let Some((step, rest)) = steps.split_first() else {
        return Ok(new);
    };
    let changed = |parts: &Rc<Vec<Value>>, i: usize| -> Result<Rc<Vec<Value>>, Exit> {
        let mut parts = (**parts).clone();
        parts[i] = write(&parts[i], rest, new.clone())?;
        Ok(Rc::new(parts))
    };
    Ok(match value {
        Value::Struct(def, parts) => Value::Struct(*def, changed(parts, step.as_int() as usize)?),
        Value::Tuple(parts) => Value::Tuple(changed(parts, step.as_int() as usize)?),
        Value::List(items) => match usize::try_from(step.as_int()) {
            Ok(i) if i < items.len() => Value::List(changed(items, i)?),
            _ => return stop("list.index"),
        },
        Value::Map(entries) => {
            assert!(rest.is_empty(), "a step behind an entry of a map");
            let mut entries = (**entries).clone();
            put(&mut entries, step.clone(), new);
            Value::Map(Rc::new(entries))
        }
        other => panic!("a step into {other:?}"),
    })
}
