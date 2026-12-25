//! Maps and sets for small keys, such as numbers of functions and names. The hash of the standard library is made for keys from strangers, and takes
//! a good part of the time here.

use std::hash::{BuildHasherDefault, Hasher};

/// A map that nobody goes through in order.
pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<Quick>>;
/// A set that nobody goes through in order.
pub type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<Quick>>;

/// Mixes with a multiplication for every eight bytes.
#[derive(Clone, Copy, Default)]
pub struct Quick(u64);

impl Quick {
    fn add(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(23) ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut last = [0; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(last) ^ (rest.len() as u64) << 56);
        }
    }
    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }
    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
    fn write_isize(&mut self, value: isize) {
        self.add(value as u64);
    }
    // The table takes the place from the lowest bits, and the mixing goes upwards.
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}
