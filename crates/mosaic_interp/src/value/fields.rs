//! The parts of structs, tuples and payloads, and captured values.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use super::Value;

/// A fixed number of values, shared until changed.
#[derive(Clone, Default)]
pub struct Fields(Option<Rc<Parts>>);

/// Most have few parts, which are kept with the count of owners.
#[derive(Clone)]
enum Parts {
    Few(u8, [Value; FEW]),
    Many(Box<[Value]>),
}

const FEW: usize = 4;

impl Parts {
    fn as_slice(&self) -> &[Value] {
        match self {
            Self::Few(count, parts) => &parts[..usize::from(*count)],
            Self::Many(parts) => parts,
        }
    }

    fn as_mut_slice(&mut self) -> &mut [Value] {
        match self {
            Self::Few(count, parts) => &mut parts[..usize::from(*count)],
            Self::Many(parts) => parts,
        }
    }
}

impl Fields {
    /// Moves values out of `parts`.
    pub fn take(parts: &mut [Value]) -> Self {
        let parts = match parts {
            [] => return Self(None),
            [a] => Parts::Few(1, [a.take(), Value::Void, Value::Void, Value::Void]),
            [a, b] => Parts::Few(2, [a.take(), b.take(), Value::Void, Value::Void]),
            [a, b, c] => Parts::Few(3, [a.take(), b.take(), c.take(), Value::Void]),
            [a, b, c, d] => Parts::Few(4, [a.take(), b.take(), c.take(), d.take()]),
            many => Parts::Many(many.iter_mut().map(Value::take).collect()),
        };
        Self(Some(Rc::new(parts)))
    }

    /// The parts.
    #[inline]
    pub fn as_slice(&self) -> &[Value] {
        match &self.0 {
            Some(parts) => parts.as_slice(),
            None => &[],
        }
    }

    /// One of the parts. There is something for each position up to 4, but [`Value::Void`] after the last part.
    #[inline]
    pub(crate) fn part(&self, at: usize) -> Option<&Value> {
        match self.0.as_deref()? {
            Parts::Few(_, parts) => parts.get(at),
            Parts::Many(parts) => parts.get(at),
        }
    }

    /// The same for changing it. The parts are copied first if they are shared.
    #[inline]
    pub(crate) fn part_mut(&mut self, at: usize) -> Option<&mut Value> {
        match super::own(self.0.as_mut()?) {
            Parts::Few(_, parts) => parts.get_mut(at),
            Parts::Many(parts) => parts.get_mut(at),
        }
    }

    /// The same as [`Self::part`] for all of them at once.
    #[inline]
    pub(crate) fn places(&self) -> &[Value] {
        match self.0.as_deref() {
            Some(Parts::Few(_, parts)) => parts,
            Some(Parts::Many(parts)) => parts,
            None => &[],
        }
    }

    /// The same for changing them. The parts are copied first if they are shared.
    #[inline]
    pub(crate) fn places_mut(&mut self) -> &mut [Value] {
        match self.0.as_mut().map(super::own) {
            Some(Parts::Few(_, parts)) => parts,
            Some(Parts::Many(parts)) => parts,
            None => &mut [],
        }
    }

    /// The parts, for changing them. Copies them first if they are shared.
    #[inline]
    pub fn make_mut(&mut self) -> &mut [Value] {
        match &mut self.0 {
            Some(parts) => super::own(parts).as_mut_slice(),
            None => &mut [],
        }
    }

    /// See [`Value::shared`].
    pub(crate) fn shared(&self) -> Option<(usize, usize)> {
        let parts = self.0.as_ref()?;
        Some((Rc::as_ptr(parts).addr(), Rc::strong_count(parts)))
    }

    /// True when both are the same in memory.
    pub fn same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Deref for Fields {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        self.as_slice()
    }
}

impl<const N: usize> From<[Value; N]> for Fields {
    fn from(mut parts: [Value; N]) -> Self {
        Self::take(&mut parts)
    }
}

impl From<Vec<Value>> for Fields {
    fn from(mut parts: Vec<Value>) -> Self {
        if parts.len() <= FEW {
            Self::take(&mut parts)
        } else {
            Self(Some(Rc::new(Parts::Many(parts.into_boxed_slice()))))
        }
    }
}

thread_local! {
    /// How many `Parts` are being dropped inside each other.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Values that wait until fewer are.
    static WAITING: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

/// Values can be nested without limit, but only through structs, payloads and captures. So this is the one place that keeps
/// a long chain, such as a linked list, from using up the stack when it is dropped.
impl Drop for Parts {
    fn drop(&mut self) {
        let parts = self.as_mut_slice();
        if !parts.iter().any(can_nest) {
            return;
        }
        let depth = DEPTH.get();
        if depth >= 100 {
            WAITING.with_borrow_mut(|waiting| waiting.extend(parts.iter_mut().map(Value::take)));
            return;
        }
        DEPTH.set(depth + 1);
        for part in parts {
            drop(part.take());
        }
        if depth == 0 {
            while let Some(value) = WAITING.with_borrow_mut(Vec::pop) {
                drop(value);
            }
        }
        DEPTH.set(depth);
    }
}

fn can_nest(value: &Value) -> bool {
    matches!(
        value,
        Value::Struct(_)
            | Value::Enum(_, Fields(Some(_)))
            | Value::List(_)
            | Value::Map(_)
            | Value::Set(_)
            | Value::Some(_)
            | Value::Func(_)
            | Value::View(_)
            | Value::Task(_)
            | Value::Service(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_when_shared() {
        for count in 0..7 {
            let parts: Vec<Value> = (0..count).map(Value::Int).collect();
            let mut a = Fields::from(parts.clone());
            assert_eq!(a.len(), parts.len());
            let b = a.clone();
            assert!(a.same(&b));
            if count > 0 {
                a.make_mut()[0] = Value::Int(9);
                assert!(!a.same(&b));
                let before = a.as_slice().as_ptr();
                a.make_mut()[0] = Value::Int(8);
                assert_eq!(a.as_slice().as_ptr(), before);
            }
            assert_eq!(b.as_slice(), &parts[..]);
        }
    }

    #[test]
    fn long_chains() {
        let mut list = Value::None;
        for n in 0..1_000_000 {
            list = Value::structure([Value::Int(n), list]);
        }
        let copy = list.clone();
        assert!(super::super::equal(&list, &copy));
        let mut other = Value::None;
        for n in 0..1_000_000 {
            other = Value::structure([Value::Int(n), other]);
        }
        assert!(super::super::equal(&list, &other));
        assert_eq!(super::super::hash(&list), super::super::hash(&other));
        drop((list, copy, other));
        assert_eq!(DEPTH.get(), 0);
        assert!(WAITING.with_borrow(Vec::is_empty));
    }
}
