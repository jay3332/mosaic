//! Lossy WebP: one key frame of VP8, as in RFC 6386.

use super::filter::{Strength, smooth};
use super::predict::{
    DC, GRADIENT, HORIZONTAL, STRIDE, VERTICAL, Workspace, add_differences, predict_small,
    predict_square, spread_first,
};
use super::tables::{AC_FACTORS, DC_FACTORS, MODES, PROBABILITIES, Probabilities, UPDATES};
use super::yuv::Band;
use crate::Error;
use crate::sink::Sink;

/// Reads width and height from the header.
pub(super) fn size(data: &[u8]) -> Result<(u32, u32), Error> {
    let header: &[u8; 10] = data.first_chunk().ok_or(Error::Truncated)?;
    if header[0] & 1 != 0 || header[3..6] != [0x9d, 0x01, 0x2a] {
        return Err(Error::Corrupt(
            "the lossy picture does not start with a key frame",
        ));
    }
    let side = |at: usize| u32::from(u16::from_le_bytes([header[at], header[at + 1]])) & 0x3fff;
    let (width, height) = (side(6), side(8));
    if width == 0 || height == 0 {
        return Err(Error::Corrupt("the picture is empty"));
    }
    Ok((width, height))
}

/// Decodes a picture into the sink. `alpha` has a byte per pixel.
pub(super) fn decode(data: &[u8], alpha: Option<&[u8]>, sink: &mut Sink) -> Result<(), Error> {
    let (width, height) = size(data)?;
    let mut decoder = Decoder::new(data, width as usize, height as usize)?;
    for row in 0..(height as usize).div_ceil(16) {
        decoder.macroblocks(row)?;
        if decoder.level > 0 {
            for (column, strength) in decoder.strengths.iter().enumerate() {
                smooth(&mut decoder.band, column, row, *strength, decoder.is_simple);
            }
        }
        decoder.band.finish_row(row, alpha, sink);
    }
    Ok(())
}

/// Reads decisions that were stored with fractions of bits.
#[derive(Clone, Copy)]
struct Bools<'a> {
    data: &'a [u8],
    /// The next eight bits are above the lowest `bits`.
    value: u64,
    bits: i32,
    /// One less than the size of the range that `value` is in.
    range: u32,
    /// How many zero bytes were made up after the end of the data.
    missing: u32,
}

impl<'a> Bools<'a> {
    fn new(data: &'a [u8]) -> Bools<'a> {
        Bools {
            data,
            value: 0,
            bits: -8,
            range: 254,
            missing: 0,
        }
    }

    #[inline(always)]
    fn refill(&mut self) {
        if let Some((bytes, rest)) = self.data.split_first_chunk::<7>() {
            let [a, b, c, d, e, f, g] = *bytes;
            self.value = self.value << 56 | u64::from_be_bytes([0, a, b, c, d, e, f, g]);
            self.bits += 56;
            self.data = rest;
        } else {
            self.refill_at_end();
        }
    }

    #[cold]
    #[inline(never)]
    fn refill_at_end(&mut self) {
        let mut byte = 0;
        if let Some((&next, rest)) = self.data.split_first() {
            byte = next;
            self.data = rest;
        } else {
            self.missing = self.missing.saturating_add(1);
        }
        self.value = self.value << 8 | u64::from(byte);
        self.bits += 8;
    }

    /// Reads a decision that is `false` with a probability of `probability / 256`.
    #[inline(always)]
    fn read(&mut self, probability: u8) -> bool {
        if self.bits < 0 {
            self.refill();
        }
        let split = (self.range * u32::from(probability)) >> 8;
        let is_set = (self.value >> self.bits) as u32 > split;
        if is_set {
            self.range -= split + 1;
            self.value -= u64::from(split + 1) << self.bits;
        } else {
            self.range = split;
        }
        // Make the range at least 128 again.
        let shift = (self.range + 1).leading_zeros() - 24;
        self.range = ((self.range + 1) << shift) - 1;
        self.bits -= shift as i32;
        is_set
    }

    fn flag(&mut self) -> bool {
        self.read(128)
    }

    fn number(&mut self, bits: u32) -> u32 {
        (0..bits).fold(0, |v, _| v << 1 | u32::from(self.flag()))
    }

    /// Reads whether there is a number, the number, and its sign.
    fn optional(&mut self, bits: u32) -> Option<i32> {
        if !self.flag() {
            return None;
        }
        let v = self.number(bits) as i32;
        Some(if self.flag() { -v } else { v })
    }

    fn check(&self) -> Result<(), Error> {
        // Some encoders leave out zeros at the end.
        if self.missing > 2 {
            Err(Error::Truncated)
        } else {
            Ok(())
        }
    }
}

/// Factors for the first and the other coefficients of a block.
type Factors = [i32; 2];

/// What a part of the macroblocks has in common.
#[derive(Clone, Copy, Default)]
struct Segment {
    luma: Factors,
    /// For the first coefficients of 16 blocks.
    first: Factors,
    color: Factors,
    /// For macroblocks that are predicted as a whole, and for those with 16 predictions.
    strengths: [Strength; 2],
}

/// What later macroblocks need of one that lies above or to the left.
#[derive(Clone, Copy, Default)]
struct Neighbor {
    /// How the four blocks next to the edge are predicted.
    modes: [u8; 4],
    /// Which blocks next to the edge have coefficients: four of luma, two of each color, and the one for first
    /// coefficients.
    filled: [bool; 9],
    /// Samples of the last row, for a macroblock above.
    y: [u8; 16],
    u: [u8; 8],
    v: [u8; 8],
}

struct Decoder<'a> {
    /// How macroblocks are predicted.
    modes: Bools<'a>,
    /// Their coefficients. Rows take turns.
    parts: Vec<Bools<'a>>,
    segments: [Segment; 4],
    /// Probabilities for the number of the segment, if macroblocks have one.
    segment_tree: Option<[u8; 3]>,
    probabilities: Probabilities,
    /// The probability that a macroblock has coefficients, if it says so.
    skipping: Option<u8>,
    above: Vec<Neighbor>,
    left: Neighbor,
    y: Workspace,
    u: Workspace,
    v: Workspace,
    level: u32,
    is_simple: bool,
    strengths: Vec<Strength>,
    band: Band,
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8], width: usize, height: usize) -> Result<Decoder<'a>, Error> {
        let start = u32::from_le_bytes([data[0], data[1], data[2], 0]);
        if start >> 1 & 7 > 3 {
            return Err(Error::Unsupported("this version of VP8"));
        }
        let (first, mut rest) = data[10..]
            .split_at_checked((start >> 5) as usize)
            .ok_or(Error::Truncated)?;
        let mut bools = Bools::new(first);
        // The color space, and whether predictions need clamping.
        bools.number(2);

        // Segments have a base for the factors and a level of smoothing.
        let has_segments = bools.flag();
        let mut segment_tree = None;
        // Without data for the segments, they have factors and levels of zero, and those of the picture don't count.
        let mut is_absolute = true;
        let mut bases = [0i32; 4];
        let mut levels = [0i32; 4];
        if has_segments {
            let has_tree = bools.flag();
            if bools.flag() {
                is_absolute = bools.flag();
                bases = std::array::from_fn(|_| bools.optional(7).unwrap_or(0));
                levels = std::array::from_fn(|_| bools.optional(6).unwrap_or(0));
            }
            if has_tree {
                segment_tree = Some(std::array::from_fn(|_| {
                    if bools.flag() {
                        bools.number(8) as u8
                    } else {
                        255
                    }
                }));
            }
        }

        let is_simple = bools.flag();
        let level = bools.number(6);
        let sharpness = bools.number(3);
        // Changes of the level by kind of macroblock. Only two of eight kinds exist in a key frame.
        let mut changes = [0i32; 8];
        if bools.flag() && bools.flag() {
            changes = std::array::from_fn(|_| bools.optional(6).unwrap_or(0));
        }

        let count = 1usize << bools.number(2);
        let sizes = rest.split_off(..3 * (count - 1)).ok_or(Error::Truncated)?;
        let mut parts = Vec::with_capacity(count);
        for size in sizes.as_chunks::<3>().0 {
            let size = u32::from_le_bytes([size[0], size[1], size[2], 0]) as usize;
            let (part, after) = rest.split_at(size.min(rest.len()));
            parts.push(Bools::new(part));
            rest = after;
        }
        parts.push(Bools::new(rest));

        let base = bools.number(7) as i32;
        let [luma_dc, first_dc, first_ac, color_dc, color_ac] =
            std::array::from_fn(|_| bools.optional(4).unwrap_or(0));
        let segments = std::array::from_fn(|i| {
            let offset = if is_absolute { 0 } else { base };
            let base = if has_segments {
                bases[i] + offset
            } else {
                base
            };
            let dc = |change: i32, max: i32| {
                i32::from(DC_FACTORS[(base + change).clamp(0, max) as usize])
            };
            let ac = |change: i32| i32::from(AC_FACTORS[(base + change).clamp(0, 127) as usize]);
            let offset = if is_absolute { 0 } else { level as i32 };
            let level = if has_segments {
                levels[i] + offset
            } else {
                level as i32
            };
            Segment {
                luma: [dc(luma_dc, 127), ac(0)],
                first: [dc(first_dc, 127) * 2, (ac(first_ac) * 155 / 100).max(8)],
                color: [dc(color_dc, 117), ac(color_ac)],
                strengths: [
                    Strength::new(level + changes[0], sharpness, false),
                    Strength::new(level + changes[0] + changes[4], sharpness, true),
                ],
            }
        });

        // Whether later frames keep the probabilities.
        bools.flag();
        let mut probabilities = PROBABILITIES;
        let updates = UPDATES.as_flattened().as_flattened().as_flattened();
        for (p, update) in probabilities
            .as_flattened_mut()
            .as_flattened_mut()
            .as_flattened_mut()
            .iter_mut()
            .zip(updates)
        {
            if bools.read(*update) {
                *p = bools.number(8) as u8;
            }
        }
        let skipping = if bools.flag() {
            Some(bools.number(8) as u8)
        } else {
            None
        };
        bools.check()?;

        let columns = width.div_ceil(16);
        Ok(Decoder {
            modes: bools,
            parts,
            segments,
            segment_tree,
            probabilities,
            skipping,
            above: vec![
                Neighbor {
                    y: [127; 16],
                    u: [127; 8],
                    v: [127; 8],
                    ..Neighbor::default()
                };
                columns
            ],
            left: Neighbor::default(),
            y: [0; _],
            u: [0; _],
            v: [0; _],
            level,
            is_simple,
            strengths: vec![Strength::default(); columns],
            band: Band::new(width, height),
        })
    }

    /// Decodes a row of macroblocks into the lower half of the band, still without smoothing.
    fn macroblocks(&mut self, row: usize) -> Result<(), Error> {
        self.left = Neighbor::default();
        let part = row % self.parts.len();
        let mut bools = self.parts[part];
        for area in [&mut self.y, &mut self.u, &mut self.v] {
            // What is outside of the picture has these values.
            area.iter_mut().step_by(STRIDE).for_each(|v| *v = 129);
            if row == 0 {
                area[..STRIDE].fill(127);
            }
        }
        for column in 0..self.above.len() {
            self.macroblock(row, column, &mut bools);
            bools.check()?;
        }
        self.modes.check()?;
        self.parts[part] = bools;
        Ok(())
    }

    fn macroblock(&mut self, row: usize, column: usize, bools: &mut Bools<'_>) {
        let modes = &mut self.modes;
        let segment = match self.segment_tree {
            Some([first, low, high]) => {
                if modes.read(first) {
                    2 + usize::from(modes.read(high))
                } else {
                    usize::from(modes.read(low))
                }
            }
            None => 0,
        };
        let segment = self.segments[segment];
        let is_skipped = self.skipping.is_some_and(|p| modes.read(p));
        let above = &mut self.above[column];
        let left = &mut self.left;
        // How the whole macroblock is predicted, or its 16 blocks.
        let mut whole = None;
        let mut small = [0u8; 16];
        if modes.read(145) {
            let mode = match (modes.read(156), modes) {
                (true, modes) => {
                    if modes.read(128) {
                        GRADIENT
                    } else {
                        HORIZONTAL
                    }
                }
                (false, modes) => {
                    if modes.read(163) {
                        VERTICAL
                    } else {
                        DC
                    }
                }
            };
            whole = Some(mode);
            above.modes = [mode; 4];
            left.modes = [mode; 4];
        } else {
            for (i, mode) in small.iter_mut().enumerate() {
                let (above, left) = (&mut above.modes[i % 4], &mut left.modes[i / 4]);
                *mode = read_small_mode(modes, &MODES[usize::from(*above)][usize::from(*left)]);
                (*above, *left) = (*mode, *mode);
            }
        }
        let modes = &mut self.modes;
        let color_mode = if !modes.read(142) {
            DC
        } else if !modes.read(114) {
            VERTICAL
        } else if modes.read(183) {
            GRADIENT
        } else {
            HORIZONTAL
        };

        let mut coefficients = [[0i16; 16]; 24];
        // Which blocks have coefficients.
        let mut filled = 0;
        if is_skipped {
            let keep = whole.is_none();
            for neighbor in [&mut *above, &mut *left] {
                neighbor.filled = std::array::from_fn(|i| i == 8 && keep && neighbor.filled[8]);
            }
        } else {
            filled = read_coefficients(
                bools,
                &self.probabilities,
                &segment,
                whole.is_some(),
                [&mut above.filled, &mut left.filled],
                &mut coefficients,
            );
        }
        let mut strength = segment.strengths[usize::from(whole.is_none())];
        strength.inside |= filled != 0;
        self.strengths[column] = strength;

        // The macroblock to the left is still in the areas.
        if column > 0 {
            for line in self.y.as_chunks_mut::<STRIDE>().0 {
                line[0] = line[16];
            }
            for lines in [&mut self.u, &mut self.v] {
                for line in lines.as_chunks_mut::<STRIDE>().0 {
                    line[0] = line[8];
                }
            }
        }
        if row > 0 {
            self.y[1..17].copy_from_slice(&above.y);
            self.u[1..9].copy_from_slice(&above.u);
            self.v[1..9].copy_from_slice(&above.v);
            let last = above.y[15];
            let after = self
                .above
                .get(column + 1)
                .map_or([last; 4], |n| [n.y[0], n.y[1], n.y[2], n.y[3]]);
            self.y[17..21].copy_from_slice(&after);
        }

        let at = |i: usize| STRIDE + 1 + i / 4 * 4 * STRIDE + i % 4 * 4;
        if let Some(mode) = whole {
            predict_square(&mut self.y, 16, mode, row > 0, column > 0);
        } else {
            // All blocks on the right look at the row above the macroblock.
            for i in [4, 8, 12] {
                self.y.copy_within(17..21, i * STRIDE + 17);
            }
        }
        for i in 0..16 {
            if whole.is_none() {
                predict_small(&mut self.y, at(i), small[i]);
            }
            if filled & 1 << i != 0 {
                add_differences(&mut self.y, at(i), &coefficients[i]);
            }
        }
        for (first, area) in [(16, &mut self.u), (20, &mut self.v)] {
            predict_square(area, 8, color_mode, row > 0, column > 0);
            for i in 0..4 {
                if filled & 1 << (first + i) != 0 {
                    let at = STRIDE + 1 + i / 2 * 4 * STRIDE + i % 2 * 4;
                    add_differences(area, at, &coefficients[first + i]);
                }
            }
        }

        let above = &mut self.above[column];
        above.y.copy_from_slice(&self.y[16 * STRIDE + 1..][..16]);
        above.u.copy_from_slice(&self.u[8 * STRIDE + 1..][..8]);
        above.v.copy_from_slice(&self.v[8 * STRIDE + 1..][..8]);
        let band = &mut self.band;
        copy_square::<16>(&self.y, &mut band.y, band.stride, column);
        copy_square::<8>(&self.u, &mut band.u, band.stride / 2, column);
        copy_square::<8>(&self.v, &mut band.v, band.stride / 2, column);
    }
}

/// Copies a finished square of samples to the lower half of a plane.
fn copy_square<const SIZE: usize>(
    area: &Workspace,
    plane: &mut [u8],
    stride: usize,
    column: usize,
) {
    let rows = plane[SIZE * stride + column * SIZE..].chunks_mut(stride);
    for (row, from) in rows
        .zip(area.as_chunks::<STRIDE>().0.iter().skip(1))
        .take(SIZE)
    {
        row[..SIZE].copy_from_slice(&from[1..=SIZE]);
    }
}

fn read_small_mode(bools: &mut Bools<'_>, p: &[u8; 9]) -> u8 {
    /// Two entries per decision: the next one, or 16 plus the mode.
    const TREE: [[u8; 2]; 9] = [
        [16, 1],
        [17, 2],
        [18, 3],
        [4, 6],
        [19, 5],
        [20, 21],
        [22, 7],
        [23, 8],
        [24, 25],
    ];
    let mut i = 0;
    while i < 16 {
        i = usize::from(TREE[i][usize::from(bools.read(p[i]))]);
    }
    i as u8 - 16
}

/// Reads the coefficients of a macroblock. Returns a bit for each block that has some. `neighbors` are above and to the
/// left.
fn read_coefficients(
    bools: &mut Bools<'_>,
    probabilities: &Probabilities,
    segment: &Segment,
    is_whole: bool,
    [above, left]: [&mut [bool; 9]; 2],
    out: &mut [[i16; 16]; 24],
) -> u32 {
    let mut filled = 0;
    let mut start = 0;
    let mut luma = &probabilities[3];
    if is_whole {
        let mut first = [0i16; 16];
        let context = usize::from(above[8]) + usize::from(left[8]);
        let has_some = read_block(
            bools,
            &probabilities[1],
            context,
            segment.first,
            0,
            &mut first,
        );
        above[8] = has_some;
        left[8] = has_some;
        if has_some {
            for (i, (block, v)) in out.iter_mut().zip(spread_first(&first)).enumerate() {
                block[0] = v;
                filled |= u32::from(v != 0) << i;
            }
        }
        start = 1;
        luma = &probabilities[0];
    }
    // Luma, then the two colors: the first block, blocks per side, and where their flags are.
    let planes = [
        (0, 4, 0, luma, segment.luma),
        (16, 2, 4, &probabilities[2], segment.color),
    ];
    let [y, u] = planes;
    for (first, side, flags, probabilities, factors) in [y, u, (20, 2, 6, u.3, u.4)] {
        for i in 0..side * side {
            let (above, left) = (&mut above[flags + i % side], &mut left[flags + i / side]);
            let context = usize::from(*above) + usize::from(*left);
            let block = &mut out[first + i];
            let has_some = read_block(bools, probabilities, context, factors, start, block);
            (*above, *left) = (has_some, has_some);
            filled |= u32::from(has_some) << (first + i);
        }
        start = 0;
    }
    filled
}

/// Reads the coefficients of a block from number `start` on. Returns whether there are any.
#[inline]
fn read_block(
    reader: &mut Bools<'_>,
    probabilities: &[[[u8; 11]; 3]; 8],
    context: usize,
    factors: Factors,
    start: usize,
    out: &mut [i16; 16],
) -> bool {
    /// Which probabilities the coefficients use.
    const BANDS: [u8; 17] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 0];
    /// Where coefficients are.
    const ZIGZAG: [u8; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];

    let mut p = &probabilities[usize::from(BANDS[start])][context];
    if !reader.read(p[0]) {
        return false;
    }
    // A copy stays in registers.
    let mut bools = *reader;
    let mut n = start;
    loop {
        if !bools.read(p[1]) {
            // A zero. The end cannot follow.
            n += 1;
            if n == 16 {
                break;
            }
            p = &probabilities[usize::from(BANDS[n])][0];
            continue;
        }
        let mut v = 1;
        let mut context = 1;
        if bools.read(p[2]) {
            v = read_large(&mut bools, p);
            context = 2;
        }
        if bools.read(128) {
            v = -v;
        }
        out[usize::from(ZIGZAG[n])] = (v * factors[usize::from(n > 0)]) as i16;
        n += 1;
        p = &probabilities[usize::from(BANDS[n & 31])][context];
        if n == 16 || !bools.read(p[0]) {
            break;
        }
    }
    *reader = bools;
    true
}

/// Reads a value of at least 2.
#[inline]
fn read_large(bools: &mut Bools<'_>, p: &[u8; 11]) -> i32 {
    if !bools.read(p[3]) {
        return if !bools.read(p[4]) {
            2
        } else {
            3 + i32::from(bools.read(p[5]))
        };
    }
    // The size, and probabilities for the bits of the rest.
    let (base, bits): (i32, &[u8]) = if !bools.read(p[6]) {
        if !bools.read(p[7]) {
            (5, &[159])
        } else {
            (7, &[165, 145])
        }
    } else if !bools.read(p[8]) {
        if !bools.read(p[9]) {
            (11, &[173, 148, 140])
        } else {
            (19, &[176, 155, 140, 135])
        }
    } else if !bools.read(p[10]) {
        (35, &[180, 157, 141, 134, 130])
    } else {
        (67, &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129])
    };
    base + bits
        .iter()
        .fold(0, |v, p| v << 1 | i32::from(bools.read(*p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_of_modes_has_all_of_them() {
        // Each mode has a sequence of decisions.
        let mut seen = [false; 10];
        let mut random = crate::test_util::Random::new(1);
        let data: Vec<u8> = (0..2000).map(|_| random.next() as u8).collect();
        let mut bools = Bools::new(&data);
        for _ in 0..1000 {
            seen[usize::from(read_small_mode(&mut bools, &[128; 9]))] = true;
        }
        assert_eq!(seen, [true; 10]);
        assert!(bools.check().is_ok());
    }

    #[test]
    fn decisions_after_the_end_are_noticed() {
        let mut bools = Bools::new(&[1, 2, 3]);
        for _ in 0..24 {
            bools.flag();
        }
        assert!(bools.check().is_ok());
        for _ in 0..1000 {
            bools.flag();
        }
        assert_eq!(bools.check(), Err(Error::Truncated));
    }
}
