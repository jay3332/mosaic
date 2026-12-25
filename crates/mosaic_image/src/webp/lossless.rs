//! Lossless WebP: pixels as references to earlier ones, after up to four transforms.

use crate::Error;
use crate::bits::{Bits, LITERAL, Table, VALUE};
use crate::sink::Sink;

/// Pixels are numbers with alpha in the highest byte, then red, green, blue.
type Pixel = u32;

const BLACK: Pixel = 0xff00_0000;
/// Alpha and green, or shifted by 8 red and blue.
const ODD_BYTES: u32 = 0xff00_ff00;

/// Reads size and transparency hint from the header.
pub(super) fn size(data: &[u8]) -> Result<(u32, u32, bool), Error> {
    let header: &[u8; 5] = data.first_chunk().ok_or(Error::Truncated)?;
    let bits = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
    if header[0] != 0x2f || bits >> 29 != 0 {
        return Err(Error::Corrupt(
            "the header of the lossless picture is wrong",
        ));
    }
    Ok((
        (bits & 0x3fff) + 1,
        (bits >> 14 & 0x3fff) + 1,
        bits >> 28 & 1 != 0,
    ))
}

/// Decodes a picture into the sink. Without `has_alpha`, what is stored for transparency means nothing.
pub(super) fn decode(data: &[u8], has_alpha: bool, sink: &mut Sink) -> Result<(), Error> {
    let (width, height, _) = size(data)?;
    let opaque = if has_alpha { 0 } else { 255 };
    let mut bytes = crate::zeroed(width as usize * 4)?;
    decode_rows(
        &mut Bits::new(data, 5),
        width as usize,
        height as usize,
        &mut |row| {
            for (out, p) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(row) {
                let [a, r, g, b] = p.to_be_bytes();
                *out = [r, g, b, a | opaque];
            }
            sink.row(&mut bytes);
        },
    )
}

/// Decodes the transparency of a lossy picture, a byte per pixel.
pub(super) fn decode_alpha(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    let (&header, data) = data.split_first().ok_or(Error::Truncated)?;
    let (width, height) = (width as usize, height as usize);
    let mut alpha: Vec<u8> = crate::reserved(width * height)?;
    match header & 3 {
        0 => alpha.extend_from_slice(data.get(..width * height).ok_or(Error::Truncated)?),
        1 => decode_rows(&mut Bits::new(data, 0), width, height, &mut |row| {
            alpha.extend(row.iter().map(|p| (p >> 8) as u8));
        })?,
        _ => {
            return Err(Error::Corrupt(
                "the transparency is compressed in an unknown way",
            ));
        }
    }
    // Each value is stored as the difference to a prediction from its neighbors.
    let kind = header >> 2 & 3;
    if kind == 0 {
        return Ok(alpha);
    }
    let (first, rest) = alpha.split_at_mut(width);
    add_up(0, first);
    let mut above: &[u8] = first;
    for row in rest.chunks_exact_mut(width) {
        match kind {
            1 => add_up(above[0], row),
            2 => {
                for (v, up) in row.iter_mut().zip(above) {
                    *v = v.wrapping_add(*up);
                }
            }
            _ => {
                let (mut left, mut corner) = (above[0], above[0]);
                for (v, &up) in row.iter_mut().zip(above) {
                    let slope = i32::from(left) + i32::from(up) - i32::from(corner);
                    *v = v.wrapping_add(slope.clamp(0, 255) as u8);
                    (left, corner) = (*v, up);
                }
            }
        }
        above = row;
    }
    Ok(alpha)
}

fn add_up(mut last: u8, row: &mut [u8]) {
    for v in row {
        *v = v.wrapping_add(last);
        last = *v;
    }
}

/// One of the changes that make pixels easier to compress. The tiles are squares of `1 << bits` pixels.
enum Transform {
    /// Pixels are differences to a prediction. Each tile has a way to predict.
    Predict {
        bits: u32,
        tiles: Vec<Pixel>,
        above: Vec<Pixel>,
    },
    /// Red and blue are differences to a part of the other colors. Each tile has three factors.
    CrossColor { bits: u32, tiles: Vec<Pixel> },
    /// Red and blue are differences to green.
    SubtractGreen,
    /// Pixels are indices, several in one if there are few colors. `bits` is how often the row has been halved.
    Palette {
        bits: u32,
        width: usize,
        colors: Vec<Pixel>,
    },
}

/// Decodes everything behind the header, and hands out the rows from top to bottom.
fn decode_rows(
    bits: &mut Bits<'_>,
    width: usize,
    height: usize,
    out: &mut dyn FnMut(&[Pixel]),
) -> Result<(), Error> {
    let mut transforms: Vec<Transform> = Vec::new();
    let mut seen = [false; 4];
    let mut stored_width = width;
    loop {
        bits.refill()?;
        if bits.take(1) == 0 {
            break;
        }
        let kind = bits.take(2);
        if std::mem::replace(&mut seen[kind as usize], true) {
            return Err(Error::Corrupt("a transform appears twice"));
        }
        transforms.push(match kind {
            0 | 1 => {
                let size = bits.take(3) + 2;
                let tiles =
                    decode_stream(bits, tiles(stored_width, size), tiles(height, size), false)?;
                if kind == 0 {
                    Transform::Predict {
                        bits: size,
                        tiles,
                        above: crate::zeroed(stored_width)?,
                    }
                } else {
                    Transform::CrossColor { bits: size, tiles }
                }
            }
            2 => Transform::SubtractGreen,
            _ => {
                let count = bits.take(8) as usize + 1;
                let mut colors = decode_stream(bits, count, 1, false)?;
                for i in 1..colors.len() {
                    colors[i] = add(colors[i], colors[i - 1]);
                }
                let bits = [(2, 3), (4, 2), (16, 1)]
                    .iter()
                    .find(|(n, _)| count <= *n)
                    .map_or(0, |(_, bits)| *bits);
                let palette = Transform::Palette {
                    bits,
                    width: stored_width,
                    colors,
                };
                stored_width = tiles(stored_width, bits);
                palette
            }
        });
    }
    let pixels = decode_stream(bits, stored_width, height, true)?;
    // Undone in the opposite order. A palette makes the row longer.
    let mut row: Vec<Pixel> = Vec::with_capacity(width);
    let mut indices: Vec<Pixel> = Vec::new();
    for (y, stored) in pixels.chunks_exact(stored_width).enumerate() {
        row.clear();
        row.extend_from_slice(stored);
        for transform in transforms.iter_mut().rev() {
            match transform {
                Transform::Predict {
                    bits,
                    tiles: modes,
                    above,
                } => {
                    let modes = &modes[(y >> *bits) * tiles(row.len(), *bits)..];
                    predict_row(&mut row, above, modes, *bits, y == 0);
                    above.copy_from_slice(&row);
                }
                Transform::CrossColor {
                    bits,
                    tiles: factors,
                } => {
                    let factors = &factors[(y >> *bits) * tiles(row.len(), *bits)..];
                    for (row, factors) in row.chunks_mut(1 << *bits).zip(factors) {
                        add_cross_color(row, *factors);
                    }
                }
                Transform::SubtractGreen => {
                    for p in &mut row {
                        let green = *p >> 8 & 0xff;
                        *p = add(*p, green << 16 | green);
                    }
                }
                Transform::Palette {
                    bits,
                    width,
                    colors,
                } => {
                    std::mem::swap(&mut row, &mut indices);
                    row.clear();
                    // An index takes 8, 4, 2 or 1 bits, and the first one is in the lowest bits.
                    let (depth, per_pixel) = (8 >> *bits, 1 << *bits);
                    for p in &indices {
                        let green = p >> 8 & 0xff;
                        for i in 0..per_pixel {
                            let index = green >> (i * depth) & ((1 << depth) - 1);
                            row.push(colors.get(index as usize).copied().unwrap_or(0));
                        }
                    }
                    row.truncate(*width);
                }
            }
        }
        out(&row);
    }
    Ok(())
}

fn tiles(pixels: usize, bits: u32) -> usize {
    pixels.div_ceil(1 << bits)
}

/// Adds the four channels, each without carrying over.
#[inline(always)]
fn add(a: Pixel, b: Pixel) -> Pixel {
    let odd = (a & ODD_BYTES).wrapping_add(b & ODD_BYTES) & ODD_BYTES;
    odd | ((a & !ODD_BYTES) + (b & !ODD_BYTES)) & !ODD_BYTES
}

/// The average of each channel, rounded down.
#[inline(always)]
fn average(a: Pixel, b: Pixel) -> Pixel {
    (a & b) + (((a ^ b) & 0xfefe_fefe) >> 1)
}

#[inline(always)]
fn per_channel(f: impl Fn(usize) -> i32) -> Pixel {
    u32::from_be_bytes(std::array::from_fn(|i| f(i).clamp(0, 255) as u8))
}

/// Whichever of left and above is nearer to `left + up - corner`.
#[inline(always)]
fn select(left: Pixel, up: Pixel, corner: Pixel) -> Pixel {
    let distance = |a: Pixel, b: Pixel| -> u32 {
        a.to_be_bytes()
            .into_iter()
            .zip(b.to_be_bytes())
            .map(|(a, b)| u32::from(a.abs_diff(b)))
            .sum()
    };
    if distance(up, corner) < distance(left, corner) {
        left
    } else {
        up
    }
}

fn predict_row(row: &mut [Pixel], above: &[Pixel], modes: &[Pixel], bits: u32, is_first: bool) {
    // The first pixel is predicted from the one above, and the first row from the left.
    let mut left = add(row[0], if is_first { BLACK } else { above[0] });
    row[0] = left;
    if is_first {
        for p in &mut row[1..] {
            left = add(*p, left);
            *p = left;
        }
        return;
    }
    let width = row.len();
    for (tile, mode) in modes.iter().enumerate().take(tiles(width, bits)) {
        let start = (tile << bits).max(1);
        let end = ((tile + 1) << bits).min(width);
        if start >= end {
            break;
        }
        // Right of the last pixel above is the first pixel of this row.
        let after = if end == width { row[0] } else { above[end] };
        let pixels = Span {
            left,
            pixels: &mut row[start..end],
            above: &above[start..end],
            corners: &above[start - 1..end - 1],
            after,
        };
        left = match mode >> 8 & 15 {
            1 => pixels.predict(|left, _, _, _| left),
            2 => pixels.predict(|_, up, _, _| up),
            3 => pixels.predict(|_, _, _, right| right),
            4 => pixels.predict(|_, _, corner, _| corner),
            5 => pixels.predict(|left, up, _, right| average(average(left, right), up)),
            6 => pixels.predict(|left, _, corner, _| average(left, corner)),
            7 => pixels.predict(|left, up, _, _| average(left, up)),
            8 => pixels.predict(|_, up, corner, _| average(corner, up)),
            9 => pixels.predict(|_, up, _, right| average(up, right)),
            10 => pixels.predict(|left, up, corner, right| {
                average(average(left, corner), average(up, right))
            }),
            11 => pixels.predict(|left, up, corner, _| select(left, up, corner)),
            12 => pixels.predict(|left, up, corner, _| {
                let [l, u, c] = [left, up, corner].map(u32::to_be_bytes);
                per_channel(|i| i32::from(l[i]) + i32::from(u[i]) - i32::from(c[i]))
            }),
            13 => pixels.predict(|left, up, corner, _| {
                let [m, c] = [average(left, up), corner].map(u32::to_be_bytes);
                per_channel(|i| i32::from(m[i]) + (i32::from(m[i]) - i32::from(c[i])) / 2)
            }),
            _ => pixels.predict(|_, _, _, _| BLACK),
        };
    }
}

/// The part of a row in one tile, with the pixels around it.
struct Span<'a> {
    left: Pixel,
    pixels: &'a mut [Pixel],
    above: &'a [Pixel],
    corners: &'a [Pixel],
    /// Right of the end of `above`.
    after: Pixel,
}

impl Span<'_> {
    /// Adds predictions that are made from the pixels to the left, above, above left and above right. Returns the last
    /// pixel.
    #[inline(always)]
    fn predict(self, f: impl Fn(Pixel, Pixel, Pixel, Pixel) -> Pixel) -> Pixel {
        let mut left = self.left;
        let right = self.above[1..].iter().chain(std::iter::once(&self.after));
        for (((p, up), corner), right) in self
            .pixels
            .iter_mut()
            .zip(self.above)
            .zip(self.corners)
            .zip(right)
        {
            left = add(*p, f(left, *up, *corner, *right));
            *p = left;
        }
        left
    }
}

fn add_cross_color(row: &mut [Pixel], factors: Pixel) {
    let [_, red_to_blue, green_to_blue, green_to_red] =
        factors.to_be_bytes().map(|b| i32::from(b as i8));
    for p in row {
        let [a, r, g, b] = p.to_be_bytes();
        let part = |factor: i32, color: u8| (factor * i32::from(color as i8)) >> 5;
        let r = r.wrapping_add(part(green_to_red, g) as u8);
        let b = b
            .wrapping_add(part(green_to_blue, g) as u8)
            .wrapping_add(part(red_to_blue, r) as u8);
        *p = u32::from_be_bytes([a, r, g, b]);
    }
}

/// The five codes for a part of the picture.
struct Codes {
    /// Green, or a length, or an index of a recently used color.
    green: Table,
    red: Table,
    blue: Table,
    alpha: Table,
    distance: Table,
}

/// The number of symbols for lengths.
const LENGTHS: usize = 24;
/// The most table entries for all codes of a picture with this many pixels. Encoders use only a small part of it.
fn max_entries(pixels: usize) -> usize {
    pixels
        .saturating_mul(16)
        .saturating_add(1 << 22)
        .min(1 << 24)
}

fn literal(symbol: u32) -> u32 {
    LITERAL | symbol << VALUE
}

/// Reads one code.
fn read_code(bits: &mut Bits<'_>, symbols: usize) -> Result<Table, Error> {
    const ORDER: [u8; 19] = [
        17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];
    const WRONG: Error = Error::Corrupt("the code lengths are wrong");
    let mut lens = vec![0u8; symbols];
    bits.refill()?;
    if bits.take(1) == 1 {
        // One or two symbols.
        let two = bits.take(1) == 1;
        let size = if bits.take(1) == 1 { 8 } else { 1 };
        *lens.get_mut(bits.take(size) as usize).ok_or(WRONG)? = 1;
        if two {
            *lens.get_mut(bits.take(8) as usize).ok_or(WRONG)? = 1;
        }
        return table(&lens);
    }

    let count = bits.take(4) as usize + 4;
    let mut code_lens = [0u8; 19];
    for &i in &ORDER[..count] {
        bits.refill()?;
        code_lens[usize::from(i)] = bits.take(3) as u8;
    }
    let code = table(&code_lens)?;
    bits.refill()?;
    let mut left = symbols;
    if bits.take(1) == 1 {
        let size = 2 + 2 * bits.take(3);
        left = 2 + bits.take(size) as usize;
        if left > symbols {
            return Err(WRONG);
        }
    }
    let mut last = 8;
    let mut i = 0;
    while i < symbols && left > 0 {
        left -= 1;
        bits.refill()?;
        let entry = code.find(bits.peek())?;
        bits.skip(entry);
        let (value, repeat) = match entry >> VALUE {
            16 => (last, 3 + bits.take(2) as usize),
            17 => (0, 3 + bits.take(3) as usize),
            18 => (0, 11 + bits.take(7) as usize),
            len => {
                if len > 0 {
                    last = len as u8;
                }
                (len as u8, 1)
            }
        };
        lens.get_mut(i..i + repeat).ok_or(WRONG)?.fill(value);
        i += repeat;
    }
    table(&lens)
}

/// The table for a code. A single symbol takes no bits.
fn table(lens: &[u8]) -> Result<Table, Error> {
    let mut used = lens.iter().enumerate().filter(|(_, len)| **len > 0);
    let longest = lens.iter().copied().max().unwrap_or(0);
    if let (Some((symbol, _)), None) = (used.next(), used.next()) {
        return Ok(Table::single(literal(symbol as u32)));
    }
    let mut table = Table::new(u32::from(longest).min(8));
    if !table.build(lens, literal)? {
        return Err(Error::Corrupt("a code has too few symbols"));
    }
    Ok(table)
}

/// The most recently used colors, by a hash.
struct Cache {
    colors: Vec<Pixel>,
    bits: u32,
}

impl Cache {
    #[inline(always)]
    fn insert(&mut self, color: Pixel) {
        let index = color.wrapping_mul(0x1e35_a7bd) >> (32 - self.bits);
        self.colors[index as usize] = color;
    }
}

/// Decodes a rectangle of pixels, or of numbers that are stored like pixels. Only the picture itself (`is_picture`) can have
/// different codes in different tiles.
fn decode_stream(
    bits: &mut Bits<'_>,
    width: usize,
    height: usize,
    is_picture: bool,
) -> Result<Vec<Pixel>, Error> {
    bits.refill()?;
    let mut cache = None;
    if bits.take(1) == 1 {
        let size = bits.take(4);
        if !(1..=11).contains(&size) {
            return Err(Error::Corrupt("the size of the color cache is wrong"));
        }
        cache = Some(Cache {
            colors: vec![0; 1 << size],
            bits: size,
        });
    }
    // Which codes each tile uses, and how large tiles are.
    let mut groups = Vec::new();
    let mut tile_bits = 0;
    if is_picture && bits.take(1) == 1 {
        tile_bits = bits.take(3) + 2;
        groups = decode_stream(
            bits,
            tiles(width, tile_bits),
            tiles(height, tile_bits),
            false,
        )?;
        groups.iter_mut().for_each(|p| *p = *p >> 8 & 0xffff);
    }
    // A file can have codes that no tile uses. They are read, but not kept.
    let count = groups.iter().max().map_or(1, |max| *max as usize + 1);
    let mut places = vec![u32::MAX; count];
    match groups.is_empty() {
        true => places[0] = 0,
        false => groups.iter().for_each(|group| places[*group as usize] = 0),
    }
    let mut codes = Vec::new();
    let mut entries = 0;
    let cached = cache.as_ref().map_or(0, |c| c.colors.len());
    for place in &mut places {
        let group = Codes {
            green: read_code(bits, 256 + LENGTHS + cached)?,
            red: read_code(bits, 256)?,
            blue: read_code(bits, 256)?,
            alpha: read_code(bits, 256)?,
            distance: read_code(bits, 40)?,
        };
        if *place != 0 {
            continue;
        }
        // A small file can describe very many large codes.
        let Codes {
            green,
            red,
            blue,
            alpha,
            distance,
        } = &group;
        let tables = [green, red, blue, alpha, distance];
        entries += tables.map(|t| t.entries.len()).iter().sum::<usize>();
        if entries > max_entries(width * height) {
            return Err(Error::TooLarge);
        }
        *place = codes.len() as u32;
        codes.push(Codes {
            green: group.green.finished(),
            red: group.red.finished(),
            blue: group.blue.finished(),
            alpha: group.alpha.finished(),
            distance: group.distance.finished(),
        });
    }
    groups
        .iter_mut()
        .for_each(|group| *group = places[*group as usize]);

    let len = width * height;
    let mut pixels: Vec<Pixel> = crate::zeroed(len)?;
    let tiles_across = tiles(width, tile_bits);
    // If there is one color for everything, no bits are left to read.
    let mut at = 0;
    let (mut x, mut y) = (0, 0);
    let mut current = &codes[0];
    while at < len {
        if !groups.is_empty() {
            let group = groups[(y >> tile_bits) * tiles_across + (x >> tile_bits)];
            current = &codes[group as usize];
        }
        // Up to here the same codes are used.
        let end = if groups.is_empty() {
            len
        } else {
            at + ((x | ((1 << tile_bits) - 1)) + 1).min(width) - x
        };
        let mut done = at;
        while done < end {
            bits.refill()?;
            let entry = current.green.find(bits.peek())?;
            bits.skip(entry);
            let symbol = entry >> VALUE;
            if symbol < 256 {
                let red = current.red.find(bits.peek())?;
                bits.skip(red);
                let blue = current.blue.find(bits.peek())?;
                bits.skip(blue);
                if current.alpha.bits > 0 {
                    bits.refill()?;
                }
                let alpha = current.alpha.find(bits.peek())?;
                bits.skip(alpha);
                let color =
                    (alpha >> VALUE) << 24 | (red >> VALUE) << 16 | symbol << 8 | blue >> VALUE;
                pixels[done] = color;
                if let Some(cache) = &mut cache {
                    cache.insert(color);
                }
                done += 1;
            } else if symbol < 256 + LENGTHS as u32 {
                let len = read_number(bits, symbol - 256) as usize;
                let entry = current.distance.find(bits.peek())?;
                bits.skip(entry);
                bits.refill()?;
                let distance = plane_distance(read_number(bits, entry >> VALUE), width);
                if distance > done || len > pixels.len() - done {
                    return Err(Error::Corrupt("a copy goes beyond the picture"));
                }
                if distance == 1 {
                    let color = pixels[done - 1];
                    pixels[done..done + len].fill(color);
                } else if distance >= len {
                    pixels.copy_within(done - distance..done - distance + len, done);
                } else {
                    for i in done..done + len {
                        pixels[i] = pixels[i - distance];
                    }
                }
                if let Some(cache) = &mut cache {
                    pixels[done..done + len]
                        .iter()
                        .for_each(|p| cache.insert(*p));
                }
                done += len;
            } else {
                let index = (symbol - 256) as usize - LENGTHS;
                let cache = cache
                    .as_mut()
                    .ok_or(Error::Corrupt("the color cache is missing"))?;
                let color = *cache
                    .colors
                    .get(index)
                    .ok_or(Error::Corrupt("the color cache is too small"))?;
                pixels[done] = color;
                cache.insert(color);
                done += 1;
            }
        }
        // A copy can go on into other tiles and rows.
        x += done - at;
        at = done;
        y += x / width;
        x %= width;
    }
    Ok(pixels)
}

/// A length or distance from its symbol and the bits that follow.
#[inline(always)]
fn read_number(bits: &mut Bits<'_>, symbol: u32) -> u32 {
    if symbol < 4 {
        return symbol + 1;
    }
    let extra = (symbol - 2) >> 1;
    ((2 + (symbol & 1)) << extra) + bits.take(extra) + 1
}

/// Small numbers mean pixels that are near in the picture, sorted by how far they are.
fn plane_distance(number: u32, width: usize) -> usize {
    /// Rows up, and eight minus the columns to the left.
    const NEAR: [u8; 120] = [
        0x18, 0x07, 0x17, 0x19, 0x28, 0x06, 0x27, 0x29, 0x16, 0x1a, 0x26, 0x2a, 0x38, 0x05, 0x37,
        0x39, 0x15, 0x1b, 0x36, 0x3a, 0x25, 0x2b, 0x48, 0x04, 0x47, 0x49, 0x14, 0x1c, 0x35, 0x3b,
        0x46, 0x4a, 0x24, 0x2c, 0x58, 0x45, 0x4b, 0x34, 0x3c, 0x03, 0x57, 0x59, 0x13, 0x1d, 0x56,
        0x5a, 0x23, 0x2d, 0x44, 0x4c, 0x55, 0x5b, 0x33, 0x3d, 0x68, 0x02, 0x67, 0x69, 0x12, 0x1e,
        0x66, 0x6a, 0x22, 0x2e, 0x54, 0x5c, 0x43, 0x4d, 0x65, 0x6b, 0x32, 0x3e, 0x78, 0x01, 0x77,
        0x79, 0x53, 0x5d, 0x11, 0x1f, 0x64, 0x6c, 0x42, 0x4e, 0x76, 0x7a, 0x21, 0x2f, 0x75, 0x7b,
        0x31, 0x3f, 0x63, 0x6d, 0x52, 0x5e, 0x00, 0x74, 0x7c, 0x41, 0x4f, 0x10, 0x20, 0x62, 0x6e,
        0x30, 0x73, 0x7d, 0x51, 0x5f, 0x40, 0x72, 0x7e, 0x61, 0x6f, 0x50, 0x71, 0x7f, 0x60, 0x70,
    ];
    let Some(near) = NEAR.get(number as usize - 1) else {
        return number as usize - NEAR.len();
    };
    let (rows, columns) = (usize::from(near >> 4), usize::from(near & 15));
    (rows * width + 8).saturating_sub(columns).max(1)
}
