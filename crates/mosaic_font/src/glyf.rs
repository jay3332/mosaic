//! The outlines of TrueType, and how WOFF2 writes them: each kind of number by itself, which can be compressed better.

use crate::bytes::{Reader, u16_at};

/// Flags of a point.
const ON_CURVE: u8 = 1;
const SHORT_X: u8 = 2;
const SHORT_Y: u8 = 4;
const REPEAT: u8 = 8;
/// The number is positive if it is short, and otherwise the same as the one before.
const SAME_X: u8 = 16;
const SAME_Y: u8 = 32;
const OVERLAPS: u8 = 64;

/// Flags of a part of a glyph that is made of others.
const WORDS: u16 = 1;
const SCALE: u16 = 8;
const MORE_PARTS: u16 = 32;
const TWO_SCALES: u16 = 64;
const MATRIX: u16 = 128;
const HAS_CODE: u16 = 256;

/// The number of outlines that says that a glyph is made of others.
const MADE_OF_OTHERS: u16 = 0xFFFF;

/// Most glyphs of a font.
const MOST_GLYPHS: usize = 0xFFFF;

/// The tables `glyf` and `loca`.
pub(crate) struct Outlines {
    pub glyf: Vec<u8>,
    pub loca: Vec<u8>,
    /// `loca` has four bytes for each place, and not two.
    pub is_long: bool,
    /// The left end of each glyph.
    pub left: Vec<i16>,
}

/// What a `glyf` of WOFF2 has one after the other.
struct Streams<'a> {
    contours: Reader<'a>,
    points: Reader<'a>,
    flags: Reader<'a>,
    /// Places of points, and lengths of code.
    places: Reader<'a>,
    parts: Reader<'a>,
    boxes: Reader<'a>,
    code: Reader<'a>,
}

/// Which glyphs something is true for, one bit for each.
fn is_in(bits: &[u8], glyph: usize) -> bool {
    bits.get(glyph / 8)
        .is_some_and(|byte| byte & (0x80 >> (glyph % 8)) != 0)
}

/// A number that mostly fits into a byte.
pub(crate) fn short(from: &mut Reader<'_>) -> Option<u16> {
    match from.u8()? {
        253 => from.u16(),
        254 => Some(506 + u16::from(from.u8()?)),
        255 => Some(253 + u16::from(from.u8()?)),
        small => Some(small.into()),
    }
}

fn put_short(number: u16, out: &mut Vec<u8>) {
    match number {
        0..253 => out.push(number as u8),
        253..506 => out.extend([255, (number - 253) as u8]),
        506..762 => out.extend([254, (number - 506) as u8]),
        _ => {
            out.push(253);
            out.extend(number.to_be_bytes());
        }
    }
}

/// Makes the two tables from what WOFF2 has.
pub(crate) fn from_streams(data: &[u8]) -> Option<Outlines> {
    let mut head = Reader(data);
    head.u16()?;
    let has_overlaps = head.u16()? & 1 != 0;
    let count = usize::from(head.u16()?);
    head.u16()?;
    let mut sizes = [0; 7];
    for size in &mut sizes {
        *size = head.size()?;
    }
    let mut next = |at: usize| head.take(sizes[at]).map(Reader);
    let mut from = Streams {
        contours: next(0)?,
        points: next(1)?,
        flags: next(2)?,
        places: next(3)?,
        parts: next(4)?,
        boxes: next(5)?,
        code: next(6)?,
    };
    let overlaps = if has_overlaps {
        head.take(count.div_ceil(8))?
    } else {
        &[]
    };
    let has_box = from.boxes.take(count.div_ceil(32) * 4)?;
    let mut glyf = Vec::with_capacity(data.len());
    let mut places = Vec::with_capacity(count + 1);
    let mut left = Vec::with_capacity(count);
    let mut points = Vec::new();
    for glyph in 0..count {
        places.push(glyf.len());
        let contours = from.contours.u16()?;
        let given = if is_in(has_box, glyph) {
            Some(from.boxes.take(8)?)
        } else {
            None
        };
        let start = glyf.len();
        match contours {
            // There is nothing to put into a box.
            0 if given.is_some() => return None,
            0 => {
                left.push(0);
                continue;
            }
            MADE_OF_OTHERS => {
                glyf.extend(contours.to_be_bytes());
                glyf.extend(given?);
                let (len, has_code) = parts(from.parts)?;
                glyf.extend(from.parts.take(len)?);
                if has_code {
                    let len = short(&mut from.places)?;
                    glyf.extend(len.to_be_bytes());
                    glyf.extend(from.code.take(len.into())?);
                }
            }
            0x8000.. => return None,
            _ => {
                glyf.extend(contours.to_be_bytes());
                let place_of_box = glyf.len();
                glyf.extend(given.unwrap_or(&[0; 8]));
                let mut all = 0_u16;
                for _ in 0..contours {
                    // Each has the number of its last point.
                    all = all.checked_add(short(&mut from.points)?)?;
                    glyf.extend(all.wrapping_sub(1).to_be_bytes());
                }
                read_points(&mut from, all, &mut points)?;
                let code = short(&mut from.places)?;
                glyf.extend(code.to_be_bytes());
                glyf.extend(from.code.take(code.into())?);
                if given.is_none() {
                    let around = around(&points).map(i16::to_be_bytes);
                    glyf[place_of_box..place_of_box + 8].copy_from_slice(around.as_flattened());
                }
                put_points(&points, is_in(overlaps, glyph), &mut glyf);
            }
        }
        left.push(u16_at(&glyf, start + 2)? as i16);
        glyf.resize(glyf.len().next_multiple_of(4), 0);
    }
    places.push(glyf.len());
    let is_long = glyf.len() > 0x1_FFFE;
    let mut loca = Vec::new();
    for place in places {
        if is_long {
            loca.extend((place as u32).to_be_bytes());
        } else {
            loca.extend(((place / 2) as u16).to_be_bytes());
        }
    }
    Some(Outlines {
        glyf,
        loca,
        is_long,
        left,
    })
}

/// How many bytes the parts of a glyph have, and whether there is code for them.
fn parts(mut from: Reader<'_>) -> Option<(usize, bool)> {
    let all = from.0.len();
    let mut has_code = false;
    loop {
        let flags = from.u16()?;
        let mut rest = if flags & WORDS != 0 { 6 } else { 4 };
        if flags & SCALE != 0 {
            rest += 2;
        } else if flags & TWO_SCALES != 0 {
            rest += 4;
        } else if flags & MATRIX != 0 {
            rest += 8;
        }
        from.take(rest)?;
        has_code |= flags & HAS_CODE != 0;
        if flags & MORE_PARTS == 0 {
            return Some((all - from.0.len(), has_code));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Point {
    x: i16,
    y: i16,
    is_on: bool,
}

/// The smallest box with all points: left, bottom, right, top.
fn around(points: &[Point]) -> [i16; 4] {
    let xs = || points.iter().map(|point| point.x);
    let ys = || points.iter().map(|point| point.y);
    [xs().min(), ys().min(), xs().max(), ys().max()].map(Option::unwrap_or_default)
}

fn read_points(from: &mut Streams<'_>, count: u16, points: &mut Vec<Point>) -> Option<()> {
    points.clear();
    let flags = from.flags.take(count.into())?;
    let (mut x, mut y) = (0_i16, 0_i16);
    for flag in flags {
        let is_on = flag & 0x80 == 0;
        let flag = i32::from(flag & 0x7F);
        let sign = |bit: i32, n: i32| if flag >> bit & 1 == 0 { -n } else { n };
        let mut next = || from.places.u8().map(i32::from);
        let first = next()?;
        let (dx, dy) = match flag {
            0..10 => (0, sign(0, ((flag & 14) << 7) + first)),
            10..20 => (sign(0, (((flag - 10) & 14) << 7) + first), 0),
            20..84 => {
                let kind = flag - 20;
                (
                    sign(0, 1 + (kind & 0x30) + (first >> 4)),
                    sign(1, 1 + ((kind & 0xC) << 2) + (first & 15)),
                )
            }
            84..120 => {
                let kind = flag - 84;
                (
                    sign(0, 1 + ((kind / 12) << 8) + first),
                    sign(1, 1 + (((kind % 12) >> 2) << 8) + next()?),
                )
            }
            120..124 => {
                let middle = next()?;
                (
                    sign(0, (first << 4) + (middle >> 4)),
                    sign(1, ((middle & 15) << 8) + next()?),
                )
            }
            _ => {
                let x = (first << 8) + next()?;
                (sign(0, x), sign(1, (next()? << 8) + next()?))
            }
        };
        // Damaged fonts run over, and look like it.
        x = x.wrapping_add(dx as i16);
        y = y.wrapping_add(dy as i16);
        points.push(Point { x, y, is_on });
    }
    Some(())
}

/// Writes the points of a glyph as `glyf` has them: the flags, then all x, then all y.
fn put_points(points: &[Point], overlaps: bool, out: &mut Vec<u8>) {
    let mut numbers = [Vec::new(), Vec::new()];
    let mut before = Point {
        x: 0,
        y: 0,
        is_on: false,
    };
    // The last flag, and how often it was repeated.
    let mut last: Option<(u8, u8)> = None;
    for (at, point) in points.iter().enumerate() {
        let mut flag = if point.is_on { ON_CURVE } else { 0 };
        if at == 0 && overlaps {
            flag |= OVERLAPS;
        }
        let steps = [
            (point.x.wrapping_sub(before.x), SHORT_X, SAME_X),
            (point.y.wrapping_sub(before.y), SHORT_Y, SAME_Y),
        ];
        for ((step, is_short, is_same), numbers) in steps.into_iter().zip(&mut numbers) {
            if step == 0 {
                flag |= is_same;
            } else if let Ok(small) = u8::try_from(step.unsigned_abs()) {
                flag |= is_short | if step > 0 { is_same } else { 0 };
                numbers.push(small);
            } else {
                numbers.extend(step.to_be_bytes());
            }
        }
        before = *point;
        match &mut last {
            Some((known, times)) if *known == flag && *times < 255 => {
                *times += 1;
                if *times == 1 {
                    if let Some(written) = out.last_mut() {
                        *written |= REPEAT;
                    }
                    out.push(1);
                } else if let Some(written) = out.last_mut() {
                    *written = *times;
                }
            }
            _ => {
                out.push(flag);
                last = Some((flag, 0));
            }
        }
    }
    let [xs, ys] = numbers;
    out.extend(xs);
    out.extend(ys);
}

/// Makes what WOFF2 has from the two tables, and the left end of each glyph. `None` if they aren't as they should be.
pub(crate) fn to_streams(
    glyf: &[u8],
    loca: &[u8],
    is_long: bool,
    count: usize,
) -> Option<(Vec<u8>, Vec<i16>)> {
    if count > MOST_GLYPHS {
        return None;
    }
    let place = |glyph: usize| {
        if is_long {
            crate::bytes::u32_at(loca, glyph * 4).map(|at| at as usize)
        } else {
            u16_at(loca, glyph * 2).map(|at| usize::from(at) * 2)
        }
    };
    let mut out: [Vec<u8>; 7] = Default::default();
    let mut has_box = vec![0; count.div_ceil(32) * 4];
    let mut overlaps = vec![0; count.div_ceil(8)];
    let mut left = Vec::with_capacity(count);
    let mut points = Vec::new();
    for glyph in 0..count {
        let [contours, lengths, flags, places, all_parts, boxes, code] = &mut out;
        let (start, end) = (place(glyph)?, place(glyph + 1)?);
        let mut data = Reader(glyf.get(start..end)?);
        let bit = 0x80 >> (glyph % 8);
        let kind = if data.0.is_empty() { 0 } else { data.u16()? };
        contours.extend(kind.to_be_bytes());
        if kind == 0 {
            left.push(0);
            continue;
        }
        let own = data.take(8)?;
        left.push(u16_at(own, 0)? as i16);
        if kind == MADE_OF_OTHERS {
            has_box[glyph / 8] |= bit;
            boxes.extend(own);
            let (len, has_code) = parts(data)?;
            all_parts.extend(data.take(len)?);
            if has_code {
                let len = data.u16()?;
                put_short(len, places);
                code.extend(data.take(len.into())?);
            }
            continue;
        }
        if kind >= 0x8000 {
            return None;
        }
        let mut all = 0_u16;
        for _ in 0..kind {
            let next = data.u16()?.checked_add(1)?;
            put_short(next.checked_sub(all)?, lengths);
            all = next;
        }
        let len = data.u16()?;
        let own_code = data.take(len.into())?;
        if parse_points(data, all, &mut points)? {
            overlaps[glyph / 8] |= bit;
        }
        if own != around(&points).map(i16::to_be_bytes).as_flattened() {
            has_box[glyph / 8] |= bit;
            boxes.extend(own);
        }
        encode_points(&points, flags, places);
        put_short(len, places);
        code.extend(own_code);
    }
    let has_overlaps = overlaps.iter().any(|byte| *byte != 0);
    has_box.append(&mut out[5]);
    out[5] = has_box;
    let mut data = Vec::new();
    for number in [0, has_overlaps.into(), count as u16, is_long.into()] {
        data.extend(u16::to_be_bytes(number));
    }
    for stream in &out {
        data.extend(u32::try_from(stream.len()).ok()?.to_be_bytes());
    }
    out.iter().for_each(|stream| data.extend(stream));
    if has_overlaps {
        data.extend(overlaps);
    }
    Some((data, left))
}

/// Reads the points of a glyph, and gives whether its outlines may overlap.
fn parse_points(mut data: Reader<'_>, count: u16, points: &mut Vec<Point>) -> Option<bool> {
    points.clear();
    let count = usize::from(count);
    let mut flags = Vec::with_capacity(count);
    while flags.len() < count {
        let flag = data.u8()?;
        let times = if flag & REPEAT != 0 { data.u8()? } else { 0 };
        let times = (1 + usize::from(times)).min(count - flags.len());
        flags.resize(flags.len() + times, flag);
    }
    let mut numbers = |is_short: u8, is_same: u8| {
        let mut at = 0_i16;
        let all = flags.iter().map(|flag| {
            let step = match (flag & is_short != 0, flag & is_same != 0) {
                (true, true) => i16::from(data.u8()?),
                (true, false) => -i16::from(data.u8()?),
                (false, true) => 0,
                (false, false) => data.i16()?,
            };
            at = at.wrapping_add(step);
            Some(at)
        });
        all.collect::<Option<Vec<i16>>>()
    };
    let xs = numbers(SHORT_X, SAME_X)?;
    let ys = numbers(SHORT_Y, SAME_Y)?;
    let all = xs.into_iter().zip(ys).zip(&flags);
    points.extend(all.map(|((x, y), flag)| Point {
        x,
        y,
        is_on: flag & ON_CURVE != 0,
    }));
    Some(flags.first().is_some_and(|flag| flag & OVERLAPS != 0))
}

fn encode_points(points: &[Point], flags: &mut Vec<u8>, places: &mut Vec<u8>) {
    let (mut last_x, mut last_y) = (0_i16, 0_i16);
    for point in points {
        let (dx, dy) = (point.x.wrapping_sub(last_x), point.y.wrapping_sub(last_y));
        (last_x, last_y) = (point.x, point.y);
        let (x, y) = (dx.unsigned_abs(), dy.unsigned_abs());
        let (right, up) = (u16::from(dx >= 0), u16::from(dy >= 0));
        let both = right + 2 * up;
        let flag = if x == 0 && y < 1280 {
            places.push(y as u8);
            ((y & 0xF00) >> 7) + up
        } else if y == 0 && x < 1280 {
            places.push(x as u8);
            10 + ((x & 0xF00) >> 7) + right
        } else if (1..65).contains(&x) && (1..65).contains(&y) {
            let (x, y) = (x - 1, y - 1);
            places.push(((x & 15) << 4 | y & 15) as u8);
            20 + (x & 0x30) + ((y & 0x30) >> 2) + both
        } else if (1..769).contains(&x) && (1..769).contains(&y) {
            let (x, y) = (x - 1, y - 1);
            places.extend([x as u8, y as u8]);
            84 + 12 * (x >> 8) + ((y >> 8) << 2) + both
        } else if x < 4096 && y < 4096 {
            places.extend([(x >> 4) as u8, ((x & 15) << 4 | y >> 8) as u8, y as u8]);
            120 + both
        } else {
            places.extend(x.to_be_bytes());
            places.extend(y.to_be_bytes());
            124 + both
        };
        flags.push(flag as u8 | if point.is_on { 0 } else { 0x80 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_numbers() {
        for number in 0..=u16::MAX {
            let mut out = Vec::new();
            put_short(number, &mut out);
            assert_eq!(short(&mut Reader(&out)), Some(number));
        }
    }

    #[test]
    fn steps_of_every_size() {
        let sizes = [
            0, 1, 2, 64, 65, 255, 256, 768, 769, 1279, 1280, 4095, 4096, 32767,
        ];
        let sizes = sizes.iter().flat_map(|n| [*n, -n]);
        let mut points = Vec::new();
        for dx in sizes.clone() {
            for dy in sizes.clone() {
                let last = points.last().copied();
                let last = last.unwrap_or(Point {
                    x: 0,
                    y: 0,
                    is_on: true,
                });
                points.push(Point {
                    x: last.x.wrapping_add(dx),
                    y: last.y.wrapping_add(dy),
                    is_on: !last.is_on,
                });
            }
        }
        let count = points.len() as u16;
        let (mut flags, mut places) = (Vec::new(), Vec::new());
        encode_points(&points, &mut flags, &mut places);
        let nothing = Reader(&[]);
        let mut from = Streams {
            contours: nothing,
            points: nothing,
            flags: Reader(&flags),
            places: Reader(&places),
            parts: nothing,
            boxes: nothing,
            code: nothing,
        };
        let mut found = Vec::new();
        read_points(&mut from, count, &mut found).unwrap();
        assert_eq!(found, points);
        assert!(from.places.0.is_empty());

        let mut plain = Vec::new();
        put_points(&points, true, &mut plain);
        assert_eq!(parse_points(Reader(&plain), count, &mut found), Some(true));
        assert_eq!(found, points);
    }
}
