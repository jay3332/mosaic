//! Maps and sets. Both keep the order in which their keys were added.

use std::rc::Rc;

use super::Value;
use super::compare::{hash, same_key};

/// A map, shared until changed.
#[derive(Clone, Default)]
pub struct Map(Option<Rc<Table>>);

/// A set, shared until changed.
#[derive(Clone, Default)]
pub struct Set(Map);

#[derive(Clone, Default)]
struct Table {
    /// In the order they were added. Those taken out stay as gaps until there are many.
    entries: Vec<Entry>,
    /// How many entries aren't gaps.
    count: usize,
    /// Positions in `entries` plus one, by hash; 0 is free. Its length is a power of two, or 0 while there are so few
    /// entries that looking at all of them is faster.
    index: Vec<u32>,
}

#[derive(Clone)]
struct Entry {
    hash: u32,
    gone: bool,
    key: Value,
    value: Value,
}

/// Up to this many entries there is no index.
const FEW: usize = 8;

impl Table {
    fn find(&self, hash: u32, key: &Value) -> Option<usize> {
        let is_it = |e: &Entry| e.hash == hash && !e.gone && same_key(&e.key, key);
        if self.index.is_empty() {
            return self.entries.iter().position(is_it);
        }
        let mask = self.index.len() - 1;
        let mut at = hash as usize & mask;
        while let Some(position) = (self.index[at] as usize).checked_sub(1) {
            if is_it(&self.entries[position]) {
                return Some(position);
            }
            at = (at + 1) & mask;
        }
        None
    }

    fn add(&mut self, hash: u32, key: Value, value: Value) {
        if self.entries.len() >= FEW && self.entries.len() * 2 >= self.index.len() {
            self.rebuild(self.count + 1);
        }
        self.entries.push(Entry {
            hash,
            gone: false,
            key,
            value,
        });
        self.count += 1;
        if !self.index.is_empty() {
            self.note(self.entries.len() - 1);
        }
    }

    fn note(&mut self, position: usize) {
        let mask = self.index.len() - 1;
        let mut at = self.entries[position].hash as usize & mask;
        while self.index[at] != 0 {
            at = (at + 1) & mask;
        }
        self.index[at] = position as u32 + 1;
    }

    /// Removes the gaps and makes an index with room for `count` entries and as many more.
    fn rebuild(&mut self, count: usize) {
        self.entries.retain(|e| !e.gone);
        self.index.clear();
        if count > FEW {
            self.index.resize((count * 4).next_power_of_two(), 0);
            for position in 0..self.entries.len() {
                self.note(position);
            }
        }
    }

    fn take_out(&mut self, position: usize) -> Entry {
        self.count -= 1;
        let entry = &mut self.entries[position];
        entry.gone = true;
        let taken = Entry {
            hash: entry.hash,
            gone: false,
            key: entry.key.take(),
            value: entry.value.take(),
        };
        if self.entries.len() > FEW && self.entries.len() > self.count * 2 {
            self.rebuild(self.count);
        }
        taken
    }
}

impl Map {
    /// See [`Value::shared`].
    pub(crate) fn shared(&self) -> Option<(usize, usize)> {
        let table = self.0.as_ref()?;
        Some((Rc::as_ptr(table).addr(), Rc::strong_count(table)))
    }

    /// An empty map.
    pub const fn new() -> Self {
        Self(None)
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |t| t.count)
    }

    /// Without entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value for a key.
    pub fn get(&self, key: &Value) -> Option<&Value> {
        let table = self.0.as_deref()?;
        table
            .find(hash(key), key)
            .map(|at| &table.entries[at].value)
    }

    /// The value for a key, for changing it.
    pub fn get_mut(&mut self, key: &Value) -> Option<&mut Value> {
        let table = self.0.as_mut()?;
        let at = table.find(hash(key), key)?;
        Some(&mut Rc::make_mut(table).entries[at].value)
    }

    /// Sets the value for a key and gives the one it had. A new key goes to the end; one that is there stays as it is.
    pub fn insert(&mut self, key: Value, value: Value) -> Option<Value> {
        let hash = hash(&key);
        let table = Rc::make_mut(self.0.get_or_insert_default());
        match table.find(hash, &key) {
            Some(at) => Some(std::mem::replace(&mut table.entries[at].value, value)),
            None => {
                table.add(hash, key, value);
                None
            }
        }
    }

    /// Takes a key out and gives its value.
    pub fn remove(&mut self, key: &Value) -> Option<Value> {
        let table = self.0.as_mut()?;
        let at = table.find(hash(key), key)?;
        Some(Rc::make_mut(table).take_out(at).value)
    }

    /// Every key with its value, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&Value, &Value)> + Clone {
        let entries = self.0.as_deref().map_or(&[][..], |t| &t.entries);
        entries
            .iter()
            .filter(|e| !e.gone)
            .map(|e| (&e.key, &e.value))
    }

    /// The first entry at or after a place, and the place after it. Places start at 0 and mean nothing else.
    pub fn entry_from(&self, place: usize) -> Option<(usize, &Value, &Value)> {
        let entries = &self.0.as_deref()?.entries;
        let at = place + entries.get(place..)?.iter().position(|e| !e.gone)?;
        Some((at + 1, &entries[at].key, &entries[at].value))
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

impl Set {
    /// See [`Value::shared`].
    pub(crate) fn shared(&self) -> Option<(usize, usize)> {
        self.0.shared()
    }

    /// An empty set.
    pub const fn new() -> Self {
        Self(Map::new())
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Without items.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether an item is in it.
    pub fn contains(&self, item: &Value) -> bool {
        self.0.get(item).is_some()
    }

    /// Adds an item. True when it wasn't there; otherwise the one that is there stays.
    pub fn insert(&mut self, item: Value) -> bool {
        // Not to copy a shared set for nothing.
        !self.contains(&item) && self.0.insert(item, Value::Void).is_none()
    }

    /// Takes an item out. True when it was there.
    pub fn remove(&mut self, item: &Value) -> bool {
        self.0.remove(item).is_some()
    }

    /// Every item, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Value> + Clone {
        self.0.iter().map(|(item, _)| item)
    }

    /// The first item at or after a place, and the place after it. Places start at 0 and mean nothing else.
    pub fn item_from(&self, place: usize) -> Option<(usize, &Value)> {
        self.0.entry_from(place).map(|(next, item, _)| (next, item))
    }

    /// True when both are the same in memory.
    pub fn same(&self, other: &Self) -> bool {
        self.0.same(&other.0)
    }
}

impl FromIterator<(Value, Value)> for Map {
    fn from_iter<I: IntoIterator<Item = (Value, Value)>>(entries: I) -> Self {
        let mut map = Self::new();
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}

impl FromIterator<Value> for Set {
    fn from_iter<I: IntoIterator<Item = Value>>(items: I) -> Self {
        let mut set = Self::new();
        for item in items {
            set.insert(item);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a vector of pairs, with keys that often meet again.
    #[test]
    fn against_a_simple_map() {
        let mut map = Map::new();
        let mut simple: Vec<(i64, i64)> = Vec::new();
        let mut random = 12345u64;
        for step in 0..20_000i64 {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let range = if step % 4000 < 2000 { 200 } else { 6 };
            let key = (random >> 33) as i64 % range;
            let at = simple.iter().position(|e| e.0 == key);
            let removing = (random >> 20) % 5 < if step % 1000 < 500 { 1 } else { 4 };
            let shared = (step % 7 == 0).then(|| (map.clone(), simple.clone()));
            if removing {
                let old = at.map(|at| Value::Int(simple.remove(at).1));
                assert_eq!(map.remove(&Value::Int(key)), old);
            } else {
                let old = match at {
                    Some(at) => Some(Value::Int(std::mem::replace(&mut simple[at].1, step))),
                    None => {
                        simple.push((key, step));
                        None
                    }
                };
                assert_eq!(map.insert(Value::Int(key), Value::Int(step)), old);
            }
            let check = |map: &Map, simple: &[(i64, i64)]| {
                assert_eq!(map.len(), simple.len());
                assert!(
                    map.iter()
                        .map(|(k, v)| (k.as_int(), v.as_int()))
                        .eq(simple.iter().copied())
                );
                let mut place = 0;
                for (k, _) in simple {
                    let (next, key, _) = map.entry_from(place).unwrap();
                    assert_eq!(key.as_int(), *k);
                    place = next;
                }
                assert!(map.entry_from(place).is_none());
            };
            check(&map, &simple);
            if let Some((map, simple)) = shared {
                check(&map, &simple);
            }
        }
    }

    #[test]
    fn odd_keys() {
        let mut set = Set::new();
        assert!(set.insert(Value::Float(f64::NAN)));
        assert!(!set.insert(Value::Float(-f64::NAN)));
        assert!(set.insert(Value::Float(-0.0)));
        assert!(!set.insert(Value::Float(0.0)));
        assert!(set.iter().nth(1).unwrap().as_float().is_sign_negative());
        assert!(set.remove(&Value::Float(f64::NAN)) && set.len() == 1);
    }
}
