//! Names for things by what is in them.

/// FNV-1a with 128 bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Hash(u128);

impl Hash {
    pub(super) const fn new() -> Self {
        Self(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d)
    }

    /// Adds bytes, and where they end.
    pub(super) fn and(self, bytes: &[u8]) -> Self {
        const PRIME: u128 = 0x0100_0000_0000_0000_0000_013b;
        let step = |hash: u128, byte: &u8| (hash ^ u128::from(*byte)).wrapping_mul(PRIME);
        let hash = bytes.iter().fold(self.0, step);
        Self((bytes.len() as u64).to_le_bytes().iter().fold(hash, step))
    }

    pub(super) fn all<'a>(self, parts: impl Iterator<Item = &'a [u8]>) -> Self {
        parts.fold(self, Self::and)
    }

    pub(super) fn name(self) -> String {
        format!("{:032x}", self.0)
    }
}
