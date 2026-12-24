//! A hash index over values stored elsewhere.

use std::hash::{Hash, Hasher};

/// The multiply-and-rotate hash used by rustc: fast on short keys, and the same on every run.
#[derive(Default)]
pub(crate) struct QuickHasher(u64);

impl Hasher for QuickHasher {
    fn finish(&self) -> u64 {
        // The best bits are at the top; the index uses the bottom ones.
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0xf135_7aea_2e62_a9c5);
    }
}

pub(crate) fn hash_of(value: impl Hash) -> u64 {
    let mut hasher = QuickHasher::default();
    value.hash(&mut hasher);
    hasher.finish()
}

const EMPTY: u32 = u32::MAX;

/// Finds the number of an entry by hash. Entries can't be removed. Being one flat allocation, it is cheap to clone.
#[derive(Clone, Default)]
pub(crate) struct Index {
    /// Entry number and the upper half of its hash. The length is a power of two.
    slots: Vec<(u32, u32)>,
    len: usize,
}

impl Index {
    /// The entry with this hash for which `is_it` holds.
    pub(crate) fn find(&self, hash: u64, mut is_it: impl FnMut(u32) -> bool) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut at = hash as usize & mask;
        loop {
            let (entry, tag) = self.slots[at];
            if entry == EMPTY {
                return None;
            }
            if tag == (hash >> 32) as u32 && is_it(entry) {
                return Some(entry);
            }
            at = (at + 1) & mask;
        }
    }

    /// Adds an entry that isn't there. `hash_entry` gives the hash of any entry already added.
    pub(crate) fn insert(&mut self, hash: u64, entry: u32, hash_entry: impl Fn(u32) -> u64) {
        if self.len * 4 >= self.slots.len() * 3 {
            let size = (self.slots.len() * 2).max(16);
            let old = std::mem::replace(&mut self.slots, vec![(EMPTY, 0); size]);
            for (entry, _) in old {
                if entry != EMPTY {
                    self.place(hash_entry(entry), entry);
                }
            }
        }
        self.place(hash, entry);
        self.len += 1;
    }

    fn place(&mut self, hash: u64, entry: u32) {
        let mask = self.slots.len() - 1;
        let mut at = hash as usize & mask;
        while self.slots[at].0 != EMPTY {
            at = (at + 1) & mask;
        }
        self.slots[at] = (entry, (hash >> 32) as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_everything_that_was_added() {
        let mut index = Index::default();
        // Few distinct hashes, so that probing is exercised.
        let hash = |i: u32| hash_of(i % 50);
        for i in 0..500 {
            assert_eq!(index.find(hash(i), |entry| entry == i), None);
            index.insert(hash(i), i, hash);
        }
        for i in 0..500 {
            assert_eq!(index.find(hash(i), |entry| entry == i), Some(i));
        }
        assert_eq!(index.find(hash(3), |_| false), None);
    }
}
