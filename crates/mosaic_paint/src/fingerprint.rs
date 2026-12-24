//! Recognizing things that were seen before.

use std::sync::atomic::{AtomicU64, Ordering};

/// Reduces any amount of data to 64 bits that are the same for the same data, and practically never for other data.
///
/// Renderers that keep something for each shape use this to find it again.
#[derive(Clone, Copy, Debug)]
pub struct Fingerprint(u64);

impl Fingerprint {
    /// Starts with a number that tells apart what the data is for.
    pub const fn new(kind: u64) -> Self {
        Self(kind ^ 0x2d35_8dcc_aa6c_78a5)
    }

    /// Adds a number.
    #[inline]
    pub fn add(&mut self, v: u64) {
        let product = u128::from(self.0 ^ v) * 0x9e37_79b9_7f4a_7c15;
        self.0 = (product as u64) ^ ((product >> 64) as u64).rotate_left(23);
    }

    /// Adds floating-point numbers, by their bits.
    pub fn add_floats(&mut self, v: &[f32]) {
        for pair in v.chunks(2) {
            let low = pair.first().map_or(0, |v| v.to_bits());
            let high = pair.get(1).map_or(0, |v| v.to_bits());
            self.add(u64::from(low) | u64::from(high) << 32);
        }
        self.add(v.len() as u64);
    }

    /// The result.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// A number that nothing else in this program has.
pub(crate) fn unique() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn small_changes_give_other_values() {
        let mut seen = HashSet::new();
        let value = |numbers: &[u64]| {
            let mut f = Fingerprint::new(0);
            numbers.iter().for_each(|&n| f.add(n));
            f.value()
        };
        for a in 0..64 {
            for b in 0..64 {
                assert!(seen.insert(value(&[1 << a, 1 << b])));
                assert!(seen.insert(value(&[1 << a, 0, 1 << b])));
            }
            assert!(seen.insert(value(&[1 << a])));
        }
        let mut floats = Fingerprint::new(0);
        floats.add_floats(&[1.0, 2.0, 0.0]);
        let mut shorter = Fingerprint::new(0);
        shorter.add_floats(&[1.0, 2.0]);
        assert_ne!(floats.value(), shorter.value());
        assert_ne!(unique(), unique());
    }
}
