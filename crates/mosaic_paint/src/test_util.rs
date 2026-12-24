//! Help for tests.

/// A small, fast generator of numbers that look random but are the same in every run (xorshift).
#[derive(Clone)]
pub struct Random(u64);

impl Random {
    /// Starts a sequence. Different seeds give unrelated sequences.
    pub fn new(seed: u32) -> Self {
        let mut random = Self(u64::from(seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..8).for_each(|_| {
            random.next();
        });
        random
    }

    /// Any number.
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }

    /// A number less than `n`.
    pub fn below(&mut self, n: u32) -> u32 {
        ((u64::from(self.next()) * u64::from(n)) >> 32) as u32
    }

    /// A number between two others.
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// A valid premultiplied color, often fully opaque or transparent.
    pub fn premultiplied(&mut self) -> u32 {
        let a = match self.below(4) {
            0 => 255,
            1 => 0,
            _ => self.below(256),
        };
        let c = [0, 8, 16].map(|shift| self.below(a + 1) << shift);
        a << 24 | c[0] | c[1] | c[2]
    }

    /// A mask with runs of 0 and 255 as real ones have.
    pub fn mask(&mut self, n: usize) -> Vec<u8> {
        let mut mask = Vec::with_capacity(n + 20);
        while mask.len() < n {
            let run = self.below(20) as usize;
            match self.below(3) {
                0 => mask.resize(mask.len() + run, 0),
                1 => mask.resize(mask.len() + run, 255),
                _ => mask.extend((0..run).map(|_| self.next() as u8)),
            }
        }
        mask.truncate(n);
        mask
    }
}
