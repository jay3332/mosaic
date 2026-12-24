//! From coefficients to samples.
//!
//! The full size gives the same bits as the "slow integer" transform of libjpeg, which is what most programs show. Smaller
//! sizes use only the low frequencies, which is the same as averaging, but without computing what is averaged away.

use super::entropy::{Block, Extent};

/// Writes the samples of a block into `out`, `size` × `size` of them, with `stride` between rows. `size` is 8, 4, 2 or 1.
#[inline]
pub(super) fn transform(block: &Block, size: usize, extent: Extent, out: &mut [u8], stride: usize) {
    if extent == Extent::First || size == 1 {
        let value = sample((i32::from(block[0]) + 4) >> 3);
        for row in out.chunks_mut(stride).take(size) {
            row[..size].fill(value);
        }
        return;
    }
    match size {
        // About half of the blocks of a photo have nothing outside of the corner, which saves a third of the time.
        8 if extent == Extent::Corner => transform_8::<4>(block, out, stride),
        8 => transform_8::<8>(block, out, stride),
        4 => transform_4(block, out, stride),
        _ => transform_2(block, out, stride),
    }
}

#[inline(always)]
fn sample(v: i32) -> u8 {
    (v + 128).clamp(0, 255) as u8
}

/// Eight numbers that are computed at the same time.
type Lanes = [i16; 8];

/// `USED` is how many of the first rows and columns have coefficients.
fn transform_8<const USED: usize>(block: &Block, out: &mut [u8], stride: usize) {
    let mut rows = [[0i16; 8]; 8];
    rows.as_flattened_mut().copy_from_slice(block);
    let columns = pass::<11, USED>(&rows);
    let samples = pass::<18, USED>(&turn(&columns));
    for (i, row) in out.chunks_mut(stride).take(8).enumerate() {
        let row: &mut [u8] = &mut row[..8];
        for (out, column) in row.iter_mut().zip(&samples) {
            *out = (column[i].clamp(-128, 127) + 128) as u8;
        }
    }
}

#[inline(always)]
fn turn(rows: &[Lanes; 8]) -> [Lanes; 8] {
    std::array::from_fn(|i| std::array::from_fn(|j| rows[j][i]))
}

/// One-dimensional transform of eight columns. The factors have 13 binary places, `SHIFT` of which are dropped.
///
/// Every sum fits in 32 bits, whatever the input: the factors of the even and the odd part add up to less than 2^15 × 1.9.
#[inline(always)]
fn pass<const SHIFT: i32, const USED: usize>(v: &[Lanes; 8]) -> [Lanes; 8] {
    let mut out = [[0i16; 8]; 8];
    for i in 0..8 {
        let [v0, v1, v2, v3, v4, v5, v6, v7]: [i32; 8] =
            std::array::from_fn(|j| if j < USED { i32::from(v[j][i]) } else { 0 });
        let round = 1 << (SHIFT - 1);
        let (sum, difference) = (((v0 + v4) << 13) + round, ((v0 - v4) << 13) + round);
        let low = v2 * 4433 - v6 * 10704;
        let high = v2 * 10703 + v6 * 4433;
        let (e0, e3) = (sum + high, sum - high);
        let (e1, e2) = (difference + low, difference - low);

        let o0 = v1 * 11363 + v3 * 9633 + v5 * 6437 + v7 * 2260;
        let o1 = v1 * 9633 - v3 * 2259 - v5 * 11362 - v7 * 6436;
        let o2 = v1 * 6437 - v3 * 11362 + v5 * 2261 + v7 * 9633;
        let o3 = v1 * 2260 - v3 * 6436 + v5 * 9633 - v7 * 11363;

        out[0][i] = ((e0 + o0) >> SHIFT) as i16;
        out[7][i] = ((e0 - o0) >> SHIFT) as i16;
        out[1][i] = ((e1 + o1) >> SHIFT) as i16;
        out[6][i] = ((e1 - o1) >> SHIFT) as i16;
        out[2][i] = ((e2 + o2) >> SHIFT) as i16;
        out[5][i] = ((e2 - o2) >> SHIFT) as i16;
        out[3][i] = ((e3 + o3) >> SHIFT) as i16;
        out[4][i] = ((e3 - o3) >> SHIFT) as i16;
    }
    out
}

fn transform_4(block: &Block, out: &mut [u8], stride: usize) {
    fn pass([v0, v1, v2, v3]: [i32; 4]) -> [i32; 4] {
        // Factors with 12 binary places: cos(π/8) and sin(π/8), times √2.
        let (sum, difference) = ((v0 + v2) << 12, (v0 - v2) << 12);
        let (a, b) = (v1 * 5352 + v3 * 2217, v1 * 2217 - v3 * 5352);
        [sum + a, difference + b, difference - b, sum - a]
    }
    let mut columns = [[0i32; 4]; 4];
    for (i, column) in columns.iter_mut().enumerate() {
        *column = pass(std::array::from_fn(|j| i32::from(block[j * 8 + i])))
            .map(|v| (v + (1 << 9)) >> 10);
    }
    for (j, row) in out.chunks_mut(stride).take(4).enumerate() {
        let values = pass(std::array::from_fn(|i| {
            columns[i][j].clamp(-0x7fff, 0x7fff)
        }));
        for (out, v) in row.iter_mut().zip(values) {
            *out = sample((v + (1 << 16)) >> 17);
        }
    }
}

fn transform_2(block: &Block, out: &mut [u8], stride: usize) {
    let [a, b, c, d] = [block[0], block[1], block[8], block[9]].map(i32::from);
    let rows = [
        [a + c + b + d, a + c - b - d],
        [a - c + b - d, a - c - b + d],
    ];
    for (row, values) in out.chunks_mut(stride).zip(rows) {
        for (out, v) in row.iter_mut().zip(values) {
            *out = sample((v + 4) >> 3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    /// The definition of the transform, for the lowest `size` × `size` frequencies.
    fn exact(block: &Block, size: usize) -> Vec<f64> {
        let n = size as f64;
        let basis = |x: usize, u: usize| {
            let scale = if u == 0 { 0.5f64.sqrt() } else { 1.0 };
            scale * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / (2.0 * n)).cos()
        };
        let mut out = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let mut sum = 0.0;
                for v in 0..size {
                    for u in 0..size {
                        sum += f64::from(block[v * 8 + u]) * basis(x, u) * basis(y, v);
                    }
                }
                out.push((sum / 4.0 + 128.0).clamp(0.0, 255.0));
            }
        }
        out
    }

    #[test]
    fn transforms_are_close_to_the_definition() {
        let mut random = Random::new(5);
        for round in 0..3000 {
            let mut block = [0i16; 64];
            block[0] = random.below(2000) as i16 - 1000;
            for _ in 0..random.below(20) {
                block[random.below(64)] = random.below(400) as i16 - 200;
            }
            for size in [8, 4, 2, 1] {
                let mut out = [0; 80];
                transform(&block, size, Extent::of(&block), &mut out, 10);
                for (i, exact) in exact(&block, size).into_iter().enumerate() {
                    let got = f64::from(out[i / size * 10 + i % size]);
                    assert!(
                        (got - exact).abs() < 1.1,
                        "round {round}, size {size}, sample {i}: {got} for {exact}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_shortcuts_are_exact() {
        let same = |block: &Block, extent: Extent| {
            for size in [8, 4, 2, 1] {
                let (mut a, mut b) = ([0; 64], [0; 64]);
                transform(block, size, extent, &mut a, size);
                transform(block, size, Extent::Whole, &mut b, size);
                assert_eq!(a[..size * size], b[..size * size], "{block:?} {size}");
            }
        };
        let mut random = Random::new(8);
        for v in -1100..1100 {
            let mut block = [0i16; 64];
            block[0] = v;
            assert!(Extent::of(&block) == Extent::First);
            same(&block, Extent::First);
            block[random.below(3) * 8 + 3] = random.below(400) as i16 - 200;
            block[24 + random.below(4)] = random.below(99) as i16 + 1;
            assert!(Extent::of(&block) == Extent::Corner);
            same(&block, Extent::Corner);
            block[if v % 2 == 0 { 4 } else { 32 }] = 1;
            assert!(Extent::of(&block) == Extent::Whole);
        }
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let mut random = Random::new(6);
        for _ in 0..3000 {
            let block = std::array::from_fn(|_| [i16::MIN, i16::MAX, 0][random.below(3)]);
            for size in [8, 4, 2, 1] {
                transform(&block, size, Extent::Whole, &mut [0; 64], size);
            }
        }
    }
}
