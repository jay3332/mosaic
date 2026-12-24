//! Predicting blocks of lossy WebP from what is around them, and adding the differences.

/// Bytes between rows of the macroblock that is being decoded: 16 or 8 samples, one column to the left, and four on the
/// right that prediction of 4×4 blocks looks at.
pub(super) const STRIDE: usize = 32;

/// Samples of a macroblock. The first row and the first column are from its neighbors.
pub(super) type Workspace = [u8; STRIDE * 17];

/// How a 16×16 or 8×8 block is predicted, and the first four ways for a 4×4 block.
pub(super) const DC: u8 = 0;
pub(super) const GRADIENT: u8 = 1;
pub(super) const VERTICAL: u8 = 2;
pub(super) const HORIZONTAL: u8 = 3;

/// Predicts a square of `size` samples. `has_above` and `has_left` say whether there are neighbors; the average leaves out
/// those that are only made up.
pub(super) fn predict_square(
    area: &mut Workspace,
    size: usize,
    mode: u8,
    has_above: bool,
    has_left: bool,
) {
    let (above, rows) = area.split_at_mut(STRIDE);
    let corner = i16::from(above[0]);
    let above: &[u8] = &above[1..=size];
    let rows = &mut rows[..size * STRIDE];
    let average = || {
        let up: u32 = above.iter().map(|&v| u32::from(v)).sum();
        let left: u32 = rows.iter().step_by(STRIDE).map(|&v| u32::from(v)).sum();
        let n = size as u32;
        match (has_above, has_left) {
            (true, true) => (up + left + n) / (2 * n),
            (true, false) => (up + n / 2) / n,
            (false, true) => (left + n / 2) / n,
            (false, false) => 128,
        }
    };
    let average = if mode == DC { average() as u8 } else { 0 };
    for row in rows.as_chunks_mut::<STRIDE>().0 {
        let left = row[0];
        let row = &mut row[1..=size];
        match mode {
            VERTICAL => row.copy_from_slice(above),
            HORIZONTAL => row.fill(left),
            GRADIENT => {
                let slope = i16::from(left) - corner;
                for (v, up) in row.iter_mut().zip(above) {
                    *v = (slope + i16::from(*up)).clamp(0, 255) as u8;
                }
            }
            _ => row.fill(average),
        }
    }
}

/// Predicts the 4×4 block whose first sample is at `at`.
pub(super) fn predict_small(area: &mut Workspace, at: usize, mode: u8) {
    let above = at - STRIDE;
    // Around the block from the bottom left to the top right: four on the left, the corner, and eight above. The first
    // and the last are there twice.
    let mut edge = [0u8; 15];
    for i in 0..4 {
        edge[4 - i] = area[at + i * STRIDE - 1];
    }
    edge[0] = edge[1];
    edge[5..14].copy_from_slice(&area[above - 1..above + 8]);
    edge[14] = edge[13];

    let mut put = |x: usize, y: usize, v: u8| area[at + y * STRIDE + x] = v;
    if mode == DC {
        let sum: u32 = edge[1..5]
            .iter()
            .chain(&edge[6..10])
            .map(|&v| u32::from(v))
            .sum();
        for i in 0..16 {
            put(i % 4, i / 4, ((sum + 4) >> 3) as u8);
        }
        return;
    }
    if mode == GRADIENT {
        for i in 0..16 {
            let v = i16::from(edge[4 - i / 4]) + i16::from(edge[6 + i % 4]) - i16::from(edge[5]);
            put(i % 4, i / 4, v.clamp(0, 255) as u8);
        }
        return;
    }
    // Everything else is an average along the edge: of three samples around a place, or, with `T` added, of two from a
    // place on.
    const T: u8 = 16;
    const PLACES: [[u8; 16]; 8] = [
        // Down.
        [6, 7, 8, 9, 6, 7, 8, 9, 6, 7, 8, 9, 6, 7, 8, 9],
        // To the right.
        [4, 4, 4, 4, 3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1],
        // Down and right.
        [5, 6, 7, 8, 4, 5, 6, 7, 3, 4, 5, 6, 2, 3, 4, 5],
        // Mostly down, a little right.
        [
            T + 5,
            T + 6,
            T + 7,
            T + 8,
            5,
            6,
            7,
            8,
            4,
            T + 5,
            T + 6,
            T + 7,
            3,
            5,
            6,
            7,
        ],
        // Down and left.
        [7, 8, 9, 10, 8, 9, 10, 11, 9, 10, 11, 12, 10, 11, 12, 13],
        // Mostly down, a little left.
        [
            T + 6,
            T + 7,
            T + 8,
            T + 9,
            7,
            8,
            9,
            10,
            T + 7,
            T + 8,
            T + 9,
            11,
            8,
            9,
            10,
            12,
        ],
        // Mostly right, a little down.
        [
            T + 4,
            5,
            6,
            7,
            T + 3,
            4,
            T + 4,
            5,
            T + 2,
            3,
            T + 3,
            4,
            T + 1,
            2,
            T + 2,
            3,
        ],
        // Mostly right, a little up.
        [
            T + 3,
            3,
            T + 2,
            2,
            T + 2,
            2,
            T + 1,
            1,
            T + 1,
            1,
            T,
            T,
            T,
            T,
            T,
            T,
        ],
    ];
    for (i, &place) in PLACES[usize::from(mode - 2) & 7].iter().enumerate() {
        let at = usize::from(place & 15);
        let v = |i: usize| u16::from(edge[i]);
        let average = if place < T {
            (v(at - 1) + 2 * v(at) + v(at + 1) + 2) >> 2
        } else {
            (v(at) + v(at + 1) + 1) >> 1
        };
        put(i % 4, i / 4, average as u8);
    }
}

/// Transforms 16 coefficients to differences, and adds them to the 4×4 block at `at`.
pub(super) fn add_differences(area: &mut Workspace, at: usize, c: &[i16; 16]) {
    if c[1..].iter().fold(0, |all, v| all | v) == 0 {
        let difference = ((i32::from(c[0]) + 4) >> 3) as i16;
        for row in 0..4 {
            for v in &mut area[at + row * STRIDE..][..4] {
                *v = (i16::from(*v) + difference).clamp(0, 255) as u8;
            }
        }
        return;
    }
    // Multiply by √2·cos(π/8) and √2·sin(π/8). Only damaged files have coefficients so large that this wraps.
    let large = |v: i32| v + (v.wrapping_mul(20091) >> 16);
    let small = |v: i32| v.wrapping_mul(35468) >> 16;
    let pass = |[v0, v1, v2, v3]: [i32; 4]| {
        let (a, b) = (v0 + v2, v0 - v2);
        let (c, d) = (small(v1) - large(v3), large(v1) + small(v3));
        [a + d, b + c, b - c, a - d]
    };
    let columns: [[i32; 4]; 4] =
        std::array::from_fn(|i| pass(std::array::from_fn(|j| i32::from(c[j * 4 + i]))));
    for j in 0..4 {
        let mut values: [i32; 4] = std::array::from_fn(|i| columns[i][j]);
        values[0] += 4;
        for (v, difference) in area[at + j * STRIDE..][..4].iter_mut().zip(pass(values)) {
            *v = (i32::from(*v) + (difference >> 3)).clamp(0, 255) as u8;
        }
    }
}

/// The transform for the 16 first coefficients of a macroblock, which are compressed together.
pub(super) fn spread_first(c: &[i16; 16]) -> [i16; 16] {
    let pass = |[v0, v1, v2, v3]: [i32; 4]| {
        let (a, b, c, d) = (v0 + v3, v1 + v2, v1 - v2, v0 - v3);
        [a + b, d + c, a - b, d - c]
    };
    let columns: [[i32; 4]; 4] =
        std::array::from_fn(|i| pass(std::array::from_fn(|j| i32::from(c[j * 4 + i]))));
    let mut out = [0; 16];
    for j in 0..4 {
        let mut values: [i32; 4] = std::array::from_fn(|i| columns[i][j]);
        values[0] += 3;
        for (out, v) in out[j * 4..].iter_mut().zip(pass(values)) {
            *out = (v >> 3) as i16;
        }
    }
    out
}
