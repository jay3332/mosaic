//! Numbers that look random but are the same every time.

/// SplitMix64. `TestRandom` and tests of kernels use it, so a seed always gives the same numbers, whatever runs the program.
#[derive(Clone, Copy, Debug)]
pub struct Random(u64);

impl Random {
    /// Starts at a seed.
    pub const fn new(seed: i64) -> Self {
        Self(seed as u64)
    }

    /// The next 64 bits.
    pub const fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ x >> 31
    }

    /// The next number from 0 up to but not including 1: the 53 highest of the next bits, divided by 2^53.
    pub const fn float(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_numbers() {
        // From the reference implementation of SplitMix64.
        let mut random = Random::new(1_234_567);
        let first = [random.bits(), random.bits(), random.bits()];
        assert_eq!(
            first,
            [
                6_457_827_717_110_365_317,
                3_203_168_211_198_807_973,
                9_817_491_932_198_370_423
            ]
        );
        let mut random = Random::new(1);
        for _ in 0..1000 {
            let x = random.float();
            assert!((0.0..1.0).contains(&x));
        }
    }
}
