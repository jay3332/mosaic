//! FLAC, after RFC 9639.

use super::bits::High;
use super::input::Reader;
use super::{Decode, Error, Format, Info, Stream};

/// How long a frame header is at most.
const HEADER: usize = 16;

/// Lost blocks up to this many samples are filled with silence, so that what comes after is where it belongs.
const LONGEST_GAP: u64 = 1 << 20;

pub(super) struct Flac {
    rate: u32,
    channels: u8,
    bits: u32,
    /// The size of all blocks but the last, if they are equal.
    block: u32,
    /// The largest size of a block.
    largest: u32,
    /// How many samples of each channel there are.
    total: Option<u64>,
    /// Where the first frame begins.
    start: u64,
    /// Places in the file by sample, from the table that some files have.
    seeks: Vec<(u64, u64)>,
    /// The next sample.
    position: u64,
    /// As many bytes as the longest frame so far.
    longest: usize,
    /// One block of each channel. 33 bits are possible.
    samples: Vec<i64>,
}

/// What stands before the samples of a block.
struct Header {
    /// How many samples it has.
    count: u32,
    /// The first of them.
    first: u64,
    /// How the channels are written.
    layout: u32,
    bits: u32,
    /// How long the header is.
    bytes: usize,
}

/// Whether a file begins like one of these.
pub(super) fn is(start: &[u8]) -> bool {
    start.starts_with(b"fLaC")
}

/// Reads everything up to the first frame.
pub(super) fn open(reader: &mut Reader) -> Result<Stream, Error> {
    reader.skip(4);
    let mut flac = None;
    let mut seeks = Vec::new();
    loop {
        let Some(head) = reader.exactly(4)? else {
            return Err(Error::Damaged("the file ends before its sound begins"));
        };
        let (kind, size) = (head[0], u32::from_be_bytes([0, head[1], head[2], head[3]]));
        reader.skip(4);
        match kind & 0x7f {
            0 => {
                if let Some(fields) = reader.exactly(34)? {
                    flac = Some(read_info(fields)?);
                }
            }
            // It has 18 bytes for each place.
            3 => {
                if let Some(table) = reader.exactly(size as usize)? {
                    let number = |b: &[u8]| b.iter().fold(0, |n, byte| n << 8 | u64::from(*byte));
                    let (places, _) = table.as_chunks::<18>();
                    seeks = places
                        .iter()
                        .map(|b| (number(&b[..8]), number(&b[8..16])))
                        .collect();
                    seeks.retain(|(sample, _)| *sample != u64::MAX);
                    seeks.sort_unstable();
                }
            }
            127 => return Err(Error::Unknown),
            _ => {}
        }
        reader.skip(u64::from(size));
        if kind & 0x80 != 0 {
            break;
        }
    }
    let Some(mut flac) = flac else {
        return Err(Error::Damaged("it doesn't say what its samples are"));
    };
    flac.start = reader.position();
    flac.seeks = seeks;
    Ok(Stream {
        info: Info {
            format: Format::Flac,
            rate: flac.rate,
            channels: flac.channels,
            frames: flac.total,
        },
        delay: 0,
        is_exact: false,
        decode: Box::new(flac),
    })
}

fn read_info(fields: &[u8]) -> Result<Flac, Error> {
    let mut bits = High::new(fields);
    let (least, most) = (bits.bits(16), bits.bits(16));
    bits.bits(24);
    let longest = bits.bits(24);
    let rate = bits.bits(20);
    let channels = bits.bits(3) as u8 + 1;
    let depth = bits.bits(5) + 1;
    let total = u64::from(bits.bits(4)) << 32 | u64::from(bits.bits(32));
    if most < 16 || depth < 4 {
        return Err(Error::Damaged(
            "it says impossible things about its samples",
        ));
    }
    Ok(Flac {
        rate,
        channels,
        bits: depth,
        block: if least == most { most } else { 0 },
        largest: most,
        total: Some(total).filter(|total| *total > 0),
        start: 0,
        seeks: Vec::new(),
        position: 0,
        // What a file claims is only a hint, and never leads to more than is there.
        longest: (longest as usize).clamp(4096, 1 << 16),
        samples: Vec::new(),
    })
}

impl Flac {
    /// Reads the header of a frame, if one begins here.
    fn header(&self, bytes: &[u8]) -> Option<Header> {
        if bytes.len() < 6 || bytes[0] != 0xff || bytes[1] & 0xfe != 0xf8 {
            return None;
        }
        let mut bits = High::new(&bytes[..bytes.len().min(HEADER)]);
        bits.bits(15);
        let has_samples = bits.bit();
        let (size, rate, layout, depth) = (bits.bits(4), bits.bits(4), bits.bits(4), bits.bits(3));
        bits.bits(1);
        // The number is written like a character of UTF-8, but can be longer.
        let first = bits.bits(8) as u8;
        let length = first.leading_ones();
        if length == 1 || length == 8 {
            return None;
        }
        let mut number = u64::from(first & (0x7f >> length));
        for _ in 1..length {
            let next = bits.bits(8);
            if next & 0xc0 != 0x80 {
                return None;
            }
            number = number << 6 | u64::from(next & 0x3f);
        }
        let count = match size {
            1 => 192,
            2..=5 => 576 << (size - 2),
            6 => bits.bits(8) + 1,
            7 => bits.bits(16) + 1,
            8..=15 => 256 << (size - 8),
            _ => return None,
        };
        let rate = match rate {
            0 => self.rate,
            1 => 88_200,
            2 => 176_400,
            3 => 192_000,
            4 => 8_000,
            5 => 16_000,
            6 => 22_050,
            7 => 24_000,
            8 => 32_000,
            9 => 44_100,
            10 => 48_000,
            11 => 96_000,
            12 => bits.bits(8) * 1000,
            13 => bits.bits(16),
            14 => bits.bits(16) * 10,
            _ => return None,
        };
        let depth = match depth {
            0 => self.bits,
            1 => 8,
            2 => 12,
            4 => 16,
            5 => 20,
            6 => 24,
            7 => 32,
            _ => return None,
        };
        let length = bits.bytes();
        let check = bits.bits(8) as u8;
        let channels = if layout < 8 { layout as u8 + 1 } else { 2 };
        let is_right = !bits.is_over()
            && check == crc8(&bytes[..length])
            && layout <= 10
            && rate == self.rate
            && channels == self.channels
            && depth == self.bits
            && count <= self.largest;
        let block = if self.block > 0 { self.block } else { count };
        is_right.then_some(Header {
            count,
            first: if has_samples {
                number
            } else {
                number * u64::from(block)
            },
            layout,
            bits: depth,
            bytes: length + 1,
        })
    }

    /// Goes to the next frame within `limit` bytes.
    fn find(&self, reader: &mut Reader, limit: u64) -> Result<Option<Header>, Error> {
        let end = reader.position().saturating_add(limit);
        loop {
            let bytes = reader.peek(HEADER)?;
            if bytes.len() < 6 {
                return Ok(None);
            }
            let mut skip = bytes.len() - 5;
            for at in 0..bytes.len() - 5 {
                if bytes[at] == 0xff && bytes[at + 1] & 0xfe == 0xf8 {
                    // It may go on after what was read.
                    if at > 0 && bytes.len() - at < HEADER {
                        skip = at;
                        break;
                    }
                    if let Some(header) = self.header(&bytes[at..]) {
                        reader.skip(at as u64);
                        return Ok(Some(header));
                    }
                }
            }
            reader.skip(skip as u64);
            if reader.position() >= end {
                return Ok(None);
            }
        }
    }

    /// Decodes the frame that begins here into `samples`, and gives its length. Nothing if it is damaged.
    fn frame(&mut self, reader: &mut Reader, header: &Header) -> Result<Option<usize>, Error> {
        let count = header.count as usize;
        self.samples.resize(count * usize::from(self.channels), 0);
        // No frame is much longer than its samples as they are.
        let most = self.samples.len() * (header.bits as usize + 1) / 8 + 1024;
        loop {
            let wanted = self.longest;
            let bytes = reader.peek(wanted)?;
            let is_all = bytes.len() < wanted || wanted >= most;
            let mut bits = High::new(&bytes[header.bytes..]);
            let mut is_right = true;
            for (channel, samples) in self.samples.chunks_exact_mut(count).enumerate() {
                // What is written as a difference needs one bit more.
                let is_side = matches!((header.layout, channel), (8 | 10, 1) | (9, 0));
                is_right = is_right
                    && subframe(&mut bits, header.bits + u32::from(is_side), samples).is_some();
            }
            if bits.is_over() && !is_all {
                // The frame is longer than any before.
                self.longest = wanted * 2;
                continue;
            }
            bits.align();
            let length = header.bytes + bits.bytes();
            let Some(check) = bytes.get(length..length + 2) else {
                return Ok(None);
            };
            is_right &= !bits.is_over()
                && u16::from_be_bytes([check[0], check[1]]) == crc16(&bytes[..length]);
            return Ok(is_right.then_some(length + 2));
        }
    }

    /// Makes left and right from what was written.
    fn undo_layout(&mut self, header: &Header) {
        if header.layout < 8 {
            return;
        }
        let (first, second) = self.samples.split_at_mut(header.count as usize);
        for (a, b) in first.iter_mut().zip(second) {
            match header.layout {
                8 => *b = *a - *b,
                9 => *a += *b,
                _ => {
                    let sum = *a << 1 | (*b & 1);
                    (*a, *b) = ((sum + *b) >> 1, (sum - *b) >> 1);
                }
            }
        }
    }
}

/// Decodes one channel of a frame.
fn subframe(bits: &mut High, depth: u32, out: &mut [i64]) -> Option<()> {
    if bits.bit() {
        return None;
    }
    let kind = bits.bits(6);
    let wasted = if bits.bit() { bits.zeros() + 1 } else { 0 };
    let depth = depth.checked_sub(wasted).filter(|depth| *depth > 0)?;
    match kind {
        0 => out.fill(bits.signed(depth)),
        1 => {
            for sample in &mut *out {
                *sample = bits.signed(depth);
            }
        }
        8..=12 => {
            let order = kind as usize - 8;
            residual(bits, depth, order, false, out)?;
        }
        32..=63 => {
            let order = kind as usize - 31;
            residual(bits, depth, order, true, out)?;
        }
        _ => return None,
    }
    if wasted > 0 {
        for sample in out {
            *sample <<= wasted;
        }
    }
    Some(())
}

/// Decodes a channel whose samples are guessed from those before, and written as what is left. The guess is one of five fixed
/// ones, or a sum with factors that stand in the file.
fn residual(
    bits: &mut High,
    depth: u32,
    order: usize,
    has_factors: bool,
    out: &mut [i64],
) -> Option<()> {
    if order > out.len() {
        return None;
    }
    for sample in &mut out[..order] {
        *sample = bits.signed(depth);
    }
    let mut factors = [0; 32];
    let mut shift = 0;
    if has_factors {
        let size = bits.bits(4) + 1;
        if size == 16 {
            return None;
        }
        shift = bits.signed(5);
        if shift < 0 {
            return None;
        }
        // The first one is for the sample right before.
        for factor in factors[..order].iter_mut().rev() {
            *factor = bits.signed(size);
        }
    }
    differences(bits, order, out)?;

    if has_factors {
        let factors = &factors[..order];
        for at in order..out.len() {
            let before = out[at - order..at].iter().zip(factors);
            let sum: i64 = before
                .map(|(a, b)| a.wrapping_mul(*b))
                .fold(0, i64::wrapping_add);
            out[at] = in_range(out[at].wrapping_add(sum >> shift))?;
        }
    } else {
        for at in order..out.len() {
            let before = |i: usize| out[at - i];
            let guess = match order {
                0 => 0,
                1 => before(1),
                2 => 2 * before(1) - before(2),
                3 => 3 * (before(1) - before(2)) + before(3),
                _ => 4 * (before(1) + before(3)) - 6 * before(2) - before(4),
            };
            out[at] = in_range(out[at] + guess)?;
        }
    }
    Some(())
}

/// Damaged files can make numbers grow without end.
#[inline]
fn in_range(sample: i64) -> Option<i64> {
    (sample.unsigned_abs() < 1 << 34).then_some(sample)
}

/// Reads what is left of the samples after the guess.
fn differences(bits: &mut High, order: usize, out: &mut [i64]) -> Option<()> {
    let (width, escape) = match bits.bits(2) {
        0 => (4, 15),
        1 => (5, 31),
        _ => return None,
    };
    let parts = 1usize << bits.bits(4);
    let length = out.len() / parts;
    if !out.len().is_multiple_of(parts) || length < order {
        return None;
    }
    for (index, part) in out.chunks_exact_mut(length).enumerate() {
        let part = if index == 0 { &mut part[order..] } else { part };
        let size = bits.bits(width);
        if size == escape {
            let size = bits.bits(5);
            for sample in part {
                *sample = bits.signed(size);
            }
        } else {
            for sample in part {
                let value = u64::from(bits.zeros()) << size | u64::from(bits.bits(size));
                *sample = (value >> 1) as i64 ^ -((value & 1) as i64);
            }
        }
        if bits.is_over() {
            return None;
        }
    }
    Some(())
}

impl Decode for Flac {
    fn next(&mut self, reader: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        let channels = usize::from(self.channels);
        loop {
            let Some(header) = self.find(reader, u64::MAX)? else {
                return Ok(false);
            };
            let count = header.count as usize;
            let Some(length) = self.frame(reader, &header)? else {
                reader.skip(header.bytes as u64);
                // A damaged frame is silent. If it isn't the one that belongs here, it is no frame, but looks like one.
                if header.first == self.position {
                    self.position += count as u64;
                    out.resize(out.len() + count * channels, 0.0);
                    return Ok(true);
                }
                continue;
            };
            self.undo_layout(&header);
            reader.skip(length as u64);
            if let Some(gap @ 1..=LONGEST_GAP) = header.first.checked_sub(self.position) {
                out.resize(out.len() + gap as usize * channels, 0.0);
            }
            self.position = header.first + count as u64;

            let scale = 1.0 / (1u64 << (header.bits - 1)) as f32;
            let start = out.len();
            out.resize(start + count * channels, 0.0);
            for (channel, samples) in self.samples.chunks_exact(count).enumerate() {
                let places = out[start + channel..].iter_mut().step_by(channels);
                for (place, sample) in places.zip(samples) {
                    *place = *sample as f32 * scale;
                }
            }
            return Ok(true);
        }
    }

    fn seek(&mut self, reader: &mut Reader, frame: u64) -> Result<u64, Error> {
        // The place before, and the one after: where in the file, and which sample.
        let mut low = (self.start, 0);
        let mut high = match (reader.length(), self.total) {
            (Some(length), Some(total)) => Some((length, total)),
            _ => None,
        };
        for (sample, place) in &self.seeks {
            let place = (self.start.saturating_add(*place), *sample);
            if *sample <= frame {
                low = place;
            } else if high.is_none_or(|high| place < high) {
                high = Some(place);
                break;
            }
        }
        if reader.is_near() {
            while let Some(end) = high
                && end.0.saturating_sub(low.0) > 1 << 16
            {
                let middle = low.0 + (end.0 - low.0) / 2;
                reader.jump(middle);
                match self.find(reader, end.0 - middle)? {
                    Some(header) if (low.1..end.1).contains(&header.first) => {
                        let place = (reader.position(), header.first);
                        if header.first <= frame {
                            low = place;
                        } else {
                            high = Some((middle, header.first));
                        }
                    }
                    _ => high = Some((middle, end.1)),
                }
            }
        } else if let Some(end) = high
            && frame - low.1 > u64::from(self.rate) * 5
        {
            // One jump, to where it should be if all parts of a second were equally long.
            let part = (frame - low.1) as f64 / (end.1 - low.1).max(1) as f64;
            low.0 += ((end.0 - low.0) as f64 * part * 0.98) as u64;
        }
        reader.jump(low.0);
        // Up to the frame that has the sample.
        loop {
            let Some(header) = self.find(reader, u64::MAX)? else {
                self.position = frame;
                return Ok(frame);
            };
            self.position = header.first;
            if header.first + u64::from(header.count) > frame {
                return Ok(header.first);
            }
            match self.frame(reader, &header)? {
                Some(length) => reader.skip(length as u64),
                None => reader.skip(header.bytes as u64),
            }
        }
    }
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ byte, |crc, _| {
            if crc & 0x80 != 0 {
                crc << 1 ^ 0x07
            } else {
                crc << 1
            }
        })
    })
}

/// Eight bits at a time.
const CRC16: [u16; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000 != 0 {
                crc << 1 ^ 0x8005
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, byte| {
        crc << 8 ^ CRC16[usize::from((crc >> 8) as u8 ^ byte)]
    })
}
