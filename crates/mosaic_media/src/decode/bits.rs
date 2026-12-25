//! Numbers of any count of bits.

/// Bits from the highest of each byte to the lowest, as in FLAC and MP3.
///
/// After the end there are only zeros. [`Self::is_over`] says whether any of those were read.
#[cfg(any(feature = "flac", feature = "mp3"))]
#[derive(Clone)]
pub(super) struct High<'a> {
    bytes: &'a [u8],
    /// The next byte that isn't in `hold`.
    at: usize,
    /// The next bits, from the highest on. Those after `count` are zeros.
    hold: u64,
    count: u32,
    is_over: bool,
}

#[cfg(any(feature = "flac", feature = "mp3"))]
impl<'a> High<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            hold: 0,
            count: 0,
            is_over: false,
        }
    }

    /// Begins after some bits.
    #[cfg(feature = "mp3")]
    pub fn from(bytes: &'a [u8], bit: usize) -> Self {
        let mut bits = Self::new(bytes);
        bits.at = bit / 8;
        bits.skip((bit % 8) as u32);
        bits
    }

    /// Makes at least 56 bits ready, as long as there are any.
    #[inline]
    fn fill(&mut self) {
        if let Some(next) = self.bytes.get(self.at..self.at + 8) {
            let next = [
                next[0], next[1], next[2], next[3], next[4], next[5], next[6], next[7],
            ];
            self.hold |= u64::from_be_bytes(next) >> self.count;
            let bytes = (63 - self.count) / 8;
            self.at += bytes as usize;
            self.count += bytes * 8;
            self.hold &= !0 << (64 - self.count);
        } else {
            while self.count <= 56
                && let Some(byte) = self.bytes.get(self.at)
            {
                self.hold |= u64::from(*byte) << (56 - self.count);
                self.at += 1;
                self.count += 8;
            }
        }
    }

    /// Leaves out bits that are ready.
    #[inline]
    fn drop_ready(&mut self, count: u32) {
        self.hold = self.hold.checked_shl(count).unwrap_or(0);
        self.count -= count;
    }

    /// The next bits as a number, at most 32.
    #[inline]
    pub fn bits(&mut self, count: u32) -> u32 {
        debug_assert!(count <= 32);
        if self.count < count {
            self.fill();
            if self.count < count {
                self.is_over = true;
                self.count = 0;
                self.hold = 0;
                return 0;
            }
        }
        let value = (self.hold >> 32) >> (32 - count);
        self.drop_ready(count);
        value as u32
    }

    /// The next bit.
    #[inline]
    pub fn bit(&mut self) -> bool {
        self.bits(1) != 0
    }

    /// The next 32 bits without using them.
    #[inline]
    #[cfg(feature = "mp3")]
    pub fn look(&mut self) -> u32 {
        if self.count < 32 {
            self.fill();
        }
        (self.hold >> 32) as u32
    }

    /// Leaves out bits, at most 32.
    #[inline]
    #[cfg(feature = "mp3")]
    pub fn skip(&mut self, count: u32) {
        self.bits(count);
    }

    /// How many bits were read.
    #[cfg(feature = "mp3")]
    pub fn position(&self) -> usize {
        self.at * 8 - self.count as usize
    }

    /// A number with a sign, at most 33 bits.
    #[cfg(feature = "flac")]
    pub fn signed(&mut self, count: u32) -> i64 {
        if count == 0 {
            return 0;
        }
        let high = if count > 32 {
            u64::from(self.bits(count - 32)) << 32
        } else {
            0
        };
        let value = high | u64::from(self.bits(count.min(32)));
        (value << (64 - count)) as i64 >> (64 - count)
    }

    /// How many zeros come before the next one, which is used up too.
    #[inline]
    #[cfg(feature = "flac")]
    pub fn zeros(&mut self) -> u32 {
        let mut zeros = 0;
        loop {
            if self.hold == 0 {
                zeros += self.count;
                self.count = 0;
                self.fill();
                if self.count == 0 {
                    self.is_over = true;
                    return zeros;
                }
                if self.hold == 0 {
                    continue;
                }
            }
            let next = self.hold.leading_zeros();
            self.drop_ready(next + 1);
            return zeros + next;
        }
    }

    /// Goes to the beginning of the next byte.
    #[cfg(feature = "flac")]
    pub fn align(&mut self) {
        self.drop_ready(self.count % 8);
    }

    /// How many bytes were read, after [`Self::align`].
    #[cfg(feature = "flac")]
    pub fn bytes(&self) -> usize {
        self.at - self.count as usize / 8
    }

    /// Whether more was read than there is.
    pub fn is_over(&self) -> bool {
        self.is_over
    }
}

/// Bits from the lowest of each byte to the highest, as in Vorbis.
///
/// After the end there are only zeros. [`Self::is_over`] says whether any of those were read.
#[cfg(feature = "vorbis")]
pub(super) struct Low<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The next bits, from the lowest on. After `count` there are zeros, or bits that are read again next time.
    hold: u64,
    count: u32,
    is_over: bool,
}

#[cfg(feature = "vorbis")]
impl<'a> Low<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            hold: 0,
            count: 0,
            is_over: false,
        }
    }

    #[inline]
    fn fill(&mut self) {
        if let Some(next) = self.bytes.get(self.at..self.at + 8) {
            let next = [
                next[0], next[1], next[2], next[3], next[4], next[5], next[6], next[7],
            ];
            self.hold |= u64::from_le_bytes(next) << self.count;
            let bytes = (63 - self.count) / 8;
            self.at += bytes as usize;
            self.count += bytes * 8;
        } else {
            while self.count <= 56
                && let Some(byte) = self.bytes.get(self.at)
            {
                self.hold |= u64::from(*byte) << self.count;
                self.at += 1;
                self.count += 8;
            }
        }
    }

    /// The next bits as a number, at most 32.
    #[inline]
    pub fn bits(&mut self, count: u32) -> u32 {
        debug_assert!(count <= 32);
        let value = self.look(count);
        self.skip(count);
        value
    }

    /// The next bit.
    #[inline]
    pub fn bit(&mut self) -> bool {
        self.bits(1) != 0
    }

    /// The next bits without using them, at most 32.
    #[inline]
    pub fn look(&mut self, count: u32) -> u32 {
        if self.count < count {
            self.fill();
        }
        (self.hold & ((1 << count) - 1)) as u32
    }

    /// Leaves out bits that were looked at.
    #[inline]
    pub fn skip(&mut self, count: u32) {
        if self.count < count {
            self.is_over = true;
            self.hold = 0;
            self.count = 0;
        } else {
            self.hold >>= count;
            self.count -= count;
        }
    }

    /// Whether more was read than there is.
    pub fn is_over(&self) -> bool {
        self.is_over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes() -> Vec<u8> {
        (0..40u32)
            .map(|i| (i * 73 + 41) as u8 ^ (i as u8) << 3)
            .collect()
    }

    /// Reads all sizes, and compares with a number that has all the bits.
    #[test]
    fn like_one_long_number() {
        let bytes = bytes();
        let all: Vec<bool> = bytes
            .iter()
            .flat_map(|byte| (0..8).map(move |i| byte >> (7 - i) & 1 != 0))
            .collect();
        for step in 1..=32 {
            let mut high = High::new(&bytes);
            let mut at = 0;
            while at + step <= all.len() {
                let expected = all[at..at + step]
                    .iter()
                    .fold(0, |value, bit| value << 1 | u32::from(*bit));
                assert_eq!(high.bits(step as u32), expected, "{step} at {at}");
                at += step;
                assert_eq!(high.position(), at);
            }
            assert!(!high.is_over());
            for _ in 0..3 {
                high.bits(32);
            }
            assert!(high.is_over());
        }
    }

    #[cfg(feature = "vorbis")]
    #[test]
    fn like_one_long_number_from_the_other_end() {
        let bytes = bytes();
        for step in 1..=32 {
            let mut low = Low::new(&bytes);
            let mut at = 0;
            while at + step <= bytes.len() * 8 {
                let bit = |i: usize| bytes[i / 8] >> (i % 8) & 1;
                let expected = (0..step).fold(0, |value, i| value | u32::from(bit(at + i)) << i);
                assert_eq!(low.bits(step as u32), expected, "{step} at {at}");
                at += step;
            }
            assert!(!low.is_over());
        }
    }

    #[test]
    fn zeros_over_many_bytes() {
        let mut bytes = vec![0; 30];
        bytes[0] = 0b0100_0000;
        bytes[29] = 1;
        let mut high = High::new(&bytes);
        assert_eq!(high.zeros(), 1);
        assert_eq!(high.zeros(), 6 + 28 * 8 + 7);
        assert!(!high.is_over());
        high.zeros();
        assert!(high.is_over());
    }

    #[test]
    fn numbers_with_a_sign() {
        let mut high = High::new(&[0b1000_1111, 0xff, 0xff, 0xff, 0xff, 0x80]);
        assert_eq!(high.signed(3), -4);
        assert_eq!(high.signed(2), 1);
        assert_eq!(high.signed(33), -1);
    }
}
