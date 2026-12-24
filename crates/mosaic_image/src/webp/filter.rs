//! Smoothing the edges between blocks of lossy WebP.

// The loops go across several rows at the same column.
#![allow(clippy::needless_range_loop)]

use super::yuv::Band;

/// How much to smooth a macroblock.
#[derive(Clone, Copy, Default)]
pub(super) struct Strength {
    /// 0 for not at all.
    level: i16,
    /// How much neighbors on one side may differ.
    interior: i16,
    /// From which difference on one side on only the samples at the edge change.
    uneven: i16,
    /// Whether to smooth inside the macroblock, too.
    pub inside: bool,
}

impl Strength {
    pub fn new(level: i32, sharpness: u32, inside: bool) -> Strength {
        let level = level.clamp(0, 63) as i16;
        let mut interior = level;
        if sharpness > 0 {
            interior = (interior >> if sharpness > 4 { 2 } else { 1 }).min(9 - sharpness as i16);
        }
        let uneven = if level >= 40 {
            2
        } else {
            i16::from(level >= 15)
        };
        Strength {
            level,
            interior: interior.max(1),
            uneven,
            inside,
        }
    }
}

/// Smooths one macroblock of the lower row of the band.
pub(super) fn smooth(band: &mut Band, column: usize, row: usize, strength: Strength, simple: bool) {
    if strength.level == 0 {
        return;
    }
    // First the vertical edges from left to right, then the horizontal ones.
    if column > 0 {
        smooth_edges::<false>(band, column, 0, strength, simple);
    }
    if strength.inside {
        smooth_edges::<false>(band, column, 4, strength, simple);
    }
    if row > 0 {
        smooth_edges::<true>(band, column, 0, strength, simple);
    }
    if strength.inside {
        smooth_edges::<true>(band, column, 4, strength, simple);
    }
}

/// Smooths the first edge of a macroblock (`first` is 0), or those inside, from the one at sample `first` on.
fn smooth_edges<const HORIZONTAL: bool>(
    band: &mut Band,
    column: usize,
    first: usize,
    strength: Strength,
    simple: bool,
) {
    let stride = band.stride;
    let limit = 2 * (2 * strength.level + strength.interior) + if first == 0 { 9 } else { 1 };
    let step = |stride: usize| if HORIZONTAL { stride } else { 1 };
    let mut around: Around = [[0; 16]; 8];
    for i in if first == 0 { 0..1 } else { 1..4 } {
        let at = 16 * stride + column * 16 + i * 4 * step(stride) - 4 * step(stride);
        load::<HORIZONTAL, 16>(&band.y, at, stride, &mut around, 0);
        let changed = match (simple, first) {
            (true, _) => smooth_simple(&mut around, limit),
            (_, 0) => smooth_outer(&mut around, limit, strength),
            _ => smooth_inner(&mut around, limit, strength),
        };
        if changed {
            store::<HORIZONTAL, 16>(&mut band.y, at, stride, &around, 0);
        }
    }
    if simple {
        return;
    }
    // Eight samples of each color.
    let stride = stride / 2;
    let at = 8 * stride + column * 8 + first * step(stride) - 4 * step(stride);
    load::<HORIZONTAL, 8>(&band.u, at, stride, &mut around, 0);
    load::<HORIZONTAL, 8>(&band.v, at, stride, &mut around, 8);
    let changed = if first == 0 {
        smooth_outer(&mut around, limit, strength)
    } else {
        smooth_inner(&mut around, limit, strength)
    };
    if changed {
        store::<HORIZONTAL, 8>(&mut band.u, at, stride, &around, 0);
        store::<HORIZONTAL, 8>(&mut band.v, at, stride, &around, 8);
    }
}

/// The samples around 16 places of an edge: four before and four after it.
type Around = [[u8; 16]; 8];

/// Reads `LEN` places of an edge. The first sample is at `at`.
#[inline(always)]
fn load<const HORIZONTAL: bool, const LEN: usize>(
    plane: &[u8],
    at: usize,
    stride: usize,
    around: &mut Around,
    place: usize,
) {
    let rows = plane[at..].chunks(stride);
    if HORIZONTAL {
        for (samples, row) in around.iter_mut().zip(rows) {
            samples[place..place + LEN].copy_from_slice(&row[..LEN]);
        }
    } else {
        for (i, row) in rows.take(LEN).enumerate() {
            for (samples, v) in around.iter_mut().zip(&row[..8]) {
                samples[place + i] = *v;
            }
        }
    }
}

#[inline(always)]
fn store<const HORIZONTAL: bool, const LEN: usize>(
    plane: &mut [u8],
    at: usize,
    stride: usize,
    around: &Around,
    place: usize,
) {
    let rows = plane[at..].chunks_mut(stride);
    if HORIZONTAL {
        // The outermost ones never change.
        for (samples, row) in around.iter().zip(rows).skip(1).take(6) {
            row[..LEN].copy_from_slice(&samples[place..place + LEN]);
        }
    } else {
        for (i, row) in rows.take(LEN).enumerate() {
            for (samples, v) in around.iter().zip(&mut row[..8]) {
                *v = samples[place + i];
            }
        }
    }
}

/// Changes one sample on each side, and only looks at two.
fn smooth_simple(s: &mut Around, limit: i16) -> bool {
    let mut any = 0;
    for i in 0..16 {
        let [p1, p0, q0, q1] = [s[2][i], s[3][i], s[4][i], s[5][i]].map(i16::from);
        let mask = mask(4 * (p0 - q0).abs() + (p1 - q1).abs() <= limit);
        any |= mask;
        let a = 3 * (q0 - p0) + signed(p1 - q1);
        s[3][i] = clamp(p0 + (step(a + 3) & mask));
        s[4][i] = clamp(q0 - (step(a + 4) & mask));
    }
    any != 0
}

/// Changes up to two samples on each side.
fn smooth_inner(s: &mut Around, limit: i16, strength: Strength) -> bool {
    let mut any = 0;
    for i in 0..16 {
        let [p3, p2, p1, p0, q0, q1, q2, q3]: [i16; 8] =
            std::array::from_fn(|j| i16::from(s[j][i]));
        let mask = is_smooth([p3, p2, p1, p0, q0, q1, q2, q3], limit, strength.interior);
        any |= mask;
        let uneven = is_uneven([p1, p0, q0, q1], strength.uneven);
        let a = 3 * (q0 - p0) + (signed(p1 - q1) & uneven);
        let (before, after) = (step(a + 3) & mask, step(a + 4) & mask);
        let far = (after + 1) >> 1 & !uneven;
        s[2][i] = clamp(p1 + far);
        s[3][i] = clamp(p0 + before);
        s[4][i] = clamp(q0 - after);
        s[5][i] = clamp(q1 - far);
    }
    any != 0
}

/// Changes up to three samples on each side.
fn smooth_outer(s: &mut Around, limit: i16, strength: Strength) -> bool {
    let mut any = 0;
    for i in 0..16 {
        let [p3, p2, p1, p0, q0, q1, q2, q3]: [i16; 8] =
            std::array::from_fn(|j| i16::from(s[j][i]));
        let mask = is_smooth([p3, p2, p1, p0, q0, q1, q2, q3], limit, strength.interior);
        any |= mask;
        let uneven = is_uneven([p1, p0, q0, q1], strength.uneven);
        let a = 3 * (q0 - p0) + signed(p1 - q1);
        let (before, after) = (step(a + 3) & uneven, step(a + 4) & uneven);
        let a = signed(a) & !uneven;
        let [near, middle, far] = [27, 18, 9].map(|factor| (factor * a + 63) >> 7 & mask);
        s[1][i] = clamp(p2 + far);
        s[2][i] = clamp(p1 + middle);
        s[3][i] = clamp(p0 + near + (before & mask));
        s[4][i] = clamp(q0 - near - (after & mask));
        s[5][i] = clamp(q1 - middle);
        s[6][i] = clamp(q2 - far);
    }
    any != 0
}

// The conditions are numbers with all bits set or none, so that the loops above have no branches.

#[inline(always)]
fn mask(condition: bool) -> i16 {
    -i16::from(condition)
}

#[inline(always)]
fn is_smooth([p3, p2, p1, p0, q0, q1, q2, q3]: [i16; 8], limit: i16, interior: i16) -> i16 {
    let steps = [p3 - p2, p2 - p1, p1 - p0, q1 - q0, q2 - q1, q3 - q2];
    let largest = steps.into_iter().fold(0, |max, v| v.abs().max(max));
    mask(4 * (p0 - q0).abs() + (p1 - q1).abs() <= limit) & mask(largest <= interior)
}

#[inline(always)]
fn is_uneven([p1, p0, q0, q1]: [i16; 4], limit: i16) -> i16 {
    mask((p1 - p0).abs().max((q1 - q0).abs()) > limit)
}

/// The range of a signed byte.
#[inline(always)]
fn signed(v: i16) -> i16 {
    v.clamp(-128, 127)
}

#[inline(always)]
fn step(v: i16) -> i16 {
    signed(v) >> 3
}

#[inline(always)]
fn clamp(v: i16) -> u8 {
    v.clamp(0, 255) as u8
}
