//! `emjc`, the format in which an iPhone keeps the pictures of its emoji.
//!
//! Apple doesn't describe it. What is here was found out by comparing with the pixels that Core Text draws, and gives
//! the same ones. After 16 bytes with the size comes a stream of LZFSE, for which there is a public reference. In that
//! are the opacity of all pixels, a filter for each row, three numbers for each pixel, and a list of those that need more
//! than eight bits.

/// Only an iPhone has such pictures, so that programs for other systems don't get any larger.
const READS: bool = cfg!(any(
    test,
    all(target_vendor = "apple", not(target_os = "macos"))
));

/// More pixels than any emoji has.
const MOST: usize = 1 << 20;

/// Width and height, if this is such a picture and can be read here.
pub(super) fn size(data: &[u8]) -> Option<(u32, u32)> {
    let (width, height, _) = head(data)?;
    Some((width as u32, height as u32))
}

/// Width, height, and how long the list is.
fn head(data: &[u8]) -> Option<(usize, usize, usize)> {
    let short = |at: usize| Some(usize::from(u16::from_le_bytes([data[at], data[at + 1]])));
    if !READS || data.len() < 16 || !data.starts_with(b"emj1") {
        return None;
    }
    let (width, height) = (short(8)?, short(10)?);
    ((1..=MOST).contains(&(width * height))).then_some((width, height, short(12)?))
}

/// Rows of blue, green, red and alpha, premultiplied.
pub(super) fn decode(data: &[u8]) -> Option<Vec<u8>> {
    let (width, height, list) = head(data)?;
    let count = width * height;
    let all = decompress(&data[16..], count * 4 + height + list)?;
    let (alpha, rest) = all.split_at(count);
    let (filters, rest) = rest.split_at(height);
    let (low, list) = rest.split_at(count * 3);

    let mut values: Vec<i32> = low.iter().map(|v| i32::from(*v)).collect();
    // Six bits say how many numbers to skip, and two are the high bits of the next one.
    let mut at = 0;
    for step in list {
        at += usize::from(step >> 2);
        if let Some(value) = values.get_mut(at) {
            *value += i32::from(step & 3) << 8;
        }
        at += 1;
    }
    for value in &mut values {
        *value = if *value & 1 == 0 {
            *value >> 1
        } else {
            -(*value >> 1)
        };
    }

    let row = width * 3;
    for (y, filter) in filters.iter().enumerate() {
        for x in 0..width {
            let at = y * row + x * 3;
            let left = (x > 0).then(|| at - 3);
            let up = (y > 0).then(|| at - row);
            // Each number is the difference to a neighbor, or to the middle between two.
            let (one, other) = match (filter, left, up) {
                (1, Some(left), Some(up)) => {
                    // The brightness decides for all three.
                    let corner = values[up - 3];
                    let along = (values[up] - corner).abs() <= (values[left] - corner).abs();
                    (Some(if along { left } else { up }), None)
                }
                (1, ..) => (left.or(up), None),
                (2, ..) => (left, None),
                (3, ..) => (up, None),
                (4, Some(_), Some(_)) => (left, up),
                (4, ..) => (left.or(up), None),
                _ => (None, None),
            };
            for n in 0..3 {
                values[at + n] += match (one, other) {
                    (Some(one), Some(other)) => (values[one + n] + values[other + n] + 1) / 2,
                    (Some(one), None) => values[one + n],
                    _ => 0,
                };
            }
        }
    }

    let mut out = Vec::with_capacity(count * 4);
    let (pixels, _) = values.as_chunks::<3>();
    for (&[light, orange, green], alpha) in pixels.iter().zip(alpha) {
        let middle = light - green / 2;
        let blue = middle - orange / 2;
        let alpha = u32::from(*alpha);
        for color in [blue, middle + green, blue + orange] {
            let color = color.clamp(0, 255) as u32;
            out.push(((color * alpha + 127) / 255) as u8);
        }
        out.push(alpha as u8);
    }
    Some(out)
}

/// Reads the blocks of LZFSE that the pictures have: `size` bytes, or nothing.
fn decompress(mut data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let (magic, rest) = data.split_first_chunk::<4>()?;
        match magic {
            b"bvx$" => return (out.len() == size).then_some(out),
            b"bvx-" => {
                let (len, rest) = rest.split_first_chunk::<4>()?;
                let (raw, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
                out.extend_from_slice(raw);
                data = rest;
            }
            b"bvx2" => data = block(data, &mut out, size)?,
            _ => return None,
        }
        if out.len() > size {
            return None;
        }
    }
}

/// Bits that are read from the end to the beginning.
struct Bits<'a> {
    bytes: &'a [u8],
    left: usize,
}

impl<'a> Bits<'a> {
    /// `last` is 7 if all bits of the last byte count, and one less for each that doesn't.
    fn new(bytes: &'a [u8], last: u64) -> Option<Self> {
        let left = (bytes.len() * 8).checked_sub(7 - last as usize)?;
        Some(Self { bytes, left })
    }

    /// At most 25.
    fn take(&mut self, count: u32) -> Option<u32> {
        self.left = self.left.checked_sub(count as usize)?;
        let mut word = [0; 4];
        let from = self.bytes.get(self.left / 8..)?;
        let len = from.len().min(4);
        word[..len].copy_from_slice(&from[..len]);
        Some(u32::from_le_bytes(word) >> (self.left % 8) & ((1 << count) - 1))
    }
}

/// What a state stands for, and how to get to the next one.
#[derive(Clone, Copy)]
struct State {
    symbol: u8,
    bits: u8,
    next: u16,
}

struct Decoder {
    states: Vec<State>,
    now: usize,
}

impl Decoder {
    /// `frequencies` says how many of the `count` states each symbol has. That is a power of two.
    fn new(frequencies: &[u16], count: usize, now: u64) -> Option<Self> {
        let mut states = Vec::with_capacity(count);
        for (symbol, &frequency) in frequencies.iter().enumerate() {
            let own = usize::from(frequency);
            if own == 0 {
                continue;
            }
            if states.len() + own > count {
                return None;
            }
            let bits = count.ilog2() - own.ilog2();
            // The first ones take a bit more than the others.
            let long = ((2 * count) >> bits) - own;
            states.extend((0..own).map(|n| {
                let (bits, next) = if n < long {
                    (bits, ((own + n) << bits) - count)
                } else {
                    (bits - 1, (n - long) << (bits - 1))
                };
                State {
                    symbol: symbol as u8,
                    bits: bits as u8,
                    next: next as u16,
                }
            }));
        }
        Some(Self {
            states,
            now: now as usize,
        })
    }

    fn read(&mut self, bits: &mut Bits) -> Option<u8> {
        let state = *self.states.get(self.now)?;
        self.now = usize::from(state.next) + bits.take(state.bits.into())? as usize;
        Some(state.symbol)
    }

    /// A number: its symbol says where to begin and how many bits to add. `extra` is the number of bits for each.
    fn number(&mut self, bits: &mut Bits, extra: impl Fn(u32) -> u32) -> Option<usize> {
        let symbol = u32::from(self.read(bits)?);
        let base: u32 = (0..symbol).map(|s| 1 << extra(s)).sum();
        Some((base + bits.take(extra(symbol))?) as usize)
    }
}

/// How often a symbol occurs, and the number of bits that said so.
fn frequency(bits: u32) -> (u16, u32) {
    match bits & 31 {
        b if b & 3 == 0 => (0, 2),
        b if b & 3 == 2 => (1, 2),
        b if b & 7 == 1 => (2, 3),
        b if b & 7 == 5 => (3, 3),
        b if b & 7 == 3 => (4 + (b >> 3) as u16, 5),
        b if b & 15 == 7 => (8 + (bits >> 4 & 15) as u16, 8),
        _ => (24 + (bits >> 4 & 0x3FF) as u16, 14),
    }
}

/// One compressed block. Returns what comes after it.
fn block<'a>(data: &'a [u8], out: &mut Vec<u8>, size: usize) -> Option<&'a [u8]> {
    let (head, _) = data.split_first_chunk::<32>()?;
    let word = |n: usize| {
        let bytes = head[8 + n * 8..].first_chunk::<8>();
        bytes.map(|b| u64::from_le_bytes(*b))
    };
    let words = [word(0)?, word(1)?, word(2)?];
    let field = |n: usize, at: u32, len: u32| words[n] >> at & ((1 << len) - 1);

    // Lengths of what is copied from the literals, lengths and distances of what is repeated, and the literals.
    let mut frequencies = [0; 20 + 20 + 64 + 256];
    let (table, rest) = data.split_at_checked(field(2, 0, 32) as usize)?;
    let mut table = table.get(32..)?.iter();
    let (mut bits, mut count) = (0u32, 0);
    for f in &mut frequencies {
        while count <= 24 {
            let Some(byte) = table.next() else { break };
            bits |= u32::from(*byte) << count;
            count += 8;
        }
        let (value, used) = frequency(bits);
        if used > count {
            return None;
        }
        *f = value;
        bits >>= used;
        count -= used;
    }

    let (literals, rest) = rest.split_at_checked(field(0, 20, 20) as usize)?;
    let (matches, rest) = rest.split_at_checked(field(1, 40, 20) as usize)?;

    let mut bits = Bits::new(literals, field(0, 60, 3))?;
    let mut decoder = Decoder::new(&frequencies[104..], 1024, 0)?;
    let mut nows = [0, 10, 20, 30].map(|at| field(1, at, 10) as usize);
    let mut literals = Vec::new();
    // Four take turns.
    for n in 0..field(0, 0, 20) as usize {
        decoder.now = nows[n % 4];
        literals.push(decoder.read(&mut bits)?);
        nows[n % 4] = decoder.now;
    }

    let mut bits = Bits::new(matches, field(1, 60, 3))?;
    let mut copied = Decoder::new(&frequencies[..20], 64, field(2, 32, 10))?;
    let mut repeated = Decoder::new(&frequencies[20..40], 64, field(2, 42, 10))?;
    let mut distances = Decoder::new(&frequencies[40..104], 256, field(2, 52, 10))?;
    let long = |symbol: u32, last: [u32; 4]| symbol.checked_sub(16).map_or(0, |n| last[n as usize]);
    let (mut literals, mut distance) = (&literals[..], 0);
    for _ in 0..field(0, 40, 20) {
        let copy = copied.number(&mut bits, |s| long(s, [2, 3, 5, 8]))?;
        let repeat = repeated.number(&mut bits, |s| long(s, [3, 5, 8, 11]))?;
        // 0 is the same as before.
        match distances.number(&mut bits, |s| s / 4)? {
            0 => {}
            new => distance = new,
        }
        let (now, later) = literals.split_at_checked(copy)?;
        out.extend_from_slice(now);
        literals = later;
        if out.len() + repeat > size {
            return None;
        }
        // What is repeated may reach into itself.
        let from = out.len().checked_sub(distance)?;
        if repeat > 0 && distance == 0 {
            return None;
        }
        for n in from..from + repeat {
            out.push(out[n]);
        }
    }
    Some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels that `expected` computes, with every filter and some large differences.
    const PICTURE: &[u8] = include_bytes!("../../tests/data/picture.emjc");

    fn expected() -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..40u32 {
            for x in 0..40u32 {
                let alpha = if x + y < 8 { 0 } else { 255 - y * 3 };
                let noise = (x * 7919 + y * 104_729) % 11;
                let (red, green, blue) = (x * 6, 255 - y * 6, (x * y + noise) % 256);
                for color in [blue, green, red] {
                    out.push(((color * alpha + 127) / 255) as u8);
                }
                out.push(alpha as u8);
            }
        }
        out
    }

    #[test]
    fn a_picture() {
        assert_eq!(size(PICTURE), Some((40, 40)));
        assert!(decode(PICTURE).unwrap() == expected());
    }

    #[test]
    fn damaged_pictures_are_refused() {
        for len in 0..PICTURE.len() {
            assert_eq!(decode(&PICTURE[..len]), None, "{len}");
        }
        // Nothing to compare with, but it has to end without a panic.
        let mut random = crate::testing::Random::new(5);
        for _ in 0..1000 {
            let mut data = PICTURE.to_vec();
            for _ in 0..1 + random.below(3) {
                let at = random.below(data.len());
                data[at] = random.below(256) as u8;
            }
            decode(&data);
        }
    }
}
