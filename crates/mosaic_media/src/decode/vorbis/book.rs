//! Code books: from bits to numbers, or to several numbers at once.

use crate::decode::Error;
use crate::decode::bits::Low;

/// How many bits are looked up at once.
const FAST: u32 = 9;

/// How many entries all books of a file have at most, and how many numbers. Encoders need less than a tenth of it. A few bytes can
/// claim much more.
pub(super) const MOST: usize = 1 << 20;

const DAMAGED: Error = Error::Damaged("the description of its codes makes no sense");

/// One book.
pub(super) struct Book {
    /// How many numbers an entry has.
    pub dimensions: usize,
    /// By the next bits: the entry and the length of its code, or nothing.
    fast: Vec<(u32, u8)>,
    fast_bits: u32,
    /// Longer codes in order, from the highest bit on, with the entry and the length.
    slow: Vec<(u32, u32, u8)>,
    /// The numbers of all entries, one after the other. Empty if the book has none.
    numbers: Vec<f32>,
}

impl Book {
    /// Reads the description. `room` is what is left of [`MOST`].
    pub fn read(bits: &mut Low, room: &mut usize) -> Result<Self, Error> {
        if bits.bits(24) != 0x56_4342 {
            return Err(DAMAGED);
        }
        let dimensions = bits.bits(16) as usize;
        let entries = bits.bits(24) as usize;
        let mut take = |count: Option<usize>| {
            *room = count
                .and_then(|count| room.checked_sub(count))
                .ok_or(DAMAGED)?;
            Ok::<_, Error>(())
        };
        take(Some(entries))?;
        if dimensions == 0 {
            return Err(DAMAGED);
        }

        // The lengths of the codes. 0 is an entry that never occurs.
        let mut lengths = Vec::with_capacity(entries);
        if bits.bit() {
            let mut length = bits.bits(5) as u8 + 1;
            while lengths.len() < entries {
                let rest = entries - lengths.len();
                let count = bits.bits(usize::BITS - rest.leading_zeros()) as usize;
                if count > rest || length > 32 {
                    return Err(DAMAGED);
                }
                lengths.resize(lengths.len() + count, length);
                length += 1;
            }
        } else {
            let is_sparse = bits.bit();
            for _ in 0..entries {
                let is_used = !is_sparse || bits.bit();
                lengths.push(if is_used { bits.bits(5) as u8 + 1 } else { 0 });
            }
        }

        let numbers = match bits.bits(4) {
            0 => Vec::new(),
            kind @ (1 | 2) => {
                let least = number(bits.bits(32));
                let step = number(bits.bits(32));
                let size = bits.bits(4) + 1;
                let is_sum = bits.bit();
                let all = entries.checked_mul(dimensions);
                take(all)?;
                let count = if kind == 1 {
                    root(entries, dimensions)
                } else {
                    all.unwrap_or_default()
                };
                let values: Vec<f32> = (0..count)
                    .map(|_| (f64::from(bits.bits(size)) * step + least) as f32)
                    .collect();
                let mut numbers = Vec::with_capacity(entries * dimensions);
                for entry in 0..entries {
                    let mut last = 0.0;
                    let mut rest = entry;
                    for dimension in 0..dimensions {
                        let value = if kind == 1 {
                            let value = values[rest % count];
                            rest /= count;
                            value
                        } else {
                            values[entry * dimensions + dimension]
                        };
                        numbers.push(value + last);
                        if is_sum {
                            last += value;
                        }
                    }
                }
                numbers
            }
            _ => return Err(DAMAGED),
        };
        if bits.is_over() {
            return Err(DAMAGED);
        }
        let codes = codes(&lengths)?;
        let fast_bits = FAST.min(u32::from(lengths.iter().copied().max().unwrap_or(0)));
        let mut fast = vec![(0, 0); 1 << fast_bits];
        let mut slow = Vec::new();
        for (entry, (code, length)) in codes.into_iter().zip(lengths).enumerate() {
            let entry = entry as u32;
            if length == 0 {
                continue;
            }
            if u32::from(length) <= fast_bits {
                let places = fast.iter_mut().skip(code.reverse_bits() as usize);
                for place in places.step_by(1 << length) {
                    *place = (entry, length);
                }
            } else {
                slow.push((code, entry, length));
            }
        }
        slow.sort_unstable();
        Ok(Self {
            dimensions,
            fast,
            fast_bits,
            slow,
            numbers,
        })
    }

    /// Whether an entry stands for numbers.
    pub fn has_numbers(&self) -> bool {
        !self.numbers.is_empty()
    }

    /// Reads one entry. Nothing at the end of the packet.
    #[inline]
    pub fn entry(&self, bits: &mut Low) -> Option<usize> {
        let (mut entry, mut length) = self.fast[bits.look(self.fast_bits) as usize];
        if length == 0 {
            let next = bits.look(32).reverse_bits();
            let after = self.slow.partition_point(|(code, ..)| *code <= next);
            let code;
            (code, entry, length) = *self.slow.get(after.checked_sub(1)?)?;
            if (code ^ next) >> (32 - u32::from(length)) != 0 {
                return None;
            }
        }
        bits.skip(u32::from(length));
        (!bits.is_over()).then_some(entry as usize)
    }

    /// Reads the numbers of one entry.
    #[inline]
    pub fn numbers(&self, bits: &mut Low) -> Option<&[f32]> {
        let start = self.entry(bits)? * self.dimensions;
        self.numbers.get(start..start + self.dimensions)
    }
}

/// Gives each entry the first code of its length that is free, in the highest bits.
fn codes(lengths: &[u8]) -> Result<Vec<u32>, Error> {
    let mut codes = vec![0; lengths.len()];
    // For each length one place that is free, if there is one: the first of them.
    let mut free = [None; 33];
    free[0] = Some(0u32);
    for (code, length) in codes.iter_mut().zip(lengths) {
        let length = usize::from(*length);
        if length == 0 {
            continue;
        }
        let Some((shorter, start)) = (0..=length).rev().find_map(|at| Some((at, free[at]?))) else {
            return Err(DAMAGED);
        };
        *code = start;
        free[shorter] = None;
        // What is left of a larger place are places of every length in between.
        for (at, free) in free
            .iter_mut()
            .enumerate()
            .take(length + 1)
            .skip(shorter + 1)
        {
            *free = Some(start + (1 << (32 - at)));
        }
    }
    Ok(codes)
}

/// The form that the format has for numbers with a fraction.
fn number(bits: u32) -> f64 {
    let value = f64::from(bits & 0x1f_ffff) * f64::from((bits >> 21 & 0x3ff) as i32 - 788).exp2();
    if bits >> 31 != 0 { -value } else { value }
}

/// The largest number that is at most `entries` when multiplied by itself `dimensions` times.
fn root(entries: usize, dimensions: usize) -> usize {
    let fits = |root: usize| {
        let power = u32::try_from(dimensions)
            .ok()
            .and_then(|n| root.checked_pow(n));
        power.is_some_and(|power| power <= entries)
    };
    let mut root = 1;
    while fits(root + 1) {
        root += 1;
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of the specification.
    #[test]
    fn codes_by_length() {
        let codes = codes(&[2, 4, 4, 4, 4, 2, 3, 3]).expect("they fit");
        let expected = [
            0b0000, 0b0100, 0b0101, 0b0110, 0b0111, 0b1000, 0b1100, 0b1110,
        ];
        assert_eq!(codes, expected.map(|code: u32| code << 28));
        assert!(super::codes(&[1, 1, 1]).is_err());
    }

    #[test]
    fn roots() {
        assert_eq!(root(81, 4), 3);
        assert_eq!(root(80, 4), 2);
        assert_eq!(root(1, 8), 1);
        assert_eq!(root(10_000, 1), 10_000);
    }
}
