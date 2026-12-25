//! From the bytes of a frame to the strength of 576 tones.

use std::sync::OnceLock;

use super::Header;
use super::tables::{FOURS_A, FOURS_B, LONG, MIXED, MORE_BITS, PAIR_TABLES, PAIRS, SHORT};
use crate::decode::bits::High;

/// The tones of one channel.
pub(super) type Lines = [f32; 576];

/// The short kind of block. 1 and 3 are long ones before and after it.
pub(super) const SHORT_BLOCK: u8 = 2;

/// How one channel of half a frame is written.
#[derive(Clone, Copy)]
pub(super) struct Part {
    /// How many bits it has.
    length: usize,
    /// How many of the lowest tones are written as pairs of numbers of any size.
    pairs: usize,
    gain: i32,
    /// How many bits the gains of the bands have, as a number of a table.
    sizes: u32,
    pub block: u8,
    pub is_mixed: bool,
    /// The widths of the bands.
    widths: &'static [u8],
    /// How many bands are long.
    long: usize,
    /// How many are short: three for each range of tones.
    short: usize,
    /// The tables for three ranges of pairs, and how many bands the ranges have.
    tables: [u8; 3],
    ranges: [u8; 3],
    /// How much softer each of three short blocks is.
    softer: [u8; 3],
    /// Whether high tones are louder than written.
    is_raised: bool,
    /// How much a step of a band's gain is.
    step: u32,
    has_second_table: bool,
    /// Which gains are those of the first half of the frame.
    same: u32,
}

/// Reads what stands before the sound of a frame, and gives how many bytes of the frames before belong to it.
pub(super) fn read_parts(bits: &mut High, header: &Header, parts: &mut Vec<Part>) -> Option<usize> {
    let channels = usize::from(header.channels);
    parts.clear();
    let (before, mut same) = if header.is_first {
        let before = bits.bits(9);
        // Private bits come between.
        bits.bits(if channels == 1 { 5 } else { 3 });
        (before, bits.bits(4 * channels as u32) << (8 - 4 * channels))
    } else {
        let before = bits.bits(8);
        bits.bits(channels as u32);
        (before, 0)
    };
    for index in 0..channels * header.halves() {
        let is_second = index >= channels;
        let length = bits.bits(12) as usize;
        let pairs = bits.bits(9) as usize;
        if pairs > 288 {
            return None;
        }
        let gain = bits.bits(8) as i32;
        let sizes = bits.bits(if header.is_first { 4 } else { 9 });
        let mut part = Part {
            length,
            pairs,
            gain,
            sizes,
            block: 0,
            is_mixed: false,
            widths: &LONG[header.bands],
            long: 22,
            short: 0,
            tables: [0; 3],
            ranges: [0; 3],
            softer: [0; 3],
            is_raised: false,
            step: 0,
            has_second_table: false,
            same: 0,
        };
        if bits.bit() {
            part.block = bits.bits(2) as u8;
            if part.block == 0 {
                return None;
            }
            part.is_mixed = bits.bit();
            part.ranges = [7, 255, 255];
            if part.block == SHORT_BLOCK {
                if part.is_mixed {
                    part.widths = &MIXED[header.bands];
                    (part.long, part.short) = (if header.is_first { 8 } else { 6 }, 30);
                    part.ranges[0] = part.long as u8 - 1;
                } else {
                    part.ranges[0] = 8;
                    part.widths = &SHORT[header.bands];
                    (part.long, part.short) = (0, 39);
                }
            }
            part.tables = [bits.bits(5) as u8, bits.bits(5) as u8, 0];
            part.softer = [(); 3].map(|()| bits.bits(3) as u8);
        } else {
            part.tables = [(); 3].map(|()| bits.bits(5) as u8);
            part.ranges = [bits.bits(4) as u8, bits.bits(3) as u8, 255];
        }
        part.is_raised = if header.is_first {
            bits.bit()
        } else {
            let is_right = index % channels == 1;
            part.sizes >= 500 && !(header.has_places && is_right)
        };
        part.step = bits.bits(1) + 1;
        part.has_second_table = bits.bit();
        if is_second && part.block != SHORT_BLOCK {
            part.same = same >> 4 & 15;
            same <<= 4;
        } else if is_second {
            same <<= 4;
        }
        parts.push(part);
    }
    (!bits.is_over()).then_some(before as usize)
}

/// The gains of bands as they are written. For the right channel, they can also be places between left and right.
pub(super) type Written = [u8; 40];

/// A place between left and right that means none.
const NOWHERE: u8 = 255;

/// Decodes one channel of half a frame, which begins at `start`, and gives where it ends.
pub(super) fn read_lines(
    main: &[u8],
    start: usize,
    header: &Header,
    part: &Part,
    is_right: bool,
    written: &mut Written,
    lines: &mut Lines,
) -> usize {
    let end = start + part.length;
    lines.fill(0.0);
    let Some(bytes) = main.get(..end.div_ceil(8)) else {
        return end;
    };
    let mut bits = High::from(bytes, start);
    let mut gains = [0.0; 40];
    read_gains(&mut bits, header, part, is_right, written, &mut gains);
    read_numbers(&mut bits, end, part, &gains, lines);
    end
}

/// Two to the power of `quarters` / 4.
fn power(quarters: i32) -> f32 {
    let part = [1.0, 1.189_207_1, std::f32::consts::SQRT_2, 1.681_792_8][(quarters & 3) as usize];
    part * f32::from_bits((((quarters >> 2) + 127).clamp(1, 254) as u32) << 23)
}

fn read_gains(
    bits: &mut High,
    header: &Header,
    part: &Part,
    is_right: bool,
    written: &mut Written,
    gains: &mut [f32; 40],
) {
    /// How many bands have gains of the same size, for long, mixed and short blocks. The first row is for MPEG 1.
    #[rustfmt::skip]
    const COUNTS: [[[u8; 4]; 7]; 3] = [
        [[6, 5, 5, 5], [6, 5, 5, 5], [6, 5, 7, 3], [11, 10, 0, 0], [7, 7, 7, 0], [6, 6, 6, 3], [8, 8, 5, 0]],
        [[8, 9, 6, 12], [6, 9, 9, 9], [6, 9, 12, 6], [15, 18, 0, 0], [6, 15, 12, 0], [6, 12, 9, 6], [6, 18, 9, 0]],
        [[9, 9, 6, 12], [9, 9, 9, 9], [9, 9, 12, 6], [18, 18, 0, 0], [12, 12, 12, 0], [12, 9, 9, 6], [15, 12, 9, 0]],
    ];
    /// How many sizes there are for each of the four, in the rows after the first.
    #[rustfmt::skip]
    const SIZES: [[u32; 4]; 6] = [[5, 5, 4, 4], [5, 5, 4, 1], [4, 3, 1, 1], [5, 6, 6, 1], [4, 4, 4, 1], [4, 3, 1, 1]];
    /// The two sizes of MPEG 1.
    #[rustfmt::skip]
    const FIRST: [(u32, u32); 16] = [
        (0, 0), (0, 1), (0, 2), (0, 3), (3, 0), (1, 1), (1, 2), (1, 3),
        (2, 1), (2, 2), (2, 3), (3, 1), (3, 2), (3, 3), (4, 2), (4, 3),
    ];
    let kind = usize::from(part.short > 0) + usize::from(part.long == 0);
    let (row, sizes) = if header.is_first {
        let (low, high) = FIRST[part.sizes as usize & 15];
        (0, [low, low, high, high])
    } else {
        let has_places = header.has_places && is_right;
        let mut rest = part.sizes >> u32::from(has_places);
        let mut row = if has_places { 3 } else { 0 };
        while row < 5 && rest >= SIZES[row].iter().product() {
            rest -= SIZES[row].iter().product::<u32>();
            row += 1;
        }
        let [a, b, c, d] = SIZES[row];
        let sizes = [
            rest / (b * c * d) % a,
            rest / (c * d) % b,
            rest / d % c,
            rest % d,
        ];
        (row + 1, sizes)
    };
    let mut values = [0; 40];
    let mut at = 0;
    for (index, (count, size)) in COUNTS[kind][row].into_iter().zip(sizes).enumerate() {
        let to = at + usize::from(count);
        if part.same >> (3 - index) & 1 != 0 {
            values[at..to].copy_from_slice(&written[at..to]);
        } else {
            for band in at..to {
                let value = bits.bits(size) as u8;
                values[band] = value;
                // In MPEG 2 the largest number is no place.
                let is_none = !header.is_first && size > 0 && value == (1 << size) - 1;
                written[band] = if is_none { NOWHERE } else { value };
            }
        }
        at = to;
    }
    values[at..].fill(0);

    // Twice as many quarters of a power of two, for each step.
    let mut quarters = values.map(|value| i32::from(value) << part.step);
    if part.short > 0 {
        for (index, quarters) in quarters[part.long..].iter_mut().enumerate() {
            *quarters += i32::from(part.softer[index % 3]) * 8;
        }
    } else if part.is_raised {
        for (quarters, more) in quarters[11..]
            .iter_mut()
            .zip([1, 1, 1, 1, 2, 2, 3, 3, 3, 2])
        {
            *quarters += more << part.step;
        }
    }
    let gain = part.gain - 210 - if header.has_sum { 2 } else { 0 };
    *gains = quarters.map(|quarters| power(gain - quarters));
}

/// Numbers to the power of 4 / 3.
fn powers() -> &'static [f32] {
    static POWERS: OnceLock<Vec<f32>> = OnceLock::new();
    // 15, and what 13 more bits can add.
    POWERS.get_or_init(|| {
        let numbers = (0..15 + (1 << 13)).map(f64::from);
        numbers
            .map(|number| (number * number.cbrt()) as f32)
            .collect()
    })
}

fn read_numbers(bits: &mut High, end: usize, part: &Part, gains: &[f32; 40], lines: &mut Lines) {
    let powers = powers();
    let mut at = 0;
    let mut band = 0;
    let mut band_end = 0;
    let pairs_end = part.pairs * 2;
    for (table, bands) in part.tables.into_iter().zip(part.ranges) {
        let codes = &PAIRS[usize::from(PAIR_TABLES[usize::from(table)])..];
        let more = u32::from(MORE_BITS[usize::from(table)]);
        for _ in 0..=bands {
            if at >= pairs_end {
                break;
            }
            let gain = gains[band];
            band_end = at + usize::from(part.widths[band]);
            band += 1;
            let (pairs, _) = lines[at..band_end.min(pairs_end)].as_chunks_mut::<2>();
            for pair in pairs {
                let mut size = 5;
                let mut code = codes[(bits.look() >> 27) as usize];
                while code < 0 {
                    bits.skip(size);
                    size = u32::from(code as u16 & 7);
                    let next = (bits.look() >> (32 - size)) as usize;
                    code = codes[next + usize::from((code >> 3).unsigned_abs())];
                }
                bits.skip((code >> 8) as u32);
                for (line, number) in pair.iter_mut().zip([code & 15, code >> 4 & 15]) {
                    let mut number = number as usize;
                    if number == 15 && more > 0 {
                        number += bits.bits(more) as usize;
                    }
                    if number > 0 {
                        let value = powers[number] * gain;
                        *line = if bits.bit() { -value } else { value };
                    }
                }
            }
            at = band_end.min(pairs_end);
        }
    }

    let codes: &[u8] = if part.has_second_table {
        &FOURS_B
    } else {
        &FOURS_A
    };
    let mut gain = gains[band.saturating_sub(1)];
    while at < lines.len() {
        let next = bits.look();
        let mut code = codes[(next >> 28) as usize];
        if code & 8 == 0 {
            let more = u32::from(code & 3);
            code = codes[usize::from(code >> 3) + (next << 4 >> (32 - more)) as usize];
        }
        bits.skip(u32::from(code & 7));
        if bits.position() > end || bits.is_over() {
            break;
        }
        for index in 0..4 {
            if at == lines.len() {
                break;
            }
            if at == band_end {
                gain = gains[band];
                band_end += usize::from(part.widths[band]);
                band += 1;
            }
            if code & 128 >> index != 0 {
                lines[at] = if bits.bit() { -gain } else { gain };
            }
            at += 1;
        }
    }
}

/// Makes left and right from what was written: from sum and difference, or from one channel and places.
pub(super) fn undo_stereo(
    header: &Header,
    parts: &[Part],
    written: &Written,
    channels: &mut [Lines; 2],
) {
    let [left, right] = channels;
    if !header.has_places {
        if header.has_sum {
            undo_sum(left, right);
        }
        return;
    }
    // Below the highest tone that the right channel has of its own, there are no places. Each of three short blocks has another
    // highest one.
    let part = &parts[1];
    let bands = part.long + part.short;
    let blocks = if part.short > 0 { 3 } else { 1 };
    // The first band that can have a place.
    let mut free = [0; 3];
    let mut at = 0;
    for (band, width) in part.widths[..bands].iter().enumerate() {
        let to = at + usize::from(*width);
        if right[at..to].iter().any(|line| *line != 0.0) {
            if band < part.long {
                free = [band + 1; 3];
            } else {
                free[(band - part.long) % 3] = band + 1;
            }
        }
        at = to;
    }
    let free_long = free.into_iter().max().unwrap_or_default();
    // The highest band has the place of the one before.
    let mut places = *written;
    for (index, free) in free.into_iter().enumerate().take(blocks) {
        let top = bands - blocks + index;
        places[top] = match top - blocks {
            before if free <= before => places[before],
            _ if header.is_first => 3,
            _ => 0,
        };
    }
    let mut at = 0;
    for (band, width) in part.widths[..bands].iter().enumerate() {
        let to = at + usize::from(*width);
        let (left, right) = (&mut left[at..to], &mut right[at..to]);
        at = to;
        let place = places[band];
        let is_place = if header.is_first {
            place < 7
        } else {
            place < 64
        };
        let free = match band.checked_sub(part.long) {
            Some(band) if part.short > 0 => free[band % 3],
            _ => free_long,
        };
        if band >= free && is_place {
            let (to_left, to_right) = if header.is_first {
                // The tangent of the angle is left to right.
                const TO_LEFT: [f32; 7] = [
                    0.0,
                    0.211_324_87,
                    0.366_025_4,
                    0.5,
                    0.633_974_6,
                    0.788_675_1,
                    1.0,
                ];
                (TO_LEFT[usize::from(place)], TO_LEFT[6 - usize::from(place)])
            } else {
                let step = if part.sizes & 1 != 0 { 2 } else { 1 };
                let softer = power(-(i32::from(place) + 1) / 2 * step);
                if place & 1 != 0 {
                    (softer, 1.0)
                } else {
                    (1.0, softer)
                }
            };
            // What the gain left out for the sum.
            let gain = if header.has_sum {
                std::f32::consts::SQRT_2
            } else {
                1.0
            };
            for (left, right) in left.iter_mut().zip(right) {
                (*left, *right) = (*left * to_left * gain, *left * to_right * gain);
            }
        } else if header.has_sum {
            undo_sum(left, right);
        }
    }
}

fn undo_sum(left: &mut [f32], right: &mut [f32]) {
    for (left, right) in left.iter_mut().zip(right) {
        (*left, *right) = (*left + *right, *left - *right);
    }
}

/// Puts the tones of three short blocks beside each other: one of each, then the next of each.
pub(super) fn reorder(part: &Part, lines: &mut Lines) {
    let source = *lines;
    let mut at: usize = part.widths[..part.long]
        .iter()
        .map(|width| usize::from(*width))
        .sum();
    let (blocks, _) = part.widths[part.long..part.long + part.short].as_chunks::<3>();
    for [width, ..] in blocks {
        let width = usize::from(*width);
        for index in 0..width {
            for block in 0..3 {
                lines[at + index * 3 + block] = source[at + block * width + index];
            }
        }
        at += width * 3;
    }
}
