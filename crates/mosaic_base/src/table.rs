//! Tables and maps with many copies that are nearly the same. The copies share what was there before them.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut, Range};
use std::sync::Arc;
use std::{fmt, mem};

use crate::index::Idx;

/// The same as an [`IndexVec`](crate::IndexVec) for everybody who uses it, but copies cost next to nothing after [`Self::share`]: each has
/// only the items that came later, and those that it has changed.
#[derive(Clone)]
pub struct Table<I, T> {
    /// What all copies have in common. Nobody changes it.
    shared: Option<Arc<Vec<T>>>,
    /// Where the changed one of each shared item is in `changed`, counted from 1, or 0 for one that is as it was. Empty if all are.
    places: Vec<u32>,
    changed: Vec<T>,
    /// What comes after the shared items.
    own: Vec<T>,
    marker: PhantomData<fn(I)>,
}

impl<I, T> Table<I, T> {
    /// An empty table.
    pub const fn new() -> Self {
        Self {
            shared: None,
            places: Vec::new(),
            changed: Vec::new(),
            own: Vec::new(),
            marker: PhantomData,
        }
    }

    #[inline]
    fn shared(&self) -> &[T] {
        match &self.shared {
            Some(shared) => shared,
            None => &[],
        }
    }
}

impl<I: Idx, T> Table<I, T> {
    /// Appends `value` and returns its index.
    pub fn push(&mut self, value: T) -> I {
        let id = self.next_id();
        self.own.push(value);
        id
    }
    /// The index the next `push` will return.
    pub fn next_id(&self) -> I {
        I::new(self.len())
    }
    /// Number of items.
    pub fn len(&self) -> usize {
        self.shared().len() + self.own.len()
    }
    /// True when there are no items.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The item at `id`, if there is one.
    pub fn get(&self, id: I) -> Option<&T> {
        (id.index() < self.len()).then(|| &self[id])
    }
    /// Items in order.
    pub fn iter(&self) -> Iter<'_, I, T> {
        Iter {
            table: self,
            left: 0..self.len(),
        }
    }
    /// Items with their indexes.
    pub fn iter_enumerated(&self) -> impl DoubleEndedIterator<Item = (I, &T)> + ExactSizeIterator {
        self.indices().map(|id| (id, &self[id]))
    }
    /// Every index.
    pub fn indices(&self) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + use<I, T> {
        self.indices_from(0)
    }
    /// The indexes of what came after the first `known` items.
    pub fn indices_from(
        &self,
        known: usize,
    ) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + use<I, T> {
        (known..self.len()).map(I::new)
    }
}

impl<I: Idx, T: Clone> Table<I, T> {
    /// Lets the copies that are made from now on share what is here.
    pub fn share(&mut self) {
        self.part();
        let mut all = mem::take(&mut self.own);
        all.shrink_to_fit();
        self.shared = (!all.is_empty()).then(|| Arc::new(all));
    }
    /// Items in order, mutable. This copies all that are shared.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.part();
        self.own.iter_mut()
    }
    /// Removes everything after the first `len` items.
    pub fn truncate(&mut self, len: usize) {
        if len < self.shared().len() {
            self.part();
        }
        self.own.truncate(len - self.shared().len());
    }
    /// Shares nothing any more.
    fn part(&mut self) {
        let Some(shared) = self.shared.take() else {
            return;
        };
        let mut all = Vec::with_capacity(shared.len() + self.own.len());
        all.extend(shared.iter().cloned());
        let places = mem::take(&mut self.places).into_iter().enumerate();
        let mut changed: Vec<(u32, usize)> = places
            .filter(|(_, place)| *place > 0)
            .map(|(i, place)| (place, i))
            .collect();
        changed.sort_unstable();
        for ((_, i), item) in changed.into_iter().zip(mem::take(&mut self.changed)) {
            all[i] = item;
        }
        all.append(&mut self.own);
        self.own = all;
    }
}

impl<I: Idx, T> Index<I> for Table<I, T> {
    type Output = T;
    #[inline]
    fn index(&self, id: I) -> &T {
        let shared = self.shared();
        match id.index().checked_sub(shared.len()) {
            Some(i) => &self.own[i],
            None => match self.places.get(id.index()) {
                Some(place) if *place > 0 => &self.changed[*place as usize - 1],
                _ => &shared[id.index()],
            },
        }
    }
}
impl<I: Idx, T: Clone> IndexMut<I> for Table<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        let known = self.shared().len();
        if let Some(i) = id.index().checked_sub(known) {
            return &mut self.own[i];
        }
        if self.places.is_empty() {
            self.places = vec![0; known];
        }
        if self.places[id.index()] == 0 {
            self.changed.push(self.shared()[id.index()].clone());
            self.places[id.index()] = self.changed.len() as u32;
        }
        &mut self.changed[self.places[id.index()] as usize - 1]
    }
}
impl<I, T> Default for Table<I, T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<I: Idx, T> FromIterator<T> for Table<I, T> {
    fn from_iter<It: IntoIterator<Item = T>>(iter: It) -> Self {
        Self {
            own: iter.into_iter().collect(),
            ..Self::new()
        }
    }
}
impl<I: Idx, T> Extend<T> for Table<I, T> {
    fn extend<It: IntoIterator<Item = T>>(&mut self, iter: It) {
        self.own.extend(iter);
    }
}
impl<I: Idx, T: fmt::Debug> fmt::Debug for Table<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self).finish()
    }
}
impl<'a, I: Idx, T> IntoIterator for &'a Table<I, T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, I, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, I: Idx, T: Clone> IntoIterator for &'a mut Table<I, T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// See [`Table::iter`].
pub struct Iter<'a, I, T> {
    table: &'a Table<I, T>,
    left: Range<usize>,
}

impl<I, T> Clone for Iter<'_, I, T> {
    fn clone(&self) -> Self {
        Self {
            table: self.table,
            left: self.left.clone(),
        }
    }
}
impl<'a, I: Idx, T> Iterator for Iter<'a, I, T> {
    type Item = &'a T;
    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        self.left.next().map(|i| &self.table[I::new(i)])
    }
    fn nth(&mut self, n: usize) -> Option<&'a T> {
        self.left.nth(n).map(|i| &self.table[I::new(i)])
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.left.size_hint()
    }
}
impl<I: Idx, T> DoubleEndedIterator for Iter<'_, I, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.left.next_back().map(|i| &self.table[I::new(i)])
    }
}
impl<I: Idx, T> ExactSizeIterator for Iter<'_, I, T> {}

/// A map for the same purpose as [`Table`]: a copy has only the values that it has changed or added after [`Self::share`].
#[derive(Clone, Debug)]
pub struct SharedMap<K, V, S> {
    shared: Option<Arc<HashMap<K, V, S>>>,
    own: HashMap<K, V, S>,
}

impl<K, V, S: Default> Default for SharedMap<K, V, S> {
    fn default() -> Self {
        Self {
            shared: None,
            own: HashMap::default(),
        }
    }
}

impl<K: Eq + Hash, V, S: BuildHasher> SharedMap<K, V, S> {
    /// The value of a key.
    pub fn get(&self, key: &K) -> Option<&V> {
        let own = self.own.get(key);
        own.or_else(|| self.shared.as_ref()?.get(key))
    }
    /// Whether a key has a value.
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
    /// Gives a key this value.
    pub fn insert(&mut self, key: K, value: V) {
        self.own.insert(key, value);
    }
    /// Keys with their values, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        let shared = self.shared.iter().flat_map(|shared| shared.iter());
        let same = shared.filter(|(key, _)| !self.own.contains_key(key));
        self.own.iter().chain(same)
    }
    /// The keys that were added after [`Self::share`], and those whose value has changed since then.
    pub fn changed(&self) -> impl Iterator<Item = (&K, &V)> {
        self.own.iter()
    }
}

impl<K: Eq + Hash + Clone, V: Clone, S: BuildHasher + Default> SharedMap<K, V, S> {
    /// Lets the copies that are made from now on share what is here.
    pub fn share(&mut self) {
        let mut all = mem::take(&mut self.own);
        for (key, value) in self.shared.take().iter().flat_map(|shared| shared.iter()) {
            if !all.contains_key(key) {
                all.insert(key.clone(), value.clone());
            }
        }
        all.shrink_to_fit();
        self.shared = Some(Arc::new(all));
    }
    /// The value of a key, to change it. A key without one gets an empty one.
    pub fn or_default(&mut self, key: K) -> &mut V
    where
        V: Default,
    {
        let shared = self.shared.as_ref();
        let known = |key: &K| shared.and_then(|shared| shared.get(key)).cloned();
        let entry = self.own.entry(key);
        entry.or_insert_with_key(|key| known(key).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::RandomState;

    use super::*;

    crate::define_index! {
        /// Of the tables here.
        Id;
    }

    /// Numbers that are the same in each run.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % end.max(1) as u64) as usize
        }
    }

    fn is_same(table: &Table<Id, String>, vector: &Vec<String>) {
        assert_eq!(table.len(), vector.len());
        assert!(table.iter().eq(vector));
        assert!(table.iter().rev().eq(vector.iter().rev()));
        assert!(table.iter().skip(3).eq(vector.iter().skip(3)));
        let numbered = table.iter_enumerated().map(|(id, item)| (id.index(), item));
        assert!(numbered.eq(vector.iter().enumerate()));
        assert_eq!(table.get(table.next_id()), None);
        assert_eq!(format!("{table:?}"), format!("{vector:?}"));
    }

    #[test]
    fn a_table_is_like_a_vector() {
        let mut random = Random(1);
        for _ in 0..200 {
            // Copies of copies, each with the vector that it stands for.
            let mut all = vec![(Table::<Id, String>::new(), Vec::<String>::new())];
            for step in 0..60 {
                let n = random.below(all.len());
                let (table, vector) = &mut all[n];
                let i = random.below(vector.len());
                match random.below(12) {
                    0 => table.share(),
                    1 | 2 => {
                        let copy = (table.clone(), vector.clone());
                        all.push(copy);
                    }
                    3 => {
                        table.truncate(i);
                        vector.truncate(i);
                    }
                    4 => {
                        table.iter_mut().for_each(|item| item.push('+'));
                        vector.iter_mut().for_each(|item| item.push('+'));
                    }
                    5 => {
                        table.extend([step.to_string(), "more".into()]);
                        vector.extend([step.to_string(), "more".into()]);
                    }
                    6..9 if !vector.is_empty() => {
                        table[Id::new(i)].push('x');
                        vector[i].push('x');
                    }
                    _ => {
                        assert_eq!(table.push(step.to_string()).index(), vector.len());
                        vector.push(step.to_string());
                    }
                }
                all.iter()
                    .for_each(|(table, vector)| is_same(table, vector));
            }
        }
    }

    #[test]
    fn a_shared_map_is_like_a_map() {
        let mut random = Random(2);
        for _ in 0..200 {
            type Shared = SharedMap<usize, Vec<usize>, RandomState>;
            let mut all = vec![(Shared::default(), HashMap::<usize, Vec<usize>>::new())];
            for step in 0..60 {
                let n = random.below(all.len());
                let (shared, map) = &mut all[n];
                let key = random.below(9);
                match random.below(8) {
                    0 => {
                        shared.share();
                        assert_eq!(shared.changed().count(), 0);
                    }
                    1 => {
                        let copy = (shared.clone(), map.clone());
                        all.push(copy);
                    }
                    2 | 3 => {
                        shared.insert(key, vec![step]);
                        map.insert(key, vec![step]);
                        assert!(shared.changed().any(|(changed, _)| *changed == key));
                    }
                    _ => {
                        shared.or_default(key).push(step);
                        map.entry(key).or_default().push(step);
                        assert!(shared.changed().any(|(changed, _)| *changed == key));
                    }
                }
                for (shared, map) in &all {
                    let found: HashMap<_, _> = shared.iter().collect();
                    assert_eq!(found, map.iter().collect());
                    assert_eq!(shared.iter().count(), map.len());
                    assert!((0..9).all(|key| shared.get(&key) == map.get(&key)));
                    assert!((0..9).all(|key| shared.contains_key(&key) == map.contains_key(&key)));
                }
            }
        }
    }
}
