//! When two values are equal, identical, the same key, or ordered. Chapter 4 of the specification defines these relations.

use std::cmp::Ordering;

use super::{Fields, Image, List, Value};

/// `a == b`: NaN isn't equal to itself, `0.0 == -0.0`, and the order of maps and sets doesn't count.
pub fn equal(a: &Value, b: &Value) -> bool {
    related(a, b, Relation::Equal, false)
}

/// The same for values of a type in which everything equals itself. Then nobody has to look at what both share.
pub(crate) fn equal_or_shared(a: &Value, b: &Value) -> bool {
    related(a, b, Relation::Equal, true)
}

/// Whether going from `a` to `b` is no change: NaN is itself, `0.0` isn't `-0.0`, and the order of maps and sets counts.
/// Functions and views, and what contains them, are never identical to anything.
pub fn identical(a: &Value, b: &Value) -> bool {
    related(a, b, Relation::Identical, false)
}

/// The same with what is known about their type: whether there can be functions or views in them. Without those, nobody has to look at what
/// both share.
pub(crate) fn identical_in(is_opaque: bool, a: &Value, b: &Value) -> bool {
    related(a, b, Relation::Identical, !is_opaque)
}

/// Whether one look is enough to see that two values are identical. A `false` says nothing. For types without functions and views.
pub(crate) fn identical_at_a_look(a: &Value, b: &Value) -> bool {
    looks_identical(a, b, 2)
}

/// Structs that were made anew with the same parts are common, so their parts are looked at too, as long as they are few.
fn looks_identical(a: &Value, b: &Value, depth: u32) -> bool {
    use Value as V;
    let parts = |a: &Fields, b: &Fields| {
        let few = |parts: &Fields| depth > 0 && parts.len() <= 16;
        a.same(b)
            || few(a)
                && a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(a, b)| looks_identical(a, b, depth - 1))
    };
    match (a, b) {
        (V::Struct(a), V::Struct(b)) => parts(a, b),
        (V::Enum(c, a), V::Enum(d, b)) => c == d && parts(a, b),
        (V::Some(a), V::Some(b)) => depth > 0 && looks_identical(a, b, depth - 1),
        (V::List(a), V::List(b)) => a.same(b),
        (V::Map(a), V::Map(b)) => a.same(b),
        (V::Set(a), V::Set(b)) => a.same(b),
        (V::Str(a), V::Str(b)) => a.same(b) || a.as_str().len() <= 64 && a == b,
        (
            V::Void
            | V::None
            | V::Bool(_)
            | V::Int(_)
            | V::UInt64(_)
            | V::Float(_)
            | V::Char(_)
            | V::Color(_),
            _,
        ) => identical(a, b),
        _ => false,
    }
}

/// Whether two keys of a map or items of a set are the same: when they are equal, or both NaN.
pub fn same_key(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        _ => related(a, b, Relation::SameKey, true),
    }
}

/// Whether two values are identical, or would be if functions and views were always identical to each other.
pub fn unchanged(a: &Value, b: &Value) -> bool {
    related(a, b, Relation::Unchanged, true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Equal,
    Identical,
    SameKey,
    Unchanged,
}

/// How values are compared.
#[derive(Clone, Copy)]
struct How {
    relation: Relation,
    by_memory: bool,
}

/// Parts further inside than this are compared later instead of inside each other, to save the stack.
const DEEP: u32 = 64;

type Later<'a> = Vec<(&'a Value, &'a Value)>;

/// With `by_memory`, what shares its memory needs no look. That is wrong for relations in which something in it isn't related to itself.
fn related(a: &Value, b: &Value, relation: Relation, by_memory: bool) -> bool {
    let how = How {
        relation,
        by_memory,
    };
    let mut later = Vec::new();
    if !check(a, b, how, DEEP, &mut later) {
        return false;
    }
    while let Some((a, b)) = later.pop() {
        if !check(a, b, how, DEEP, &mut later) {
            return false;
        }
    }
    true
}

fn check<'a>(a: &'a Value, b: &'a Value, how: How, depth: u32, later: &mut Later<'a>) -> bool {
    use Value as V;
    if depth == 0 {
        later.push((a, b));
        return true;
    }
    let shortcut = how.by_memory;
    match (a, b) {
        (V::Void, V::Void) | (V::None, V::None) => true,
        (V::Bool(a), V::Bool(b)) => a == b,
        (V::Int(a), V::Int(b)) => a == b,
        (V::UInt64(a), V::UInt64(b)) => a == b,
        (V::Float(a), V::Float(b)) => match how.relation {
            Relation::Equal => a == b,
            Relation::Identical | Relation::Unchanged => {
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
            }
            Relation::SameKey => a == b || (a.is_nan() && b.is_nan()),
        },
        (V::Char(a), V::Char(b)) => a == b,
        (V::Color(a), V::Color(b)) => a == b,
        (V::Str(a), V::Str(b)) => a == b,
        (V::Some(a), V::Some(b)) => check(a, b, how, depth - 1, later),
        (V::Struct(a), V::Struct(b)) => (shortcut && a.same(b)) || parts(a, b, how, depth, later),
        (V::Enum(c, a), V::Enum(d, b)) => {
            c == d && ((shortcut && a.same(b)) || parts(a, b, how, depth, later))
        }
        (V::Map(a), V::Map(b)) if shortcut && a.same(b) => true,
        (V::Set(a), V::Set(b)) if shortcut && a.same(b) => true,
        (V::List(a), V::List(b)) => (shortcut && a.same(b)) || lists(a, b, how, depth, later),
        (V::Map(a), V::Map(b)) => {
            a.len() == b.len()
                && if matches!(how.relation, Relation::Identical | Relation::Unchanged) {
                    a.iter().zip(b.iter()).all(|((k, v), (l, w))| {
                        check(k, l, how, depth - 1, later) && check(v, w, how, depth - 1, later)
                    })
                } else {
                    a.iter().all(|(k, v)| match b.get(k) {
                        Some(w) => check(v, w, how, depth - 1, later),
                        None => false,
                    })
                }
        }
        (V::Set(a), V::Set(b)) => {
            a.len() == b.len()
                && if matches!(how.relation, Relation::Identical | Relation::Unchanged) {
                    a.iter()
                        .zip(b.iter())
                        .all(|(k, l)| check(k, l, how, depth - 1, later))
                } else {
                    a.iter().all(|k| b.contains(k))
                }
        }
        (V::Image(a), V::Image(b)) => same_image(a, b),
        (V::Theme(a), V::Theme(b)) => a == b,
        (V::Task(a), V::Task(b)) => std::rc::Rc::ptr_eq(a, b),
        (V::Service(a), V::Service(b)) => std::rc::Rc::ptr_eq(a, b),
        (V::Handle(a), V::Handle(b)) => std::rc::Rc::ptr_eq(a, b) || a == b,
        (V::Func(_), V::Func(_)) | (V::View(_), V::View(_)) => how.relation == Relation::Unchanged,
        _ => false,
    }
}

fn parts<'a>(a: &'a Fields, b: &'a Fields, how: How, depth: u32, later: &mut Later<'a>) -> bool {
    let (a, b) = (a.as_slice(), b.as_slice());
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| check(a, b, how, depth - 1, later))
}

fn lists<'a>(a: &'a List, b: &'a List, how: How, depth: u32, later: &mut Later<'a>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    match (a.as_values(), b.as_values()) {
        (Some(a), Some(b)) => a
            .iter()
            .zip(b)
            .all(|(a, b)| check(a, b, how, depth - 1, later)),
        // One of them holds bytes, so both do.
        _ => a.to_bytes() == b.to_bytes(),
    }
}

pub(crate) fn same_image(a: &Image, b: &Image) -> bool {
    match (a, b) {
        (Image::Url(a), Image::Url(b)) | (Image::Asset(a), Image::Asset(b)) => a == b,
        (Image::Bytes(a), Image::Bytes(b)) => a.same(b) || a.to_bytes() == b.to_bytes(),
        (Image::Pixels(width, a), Image::Pixels(other, b)) => {
            width == other && (a.same(b) || a.to_bytes() == b.to_bytes())
        }
        (Image::Values(width, a), Image::Values(other, b)) => {
            width == other && (a.same(b) || a.len() == b.len() && float_bits(a).eq(float_bits(b)))
        }
        (Image::Live(a), Image::Live(b)) => a == b,
        _ => false,
    }
}

/// The bits of `float32` in a list. NaN is the same as itself here, or a picture with one would be a new one each time.
pub(crate) fn float_bits(list: &List) -> impl Iterator<Item = u32> {
    list.iter().map(|value| (value.as_float() as f32).to_bits())
}

/// `a < b` and the like, on the types that have an order without a trait. Nothing if one of them is NaN.
///
/// # Panics
/// When the values have different types or no order.
pub fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    use Value as V;
    match (a, b) {
        (V::Int(a), V::Int(b)) => Some(a.cmp(b)),
        (V::UInt64(a), V::UInt64(b)) => Some(a.cmp(b)),
        (V::Float(a), V::Float(b)) => a.partial_cmp(b),
        (V::Char(a), V::Char(b)) => Some(a.cmp(b)),
        (V::Bool(a), V::Bool(b)) => Some(a.cmp(b)),
        // The order of UTF-8 bytes is that of characters.
        (V::Str(a), V::Str(b)) => Some(a.as_str().cmp(b.as_str())),
        (V::Struct(a), V::Struct(b)) => {
            for (a, b) in a.iter().zip(b.iter()) {
                match compare(a, b) {
                    Some(Ordering::Equal) => {}
                    decided => return decided,
                }
            }
            Some(Ordering::Equal)
        }
        _ => panic!("{} and {} have no order", a.kind(), b.kind()),
    }
}

/// A number that is the same for keys that are the same. Never shown to programs.
pub fn hash(value: &Value) -> u32 {
    let mixed = hash_deep(value, DEEP);
    // The low bits choose the place in a map.
    (mixed ^ (mixed >> 32)) as u32
}

const fn mix(state: u64, more: u64) -> u64 {
    let product = (state.rotate_left(23) ^ more) as u128 * 0x9e37_79b9_7f4a_7c15;
    (product as u64) ^ (product >> 64) as u64
}

fn hash_text(text: &str) -> u64 {
    let mut state = 0x51_7cc1 ^ text.len() as u64;
    let (words, rest) = text.as_bytes().as_chunks::<8>();
    for word in words {
        state = mix(state, u64::from_le_bytes(*word));
    }
    let mut word = [0; 8];
    word[..rest.len()].copy_from_slice(rest);
    mix(state, u64::from_le_bytes(word))
}

fn hash_deep(value: &Value, depth: u32) -> u64 {
    use Value as V;
    if depth == 0 {
        // What is further inside doesn't have to count.
        return 1;
    }
    let all = |start: u64, parts: &[Value]| {
        parts
            .iter()
            .fold(start, |state, part| mix(state, hash_deep(part, depth - 1)))
    };
    match value {
        V::Void => 2,
        V::None => 3,
        V::Bool(v) => mix(4, u64::from(*v)),
        V::Int(v) => mix(5, *v as u64),
        V::UInt64(v) => mix(5, *v),
        V::Float(v) if v.is_nan() => 6,
        // Both zeros are the same key.
        V::Float(v) => mix(7, (*v + 0.0).to_bits()),
        V::Char(v) => mix(8, u64::from(u32::from(*v))),
        V::Color(v) => mix(9, u64::from(*v)),
        V::Str(v) => hash_text(v),
        V::Some(v) => mix(10, hash_deep(v, depth - 1)),
        V::Struct(parts) => all(11, parts),
        V::Enum(case, payload) => all(mix(12, u64::from(*case)), payload),
        V::List(list) => match list.as_values() {
            Some(items) => all(13, items),
            None => list
                .iter()
                .fold(13, |state, v| mix(state, hash_deep(&v, depth - 1))),
        },
        // In any order.
        V::Map(map) => map.iter().fold(14u64, |sum, (k, v)| {
            sum.wrapping_add(mix(hash_deep(k, depth - 1), hash_deep(v, depth - 1)))
        }),
        V::Set(set) => set
            .iter()
            .fold(15u64, |sum, k| sum.wrapping_add(hash_deep(k, depth - 1))),
        V::Image(image) => match &**image {
            Image::Url(text) | Image::Asset(text) => hash_text(text),
            Image::Bytes(bytes) => mix(16, bytes.len() as u64),
            Image::Pixels(width, colors) => mix(mix(19, *width as u64), colors.len() as u64),
            Image::Values(width, values) => mix(mix(20, *width as u64), values.len() as u64),
            Image::Live(line) => mix(21, *line as u64),
        },
        V::Theme(theme) => mix(17, u64::from(theme.id.0)),
        // Can't be keys.
        V::Func(_) | V::View(_) | V::Task(_) | V::Service(_) | V::Handle(_) => 18,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Map, Set};
    use super::*;

    fn f(v: f64) -> Value {
        Value::Float(v)
    }

    #[test]
    fn three_relations() {
        let nan = f(f64::NAN);
        assert!(!equal(&nan, &nan) && identical(&nan, &nan) && same_key(&nan, &nan));
        assert!(
            equal(&f(0.0), &f(-0.0))
                && !identical(&f(0.0), &f(-0.0))
                && same_key(&f(0.0), &f(-0.0))
        );
        // Also when they share memory.
        let shared = Value::structure([nan.clone(), Value::Int(1)]);
        let copy = shared.clone();
        assert!(!equal(&shared, &copy) && identical(&shared, &copy) && same_key(&shared, &copy));
        let list = Value::list(vec![nan]);
        assert!(!equal(&list, &list.clone()));
    }

    #[test]
    fn sharing_memory() {
        // Without a function and NaN, both ways say the same, also where only a part is shared.
        let list = Value::list((0..100).map(Value::Int).collect());
        let with = |n: i64, list: &Value| Value::structure([Value::Int(n), list.clone()]);
        let same = with(1, &list);
        let made_anew = Value::list((0..100).map(Value::Int).collect());
        for (a, b, is_equal) in [
            (&same, &same.clone(), true),
            (&same, &with(1, &list), true),
            (&same, &with(1, &made_anew), true),
            (&same, &with(2, &list), false),
        ] {
            assert_eq!(equal(a, b), is_equal);
            assert_eq!(equal_or_shared(a, b), is_equal);
            assert_eq!(identical_in(false, a, b), is_equal);
        }
        assert!(identical_at_a_look(&same, &same.clone()));
        assert!(identical_at_a_look(&same, &with(1, &list)));
        // It could be found out, but not at a look.
        assert!(!identical_at_a_look(&same, &with(1, &made_anew)));
        assert!(!identical_at_a_look(&same, &with(2, &list)));
        // Whoever knows that there is a function in it says so.
        let func = Value::structure([Value::View(std::rc::Rc::new(crate::value::View::Text(
            "text".into(),
        )))]);
        assert!(!identical_in(true, &func, &func.clone()));
        assert!(unchanged(&func, &func.clone()));
        let zeros = [f(0.0), f(-0.0)].map(|zero| Value::structure([zero]));
        assert!(!identical_at_a_look(&zeros[0], &zeros[1]));
    }

    #[test]
    fn order_of_maps_and_sets() {
        let map = |keys: &[i64]| {
            Value::Map(
                keys.iter()
                    .map(|k| (Value::Int(*k), Value::Int(k * 2)))
                    .collect::<Map>(),
            )
        };
        assert!(equal(&map(&[1, 2]), &map(&[2, 1])) && !identical(&map(&[1, 2]), &map(&[2, 1])));
        assert!(identical(&map(&[1, 2]), &map(&[1, 2])) && !equal(&map(&[1, 2]), &map(&[1, 3])));
        assert_eq!(hash(&map(&[1, 2])), hash(&map(&[2, 1])));
        let set = |items: &[i64]| Value::Set(items.iter().map(|k| Value::Int(*k)).collect::<Set>());
        assert!(equal(&set(&[1, 2]), &set(&[2, 1])) && !identical(&set(&[1, 2]), &set(&[2, 1])));
        assert_eq!(hash(&set(&[1, 2])), hash(&set(&[2, 1])));
    }

    #[test]
    fn bytes_and_values_are_alike() {
        let a = Value::bytes(vec![1, 2]);
        let b = Value::list(vec![Value::Int(1), Value::Int(2)]);
        assert!(equal(&a, &b) && identical(&b, &a) && hash(&a) == hash(&b));
        assert!(!equal(&a, &Value::bytes(vec![1])));
        assert!(equal(&Value::bytes(vec![]), &Value::list(vec![])));
        assert_eq!(hash(&Value::bytes(vec![])), hash(&Value::list(vec![])));
    }

    #[test]
    fn ordering() {
        assert_eq!(compare(&f(f64::NAN), &f(1.0)), None);
        assert_eq!(
            compare(&Value::str("a"), &Value::str("ab")),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare(&Value::str("\u{ff61}"), &Value::str("\u{1f600}")),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare(&Value::UInt64(u64::MAX), &Value::UInt64(1)),
            Some(Ordering::Greater)
        );
        let pair = |a, b| Value::structure([Value::Int(a), Value::Int(b)]);
        assert_eq!(compare(&pair(1, 5), &pair(1, 7)), Some(Ordering::Less));
    }
}
