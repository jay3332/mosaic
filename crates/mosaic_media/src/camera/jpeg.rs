//! A photo as a JPEG file, the same on every system: baseline, with one color for each four pixels, as cameras write it.

use std::f32::consts::PI;

use crate::picture::Picture;

/// Where the numbers of a block are, from the coarse ones to the fine ones.
const ORDER: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// How coarse each number of the brightness and of the colors is, row by row: annex K of the standard, for a quality of 50.
const STEPS: [[u8; 64]; 2] = [
    [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
        56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
        104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ],
    [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
        99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];

/// `200 - 2 * quality`, in percent of the steps above.
const PERCENT: u32 = 16;

/// How many codes there are of each length, and what they mean: the tables of annex K.
struct Codes {
    lengths: [u8; 16],
    meanings: &'static [u8],
}

/// Those of the mean of a block, for the brightness and the colors.
const MEANS: [Codes; 2] = [
    Codes {
        lengths: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        meanings: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    },
    Codes {
        lengths: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
        meanings: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    },
];

/// Those of all other numbers.
const OTHERS: [Codes; 2] = [
    Codes {
        lengths: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
        meanings: &[
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51,
            0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1,
            0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18,
            0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
            0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
            0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92,
            0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
            0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
            0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8,
            0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2,
            0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    },
    Codes {
        lengths: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
        meanings: &[
            0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07,
            0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09,
            0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25,
            0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38,
            0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56,
            0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74,
            0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
            0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
            0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba,
            0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6,
            0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2,
            0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    },
];

/// The code of each meaning, and how many bits it has.
type Table = [(u16, u8); 256];

fn table(codes: &Codes) -> Table {
    let mut table = [(0, 0); 256];
    let mut meanings = codes.meanings.iter();
    let mut code = 0;
    for (length, count) in (1..).zip(codes.lengths) {
        for meaning in meanings.by_ref().take(count.into()) {
            table[usize::from(*meaning)] = (code, length);
            code += 1;
        }
        code <<= 1;
    }
    table
}

/// The file, in which numbers have as many bits as they need.
struct Out {
    bytes: Vec<u8>,
    bits: u32,
    count: u8,
}

impl Out {
    fn put(&mut self, value: u16, count: u8) {
        self.bits = self.bits << count | u32::from(value);
        self.count += count;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.bits >> self.count) as u8;
            self.bytes.push(byte);
            // 255 begins a mark, unless a zero is behind it.
            if byte == 0xff {
                self.bytes.push(0);
            }
        }
    }

    /// How many bits the number has goes into its code, with how many zeros are before it.
    fn number(&mut self, table: &Table, zeros: u8, value: i32) {
        let size = (32 - value.unsigned_abs().leading_zeros()) as u8;
        let (code, length) = table[usize::from(zeros << 4 | size)];
        self.put(code, length);
        // One that is less than 0 has the bits of the one before it.
        let bits = if value < 0 { value - 1 } else { value };
        self.put(bits as u16 & ((1 << size) - 1), size);
    }

    fn mark(&mut self, mark: u8, parts: &[&[u8]]) {
        let length = 2 + parts.iter().map(|part| part.len()).sum::<usize>();
        self.bytes.extend([0xff, mark]);
        self.bytes.extend((length as u16).to_be_bytes());
        parts.iter().for_each(|part| self.bytes.extend(*part));
    }
}

/// What turns 8 values into the waves that they consist of.
fn waves() -> [[f32; 8]; 8] {
    std::array::from_fn(|wave| {
        let scale = if wave == 0 { 0.125_f32.sqrt() } else { 0.5 };
        std::array::from_fn(|at| {
            let angle = (2 * at + 1) as f32 * wave as f32 * PI / 16.0;
            scale * angle.cos()
        })
    })
}

/// One of the three parts of the picture.
struct Part {
    steps: [f32; 64],
    means: Table,
    others: Table,
}

impl Part {
    /// Writes a block, and gives its mean, from which the next one of the same part counts.
    fn write(&self, out: &mut Out, waves: &[[f32; 8]; 8], block: &[f32; 64], before: i32) -> i32 {
        // Rows, then columns.
        let mut half = [0.0_f32; 64];
        for (row, half) in block
            .as_chunks::<8>()
            .0
            .iter()
            .zip(half.as_chunks_mut::<8>().0)
        {
            for (wave, to) in waves.iter().zip(half) {
                *to = wave.iter().zip(row).map(|(a, b)| a * b).sum();
            }
        }
        let mut whole = [0; 64];
        for (y, wave) in waves.iter().enumerate() {
            for x in 0..8 {
                let sum: f32 = (0..8).map(|i| wave[i] * half[i * 8 + x]).sum();
                whole[y * 8 + x] = (sum / self.steps[y * 8 + x]).round() as i32;
            }
        }
        let mean = whole[0];
        out.number(&self.means, 0, mean - before);
        let mut zeros = 0;
        for at in &ORDER[1..] {
            let value = whole[usize::from(*at)];
            if value == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 {
                let (code, length) = self.others[0xf0];
                out.put(code, length);
                zeros -= 16;
            }
            out.number(&self.others, zeros, value);
            zeros = 0;
        }
        if zeros > 0 {
            let (code, length) = self.others[0];
            out.put(code, length);
        }
        mean
    }
}

/// Writes a picture that isn't empty.
pub(super) fn encode(picture: &Picture) -> Vec<u8> {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let steps = STEPS.map(|steps| {
        steps.map(|step| ((u32::from(step) * PERCENT + 50) / 100).clamp(1, 255) as u8)
    });
    let mut out = Out {
        bytes: Vec::with_capacity(width * height / 3),
        bits: 0,
        count: 0,
    };
    out.bytes.extend([0xff, 0xd8]);
    out.mark(0xe0, &[b"JFIF\0", &[1, 1, 0, 0, 1, 0, 1, 0, 0]]);
    for (number, steps) in (0..).zip(&steps) {
        let steps = ORDER.map(|at| steps[usize::from(at)]);
        out.mark(0xdb, &[&[number], &steps]);
    }
    let [high, low] = (height as u16).to_be_bytes();
    let [left, right] = (width as u16).to_be_bytes();
    // The brightness has 2 by 2 blocks where each color has one.
    let parts = [1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1];
    out.mark(0xc0, &[&[8, high, low, left, right, 3], &parts]);
    for (number, codes) in [
        (0x00, &MEANS[0]),
        (0x10, &OTHERS[0]),
        (0x01, &MEANS[1]),
        (0x11, &OTHERS[1]),
    ] {
        out.mark(0xc4, &[&[number], &codes.lengths, codes.meanings]);
    }
    out.mark(0xda, &[&[3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]]);
    let parts = [0, 1].map(|i| Part {
        steps: steps[i].map(f32::from),
        means: table(&MEANS[i]),
        others: table(&OTHERS[i]),
    });
    let waves = waves();
    let mut means = [0; 3];
    for top in (0..height).step_by(16) {
        for left in (0..width).step_by(16) {
            let mut light = [[0.0_f32; 64]; 4];
            let mut colors = [[0.0_f32; 64]; 2];
            for y in 0..16 {
                // The last row and column go on beyond the end.
                let row = &picture.pixels[(top + y).min(height - 1) * width..][..width];
                for x in 0..16 {
                    let pixel = row[(left + x).min(width - 1)];
                    let [red, green, blue, _] = pixel.to_le_bytes().map(f32::from);
                    let bright = 0.299 * red + 0.587 * green + 0.114 * blue;
                    light[y / 8 * 2 + x / 8][y % 8 * 8 + x % 8] = bright - 128.0;
                    let at = y / 2 * 8 + x / 2;
                    colors[0][at] += (blue - bright) / (1.772 * 4.0);
                    colors[1][at] += (red - bright) / (1.402 * 4.0);
                }
            }
            for block in &light {
                means[0] = parts[0].write(&mut out, &waves, block, means[0]);
            }
            for (block, mean) in colors.iter().zip(&mut means[1..]) {
                *mean = parts[1].write(&mut out, &waves, block, *mean);
            }
        }
    }
    // The last byte is filled with ones.
    out.put(0x7f, 7);
    out.bytes.extend([0xff, 0xd9]);
    out.bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_can_be_read() {
        for (width, height) in [(1, 1), (16, 16), (33, 20), (640, 360)] {
            let color = |x: u32, y: u32| {
                let part = |at: u32, all: u32| at * 255 / all.max(2);
                [part(x, width), part(y, height), 255 - part(x, width), 255].map(|x| x as u8)
            };
            let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
            let picture = Picture {
                width,
                height,
                pixels: pixels
                    .map(|(x, y)| u32::from_le_bytes(color(x, y)))
                    .collect(),
            };
            let file = encode(&picture);
            assert!(
                file.len() < 700 + (width * height) as usize,
                "{}",
                file.len()
            );
            let read = mosaic_image::decode(&file, mosaic_image::Options::default());
            let read = read.expect("a JPEG file");
            assert_eq!((read.width, read.height), (width, height));
            let far = (read
                .data
                .iter()
                .zip(picture.pixels.iter().flat_map(|p| p.to_le_bytes())))
            .map(|(a, b)| a.abs_diff(b))
            .max();
            // Four neighbors share a color. In small pictures of these colors they are far from each other.
            let most = if width < 100 { 24 } else { 12 };
            assert!(far < Some(most), "{width} x {height}: {far:?}");
        }
    }

    /// Everything that the codes can say: neighbors that have nothing in common.
    #[test]
    fn noise_can_be_read() {
        let mut state = 1_u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state | 0xff00_0000
        };
        let picture = Picture {
            width: 128,
            height: 96,
            pixels: (0..128 * 96).map(|_| next()).collect(),
        };
        let read = mosaic_image::decode(&encode(&picture), mosaic_image::Options::default());
        let read = read.expect("a JPEG file");
        let light = |[red, green, blue]: [u8; 3]| {
            0.299 * f64::from(red) + 0.587 * f64::from(green) + 0.114 * f64::from(blue)
        };
        let far: f64 = (read.data.as_chunks::<4>().0.iter().zip(&picture.pixels))
            .map(|(a, b)| {
                let [red, green, blue, _] = b.to_le_bytes();
                (light([a[0], a[1], a[2]]) - light([red, green, blue])).abs()
            })
            .sum();
        assert!(far / f64::from(128 * 96) < 8.0, "{far}");
    }
}
