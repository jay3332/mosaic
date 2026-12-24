//! The compressed part of a JPEG file: bits, Huffman codes, and the coefficients of 8×8 blocks.

use crate::Error;

/// Reads bits, highest first, up to the next marker.
pub(super) struct Bits<'a> {
    data: &'a [u8],
    /// Of the next byte that is not in the buffer.
    at: usize,
    /// The next bits, starting at the top.
    buffer: u64,
    count: u32,
    /// How many zero bytes were made up after the end.
    missing: u32,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8], at: usize) -> Bits<'a> {
        Bits {
            data,
            at,
            buffer: 0,
            count: 0,
            missing: 0,
        }
    }

    /// Makes sure that there are at least 32 bits.
    #[inline(always)]
    fn refill(&mut self) {
        if self.count < 32 {
            self.refill_now();
        }
    }

    #[inline]
    fn refill_now(&mut self) {
        if let Some(bytes) = self.data.get(self.at..).and_then(|d| d.first_chunk::<8>()) {
            let word = u64::from_be_bytes(*bytes);
            // Whether one of the bytes is 0xff, which starts a marker or is followed by a zero to skip.
            let special =
                (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080;
            if special == 0 {
                self.buffer |= word >> self.count;
                let bytes = (64 - self.count) / 8;
                self.at += bytes as usize;
                self.count += bytes * 8;
                return;
            }
        }
        self.refill_slowly();
    }

    #[inline(never)]
    fn refill_slowly(&mut self) {
        // Bits below `count` can be left over from a fast refill. They are part of the bytes that follow, so setting them
        // again changes nothing.
        while self.count <= 56 {
            let byte = match (self.data.get(self.at), self.data.get(self.at + 1)) {
                (Some(0xff), Some(0)) => {
                    self.at += 2;
                    0xff
                }
                (Some(0xff), _) | (None, _) => {
                    self.missing += 1;
                    0
                }
                (Some(&byte), _) => {
                    self.at += 1;
                    byte
                }
            };
            self.buffer |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    /// Takes up to 16 bits, which must be there.
    #[inline(always)]
    fn take(&mut self, n: u32) -> u32 {
        // In two steps, because shifting by 64 is not possible.
        let v = (self.buffer >> 1 >> (63 - n)) as u32;
        self.skip(n);
        v
    }

    #[inline(always)]
    fn skip(&mut self, n: u32) {
        self.buffer <<= n;
        self.count -= n;
    }

    /// Whether bits after the end were used.
    pub fn is_past_end(&self) -> bool {
        self.missing * 8 > self.count
    }

    /// The position behind the compressed data, where a marker should be.
    pub fn end(&self) -> usize {
        self.at
    }

    /// Goes on after the next restart marker.
    pub fn restart(&mut self) -> Result<(), Error> {
        let mut at = self.at;
        loop {
            match (self.data.get(at), self.data.get(at + 1)) {
                (Some(0xff), Some(0xd0..=0xd7)) => break,
                (Some(_), Some(_)) => at += 1,
                _ => return Err(Error::Truncated),
            }
        }
        *self = Bits::new(self.data, at + 2);
        Ok(())
    }
}

/// How many bits a lookup uses. Longer codes are searched for.
const LOOKUP: u32 = 10;

/// A Huffman code.
pub(super) struct Code {
    /// For the next bits: the length of the code in the low byte and its symbol in the high byte, or 0 for longer codes.
    symbols: [u16; 1 << LOOKUP],
    /// For the next bits, when they contain a code and the value behind it: that value, the number of zeros before it, and
    /// the length of both.
    values: [Value; 1 << LOOKUP],
    /// For each length, the first bits behind the last code of this length, aligned to 16 bits.
    limits: [u32; 17],
    /// For each length, what to add to a code to get the index of its symbol.
    offsets: [i32; 17],
    all: [u8; 256],
}

#[derive(Clone, Copy, Default)]
struct Value {
    value: i16,
    zeros: u8,
    len: u8,
}

impl Code {
    /// From the numbers of codes of each length, and the symbols in order.
    pub fn new(counts: &[u8; 16], symbols: &[u8]) -> Result<Box<Code>, Error> {
        let mut code = Box::new(Code {
            symbols: [0; 1 << LOOKUP],
            values: [Value::default(); 1 << LOOKUP],
            limits: [0; 17],
            offsets: [0; 17],
            all: [0; 256],
        });
        code.all[..symbols.len()].copy_from_slice(symbols);
        let mut next = 0u32;
        let mut index = 0;
        for len in 1..=16u32 {
            let count = usize::from(counts[len as usize - 1]);
            code.offsets[len as usize] = index as i32 - next as i32;
            for symbol in &symbols[index..index + count] {
                if len <= LOOKUP && next < 1 << len {
                    let first = (next << (LOOKUP - len)) as usize;
                    code.symbols[first..first + (1 << (LOOKUP - len))]
                        .fill(u16::from(*symbol) << 8 | len as u16);
                }
                next += 1;
            }
            if next > 1 << len {
                return Err(Error::Corrupt("a Huffman table has too many codes"));
            }
            code.limits[len as usize] = next << (16 - len);
            index += count;
            next <<= 1;
        }
        for (bits, (value, symbol)) in code.values.iter_mut().zip(code.symbols).enumerate() {
            let (len, size) = (u32::from(symbol & 0xff), u32::from(symbol >> 8 & 15));
            if len > 0 && size > 0 && len + size <= LOOKUP {
                let raw = bits as u32 >> (LOOKUP - len - size) & ((1 << size) - 1);
                *value = Value {
                    value: extend(raw, size) as i16,
                    zeros: (symbol >> 12) as u8,
                    len: (len + size) as u8,
                };
            }
        }
        Ok(code)
    }

    /// Reads a symbol. Needs 16 bits.
    #[inline(always)]
    fn read(&self, bits: &mut Bits<'_>) -> Result<u8, Error> {
        let entry = self.symbols[(bits.buffer >> (64 - LOOKUP)) as usize];
        if entry != 0 {
            bits.skip(u32::from(entry & 0xff));
            return Ok((entry >> 8) as u8);
        }
        self.read_long(bits)
    }

    #[cold]
    #[inline(never)]
    fn read_long(&self, bits: &mut Bits<'_>) -> Result<u8, Error> {
        let next = (bits.buffer >> 48) as u32;
        for len in LOOKUP + 1..=16 {
            if next < self.limits[len as usize] {
                let index = (next >> (16 - len)) as i32 + self.offsets[len as usize];
                bits.skip(len);
                return Ok(self.all[index as usize & 255]);
            }
        }
        Err(Error::Corrupt("unknown code in the compressed data"))
    }
}

/// The value of `size` bits: those that start with 0 are negative.
#[inline(always)]
fn extend(raw: u32, size: u32) -> i32 {
    let half = (1u32 << size) >> 1;
    if raw < half {
        raw as i32 - (1 << size) + 1
    } else {
        raw as i32
    }
}

/// Coefficients in rows, from low to high frequency.
pub(super) type Block = [i16; 64];

/// Where a block has coefficients that are not zero.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Extent {
    /// Only the first, which is the average.
    First,
    /// The first four rows and columns.
    Corner,
    Whole,
}

impl Extent {
    pub fn of(block: &Block) -> Extent {
        let any = |values: &[i16]| values.iter().fold(0, |all, v| all | v) != 0;
        let (top, bottom) = block.split_at(32);
        if any(bottom) || top.as_chunks::<8>().0.iter().any(|row| any(&row[4..])) {
            Extent::Whole
        } else if any(&top[1..]) {
            Extent::Corner
        } else {
            Extent::First
        }
    }
}

/// Where the coefficients are in a block, in the order in which they are stored. The last entries are for damaged
/// files that go too far.
pub(super) const ZIGZAG: [u8; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63,
];

#[inline(always)]
fn read_dc(bits: &mut Bits<'_>, code: &Code, last: &mut i16) -> Result<i16, Error> {
    let size = u32::from(code.read(bits)?);
    if size > 15 {
        return Err(Error::Corrupt("unknown code in the compressed data"));
    }
    let raw = bits.take(size);
    *last = last.wrapping_add(extend(raw, size) as i16);
    Ok(*last)
}

/// Reads a block of a sequential scan and multiplies it with the quantization table. `block` is all zeros before.
#[inline]
pub(super) fn read_block(
    bits: &mut Bits<'_>,
    (dc, ac): (&Code, &Code),
    last: &mut i16,
    quant: &[u16; 64],
    block: &mut Block,
) -> Result<Extent, Error> {
    bits.refill();
    block[0] = read_dc(bits, dc, last)?.wrapping_mul(quant[0] as i16);
    let mut k = 1;
    while k < 64 {
        bits.refill();
        let quick = ac.values[(bits.buffer >> (64 - LOOKUP)) as usize];
        let value = if quick.len != 0 {
            bits.skip(u32::from(quick.len));
            k += usize::from(quick.zeros);
            quick.value
        } else {
            let symbol = ac.read(bits)?;
            let size = u32::from(symbol & 15);
            if size == 0 {
                if symbol != 0xf0 {
                    break;
                }
                k += 16;
                continue;
            }
            k += usize::from(symbol >> 4);
            extend(bits.take(size), size) as i16
        };
        let place = usize::from(ZIGZAG[k]) & 63;
        block[place] = value.wrapping_mul(quant[k & 63] as i16);
        k += 1;
    }
    Ok(match k {
        1 => Extent::First,
        // Up to here, the zigzag stays in the corner.
        2..=10 => Extent::Corner,
        _ => Extent::Whole,
    })
}

/// What one scan of a progressive file adds.
#[derive(Clone, Copy)]
pub(super) struct Refinement {
    /// First and last coefficient.
    pub from: usize,
    pub to: usize,
    /// Number of low bits that come later.
    pub low: u32,
    /// Whether this is the first scan for these coefficients.
    pub first: bool,
}

/// Reads the first coefficient of a block, or one more bit of it.
#[inline]
pub(super) fn read_progressive_dc(
    bits: &mut Bits<'_>,
    code: Option<&Code>,
    last: &mut i16,
    scan: Refinement,
    block: &mut Block,
) -> Result<(), Error> {
    bits.refill();
    if let (true, Some(code)) = (scan.first, code) {
        block[0] = read_dc(bits, code, last)?.wrapping_shl(scan.low);
    } else if bits.take(1) == 1 {
        block[0] |= 1 << scan.low;
    }
    Ok(())
}

/// Reads other coefficients of a block for the first time. `skip` is how many blocks have nothing more in this scan.
#[inline]
pub(super) fn read_progressive_ac(
    bits: &mut Bits<'_>,
    code: &Code,
    skip: &mut u32,
    scan: Refinement,
    block: &mut Block,
) -> Result<(), Error> {
    if *skip > 0 {
        *skip -= 1;
        return Ok(());
    }
    let mut k = scan.from;
    while k <= scan.to {
        bits.refill();
        let quick = code.values[(bits.buffer >> (64 - LOOKUP)) as usize];
        let value = if quick.len != 0 {
            bits.skip(u32::from(quick.len));
            k += usize::from(quick.zeros);
            quick.value
        } else {
            let symbol = code.read(bits)?;
            let (zeros, size) = (u32::from(symbol >> 4), u32::from(symbol & 15));
            if size == 0 {
                if zeros < 15 {
                    *skip = (1 << zeros) - 1 + bits.take(zeros);
                    break;
                }
                k += 16;
                continue;
            }
            k += zeros as usize;
            extend(bits.take(size), size) as i16
        };
        block[usize::from(ZIGZAG[k]) & 63] = value.wrapping_shl(scan.low);
        k += 1;
    }
    Ok(())
}

/// Reads one more bit of coefficients that are known roughly, and new ones between them.
pub(super) fn refine_progressive_ac(
    bits: &mut Bits<'_>,
    code: &Code,
    skip: &mut u32,
    scan: Refinement,
    block: &mut Block,
) -> Result<(), Error> {
    let bit = 1i16 << scan.low;
    let refine = |bits: &mut Bits<'_>, v: &mut i16| {
        bits.refill();
        if bits.take(1) == 1 && *v & bit == 0 {
            *v = v.wrapping_add(if *v > 0 { bit } else { -bit });
        }
    };
    let mut k = scan.from;
    if *skip == 0 {
        while k <= scan.to {
            bits.refill();
            let symbol = code.read(bits)?;
            let (mut zeros, size) = (u32::from(symbol >> 4), symbol & 15);
            let mut new = 0;
            match size {
                0 if zeros < 15 => {
                    *skip = (1 << zeros) + bits.take(zeros);
                    break;
                }
                0 => {}
                1 => new = if bits.take(1) == 1 { bit } else { -bit },
                _ => return Err(Error::Corrupt("unknown code in the compressed data")),
            }
            // Pass this many places that are still zero, and refine the others on the way.
            while k <= scan.to {
                let v = &mut block[usize::from(ZIGZAG[k]) & 63];
                k += 1;
                if *v != 0 {
                    refine(bits, v);
                } else if zeros == 0 {
                    *v = new;
                    break;
                } else {
                    zeros -= 1;
                }
            }
        }
    }
    if *skip > 0 {
        for place in ZIGZAG.iter().take(scan.to + 1).skip(k) {
            let v = &mut block[usize::from(*place) & 63];
            if *v != 0 {
                refine(bits, v);
            }
        }
        *skip -= 1;
    }
    Ok(())
}
