//! Maps and sets known while compiling.

use std::collections::HashMap;

use super::Value;

/// So few keys are compared one by one.
const FEW: usize = 8;

/// Keys in the order in which they were added, each with what belongs to it.
#[derive(Clone, Debug)]
pub(in crate::opt) struct Keyed<V> {
    entries: Vec<(Value, V)>,
    /// Where the keys with a hash are. Empty while there are only a [`FEW`].
    places: HashMap<u64, Vec<u32>>,
}

impl<V> Default for Keyed<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            places: HashMap::new(),
        }
    }
}

impl<V> Keyed<V> {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Keys with what belongs to them, in order.
    pub fn iter(&self) -> std::slice::Iter<'_, (Value, V)> {
        self.entries.iter()
    }

    /// The position of a key.
    pub fn find(&self, key: &Value) -> Option<usize> {
        if self.places.is_empty() {
            return self.iter().position(|(known, _)| known.same_key(key));
        }
        let candidates = self.places.get(&key.key_hash())?;
        let mut candidates = candidates.iter().map(|at| *at as usize);
        candidates.find(|at| self.entries[*at].0.same_key(key))
    }

    pub fn get(&self, key: &Value) -> Option<&V> {
        self.find(key).map(|at| &self.entries[at].1)
    }

    /// What belongs to the key at a position.
    pub fn at_mut(&mut self, at: usize) -> &mut V {
        &mut self.entries[at].1
    }

    /// Adds a key, or replaces what belongs to one that is there and stays as it is. Gives its position.
    pub fn insert(&mut self, key: Value, value: V) -> usize {
        if let Some(at) = self.find(&key) {
            self.entries[at].1 = value;
            return at;
        }
        let at = self.entries.len();
        if !self.places.is_empty() {
            self.note(&key, at);
        }
        self.entries.push((key, value));
        if self.places.is_empty() && self.entries.len() > FEW {
            self.note_all();
        }
        at
    }

    /// Takes the key at a position out.
    pub fn remove(&mut self, at: usize) -> V {
        let (_, value) = self.entries.remove(at);
        self.places.clear();
        if self.entries.len() > FEW {
            self.note_all();
        }
        value
    }

    /// Takes everything out.
    pub fn take(&mut self) -> Vec<(Value, V)> {
        self.places.clear();
        std::mem::take(&mut self.entries)
    }

    fn note(&mut self, key: &Value, at: usize) {
        let places = self.places.entry(key.key_hash()).or_default();
        places.push(at as u32);
    }

    fn note_all(&mut self) {
        let hashes: Vec<u64> = self.iter().map(|(key, _)| key.key_hash()).collect();
        for (at, hash) in hashes.into_iter().enumerate() {
            self.places.entry(hash).or_default().push(at as u32);
        }
    }
}

impl<V> FromIterator<(Value, V)> for Keyed<V> {
    fn from_iter<I: IntoIterator<Item = (Value, V)>>(entries: I) -> Self {
        let mut keyed = Self::default();
        for (key, value) in entries {
            keyed.insert(key, value);
        }
        keyed
    }
}
