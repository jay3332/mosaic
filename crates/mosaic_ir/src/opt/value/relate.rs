//! When two values are equal, the same key, or can't be told apart. Chapter 4 of the specification defines these relations.

use std::hash::{DefaultHasher, Hash, Hasher};

use super::{Keyed, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Equal,
    SameKey,
    Identical,
}

/// Parts further inside than this are compared later instead of inside each other, to save the stack.
const DEEP: u32 = 64;

/// What is left to compare.
type Later<'a> = Vec<(&'a Value, &'a Value)>;

impl Value {
    /// `a == b`: NaN isn't equal to itself, `0.0 == -0.0`, and the order of maps and sets doesn't count.
    pub fn equals(&self, other: &Self) -> bool {
        related(self, other, Relation::Equal)
    }

    /// Whether these are the same key of a map or item of a set: when they are equal, or both NaN.
    pub fn same_key(&self, other: &Self) -> bool {
        related(self, other, Relation::SameKey)
    }

    /// Whether these can't be told apart, not even by the sign of a zero.
    pub fn same(&self, other: &Self) -> bool {
        related(self, other, Relation::Identical)
    }

    /// A number that is the same for the same key.
    pub fn key_hash(&self) -> u64 {
        hash(self, DEEP)
    }
}

fn related(a: &Value, b: &Value, how: Relation) -> bool {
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

fn check<'a>(a: &'a Value, b: &'a Value, how: Relation, deep: u32, later: &mut Later<'a>) -> bool {
    use Value as V;
    let Some(deep) = deep.checked_sub(1) else {
        later.push((a, b));
        return true;
    };
    match (a, b) {
        (V::Void, V::Void) | (V::None, V::None) => true,
        (V::Bool(a), V::Bool(b)) => a == b,
        (V::Int(a), V::Int(b)) => a == b,
        (V::Float(a), V::Float(b)) => match how {
            Relation::Equal => a == b,
            Relation::SameKey => a == b || (a.is_nan() && b.is_nan()),
            Relation::Identical => a.to_bits() == b.to_bits(),
        },
        (V::Char(a), V::Char(b)) => a == b,
        (V::Str(a), V::Str(b)) => a == b,
        (V::Color(a), V::Color(b)) => a == b,
        (V::Parts(a), V::Parts(b)) | (V::List(a), V::List(b)) => all(a, b, how, deep, later),
        (V::Variant(a, p), V::Variant(b, q)) => a == b && all(p, q, how, deep, later),
        (V::Func(a, p, s), V::Func(b, q, t)) => {
            how == Relation::Identical && a == b && s == t && all(p, q, how, deep, later)
        }
        (V::File(f, a), V::File(g, b)) => f == g && a == b,
        (V::Some(a), V::Some(b)) => check(a, b, how, deep, later),
        (V::Set(a), V::Set(b)) => {
            a.len() == b.len()
                && pairs(a, b, how).all(|((k, ()), l)| {
                    l.is_some_and(|(l, ())| {
                        how != Relation::Identical || check(k, l, how, deep, later)
                    })
                })
        }
        (V::Map(a), V::Map(b)) => {
            a.len() == b.len()
                && pairs(a, b, how).all(|((k, v), l)| {
                    l.is_some_and(|(l, w)| {
                        (how != Relation::Identical || check(k, l, how, deep, later))
                            && check(v, w, how, deep, later)
                    })
                })
        }
        _ => false,
    }
}

fn all<'a>(
    a: &'a [Value],
    b: &'a [Value],
    how: Relation,
    deep: u32,
    later: &mut Later<'a>,
) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| check(a, b, how, deep, later))
}

/// Each entry of `a` with the one in `b` that it has to be compared with: the one in the same position where order counts, or else the one
/// with the same key.
fn pairs<'a, V>(
    a: &'a Keyed<V>,
    b: &'a Keyed<V>,
    how: Relation,
) -> impl Iterator<Item = (&'a (Value, V), Option<&'a (Value, V)>)> {
    a.iter().enumerate().map(move |(at, entry)| {
        let at = match how {
            Relation::Identical => Some(at),
            Relation::Equal | Relation::SameKey => b.find(&entry.0),
        };
        (entry, at.and_then(|at| b.iter().as_slice().get(at)))
    })
}

fn hash(value: &Value, deep: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    std::mem::discriminant(value).hash(&mut hasher);
    let Some(deep) = deep.checked_sub(1) else {
        return 0;
    };
    let all = |values: &[Value], hasher: &mut DefaultHasher| {
        values.len().hash(hasher);
        values.iter().for_each(|v| hash(v, deep).hash(hasher));
    };
    match value {
        Value::Void | Value::None => {}
        Value::Bool(b) => b.hash(&mut hasher),
        Value::Int(i) => i.hash(&mut hasher),
        Value::Float(f) if f.is_nan() => f64::NAN.to_bits().hash(&mut hasher),
        // Both zeros are the same key.
        Value::Float(f) => (f + 0.0).to_bits().hash(&mut hasher),
        Value::Char(c) => c.hash(&mut hasher),
        Value::Str(s) => s.hash(&mut hasher),
        Value::Color(c) => c.hash(&mut hasher),
        Value::Some(v) => hash(v, deep).hash(&mut hasher),
        Value::Parts(parts) | Value::List(parts) => all(parts, &mut hasher),
        Value::Variant(case, parts) => {
            all(parts, &mut hasher);
            case.hash(&mut hasher);
        }
        // Their order doesn't count.
        Value::Set(items) => (items.iter())
            .fold(0u64, |sum, (k, ())| sum.wrapping_add(hash(k, deep)))
            .hash(&mut hasher),
        Value::Map(entries) => (entries.iter())
            .fold(0u64, |sum, (k, v)| {
                sum.wrapping_add(hash(k, deep) ^ hash(v, deep).rotate_left(17))
            })
            .hash(&mut hasher),
        // No key holds one.
        Value::Func(id, ..) => id.0.hash(&mut hasher),
        Value::File(_, path) => path.hash(&mut hasher),
        // Nothing asks for the key of one.
        Value::Skipped => {}
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(Value, Value)]) -> Value {
        let entries: Keyed<Value> = entries.iter().cloned().collect();
        Value::Map(std::sync::Arc::new(entries))
    }

    #[test]
    fn relations_differ_in_zeros_nan_and_order() {
        let float = Value::Float;
        // Whether they are equal, the same key, and identical.
        let check = |a: Value, b: Value, expected: [bool; 3]| {
            let found = [a.equals(&b), a.same_key(&b), a.same(&b)];
            assert_eq!(found, expected, "{a:?} and {b:?}");
            assert!(!found[1] || a.key_hash() == b.key_hash(), "{a:?} and {b:?}");
        };
        check(float(0.0), float(-0.0), [true, true, false]);
        check(float(f64::NAN), float(f64::NAN), [false, true, true]);
        check(float(1.0), float(2.0), [false; 3]);
        let list = |f| Value::list(vec![float(1.0), float(f)]);
        check(list(0.0), list(-0.0), [true, true, false]);
        check(list(f64::NAN), list(f64::NAN), [false, true, true]);
        let set = |items: [i128; 3]| Value::set(items.map(Value::Int));
        check(set([1, 2, 3]), set([3, 1, 2]), [true, true, false]);
        check(set([1, 2, 2]), set([1, 2, 1]), [true; 3]);
        check(set([1, 2, 3]), set([1, 2, 4]), [false; 3]);
        // A key that is NaN is found again, but a value that is NaN isn't equal to itself.
        let nan = || float(f64::NAN);
        check(
            map(&[(nan(), Value::Void)]),
            map(&[(nan(), Value::Void)]),
            [true; 3],
        );
        check(
            map(&[(Value::Void, nan())]),
            map(&[(Value::Void, nan())]),
            [false, true, true],
        );
        let (a, b) = ((Value::Int(1), float(1.0)), (Value::Int(2), float(2.0)));
        check(
            map(&[a.clone(), b.clone()]),
            map(&[b, a]),
            [true, true, false],
        );
    }

    #[test]
    fn many_keys_are_found_in_their_order() {
        let key = |i: i128| Value::list(vec![Value::Int(i), Value::text(i.to_string())]);
        let mut map: Keyed<i128> = Keyed::default();
        for i in 0..200 {
            assert_eq!(map.insert(key(i), i), i as usize);
        }
        // One that is there stays in its place.
        assert_eq!(map.insert(key(7), 70), 7);
        for i in (0..200).filter(|i| i % 3 != 0) {
            let at = map.find(&key(i)).unwrap();
            assert_eq!(map.remove(at), if i == 7 { 70 } else { i });
        }
        let left: Vec<i128> = map.iter().map(|(_, i)| *i).collect();
        assert_eq!(left, (0..200).step_by(3).collect::<Vec<_>>());
        for i in 0..200 {
            assert_eq!(map.find(&key(i)).is_some(), i % 3 == 0, "{i}");
        }
        while map.len() > 0 {
            map.remove(0);
        }
        assert_eq!(map.find(&key(0)), None);
    }

    /// Neither comparing nor letting go of it takes more stack than there is.
    #[test]
    fn values_can_be_very_deep() {
        let deep = |last: i128| {
            let mut value = Value::Int(last);
            for i in 0..300_000 {
                value = match i % 4 {
                    0 => Value::Parts(vec![Value::Int(i), value].into()),
                    1 => Value::option(Some(value)),
                    2 => map(&[(Value::Int(1), value)]),
                    _ => Value::Variant(2, vec![value].into()),
                };
            }
            value
        };
        let (a, b, c) = (deep(1), deep(1), deep(2));
        assert!(a.equals(&b) && a.same(&b) && !a.equals(&c) && !a.same_key(&c));
        assert_eq!(a.key_hash(), b.key_hash());
        assert_eq!(a.size(usize::MAX), None);
    }
}
