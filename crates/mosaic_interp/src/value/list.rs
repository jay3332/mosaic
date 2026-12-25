//! Lists.

use std::borrow::Cow;
use std::rc::Rc;

use super::Value;
use crate::{Code, Trap};

/// More items than this are the stop `list.too_long`.
pub const MOST_ITEMS: usize = i32::MAX as usize;

/// A single collection or text can't use more memory than this.
pub const MOST_BYTES: usize = 1 << 31;

/// Stops the program if a collection can't have `count` items that take `size` bytes each.
pub fn room_for(count: usize, size: usize) -> Result<(), Trap> {
    if count > MOST_ITEMS {
        return Err(Trap::new(
            Code::ListTooLong,
            "a collection or text can't have more than 2147483647 items",
        ));
    }
    if count.saturating_mul(size) > MOST_BYTES {
        return Err(Trap::new(
            Code::OutOfMemory,
            format!("a collection or text with {count} items doesn't fit in memory"),
        ));
    }
    Ok(())
}

/// A list, shared until changed. An empty one uses no memory.
///
/// Lists of bytes are kept as bytes. That can't be seen from outside, except by asking for [`as_bytes`](Self::as_bytes).
#[derive(Clone, Default)]
pub struct List(Option<Rc<Items>>);

#[derive(Clone)]
enum Items {
    Values(Vec<Value>),
    Bytes(Vec<u8>),
}

impl List {
    /// See [`Value::shared`]. All items are of one type, so the first one shows whether they can only be data.
    pub(crate) fn shared(&self) -> Option<(usize, usize)> {
        let items = self.0.as_ref()?;
        let first = self.as_values()?.first()?;
        let is_data = matches!(
            first,
            Value::Bool(_)
                | Value::Int(_)
                | Value::UInt64(_)
                | Value::Float(_)
                | Value::Char(_)
                | Value::Color(_)
                | Value::Str(_)
        );
        (!is_data).then(|| (Rc::as_ptr(items).addr(), Rc::strong_count(items)))
    }

    /// An empty list.
    pub const fn new() -> Self {
        Self(None)
    }

    /// An empty list whose items will be kept as bytes.
    pub fn new_bytes() -> Self {
        Self(Some(Rc::new(Items::Bytes(Vec::new()))))
    }

    /// Number of items.
    #[inline]
    pub fn len(&self) -> usize {
        match self.0.as_deref() {
            None => 0,
            Some(Items::Values(items)) => items.len(),
            Some(Items::Bytes(items)) => items.len(),
        }
    }

    /// Without items.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// An item.
    #[inline]
    pub fn get(&self, index: usize) -> Option<Value> {
        match self.0.as_deref()? {
            Items::Values(items) => items.get(index).cloned(),
            Items::Bytes(items) => items.get(index).map(|&b| Value::from(b)),
        }
    }

    /// An item where it is, unless items are kept as bytes.
    #[inline]
    pub(crate) fn item(&self, index: usize) -> Option<&Value> {
        match self.0.as_deref()? {
            Items::Values(items) => items.get(index),
            Items::Bytes(_) => None,
        }
    }

    /// The same for changing it, which makes the list one of its own. Without such an item, it says how many there are.
    #[inline]
    pub(crate) fn item_mut(&mut self, index: usize) -> Result<&mut Value, usize> {
        let Some(items) = &mut self.0 else {
            return Err(0);
        };
        match super::own(items) {
            Items::Values(items) => {
                let count = items.len();
                items.get_mut(index).ok_or(count)
            }
            Items::Bytes(items) => Err(items.len()),
        }
    }

    /// The items, unless they are kept as bytes.
    #[inline]
    pub fn as_values(&self) -> Option<&[Value]> {
        match self.0.as_deref() {
            None => Some(&[]),
            Some(Items::Values(items)) => Some(items),
            Some(Items::Bytes(_)) => None,
        }
    }

    /// The items, if they are kept as bytes.
    #[inline]
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self.0.as_deref() {
            Some(Items::Bytes(items)) => Some(items),
            None => Some(&[]),
            Some(Items::Values(_)) => None,
        }
    }

    /// The items of a list of `uint8`.
    pub fn to_bytes(&self) -> Cow<'_, [u8]> {
        match self.0.as_deref() {
            None => Cow::Borrowed(&[]),
            Some(Items::Bytes(items)) => Cow::Borrowed(items),
            Some(Items::Values(items)) => {
                Cow::Owned(items.iter().map(|item| item.as_int() as u8).collect())
            }
        }
    }

    /// Every item.
    pub fn iter(&self) -> ListIter<'_> {
        ListIter {
            list: self,
            next: 0,
            end: self.len(),
        }
    }

    /// True when both are the same in memory.
    pub fn same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    /// The items for changing them, copied first if they are shared.
    #[inline]
    fn items(&mut self) -> &mut Items {
        super::own(
            self.0
                .get_or_insert_with(|| Rc::new(Items::Values(Vec::new()))),
        )
    }

    /// An item for changing it. Nothing without such an item, or if items are kept as bytes; use [`set`](Self::set) then.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Value> {
        match self.items() {
            Items::Values(items) => items.get_mut(index),
            Items::Bytes(_) => None,
        }
    }

    /// Replaces an item.
    ///
    /// # Panics
    /// Without such an item.
    #[inline]
    pub fn set(&mut self, index: usize, value: Value) {
        match self.items() {
            Items::Values(items) => items[index] = value,
            Items::Bytes(items) => items[index] = value.as_int() as u8,
        }
    }

    /// Adds an item at the end.
    #[inline]
    pub fn push(&mut self, value: Value) {
        match self.items() {
            Items::Values(items) => items.push(value),
            Items::Bytes(items) => items.push(value.as_int() as u8),
        }
    }

    /// Puts an item at a position.
    ///
    /// # Panics
    /// When `index` is greater than the number of items.
    pub fn insert(&mut self, index: usize, value: Value) {
        match self.items() {
            Items::Values(items) => items.insert(index, value),
            Items::Bytes(items) => items.insert(index, value.as_int() as u8),
        }
    }

    /// Takes an item out.
    ///
    /// # Panics
    /// Without such an item.
    pub fn remove(&mut self, index: usize) -> Value {
        match self.items() {
            Items::Values(items) => items.remove(index),
            Items::Bytes(items) => items.remove(index).into(),
        }
    }

    /// The items from `start` up to but not including `end`.
    ///
    /// # Panics
    /// When these aren't positions in the list.
    #[must_use]
    pub fn slice(&self, start: usize, end: usize) -> Self {
        if start == 0 && end == self.len() {
            return self.clone();
        }
        match self.0.as_deref() {
            None => Self::new(),
            Some(Items::Values(items)) => Self::from(items[start..end].to_vec()),
            Some(Items::Bytes(items)) => Self::from(items[start..end].to_vec()),
        }
    }

    /// Adds the items of another list at the end.
    pub fn append(&mut self, other: &Self) {
        if other.is_empty() {
            return;
        }
        if self.0.is_none() {
            *self = other.clone();
            return;
        }
        match (self.items(), other.as_bytes()) {
            (Items::Bytes(items), Some(more)) => items.extend_from_slice(more),
            (Items::Bytes(items), None) => items.extend_from_slice(&other.to_bytes()),
            (Items::Values(items), _) => match other.as_values() {
                Some(more) => items.extend_from_slice(more),
                None => items.extend(other.iter()),
            },
        }
    }
}

impl From<Vec<Value>> for List {
    fn from(items: Vec<Value>) -> Self {
        if items.is_empty() {
            return Self::new();
        }
        Self(Some(Rc::new(Items::Values(items))))
    }
}

/// A list of `uint8`.
impl From<Vec<u8>> for List {
    fn from(items: Vec<u8>) -> Self {
        Self(Some(Rc::new(Items::Bytes(items))))
    }
}

impl FromIterator<Value> for List {
    fn from_iter<I: IntoIterator<Item = Value>>(items: I) -> Self {
        Self::from(items.into_iter().collect::<Vec<_>>())
    }
}

impl<'a> IntoIterator for &'a List {
    type Item = Value;
    type IntoIter = ListIter<'a>;
    fn into_iter(self) -> ListIter<'a> {
        self.iter()
    }
}

/// See [`List::iter`].
#[derive(Clone)]
pub struct ListIter<'a> {
    list: &'a List,
    next: usize,
    end: usize,
}

impl Iterator for ListIter<'_> {
    type Item = Value;
    fn next(&mut self) -> Option<Value> {
        if self.next == self.end {
            return None;
        }
        self.next += 1;
        self.list.get(self.next - 1)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.end - self.next;
        (left, Some(left))
    }
}

impl DoubleEndedIterator for ListIter<'_> {
    fn next_back(&mut self) -> Option<Value> {
        if self.next == self.end {
            return None;
        }
        self.end -= 1;
        self.list.get(self.end)
    }
}

impl ExactSizeIterator for ListIter<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_work_alike() {
        for mut list in [List::new(), List::new_bytes()] {
            for n in 0..5 {
                list.push(Value::Int(n));
            }
            let copy = list.clone();
            list.set(1, Value::Int(9));
            list.insert(0, Value::Int(7));
            assert_eq!(list.remove(3), Value::Int(2));
            let items = |list: &List| list.iter().map(|v| v.as_int()).collect::<Vec<_>>();
            assert_eq!(items(&list), [7, 0, 9, 3, 4]);
            assert_eq!(items(&copy), [0, 1, 2, 3, 4]);
            assert_eq!(items(&list.slice(1, 3)), [0, 9]);
            assert_eq!(list.iter().next_back(), Some(Value::Int(4)));
            list.append(&copy.slice(0, 2));
            list.append(&List::from(vec![Value::Int(8)]));
            list.append(&List::from(vec![6u8]));
            assert_eq!(items(&list), [7, 0, 9, 3, 4, 0, 1, 8, 6]);
            assert_eq!(&*list.to_bytes(), [7, 0, 9, 3, 4, 0, 1, 8, 6]);
        }
    }

    #[test]
    fn unshared_lists_are_changed_in_place() {
        let mut list = List::from(vec![Value::Int(1), Value::Int(2)]);
        let before = list.as_values().unwrap().as_ptr();
        list.set(0, Value::Int(5));
        assert_eq!(list.as_values().unwrap().as_ptr(), before);
    }
}
