//! Decompression of zlib data (RFC 1950 and 1951), a piece at a time.

use crate::Error;
use crate::bits::{Bits, EXTRA, LITERAL, Table, VALUE};

/// How far back copies can reach.
const WINDOW: usize = 32 * 1024;
/// How much is decompressed before older data is dropped.
const PIECE: usize = 64 * 1024;
/// Room for what one round of decoding may add after the buffer counts as full: literals, a copy, and what both write
/// beyond their end because they work on whole blocks.
const SLACK: usize = 8 + 258 + 16;
/// Sizes of the first part of the tables.
const LENGTHS: usize = 2048;
const DISTANCES: usize = 256;

/// Decompresses into a buffer of its own, from which the caller takes what it needs.
pub(crate) struct Inflate<'a> {
    bits: Bits<'a>,
    state: State,
    last_block: bool,
    lengths: Table,
    distances: Table,
    /// The tables hold the fixed codes. Making them again for each of many empty blocks would take very long.
    fixed: bool,
    /// What is wrong behind the data that is still there.
    failed: Option<Error>,
    /// The window, followed by new data. What is after `end` is not valid yet.
    out: Vec<u8>,
    taken: usize,
    end: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Before the header of a block.
    Block,
    /// Inside a block without compression, with this much left.
    Stored(usize),
    /// Inside a compressed block.
    Codes,
    Done,
}

impl<'a> Inflate<'a> {
    /// For a complete zlib stream.
    pub fn new(data: &'a [u8]) -> Result<Inflate<'a>, Error> {
        let (Some(&method), Some(&flags)) = (data.first(), data.get(1)) else {
            return Err(Error::Truncated);
        };
        if method & 0x0f != 8 || (u32::from(method) * 256 + u32::from(flags)) % 31 != 0 {
            return Err(Error::Corrupt("the compressed data has no zlib header"));
        }
        if flags & 0x20 != 0 {
            return Err(Error::Corrupt("the compressed data needs a dictionary"));
        }
        Ok(Inflate {
            bits: Bits::new(data, 2),
            state: State::Block,
            last_block: false,
            lengths: Table::new(LENGTHS.ilog2()),
            distances: Table::new(DISTANCES.ilog2()),
            fixed: false,
            failed: None,
            out: Vec::new(),
            taken: 0,
            end: 0,
        })
    }

    /// Fills `into`, or fails with [`Error::Truncated`] when the stream ends before that.
    pub fn read(&mut self, mut into: &mut [u8]) -> Result<(), Error> {
        while !into.is_empty() {
            if self.taken == self.end {
                if self.state == State::Done {
                    return Err(Error::Truncated);
                }
                self.fill()?;
            }
            let n = into.len().min(self.end - self.taken);
            let (now, later) = into.split_at_mut(n);
            now.copy_from_slice(&self.out[self.taken..self.taken + n]);
            self.taken += n;
            into = later;
        }
        Ok(())
    }

    /// Everything up to the end of the stream, but at most `limit` bytes.
    pub fn read_all(mut self, limit: usize) -> Result<Vec<u8>, Error> {
        let mut all = Vec::new();
        while self.state != State::Done {
            self.fill()?;
            if all.len() + self.end - self.taken > limit {
                return Err(Error::TooLarge);
            }
            all.extend_from_slice(&self.out[self.taken..self.end]);
            self.taken = self.end;
        }
        Ok(all)
    }

    /// Decompresses until the buffer is full or the stream ends. Everything has been taken before.
    fn fill(&mut self) -> Result<(), Error> {
        if self.out.is_empty() {
            self.out = crate::zeroed(WINDOW + PIECE + SLACK)?;
        } else if self.end > WINDOW {
            self.out.copy_within(self.end - WINDOW..self.end, 0);
            self.end = WINDOW;
            self.taken = WINDOW;
        }
        while self.state != State::Done && self.end < WINDOW + PIECE && self.failed.is_none() {
            self.failed = self.step().err();
        }
        match self.failed {
            // The caller may need no more than what came before.
            Some(error) if self.end == self.taken => Err(error),
            _ => Ok(()),
        }
    }

    /// Goes on with the header of a block or its content.
    fn step(&mut self) -> Result<(), Error> {
        match self.state {
            State::Block => self.block_header(),
            State::Stored(left) => {
                let n = left.min(WINDOW + PIECE - self.end);
                self.bits
                    .copy_bytes(&mut self.out[self.end..self.end + n])?;
                self.end += n;
                self.state = if n < left {
                    State::Stored(left - n)
                } else {
                    self.after_block()
                };
                Ok(())
            }
            State::Codes => self.codes(),
            State::Done => Ok(()),
        }
    }

    fn after_block(&self) -> State {
        if self.last_block {
            State::Done
        } else {
            State::Block
        }
    }

    fn block_header(&mut self) -> Result<(), Error> {
        let bits = &mut self.bits;
        bits.refill()?;
        self.last_block = bits.take(1) == 1;
        self.state = match bits.take(2) {
            0 => {
                bits.align();
                bits.refill()?;
                let len = bits.take(16);
                if len ^ 0xffff != bits.take(16) {
                    return Err(Error::Corrupt("the length of a stored block is wrong"));
                }
                if len == 0 {
                    self.after_block()
                } else {
                    State::Stored(len as usize)
                }
            }
            1 => {
                if !self.fixed {
                    let mut lens = [8u8; 288];
                    lens[144..256].fill(9);
                    lens[256..280].fill(7);
                    self.lengths.build(&lens, length_entry)?;
                    self.distances.build(&[5; 32], distance_entry)?;
                    pair_literals(&mut self.lengths);
                    self.fixed = true;
                }
                State::Codes
            }
            2 => {
                self.fixed = false;
                self.dynamic_codes()?;
                State::Codes
            }
            _ => return Err(Error::Corrupt("unknown kind of compressed block")),
        };
        Ok(())
    }

    fn dynamic_codes(&mut self) -> Result<(), Error> {
        const ORDER: [u8; 19] = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        let bits = &mut self.bits;
        let lengths = bits.take(5) as usize + 257;
        let distances = bits.take(5) as usize + 1;
        let codes = bits.take(4) as usize + 4;
        let mut lens = [0u8; 320];
        for &i in &ORDER[..codes] {
            bits.refill()?;
            lens[usize::from(i)] = bits.take(3) as u8;
        }
        // The table for distances is free until the end, and large enough.
        self.distances
            .build(&lens[..19], |symbol| LITERAL | symbol << VALUE)?;
        lens.fill(0);
        let mut i = 0;
        while i < lengths + distances {
            bits.refill()?;
            let entry = self.distances.find(bits.peek())?;
            bits.skip(entry);
            let (value, count) = match entry >> VALUE {
                symbol @ 0..=15 => (symbol as u8, 1),
                16 if i == 0 => return Err(Error::Corrupt("the code lengths are wrong")),
                16 => (lens[i - 1], 3 + bits.take(2)),
                17 => (0, 3 + bits.take(3)),
                _ => (0, 11 + bits.take(7)),
            };
            let end = i + count as usize;
            if end > lengths + distances {
                return Err(Error::Corrupt("the code lengths are wrong"));
            }
            lens[i..end].fill(value);
            i = end;
        }
        self.lengths.build(&lens[..lengths], length_entry)?;
        self.distances
            .build(&lens[lengths..lengths + distances], distance_entry)?;
        pair_literals(&mut self.lengths);
        Ok(())
    }

    /// Decodes symbols until the buffer is full or the block ends.
    fn codes(&mut self) -> Result<(), Error> {
        // As local variables, they stay in registers.
        let mut bits = self.bits;
        let out = self.out.as_mut_slice();
        let (lengths, distances) = (
            self.lengths.fast::<LENGTHS>(),
            self.distances.fast::<DISTANCES>(),
        );
        let (Some(lengths), Some(distances)) = (lengths, distances) else {
            return Err(Error::Truncated);
        };
        let mut end = self.end;
        let mut result = Ok(());
        // Ends the loop with a mistake, so that what was written before it still counts.
        macro_rules! ok {
            ($step:expr) => {
                match $step {
                    Ok(value) => value,
                    Err(error) => {
                        result = Err(error);
                        break;
                    }
                }
            };
        }
        while end < WINDOW + PIECE {
            ok!(bits.refill());
            // There are enough bits for three short literals or pairs. They are collected here and written at once.
            let mut values = 0u64;
            let mut count = 0;
            let mut entry = lengths.first(bits.peek());
            for _ in 0..3 {
                if entry & LITERAL == 0 {
                    break;
                }
                bits.skip(entry);
                values |= u64::from(entry >> VALUE) << (8 * count);
                count += 1 + (entry >> PAIR & 1);
                entry = lengths.first(bits.peek());
            }
            out[end..end + 8].copy_from_slice(&values.to_le_bytes());
            end += count as usize;
            if entry & LITERAL != 0 {
                continue;
            }
            ok!(bits.refill());
            entry = ok!(lengths.longer(entry, bits.peek()));
            bits.skip(entry);
            if entry & LITERAL != 0 {
                out[end] = (entry >> VALUE) as u8;
                end += 1;
                continue;
            }
            if entry & END != 0 {
                self.state = self.after_block();
                break;
            }
            let len = ((entry >> VALUE) + bits.take(entry >> EXTRA & 31)) as usize;
            let entry = ok!(distances.longer(distances.first(bits.peek()), bits.peek()));
            bits.skip(entry);
            let distance = (entry >> VALUE) as usize + bits.take(entry >> EXTRA & 31) as usize;
            if distance > end {
                result = Err(Error::Corrupt(
                    "the compressed data refers to what is before its start",
                ));
                break;
            }
            copy_back(out, end, distance, len);
            end += len;
        }
        self.bits = bits;
        self.end = end;
        result
    }
}

/// Appends `len` bytes from `distance` back. Writes up to 15 bytes more.
#[inline]
fn copy_back(out: &mut [u8], end: usize, distance: usize, len: usize) {
    if distance >= 16 {
        let mut done = 0;
        while done < len {
            let from = end + done - distance;
            if let Some(block) = out
                .get(from..from + 16)
                .and_then(|b| <[u8; 16]>::try_from(b).ok())
            {
                out[end + done..end + done + 16].copy_from_slice(&block);
            }
            done += 16;
        }
    } else if distance == 1 {
        let value = out[end - 1];
        out[end..end + len].fill(value);
    } else {
        // What is written becomes part of what is copied, so each round can take twice as much.
        let from = end - distance;
        let mut done = 0;
        while done < len {
            let n = (distance + done).min(len - done);
            out.copy_within(from..from + n, end + done);
            done += n;
        }
    }
}

/// The end of the block, in a table entry.
const END: u32 = 1 << 12;
/// Position of the flag for two literals in a table entry.
const PAIR: u32 = 11;

fn length_entry(symbol: u32) -> u32 {
    const BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    match symbol {
        0..=255 => LITERAL | symbol << VALUE,
        256 => END,
        257..=285 => {
            let i = symbol - 257;
            let extra = if i == 28 {
                0
            } else {
                (i / 4).saturating_sub(1)
            };
            u32::from(BASE[i as usize]) << VALUE | extra << EXTRA
        }
        _ => 0,
    }
}

fn distance_entry(symbol: u32) -> u32 {
    let extra = (symbol / 2).saturating_sub(1);
    match symbol {
        0..=3 => (symbol + 1) << VALUE,
        4..=29 => (((2 + (symbol & 1)) << extra) + 1) << VALUE | extra << EXTRA,
        _ => 0,
    }
}

/// Puts two literals into entries whose bits contain both.
fn pair_literals(table: &mut Table) {
    let size = 1usize << table.bits;
    let entries = &mut table.entries[..size];
    // From the end, so that the second lookup, which is always at a lower index, finds an entry that has not been
    // paired. Index 0 looks at itself.
    for i in (0..size).rev() {
        let first = entries[i];
        let len = first & 31;
        let second = entries[i >> len];
        let both = first & second & LITERAL != 0 && len + (second & 31) <= table.bits;
        let pair = (first + (second & 31)) | 1 << PAIR | (second >> VALUE & 0xff) << (VALUE + 8);
        // Always written, because a branch would be mispredicted most of the time.
        entries[i] = if both { pair } else { first };
    }
}
