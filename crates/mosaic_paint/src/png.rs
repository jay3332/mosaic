//! PNG files, for tests and tools.

use std::fmt;

use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use crate::pixmap::Pixmap;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
/// The largest side of a picture to read.
const MAX_SIDE: u32 = 32_768;
/// The most pixels of a picture to read.
const MAX_PIXELS: u64 = 1 << 28;

/// Why a file can't be read as a PNG picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum PngError {
    /// The file doesn't start like a PNG file.
    NotPng,
    /// The file ends too early.
    Truncated,
    /// A part of the file doesn't match its checksum.
    Checksum,
    /// The file breaks a rule of the format; the text says where.
    Invalid(&'static str),
    /// The picture is larger than 32768 pixels on a side, or than 2^28 pixels.
    TooLarge,
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPng => f.write_str("this is not a PNG file"),
            Self::Truncated => f.write_str("the PNG file ends too early"),
            Self::Checksum => f.write_str("a checksum in the PNG file is wrong"),
            Self::Invalid(what) => write!(f, "the PNG file has an invalid {what}"),
            Self::TooLarge => f.write_str("the PNG picture is too large"),
        }
    }
}

impl std::error::Error for PngError {}

const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = (c >> 1) ^ (0xedb8_8320 * (c & 1));
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc(bytes: &[u8]) -> u32 {
    let step = |c: u32, &b: &u8| (c >> 8) ^ CRC[((c ^ u32::from(b)) & 255) as usize];
    !bytes.iter().fold(!0, step)
}

/// The predictor of the last filter: whichever of left, above and above left is closest to left + above - above left.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (x, y, z) = (i16::from(a), i16::from(b), i16::from(c));
    let (da, db, dc) = ((y - z).abs(), (x - z).abs(), (x + y - 2 * z).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

fn predict(filter: u8, left: u8, above: u8, corner: u8) -> u8 {
    match filter {
        0 => 0,
        1 => left,
        2 => above,
        3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
        _ => paeth(left, above, corner),
    }
}

/// Writes a picture as a PNG file, without an alpha channel if everything is opaque, and with a palette if it has at most 256 colors.
///
/// Reading it again gives exactly the same pixels.
pub fn encode(pixmap: &Pixmap) -> Vec<u8> {
    let opaque = pixmap.pixels().iter().all(|p| p >> 24 == 255);
    let numbered = if opaque { numbered(pixmap) } else { None };
    let (color, data, palette) = match numbered {
        Some((data, palette)) => (3, data, palette),
        None if opaque => (2, filtered::<3>(pixmap), Vec::new()),
        None => (6, filtered::<4>(pixmap), Vec::new()),
    };
    let mut out = SIGNATURE.to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let crc = crc(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&pixmap.width().to_be_bytes());
    header.extend_from_slice(&pixmap.height().to_be_bytes());
    header.extend_from_slice(&[8, color, 0, 0, 0]);
    chunk(b"IHDR", &header);
    if !palette.is_empty() {
        chunk(b"PLTE", &palette);
    }
    chunk(b"IDAT", &compress_to_vec_zlib(&data, 4));
    chunk(b"IEND", &[]);
    out
}

/// Rows with the number of a color for each pixel, and red, green and blue of each color. Nothing if there are more than 256 colors.
fn numbered(pixmap: &Pixmap) -> Option<(Vec<u8>, Vec<u8>)> {
    const PLACES: usize = 1024;
    let width = pixmap.width().max(1) as usize;
    let mut palette = Vec::new();
    let mut places: [Option<(u32, u8)>; PLACES] = [None; PLACES];
    let mut data = Vec::with_capacity((width + 1) * pixmap.height() as usize);
    let mut above: &[u32] = &[];
    let mut last = None;
    for pixels in pixmap.pixels().chunks_exact(width) {
        if pixels == above {
            data.push(2);
            data.resize(data.len() + width, 0);
            continue;
        }
        above = pixels;
        data.push(0);
        for pixel in pixels {
            let number = match last {
                Some((known, number)) if known == *pixel => number,
                _ => {
                    let mut place = (pixel.wrapping_mul(0x9e37_79b1) >> 22) as usize;
                    loop {
                        match places[place] {
                            Some((known, number)) if known == *pixel => break number,
                            Some(_) => place = (place + 1) % PLACES,
                            None => {
                                let number = u8::try_from(palette.len() / 3).ok()?;
                                palette.extend_from_slice(&pixel.to_le_bytes()[..3]);
                                places[place] = Some((*pixel, number));
                                break number;
                            }
                        }
                    }
                }
            };
            last = Some((*pixel, number));
            data.push(number);
        }
    }
    Some((data, palette))
}

/// Leaves what a filter doesn't predict of a row, and says how far that is from nothing in all. `around` is the row itself, and the
/// bytes to the left, above, and above to the left of each. Every filter is a loop of its own, which compilers make fast.
fn filter_row(out: &mut [u8], around: [&[u8]; 4], predict: impl Fn(u8, u8, u8) -> u8) -> u64 {
    let count = out.len();
    let [row, left, above, corner] = around.map(|bytes| &bytes[..count]);
    for i in 0..count {
        out[i] = row[i].wrapping_sub(predict(left[i], above[i], corner[i]));
    }
    let sums = out.chunks(256).map(|part| {
        let far = part.iter().map(|v| u32::from((*v as i8).unsigned_abs()));
        u64::from(far.sum::<u32>())
    });
    sums.sum()
}

/// Rows with so many bytes for each pixel, each with the number of its filter in front.
fn filtered<const BYTES: usize>(pixmap: &Pixmap) -> Vec<u8> {
    let width = pixmap.width().max(1) as usize;
    let stride = width * BYTES;
    // With a pixel in front of each row that has nothing.
    let mut above = vec![0; stride + BYTES];
    let mut row = vec![0; stride + BYTES];
    let mut tried = vec![0; stride];
    let mut best = vec![0; stride];
    let mut data = Vec::with_capacity((stride + 1) * pixmap.height() as usize);
    let mut last: &[u32] = &[];
    for pixels in pixmap.pixels().chunks_exact(width) {
        if pixels == last {
            data.push(2);
            data.resize(data.len() + stride, 0);
            continue;
        }
        last = pixels;
        for (to, p) in row[BYTES..]
            .as_chunks_mut::<BYTES>()
            .0
            .iter_mut()
            .zip(pixels)
        {
            let [r, g, b, a] = p.to_le_bytes();
            let straight = |c: u8| match u32::from(a) {
                255 => c,
                0 => 0,
                a => ((u32::from(c) * 255 + a / 2) / a) as u8,
            };
            to.copy_from_slice(&[straight(r), straight(g), straight(b), a][..BYTES]);
        }
        // The usual way to choose: the filter whose output is closest to zero.
        let (mut least, mut chosen) = (u64::MAX, 0);
        for filter in 0..5 {
            let around = [&row[BYTES..], &row, &above[BYTES..], &above];
            let sum = match filter {
                0 => filter_row(&mut tried, around, |_, _, _| 0),
                1 => filter_row(&mut tried, around, |left, _, _| left),
                2 => filter_row(&mut tried, around, |_, above, _| above),
                3 => filter_row(&mut tried, around, |left, above, _| {
                    predict(3, left, above, 0)
                }),
                _ => filter_row(&mut tried, around, paeth),
            };
            if sum < least {
                (least, chosen) = (sum, filter);
                std::mem::swap(&mut best, &mut tried);
            }
        }
        data.push(chosen);
        data.extend_from_slice(&best);
        std::mem::swap(&mut above, &mut row);
    }
    data
}

struct Header {
    width: u32,
    height: u32,
    depth: usize,
    color: u8,
    interlaced: bool,
}

impl Header {
    fn read(data: &[u8]) -> Result<Self, PngError> {
        let &[
            w0,
            w1,
            w2,
            w3,
            h0,
            h1,
            h2,
            h3,
            depth,
            color,
            method,
            filter,
            interlace,
        ] = data
        else {
            return Err(PngError::Invalid("header"));
        };
        let width = u32::from_be_bytes([w0, w1, w2, w3]);
        let height = u32::from_be_bytes([h0, h1, h2, h3]);
        let depths: &[u8] = match color {
            0 => &[1, 2, 4, 8, 16],
            3 => &[1, 2, 4, 8],
            2 | 4 | 6 => &[8, 16],
            _ => return Err(PngError::Invalid("color type")),
        };
        if width == 0 || height == 0 || !depths.contains(&depth) {
            return Err(PngError::Invalid("header"));
        }
        if method != 0 || filter != 0 || interlace > 1 {
            return Err(PngError::Invalid("header"));
        }
        if width.max(height) > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err(PngError::TooLarge);
        }
        Ok(Self {
            width,
            height,
            depth: depth.into(),
            color,
            interlaced: interlace == 1,
        })
    }

    fn channels(&self) -> usize {
        match self.color {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        }
    }

    /// First pixel and distance between pixels, for both directions, of every pass.
    fn passes(&self) -> &'static [[usize; 4]] {
        if self.interlaced {
            &[
                [0, 0, 8, 8],
                [4, 0, 8, 8],
                [0, 4, 4, 8],
                [2, 0, 4, 4],
                [0, 2, 2, 4],
                [1, 0, 2, 2],
                [0, 1, 1, 2],
            ]
        } else {
            &[[0, 0, 1, 1]]
        }
    }

    /// Size of a pass in pixels.
    fn size(&self, [x, y, dx, dy]: [usize; 4]) -> (usize, usize) {
        let count = |size: u32, first: usize, step: usize| {
            (size as usize).saturating_sub(first).div_ceil(step)
        };
        (count(self.width, x, dx), count(self.height, y, dy))
    }

    /// Bytes per row of a number of pixels.
    fn stride(&self, width: usize) -> usize {
        (width * self.channels() * self.depth).div_ceil(8)
    }
}

/// Reads a PNG file. All kinds of pixels are converted to 8 bits per channel; color profiles are ignored.
pub fn decode(file: &[u8]) -> Result<Pixmap, PngError> {
    let mut rest = file.strip_prefix(&SIGNATURE).ok_or(PngError::NotPng)?;
    let mut header: Option<Header> = None;
    let (mut palette, mut alpha): (&[u8], Option<&[u8]>) = (&[], None);
    let mut packed = Vec::new();
    loop {
        let (length, after) = rest.split_first_chunk().ok_or(PngError::Truncated)?;
        let length = u32::from_be_bytes(*length) as usize;
        let size = length.checked_add(8).ok_or(PngError::Truncated)?;
        let (chunk, after) = after.split_at_checked(size).ok_or(PngError::Truncated)?;
        rest = after;
        let (body, sum) = chunk.split_at(length + 4);
        let (name, data) = body.split_at(4);
        if crc(body).to_be_bytes() != sum {
            return Err(PngError::Checksum);
        }
        if header.is_none() && name != b"IHDR" {
            return Err(PngError::Invalid("first chunk"));
        }
        match name {
            b"IHDR" if header.is_none() => header = Some(Header::read(data)?),
            b"PLTE" if data.len() % 3 == 0 && data.len() <= 768 => palette = data,
            b"tRNS" => alpha = Some(data),
            b"IDAT" => packed.extend_from_slice(data),
            b"IEND" => break,
            // Chunks whose name starts with a small letter may be skipped.
            [first, ..] if first & 32 != 0 => {}
            _ => return Err(PngError::Invalid("chunk")),
        }
    }
    let header = header.ok_or(PngError::Truncated)?;
    let sizes = header.passes().iter().map(|&pass| header.size(pass));
    let expected = sizes
        .filter(|&(w, h)| w > 0 && h > 0)
        .map(|(w, h)| (header.stride(w) + 1) * h)
        .sum();
    let mut data = decompress_to_vec_zlib_with_limit(&packed, expected)
        .map_err(|_| PngError::Invalid("compressed data"))?;
    if data.len() < expected {
        return Err(PngError::Truncated);
    }
    let (width, height) = (header.width as usize, header.height as usize);
    let mut out = vec![0; width * height * 4];
    let mut rest = &mut data[..];
    for &pass in header.passes() {
        let (w, h) = header.size(pass);
        if w == 0 || h == 0 {
            continue;
        }
        let stride = header.stride(w);
        let (rows, after) = rest.split_at_mut((stride + 1) * h);
        rest = after;
        unfilter(rows, stride, (header.channels() * header.depth).div_ceil(8))?;
        let [x0, y0, dx, dy] = pass;
        for (y, row) in rows.chunks_exact(stride + 1).enumerate() {
            for x in 0..w {
                let color = pixel(&header, &row[1..], x, palette, alpha)?;
                let at = ((y0 + y * dy) * width + x0 + x * dx) * 4;
                out[at..at + 4].copy_from_slice(&color);
            }
        }
    }
    Pixmap::from_straight(header.width, header.height, &out).ok_or(PngError::TooLarge)
}

/// Undoes the filters of all rows, each of which has its filter's number in front.
fn unfilter(rows: &mut [u8], stride: usize, bpp: usize) -> Result<(), PngError> {
    let mut above = vec![0; stride + 1];
    for row in rows.chunks_exact_mut(stride + 1) {
        let filter = row[0];
        if filter > 4 {
            return Err(PngError::Invalid("filter"));
        }
        for i in 1..=stride {
            let (left, corner) = if i <= bpp {
                (0, 0)
            } else {
                (row[i - bpp], above[i - bpp])
            };
            row[i] = row[i].wrapping_add(predict(filter, left, above[i], corner));
        }
        above.copy_from_slice(row);
    }
    Ok(())
}

/// One pixel of a row, not premultiplied.
fn pixel(
    header: &Header,
    row: &[u8],
    x: usize,
    palette: &[u8],
    alpha: Option<&[u8]>,
) -> Result<[u8; 4], PngError> {
    let (depth, channels) = (header.depth, header.channels());
    // The sample as it is in the file.
    let raw = |channel: usize| -> u16 {
        let i = x * channels + channel;
        match depth {
            8 => row[i].into(),
            16 => u16::from_be_bytes([row[2 * i], row[2 * i + 1]]),
            _ => {
                let shift = 8 - depth - i * depth % 8;
                u16::from(row[i * depth / 8] >> shift) & ((1 << depth) - 1)
            }
        }
    };
    let max = (1_u32 << depth) - 1;
    let byte = |channel: usize| ((u32::from(raw(channel)) * 255 + max / 2) / max) as u8;
    // One color can be declared transparent.
    let hidden = |n: usize| {
        alpha.is_some_and(|key| {
            let mut channels = key.as_chunks::<2>().0.iter().take(n).enumerate();
            key.len() >= 2 * n && channels.all(|(i, k)| u16::from_be_bytes(*k) == raw(i))
        })
    };
    let opacity = |n: usize| if hidden(n) { 0 } else { 255 };
    Ok(match header.color {
        0 => [byte(0), byte(0), byte(0), opacity(1)],
        2 => [byte(0), byte(1), byte(2), opacity(3)],
        3 => {
            let i = usize::from(raw(0));
            let color = palette.get(3 * i..3 * i + 3);
            let &[r, g, b] = color.ok_or(PngError::Invalid("palette index"))? else {
                return Err(PngError::Invalid("palette"));
            };
            let a = alpha.and_then(|a| a.get(i)).copied().unwrap_or(255);
            [r, g, b, a]
        }
        4 => [byte(0), byte(0), byte(0), byte(1)],
        _ => [byte(0), byte(1), byte(2), byte(3)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    /// Writes a file with rows as they are, without filters.
    fn file(
        header: [u8; 5],
        width: u32,
        height: u32,
        extra: &[(&[u8; 4], &[u8])],
        rows: &[u8],
    ) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        let mut chunk = |name: &[u8; 4], data: &[u8]| {
            let body = [&name[..], data].concat();
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        };
        let head = [&width.to_be_bytes()[..], &height.to_be_bytes(), &header].concat();
        chunk(b"IHDR", &head);
        for (name, data) in extra {
            chunk(name, data);
        }
        // In two parts, which is allowed.
        let packed = compress_to_vec_zlib(rows, 6);
        let (a, b) = packed.split_at(packed.len() / 2);
        chunk(b"IDAT", a);
        chunk(b"IDAT", b);
        chunk(b"IEND", &[]);
        out
    }

    fn colors(file: &[u8]) -> Vec<[u8; 4]> {
        let pixmap = decode(file).unwrap();
        pixmap.pixels().iter().map(|p| p.to_le_bytes()).collect()
    }

    #[test]
    fn checksums() {
        assert_eq!(crc(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn round_trips() {
        let mut random = Random::new(3);
        for (w, h) in [(1, 1), (7, 3), (64, 40), (0, 0)] {
            for opaque in [false, true] {
                let pixels = (0..w * h)
                    .map(|i| {
                        let p = if i % 3 == 0 {
                            0x8000_4020
                        } else {
                            random.premultiplied()
                        };
                        if opaque { p | 0xff00_0000 } else { p }
                    })
                    .collect();
                let pixmap = Pixmap::from_pixels(w, h, pixels).unwrap();
                let file = encode(&pixmap);
                if w > 0 {
                    assert_eq!(decode(&file).unwrap().pixels(), pixmap.pixels());
                } else {
                    // The format doesn't allow empty pictures.
                    assert!(decode(&file).is_err());
                }
            }
        }
    }

    #[test]
    fn few_and_many_colors() {
        // 256 of them fit into a palette, and one more doesn't. Some rows are as the one above.
        for (count, color) in [(1, 3), (2, 3), (256, 3), (257, 2)] {
            let pixels = (0..80 * 40).map(|i| {
                let number = (i % 80 + i / 240 * 80) % count;
                0xff00_0000 | (number * 0x01_03_07)
            });
            let pixmap = Pixmap::from_pixels(80, 40, pixels.collect()).unwrap();
            let file = encode(&pixmap);
            // The kind of pixels stands behind the signature, the name of the chunk, the size and the bits.
            assert_eq!(file[25], color, "{count}");
            assert_eq!(decode(&file).unwrap().pixels(), pixmap.pixels(), "{count}");
        }
    }

    #[test]
    fn kinds_of_pixels() {
        // Gray with 1 to 16 bits.
        let gray = file([1, 0, 0, 0, 0], 10, 1, &[], &[0, 0b1010_0000, 0b0100_0000]);
        let white: Vec<bool> = colors(&gray).iter().map(|c| c[0] == 255).collect();
        let expected = [1, 0, 1, 0, 0, 0, 0, 0, 0, 1].map(|v| v == 1);
        assert_eq!(white, expected);
        let gray = file(
            [2, 0, 0, 0, 0],
            3,
            1,
            &[(b"tRNS", &[0, 1])],
            &[0, 0b0001_1000],
        );
        assert_eq!(
            colors(&gray),
            [[0, 0, 0, 255], [0; 4], [170, 170, 170, 255]]
        );
        let gray = file([16, 4, 0, 0, 0], 1, 1, &[], &[0, 0x80, 0x80, 0xff, 0xff]);
        assert_eq!(colors(&gray), [[128, 128, 128, 255]]);
        // A palette with alpha for the first color only.
        let palette: &[(&[u8; 4], &[u8])] =
            &[(b"PLTE", &[255, 0, 0, 0, 0, 255]), (b"tRNS", &[128])];
        let indexed = file([4, 3, 0, 0, 0], 2, 1, palette, &[0, 0x01]);
        assert_eq!(colors(&indexed), [[128, 0, 0, 128], [0, 0, 255, 255]]);
        let outside = file([4, 3, 0, 0, 0], 2, 1, palette, &[0, 0x02]);
        assert_eq!(
            decode(&outside).err(),
            Some(PngError::Invalid("palette index"))
        );
        // Colors with 16 bits, one of which is transparent.
        let key: &[(&[u8; 4], &[u8])] = &[(b"tRNS", &[0, 1, 0, 2, 0, 3])];
        let rows = [0, 0, 1, 0, 2, 0, 3, 0, 1, 0, 2, 0, 4];
        let rgb = file([16, 2, 0, 0, 0], 2, 1, key, &rows);
        assert_eq!(colors(&rgb), [[0; 4], [0, 0, 0, 255]]);
    }

    #[test]
    fn interlaced() {
        // Every pixel's value is its number in the picture; found in the order of the seven passes.
        for (w, h) in [(8_u32, 8_u32), (5, 3), (1, 1), (13, 11)] {
            let mut rows = Vec::new();
            for [x0, y0, dx, dy] in [
                [0, 0, 8, 8],
                [4, 0, 8, 8],
                [0, 4, 4, 8],
                [2, 0, 4, 4],
                [0, 2, 2, 4],
                [1, 0, 2, 2],
                [0, 1, 1, 2],
            ] {
                for y in (y0..h).step_by(dy as usize) {
                    if x0 < w {
                        rows.push(0);
                    }
                    rows.extend((x0..w).step_by(dx as usize).map(|x| (y * w + x) as u8));
                }
            }
            let file = file([8, 0, 0, 0, 1], w, h, &[], &rows);
            let values: Vec<u8> = colors(&file).iter().map(|c| c[0]).collect();
            assert_eq!(values, (0..(w * h) as u8).collect::<Vec<_>>());
        }
    }

    #[test]
    fn broken_files() {
        let mut random = Random::new(4);
        let pixels = (0..30 * 20).map(|_| random.premultiplied()).collect();
        let good = encode(&Pixmap::from_pixels(30, 20, pixels).unwrap());
        assert_eq!(decode(b"GIF89a").err(), Some(PngError::NotPng));
        for n in 0..good.len() {
            assert!(decode(&good[..n]).is_err());
            let mut bad = good.clone();
            bad[n] ^= 1 << random.below(8);
            assert!(decode(&bad).is_err(), "{n}");
        }
        // Damage behind valid checksums must not lead to panics.
        for _ in 0..3000 {
            let mut bytes = |n| -> Vec<u8> { (0..n).map(|_| random.next() as u8).collect() };
            let header = bytes(5);
            let header = [
                [1, 2, 4, 8, 16][usize::from(header[0] % 5)],
                header[1] % 7,
                0,
                0,
                header[2] % 2,
            ];
            let (palette, alpha, rows) = (bytes(30), bytes(7), bytes(200));
            let extra: &[(&[u8; 4], &[u8])] = &[(b"PLTE", &palette), (b"tRNS", &alpha)];
            let _ = decode(&file(header, 9, 7, extra, &rows));
        }
        let huge = file([8, 0, 0, 0, 0], 1 << 30, 1, &[], &[]);
        assert_eq!(decode(&huge).err(), Some(PngError::TooLarge));
    }
}
