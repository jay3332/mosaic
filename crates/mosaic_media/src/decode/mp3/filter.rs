//! From the strength of tones to samples.

use super::frame::{Lines, SHORT_BLOCK};
use super::tables::WINDOW;

/// 18 times in a row, for one of 32 bands.
type Row = [f32; 18];

/// What is kept of one channel for its next samples.
pub(super) struct Filter {
    /// The second half of each block, which is added to the next.
    overlap: [[f32; 9]; 32],
    /// The bands of the last 15 times, and room for 18 more, as 64 numbers each.
    times: [[f32; 64]; 33],
}

impl Filter {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            overlap: [[0.0; 9]; 32],
            times: [[0.0; 64]; 33],
        })
    }

    /// Forgets everything before.
    pub fn reset(&mut self) {
        self.overlap = [[0.0; 9]; 32];
        self.times = [[0.0; 64]; 33];
    }

    /// Makes 576 samples and writes them into every `step`th place. `long` is how many bands have long blocks in any case.
    pub fn run(&mut self, lines: &mut Lines, block: u8, long: usize, out: &mut [f32], step: usize) {
        soften_edges(
            lines,
            if block == SHORT_BLOCK {
                long.max(1) - 1
            } else {
                31
            },
        );
        let rows: &mut [Row] = lines.as_chunks_mut().0;
        for (band, (row, overlap)) in rows.iter_mut().zip(&mut self.overlap).enumerate() {
            match block {
                _ if band < long => long_block(row, overlap, &WINDOW_LONG),
                SHORT_BLOCK => short_blocks(row, overlap),
                3 => long_block(row, overlap, &WINDOW_AFTER_SHORT),
                _ => long_block(row, overlap, &WINDOW_LONG),
            }
            // Every other band runs backwards.
            if band % 2 != 0 {
                for sample in row.iter_mut().skip(1).step_by(2) {
                    *sample = -*sample;
                }
            }
        }

        cosines(rows);
        for (time, place) in self.times[15..].iter_mut().enumerate() {
            for index in 0..16 {
                let (low, high) = (rows[index][time], rows[16 + index][time]);
                place[index] = high;
                place[48 - index] = -low;
                place[48 + index] = -low;
                // Its own mirror image is where the cosine is zero.
                place[32 - index] = if index == 0 { -rows[16][time] } else { -high };
            }
            place[16] = 0.0;
        }
        for (time, out) in out.chunks_mut(32 * step).take(18).enumerate() {
            let mut sums = [0.0; 32];
            for (index, window) in WINDOW.as_chunks::<64>().0.iter().enumerate() {
                let even = &self.times[15 + time - 2 * index];
                let odd = &self.times[14 + time - 2 * index];
                for (at, sum) in sums.iter_mut().enumerate() {
                    *sum += even[at] * window[at] + odd[32 + at] * window[32 + at];
                }
            }
            for (out, sum) in out.iter_mut().step_by(step).zip(sums) {
                *out = sum;
            }
        }
        self.times.copy_within(18.., 0);
    }
}

/// Takes away what each band has of its neighbor's tones.
fn soften_edges(lines: &mut Lines, edges: usize) {
    const OWN: [f32; 8] = [
        0.857_492_9,
        0.881_742,
        0.949_628_65,
        0.983_314_6,
        0.995_517_8,
        0.999_160_6,
        0.999_899_2,
        0.999_993_2,
    ];
    const OTHER: [f32; 8] = [
        0.514_495_8,
        0.471_731_97,
        0.313_377_45,
        0.181_913_2,
        0.094_574_19,
        0.040_965_58,
        0.014_198_56,
        0.003_699_97,
    ];
    for edge in 1..=edges {
        let at = edge * 18;
        for index in 0..8 {
            let (up, down) = (lines[at + index], lines[at - 1 - index]);
            lines[at + index] = up * OWN[index] - down * OTHER[index];
            lines[at - 1 - index] = up * OTHER[index] + down * OWN[index];
        }
    }
}

/// How the end of a block fades out, and the next one fades in.
type Fade = [f32; 18];

const WINDOW_LONG: Fade = [
    0.999_048_2,
    0.991_444_9,
    0.976_296,
    0.953_716_95,
    0.923_879_5,
    0.887_010_8,
    0.843_391_5,
    0.793_353_3,
    0.737_277_3,
    0.043_619_38,
    0.130_526_2,
    0.216_439_6,
    0.300_705_8,
    0.382_683_43,
    0.461_748_6,
    0.537_299_6,
    0.608_761_4,
    0.675_590_2,
];

const WINDOW_AFTER_SHORT: Fade = [
    1.0,
    1.0,
    1.0,
    1.0,
    1.0,
    1.0,
    0.991_444_9,
    0.923_879_5,
    0.793_353_3,
    0.0,
    0.0,
    0.0,
    0.0,
    0.0,
    0.0,
    0.130_526_2,
    0.382_683_43,
    0.608_761_4,
];

/// 18 tones to 18 samples and as many that wait for the next block.
fn long_block(row: &mut Row, overlap: &mut [f32; 9], window: &Fade) {
    const COSINES: [f32; 9] = [
        0.737_277_3,
        0.793_353_3,
        0.843_391_5,
        0.887_010_8,
        0.923_879_5,
        0.953_716_95,
        0.976_296,
        0.991_444_9,
        0.999_048_2,
    ];
    const SINES: [f32; 9] = [
        0.675_590_2,
        0.608_761_4,
        0.537_299_6,
        0.461_748_6,
        0.382_683_43,
        0.300_705_8,
        0.216_439_6,
        0.130_526_2,
        0.043_619_38,
    ];
    let mut a = [0.0; 9];
    let mut b = [0.0; 9];
    a[0] = -row[0];
    b[0] = row[17];
    for i in 0..4 {
        b[8 - 2 * i] = row[4 * i + 1] - row[4 * i + 2];
        a[1 + 2 * i] = row[4 * i + 1] + row[4 * i + 2];
        b[7 - 2 * i] = row[4 * i + 4] - row[4 * i + 3];
        a[2 + 2 * i] = -(row[4 * i + 3] + row[4 * i + 4]);
    }
    nine(&mut a);
    nine(&mut b);
    for i in [1, 3, 5, 7] {
        b[i] = -b[i];
    }
    for i in 0..9 {
        let before = overlap[i];
        let sum = a[i] * SINES[i] + b[i] * COSINES[i];
        overlap[i] = a[i] * COSINES[i] - b[i] * SINES[i];
        row[i] = before * window[i] - sum * window[9 + i];
        row[17 - i] = before * window[9 + i] + sum * window[i];
    }
}

/// Cosines of nine numbers.
fn nine(y: &mut [f32; 9]) {
    let (s0, s2, s4, s6, s8) = (y[0], y[2], y[4], y[6], y[8]);
    let t0 = s0 + s6 * 0.5;
    let s0 = s0 - s6;
    let t4 = (s4 + s2) * 0.939_692_6;
    let t2 = (s8 + s2) * 0.766_044_44;
    let s6 = (s4 - s8) * 0.173_648_18;
    let s4 = s4 + s8 - s2;
    let s2 = s0 - s4 * 0.5;
    y[4] = s4 + s0;
    let s8 = t0 - t2 + s6;
    let s0 = t0 - t4 + t2;
    let s4 = t0 + t4 - s6;

    let (s1, s3, s5, s7) = (y[1], y[3] * 0.866_025_4, y[5], y[7]);
    let t0 = (s5 + s1) * 0.984_807_7;
    let t4 = (s5 - s7) * 0.342_020_14;
    let t2 = (s1 + s7) * 0.642_787_6;
    let s1 = (s1 - s5 - s7) * 0.866_025_4;
    let s5 = t0 - s3 - t2;
    let s7 = t4 - s3 - t0;
    let s3 = t4 + s3 - t2;

    y[0] = s4 - s7;
    y[1] = s2 + s1;
    y[2] = s0 - s3;
    y[3] = s8 + s5;
    y[5] = s8 - s5;
    y[6] = s0 + s3;
    y[7] = s2 - s1;
    y[8] = s4 + s7;
}

/// Three blocks with six tones each.
fn short_blocks(row: &mut Row, overlap: &mut [f32; 9]) {
    let source = *row;
    row[..6].copy_from_slice(&overlap[..6]);
    let mut fade = [overlap[6], overlap[7], overlap[8]];
    let mut out = [0.0; 6];
    for block in 0..3 {
        six(&source, block, &mut out, &mut fade);
        match block {
            0 => row[6..12].copy_from_slice(&out),
            1 => row[12..].copy_from_slice(&out),
            _ => overlap[..6].copy_from_slice(&out),
        }
    }
    overlap[6..].copy_from_slice(&fade);
}

fn six(source: &Row, block: usize, out: &mut [f32; 6], overlap: &mut [f32; 3]) {
    const COSINES: [f32; 3] = [0.793_353_3, 0.923_879_5, 0.991_444_9];
    const SINES: [f32; 3] = [0.608_761_4, 0.382_683_43, 0.130_526_2];
    let x = [0, 3, 6, 9, 12, 15].map(|at| source[at + block]);
    let a = three(-x[0], x[2] + x[1], x[4] + x[3]);
    let mut b = three(x[5], x[4] - x[3], x[2] - x[1]);
    b[1] = -b[1];
    for i in 0..3 {
        let before = overlap[i];
        let sum = a[i] * SINES[i] + b[i] * COSINES[i];
        overlap[i] = a[i] * COSINES[i] - b[i] * SINES[i];
        out[i] = before * COSINES[2 - i] - sum * SINES[2 - i];
        out[5 - i] = before * SINES[2 - i] + sum * COSINES[2 - i];
    }
}

/// Cosines of three numbers.
fn three(x0: f32, x1: f32, x2: f32) -> [f32; 3] {
    let m1 = x1 * 0.866_025_4;
    let a1 = x0 - x2 * 0.5;
    [a1 + m1, x0 + x2, a1 - m1]
}

/// The same calculation at 18 times.
fn each(a: &Row, b: &Row, f: impl Fn(f32, f32) -> f32) -> Row {
    let mut out = [0.0; 18];
    for i in 0..18 {
        out[i] = f(a[i], b[i]);
    }
    out
}

fn sum(a: &Row, b: &Row) -> Row {
    each(a, b, |a, b| a + b)
}

fn difference(a: &Row, b: &Row, factor: f32) -> Row {
    each(a, b, |a, b| (a - b) * factor)
}

/// Cosines of 32 numbers: row `n` becomes the sum of all rows `k` times the cosine of `n * (2 * k + 1) * π / 64`.
fn cosines(rows: &mut [Row]) {
    #[rustfmt::skip]
    const FACTORS: [[f32; 3]; 8] = [
        [10.190_008, 0.500_603, 0.502_419_3], [3.407_608_5, 0.505_470_93, 0.522_498_6],
        [2.057_781, 0.515_447_3, 0.566_944_06], [1.484_164_6, 0.531_042_6, 0.646_821_8],
        [1.169_44, 0.553_103_9, 0.788_154_6], [0.972_568_2, 0.582_935, 1.060_677_6],
        [0.839_349_6, 0.622_504_1, 1.722_447_2], [0.744_536_3, 0.674_808_3, 5.101_148_6],
    ];
    let mut t = [[[0.0; 18]; 8]; 4];
    for (i, factors) in FACTORS.iter().enumerate() {
        let (x0, x1, x2, x3) = (&rows[i], &rows[15 - i], &rows[16 + i], &rows[31 - i]);
        let (t0, t1) = (sum(x0, x3), sum(x1, x2));
        let (t2, t3) = (
            difference(x1, x2, factors[0]),
            difference(x0, x3, factors[1]),
        );
        t[0][i] = sum(&t0, &t1);
        t[1][i] = difference(&t0, &t1, factors[2]);
        t[2][i] = sum(&t3, &t2);
        t[3][i] = difference(&t3, &t2, factors[2]);
    }
    for x in &mut t {
        for time in 0..18 {
            let mut y = [0.0; 8];
            for (y, x) in y.iter_mut().zip(x.iter()) {
                *y = x[time];
            }
            eight(&mut y);
            for (y, x) in y.iter().zip(x.iter_mut()) {
                x[time] = *y;
            }
        }
    }
    for i in 0..8 {
        let next = |part: usize| if i < 7 { t[part][i + 1] } else { [0.0; 18] };
        let both = sum(&t[3][i], &next(3));
        rows[4 * i] = t[0][i];
        rows[4 * i + 1] = sum(&t[2][i], &both);
        rows[4 * i + 2] = sum(&t[1][i], &next(1));
        rows[4 * i + 3] = sum(&next(2), &both);
    }
}

/// Cosines of eight numbers.
fn eight(x: &mut [f32; 8]) {
    let [x0, x1, x2, x3, x4, x5, x6, x7] = *x;
    let (y0, y7) = (x0 + x7, x0 - x7);
    let (y1, y6) = (x1 + x6, x1 - x6);
    let (y2, y5) = (x2 + x5, x2 - x5);
    let (y3, y4) = (x3 + x4, x3 - x4);
    let (z0, z3) = (y0 + y3, y0 - y3);
    let (z1, z2) = (y1 + y2, y1 - y2);
    x[0] = z0 + z1;
    x[4] = (z0 - z1) * std::f32::consts::FRAC_1_SQRT_2;
    // The odd ones, turned by an eighth of a half circle.
    let a = y4 + y5;
    let b = (y5 + y6) * std::f32::consts::FRAC_1_SQRT_2;
    let c = y6 + y7;
    let d = (z2 + z3) * std::f32::consts::FRAC_1_SQRT_2;
    let a = a - c * 0.198_912_37;
    let c = c + a * 0.382_683_43;
    let a = a - c * 0.198_912_37;
    let (low, high) = (y7 - b, y7 + b);
    x[1] = (high + c) * 0.509_795_6;
    x[2] = (z3 + d) * 0.541_196_1;
    x[3] = (low - a) * 0.601_344_9;
    x[5] = (low + a) * 0.899_976_2;
    x[6] = (z3 - d) * 1.306_563;
    x[7] = (high - c) * 2.562_915_6;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosines_are_like_their_definition() {
        let mut rows = [[0.0; 18]; 32];
        for (band, row) in rows.iter_mut().enumerate() {
            for (time, value) in row.iter_mut().enumerate() {
                *value = ((band * 37 + time * 101 + band * time * 13) % 97) as f32 / 48.0 - 1.0;
            }
        }
        let source = rows;
        cosines(&mut rows);
        for (n, row) in rows.iter().enumerate() {
            for (time, value) in row.iter().enumerate() {
                let sum: f64 = (0..32)
                    .map(|k| {
                        let angle = (n * (2 * k + 1)) as f64 * std::f64::consts::PI / 64.0;
                        f64::from(source[k][time]) * angle.cos()
                    })
                    .sum();
                assert!(
                    (f64::from(*value) - sum).abs() < 1e-4,
                    "{n} {time}: {value} {sum}"
                );
            }
        }
    }
}
