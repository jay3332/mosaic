//! Writing PNG files.

use super::deflate::compress;
use super::rows::paeth;
use crate::color::unpremultiply;
use crate::{Error, Pixels, reserved};

/// Writes a PNG file without loss, apart from what premultiplying has lost already.
///
/// Uses a palette, gray, or no alpha when that is enough for the picture. Fails when `data` of the pixels does not fit their
/// size, or when there is not enough memory.
pub fn encode_png(pixels: &Pixels) -> Result<Vec<u8>, Error> {
    if !pixels.is_valid() {
        return Err(Error::Corrupt("size and data of the pixels disagree"));
    }
    let all = pixels.data.as_chunks().0;
    let mut colors: Vec<[u8; 4]> = reserved(all.len())?;
    colors.extend(all.iter().map(|p| unpremultiply(*p)));
    encode(pixels.width, pixels.height, &colors)
}

/// The same for pixels that aren't premultiplied, of which nothing is lost.
pub fn encode_png_straight(pixels: &Pixels) -> Result<Vec<u8>, Error> {
    if !pixels.is_valid() {
        return Err(Error::Corrupt("size and data of the pixels disagree"));
    }
    encode(pixels.width, pixels.height, pixels.data.as_chunks().0)
}

fn encode(width: u32, height: u32, colors: &[[u8; 4]]) -> Result<Vec<u8>, Error> {
    let opaque = colors.iter().all(|p| p[3] == 255);
    let gray = opaque && colors.iter().all(|p| p[0] == p[1] && p[1] == p[2]);

    let mut chunks = Vec::new();
    let (depth, kind, data) = match Palette::new(colors) {
        // A palette pays off when there are few colors for the number of pixels.
        Some(palette)
            if palette.colors.len() <= 16 || !gray && palette.colors.len() * 8 <= colors.len() =>
        {
            let rgb: Vec<u8> = palette
                .colors
                .iter()
                .flat_map(|c| [c[0], c[1], c[2]])
                .collect();
            write_chunk(&mut chunks, b"PLTE", &rgb);
            let clear = palette
                .colors
                .iter()
                .take_while(|c| c[3] < 255)
                .map(|c| c[3]);
            let clear: Vec<u8> = clear.collect();
            if !clear.is_empty() {
                write_chunk(&mut chunks, b"tRNS", &clear);
            }
            let (depth, data) = palette.pack(width as usize);
            (depth, 3, data)
        }
        _ => {
            let (kind, channels) = if gray {
                (0, 1)
            } else {
                (if opaque { 2 } else { 6 }, if opaque { 3 } else { 4 })
            };
            let mut samples: Vec<u8> = reserved(colors.len() * channels)?;
            samples.extend(colors.iter().flat_map(|p| &p[..channels]));
            (
                8,
                kind,
                filter(&samples, width as usize * channels, channels)?,
            )
        }
    };

    let mut header = [0; 13];
    header[..4].copy_from_slice(&width.to_be_bytes());
    header[4..8].copy_from_slice(&height.to_be_bytes());
    header[8] = depth;
    header[9] = kind;
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    write_chunk(&mut file, b"IHDR", &header);
    file.extend(chunks);
    let compressed = compress(&data)?;
    drop(data);
    file.try_reserve_exact(compressed.len() + 64)
        .map_err(|_| Error::OutOfMemory)?;
    write_chunk(&mut file, b"IDAT", &compressed);
    write_chunk(&mut file, b"IEND", &[]);
    Ok(file)
}

fn write_chunk(file: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    file.extend((data.len() as u32).to_be_bytes());
    let start = file.len();
    file.extend(name);
    file.extend(data);
    let crc = crc32(&file[start..]);
    file.extend(crc.to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut v = i as u32;
            let mut bit = 0;
            while bit < 8 {
                v = if v & 1 == 1 {
                    v >> 1 ^ 0xedb8_8320
                } else {
                    v >> 1
                };
                bit += 1;
            }
            table[i] = v;
            i += 1;
        }
        table
    };
    !data
        .iter()
        .fold(!0, |crc, &b| TABLE[usize::from(crc as u8 ^ b)] ^ crc >> 8)
}

/// The colors of a picture with at most 256 of them.
struct Palette {
    /// Transparent ones first, because only those need an alpha.
    colors: Vec<[u8; 4]>,
    /// For each pixel its color.
    indices: Vec<u8>,
}

impl Palette {
    fn new(pixels: &[[u8; 4]]) -> Option<Palette> {
        const SLOTS: usize = 1024;
        // Open addressing, with one more than the index of the color.
        let mut slots = [0u16; SLOTS];
        let mut colors: Vec<[u8; 4]> = Vec::new();
        let mut indices = Vec::with_capacity(pixels.len());
        let mut last = (pixels[0], None);
        for &p in pixels {
            let index = match last {
                (color, Some(index)) if color == p => index,
                _ => {
                    let hash = u32::from_le_bytes(p).wrapping_mul(0x9e37_79b1) >> 22;
                    let mut slot = hash as usize;
                    loop {
                        match slots[slot] {
                            0 if colors.len() == 256 => return None,
                            0 => {
                                colors.push(p);
                                slots[slot] = colors.len() as u16;
                                break;
                            }
                            i if colors[usize::from(i) - 1] == p => break,
                            _ => slot = (slot + 1) % SLOTS,
                        }
                    }
                    (slots[slot] - 1) as u8
                }
            };
            last = (p, Some(index));
            indices.push(index);
        }
        let is_opaque = |i: &usize| colors[*i][3] == 255;
        let mut order: Vec<usize> = (0..colors.len()).filter(|i| !is_opaque(i)).collect();
        order.extend((0..colors.len()).filter(is_opaque));
        let mut places = [0u8; 256];
        for (place, &i) in order.iter().enumerate() {
            places[i] = place as u8;
        }
        for i in &mut indices {
            *i = places[usize::from(*i)];
        }
        Some(Palette {
            colors: order.iter().map(|&i| colors[i]).collect(),
            indices,
        })
    }

    /// Bits per pixel, and the rows, each with a zero for "no filter" in front.
    fn pack(&self, width: usize) -> (u8, Vec<u8>) {
        let depth = match self.colors.len() {
            0..=2 => 1,
            3..=4 => 2,
            5..=16 => 4,
            _ => 8,
        };
        let per_byte = 8 / depth;
        let mut data =
            Vec::with_capacity(self.indices.len() / per_byte + self.indices.len() / width * 2);
        for row in self.indices.chunks(width) {
            data.push(0);
            for group in row.chunks(per_byte) {
                let bits = group
                    .iter()
                    .enumerate()
                    .map(|(i, v)| v << (8 - depth - i * depth));
                data.push(bits.fold(0, |a, b| a | b));
            }
        }
        (depth as u8, data)
    }
}

/// Puts the filter in front of each row that makes its bytes smallest.
fn filter(samples: &[u8], stride: usize, channels: usize) -> Result<Vec<u8>, Error> {
    let mut data = reserved(samples.len() + samples.len() / stride)?;
    let zeros = vec![0; stride];
    let mut above = zeros.as_slice();
    let mut candidates: [Vec<u8>; 5] = std::array::from_fn(|_| vec![0; stride]);
    for row in samples.chunks_exact(stride) {
        // The row shifted by a pixel, so that all inputs are plain slices.
        let left = |s: &'_ [u8]| -> Vec<u8> {
            let mut v = vec![0; stride];
            v[channels.min(stride)..].copy_from_slice(&s[..stride - channels.min(stride)]);
            v
        };
        let (a, c) = (left(row), left(above));
        candidates[0].copy_from_slice(row);
        for i in 0..stride {
            candidates[1][i] = row[i].wrapping_sub(a[i]);
        }
        for i in 0..stride {
            candidates[2][i] = row[i].wrapping_sub(above[i]);
        }
        for i in 0..stride {
            let average = (u16::from(a[i]) + u16::from(above[i])) >> 1;
            candidates[3][i] = row[i].wrapping_sub(average as u8);
        }
        for i in 0..stride {
            let predicted = paeth(i16::from(a[i]), i16::from(above[i]), i16::from(c[i]));
            candidates[4][i] = row[i].wrapping_sub(predicted as u8);
        }
        let size = |v: &[u8]| {
            v.iter()
                .map(|&b| u64::from((b as i8).unsigned_abs()))
                .sum::<u64>()
        };
        let best = (0..5).min_by_key(|&i| size(&candidates[i])).unwrap_or(0);
        data.push(best as u8);
        data.extend_from_slice(&candidates[best]);
        above = row;
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::super::deflate::compress;
    use super::super::inflate::Inflate;
    use super::*;
    use crate::test_util::Random;

    fn round_trip(data: &[u8]) -> usize {
        let packed = compress(data).unwrap();
        let unpacked = Inflate::new(&packed).unwrap().read_all(usize::MAX).unwrap();
        assert!(unpacked == data, "{} bytes changed", data.len());
        packed.len()
    }

    #[test]
    fn compression_can_be_undone() {
        let mut random = Random::new(1);
        for len in [
            0, 1, 2, 3, 4, 5, 100, 257, 258, 259, 1000, 32768, 65535, 65536, 200_000, 1_000_000,
        ] {
            // From noise to long runs.
            for alphabet in [256, 40, 3, 1] {
                let data: Vec<u8> = (0..len).map(|_| random.below(alphabet) as u8).collect();
                let packed = round_trip(&data);
                assert!(
                    packed <= len + 11 + len / 16384 * 5,
                    "{len} {alphabet}: {packed}"
                );
                if alphabet == 1 && len >= 1000 {
                    assert!(packed <= 20 + len / 200, "{len}: {packed}");
                }
            }
            // Pieces of what came before.
            let mut data: Vec<u8> = vec![7; len.min(1)];
            while data.len() < len {
                let from =
                    random.below(data.len().min(40_000)) + data.len() - data.len().min(40_000);
                let n = (random.below(400) + 1).min(data.len() - from);
                data.extend_from_within(from..from + n);
                data.push(random.below(256) as u8);
            }
            round_trip(&data);
        }
    }

    #[test]
    fn skewed_counts_keep_codes_short() {
        // Fibonacci numbers of occurrences ask for codes that are longer than 15 bits.
        let mut data = Vec::new();
        let (mut a, mut b) = (1usize, 1usize);
        for symbol in 0..24u8 {
            data.extend(std::iter::repeat_n(symbol, a));
            (a, b) = (b, a + b);
        }
        // Shuffled, so that copies don't hide it.
        let mut random = Random::new(2);
        for i in (1..data.len()).rev() {
            data.swap(i, random.below(i + 1));
        }
        round_trip(&data);
    }

    #[test]
    fn files_can_be_read_again() {
        let mut random = Random::new(3);
        for (w, h) in [(1, 1), (1, 9), (9, 1), (5, 3), (33, 17), (200, 100)] {
            for kind in 0..6 {
                let data = (0..w * h)
                    .flat_map(|i| {
                        let (x, y) = (i % w, i / w);
                        let mut p = match kind {
                            0 => [255, 0, 0, 255],
                            1 => [(x * 9) as u8, (y * 5) as u8, 77, 255],
                            2 => [(x + y) as u8; 4].map(|v| v | 1),
                            3 => [random.below(256) as u8; 4],
                            4 => [random.below(3) as u8 * 100, 0, random.below(2) as u8, 255],
                            _ => [(x * 3) as u8, (x * 3) as u8, (x * 3) as u8, 255],
                        };
                        crate::color::premultiply(&mut p);
                        p
                    })
                    .collect();
                let pixels = Pixels {
                    width: w,
                    height: h,
                    data,
                };
                let file = encode_png(&pixels).unwrap();
                assert_eq!(
                    crate::decode(&file, crate::Options::default()).unwrap(),
                    pixels,
                    "{w} {h} {kind}"
                );
            }
        }
        assert!(
            encode_png(&Pixels {
                width: 2,
                height: 2,
                data: vec![0; 3]
            })
            .is_err()
        );
        assert!(encode_png(&Pixels::default()).is_err());
    }

    #[test]
    fn checksum_is_the_one_of_the_standard() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
