//! Reading bits and prefix codes that start at the lowest bit of each byte, as in PNG and lossless WebP.

use crate::Error;

/// Reads bits, lowest first.
#[derive(Clone, Copy)]
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    /// The next bits, lowest first. Above `count` there may be more of them, or zeros.
    buffer: u64,
    count: u32,
    /// How many zero bytes were made up after the end of the data.
    missing: u32,
}

impl<'a> Bits<'a> {
    /// Starts at a byte of `data`.
    pub fn new(data: &'a [u8], at: usize) -> Bits<'a> {
        Bits {
            data,
            at,
            buffer: 0,
            count: 0,
            missing: 0,
        }
    }

    /// Makes sure that there are at least 56 bits. Fails after bits behind the end were used.
    #[inline(always)]
    pub fn refill(&mut self) -> Result<(), Error> {
        if let Some(bytes) = self.data.get(self.at..).and_then(|d| d.first_chunk::<8>()) {
            self.buffer |= u64::from_le_bytes(*bytes) << self.count;
            self.at += (63 - self.count as usize) >> 3;
            self.count |= 56;
            return Ok(());
        }
        // Works on a copy, as `self` could not stay in registers if this needed its address.
        *self = self.refilled_at_end()?;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn refilled_at_end(mut self) -> Result<Bits<'a>, Error> {
        while self.count < 56 {
            if let Some(&byte) = self.data.get(self.at) {
                self.buffer |= u64::from(byte) << self.count;
                self.at += 1;
            } else {
                self.missing += 1;
                // More than the buffer holds means that some have been used.
                if self.missing > 8 {
                    return Err(Error::Truncated);
                }
            }
            self.count += 8;
        }
        Ok(self)
    }

    /// Takes up to 32 bits, which must be there.
    #[inline(always)]
    pub fn take(&mut self, n: u32) -> u32 {
        let v = (self.buffer & ((1 << n) - 1)) as u32;
        self.buffer >>= n;
        self.count -= n;
        v
    }

    /// The next bits, for [`Table::find`].
    #[inline(always)]
    pub fn peek(&self) -> u64 {
        self.buffer
    }

    /// Drops the bits of a code.
    #[inline(always)]
    pub fn skip(&mut self, entry: u32) {
        let n = entry & 31;
        self.buffer >>= n;
        self.count -= n;
    }

    /// Goes on at the next whole byte.
    #[cfg(feature = "png")]
    pub fn align(&mut self) {
        let n = self.count & 7;
        self.buffer >>= n;
        self.count -= n;
    }

    /// Copies whole bytes. The position must be at the start of a byte.
    #[cfg(feature = "png")]
    pub fn copy_bytes(&mut self, out: &mut [u8]) -> Result<(), Error> {
        // Bytes in the buffer were counted as read. Go back to the first unused one.
        let unused = (self.count / 8).saturating_sub(self.missing) as usize;
        let start = self.at.saturating_sub(unused);
        let bytes = self
            .data
            .get(start..start + out.len())
            .ok_or(Error::Truncated)?;
        out.copy_from_slice(bytes);
        *self = Bits::new(self.data, start + out.len());
        Ok(())
    }
}

// What a table entry has. The lowest five bits are the length of the code.

/// Position of a number that belongs to the symbol, for example of extra bits. It has five bits.
pub(crate) const EXTRA: u32 = 5;
/// Position of the value of the symbol. What is between the extra bits and this is free for flags.
pub(crate) const VALUE: u32 = 16;
/// Flag for a symbol that stands for itself, so that no entry for a symbol is 0.
pub(crate) const LITERAL: u32 = 1 << 10;
/// Flag for a longer code: `VALUE` is where its table starts, and `EXTRA` how many bits index it.
const LONGER: u32 = 1 << 15;

/// Finds symbols by the next bits. Codes longer than `bits` need a second step.
pub(crate) struct Table {
    /// The number of bits that index the first part.
    pub bits: u32,
    pub entries: Vec<u32>,
    /// Symbols from short to long codes. Kept to be used again.
    sorted: Vec<u16>,
}

impl Table {
    pub fn new(bits: u32) -> Table {
        Table {
            bits,
            entries: Vec::new(),
            sorted: Vec::new(),
        }
    }

    /// The table for a code of a single symbol, which takes no bits.
    #[cfg(feature = "webp")]
    pub fn single(entry: u32) -> Table {
        Table {
            bits: 0,
            entries: vec![entry],
            sorted: Vec::new(),
        }
    }

    /// Gives back memory that is only needed for making tables, which this one was the last time.
    #[cfg(feature = "webp")]
    pub fn finished(mut self) -> Table {
        self.sorted = Vec::new();
        self.entries.shrink_to_fit();
        self
    }

    /// Makes the table for a code given by its lengths, which are at most 15. `entry` says what a symbol means; 0 stands
    /// for one that must not appear. Returns whether every sequence of bits is a code.
    pub fn build(&mut self, lens: &[u8], entry: fn(u32) -> u32) -> Result<bool, Error> {
        let mut count = [0usize; 16];
        for &len in lens {
            count[usize::from(len & 15)] += 1;
        }
        count[0] = 0;
        // The end of the codes of each length, as a code and as a place in the sorted list.
        let mut code_ends = [0u32; 16];
        let mut ends = [0usize; 16];
        let mut code = 0;
        for len in 1..16 {
            code = (code << 1) + count[len] as u32;
            code_ends[len] = code;
            ends[len] = ends[len - 1] + count[len];
            if code > 1 << len {
                return Err(Error::Corrupt("a code has too many symbols"));
            }
        }
        let is_complete = code == 1 << 15;
        self.sorted.clear();
        self.sorted.resize(ends[15], 0);
        let mut at = ends;
        for (symbol, &len) in lens.iter().enumerate().rev() {
            if len != 0 {
                let at = &mut at[usize::from(len & 15)];
                *at -= 1;
                self.sorted[*at] = symbol as u16;
            }
        }

        let first_size = 1usize << self.bits;
        self.entries.clear();
        self.entries.resize(first_size, 0);
        // From long to short, so that the first code that needs a second table knows how large it must be.
        for len in (1..16u32).rev() {
            let last = code_ends[len as usize].wrapping_sub(1);
            let symbols = &self.sorted[ends[len as usize - 1]..ends[len as usize]];
            for (i, symbol) in symbols.iter().rev().enumerate() {
                let code = last - i as u32;
                let reversed = (code.reverse_bits() >> (32 - len)) as usize;
                let mut value = entry(u32::from(*symbol));
                if value != 0 {
                    value |= len;
                }
                if len <= self.bits {
                    for e in self.entries[reversed..first_size]
                        .iter_mut()
                        .step_by(1 << len)
                    {
                        *e = value;
                    }
                    continue;
                }
                let first = reversed & (first_size - 1);
                if self.entries[first] == 0 {
                    let start = self.entries.len();
                    let more = len - self.bits;
                    self.entries.resize(start + (1 << more), 0);
                    self.entries[first] = LONGER | (start as u32) << VALUE | more << EXTRA;
                }
                let start = (self.entries[first] >> VALUE) as usize;
                let size = 1 << (self.entries[first] >> EXTRA & 31);
                let second = &mut self.entries[start..start + size];
                for e in second[reversed >> self.bits..]
                    .iter_mut()
                    .step_by(1 << (len - self.bits))
                {
                    *e = value;
                }
            }
        }
        Ok(is_complete)
    }

    /// The entry for the next bits, or an error when they are no code.
    #[inline(always)]
    pub fn find(&self, bits: u64) -> Result<u32, Error> {
        let entry = self.entries[bits as usize & ((1 << self.bits) - 1)];
        find_longer(&self.entries, self.bits, entry, bits)
    }

    /// The same table for faster lookups. `N` is the number of entries in the first part.
    #[cfg(feature = "png")]
    pub fn fast<const N: usize>(&self) -> Option<FastTable<'_, N>> {
        (self.entries.len() >= N).then_some(FastTable {
            entries: &self.entries,
        })
    }
}

#[inline(always)]
fn find_longer(entries: &[u32], first_bits: u32, mut entry: u32, bits: u64) -> Result<u32, Error> {
    if entry & LONGER != 0 {
        let index = (bits >> first_bits) as usize & ((1 << (entry >> EXTRA & 31)) - 1);
        entry = entries[(entry >> VALUE) as usize + index];
    }
    if entry == 0 {
        Err(Error::Corrupt("the compressed data has an unknown code"))
    } else {
        Ok(entry)
    }
}

/// A [`Table`] of which the compiler knows the size.
#[cfg(feature = "png")]
#[derive(Clone, Copy)]
pub(crate) struct FastTable<'a, const N: usize> {
    /// At least `N` of them. A slice of that part would take another register.
    entries: &'a [u32],
}

#[cfg(feature = "png")]
impl<const N: usize> FastTable<'_, N> {
    /// The entry in the first part of the table, which [`Self::longer`] has to check unless it is for a [`LITERAL`].
    #[inline(always)]
    pub fn first(&self, bits: u64) -> u32 {
        self.entries[bits as usize & (N - 1)]
    }

    /// The entry for the next bits, given the one from [`Self::first`]. An error when they are no code.
    #[inline(always)]
    pub fn longer(&self, first: u32, bits: u64) -> Result<u32, Error> {
        find_longer(self.entries, N.ilog2(), first, bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    fn literal(symbol: u32) -> u32 {
        LITERAL | symbol << VALUE
    }

    /// Looks a symbol up the slow way: canonical codes, bit by bit.
    fn find_slowly(lens: &[u8], bits: u64) -> Option<(u32, u32)> {
        let mut code = 0;
        let mut first = 0;
        for len in 1..16 {
            code = code << 1 | (bits >> (len - 1) & 1) as u32;
            let of_len: Vec<usize> = (0..lens.len())
                .filter(|&i| u32::from(lens[i]) == len)
                .collect();
            if code - first < of_len.len() as u32 {
                return Some((of_len[(code - first) as usize] as u32, len));
            }
            first = (first + of_len.len() as u32) << 1;
        }
        None
    }

    #[test]
    fn tables_find_what_codes_mean() {
        let mut random = Random::new(3);
        for round in 0..200 {
            // Splits codes until there are enough, which makes a complete one with some very long codes.
            let mut lens = vec![1u8, 1];
            let symbols = 2 + random.below(300);
            while lens.len() < symbols {
                let longest = lens.len() - 1;
                let i = if random.below(3) == 0 {
                    longest
                } else {
                    random.below(lens.len())
                };
                if lens[i] < 15 {
                    lens[i] += 1;
                    let len = lens[i];
                    lens.push(len);
                } else {
                    lens.swap(i, 0);
                }
            }
            if round % 2 == 0 {
                lens.insert(random.below(lens.len()), 0);
            }
            let mut table = Table::new(1 + random.below(11) as u32);
            assert_eq!(table.build(&lens, literal), Ok(true));
            if table.bits >= 8 {
                // Eight codes with 9 to 15 bits can fill a second table of 128.
                assert!(table.entries.len() <= (1 << table.bits) + 16 * lens.len());
            }
            for _ in 0..200 {
                let bits = u64::from(random.next());
                let entry = table.find(bits).unwrap();
                #[cfg(feature = "png")]
                if table.bits == 11 {
                    let fast = table.fast::<2048>().unwrap();
                    assert_eq!(fast.longer(fast.first(bits), bits), Ok(entry));
                }
                assert_eq!(Some((entry >> VALUE, entry & 31)), find_slowly(&lens, bits));
            }
        }
    }

    #[test]
    fn wrong_codes_are_noticed() {
        let mut table = Table::new(4);
        assert_eq!(
            table.build(&[1, 1, 1], literal),
            Err(Error::Corrupt("a code has too many symbols"))
        );
        assert_eq!(table.build(&[1, 2], literal), Ok(false));
        assert!(table.find(0b01).is_ok());
        assert!(table.find(0b11).is_err());
        assert_eq!(table.build(&[], literal), Ok(false));
        assert!(table.find(0).is_err());
    }
}
