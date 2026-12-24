//! From the bytes of a PNG row to RGBA pixels.

use super::Header;
use crate::{Error, be16};

/// How many bytes each row must have in addition to those of its pixels.
pub(super) const SPARE: usize = 1;

/// Undoes the filter named by the first byte of `stored`. `above` is the row before it, or zeros. All of them must have
/// [`SPARE`] bytes at the end, where the result has no meaning.
pub(super) fn unfilter(
    stored: &[u8],
    above: &[u8],
    row: &mut [u8],
    bytes_per_pixel: usize,
) -> Result<(), Error> {
    let Some((&filter, stored)) = stored.split_first() else {
        return Ok(());
    };
    match (filter, bytes_per_pixel) {
        (0, _) => row.copy_from_slice(stored),
        (2, _) => {
            for ((to, v), up) in row.iter_mut().zip(stored).zip(above) {
                *to = v.wrapping_add(*up);
            }
        }
        // Constant sizes let the compiler use SIMD registers for whole pixels.
        (1 | 3 | 4, 1) => unfilter_pixels::<1, 1>(filter, stored, above, row),
        (1 | 3 | 4, 2) => unfilter_pixels::<2, 2>(filter, stored, above, row),
        (1 | 3 | 4, 3) => unfilter_pixels::<3, 4>(filter, stored, above, row),
        (1 | 3 | 4, 4) => unfilter_pixels::<4, 4>(filter, stored, above, row),
        (1 | 3 | 4, 6) => unfilter_pixels::<6, 6>(filter, stored, above, row),
        (1 | 3 | 4, _) => unfilter_pixels::<8, 8>(filter, stored, above, row),
        _ => return Err(Error::Corrupt("a row has an unknown filter")),
    }
    Ok(())
}

/// For pixels of `N` bytes, of which `L` are computed at once. The next pixel overwrites what is too much.
fn unfilter_pixels<const N: usize, const L: usize>(
    filter: u8,
    stored: &[u8],
    above: &[u8],
    row: &mut [u8],
) {
    match filter {
        1 => add_predicted::<N, L>(stored, above, row, |left, _, _| left),
        3 => add_predicted::<N, L>(stored, above, row, |left, up, _| (left + up) >> 1),
        _ if L < 4 => add_predicted::<N, L>(stored, above, row, paeth),
        _ => add_predicted::<N, L>(stored, above, row, paeth_simd),
    }
}

/// Adds what `predict` makes of the values to the left, above, and above that to the left.
#[inline(always)]
fn add_predicted<const N: usize, const L: usize>(
    stored: &[u8],
    above: &[u8],
    row: &mut [u8],
    predict: impl Fn(i16, i16, i16) -> i16,
) {
    let mut left = [0i16; L];
    let mut corner = [0i16; L];
    let mut at = 0;
    while let (Some(stored), Some(above), Some(row)) = (
        stored.get(at..at + L),
        above.get(at..at + L),
        row.get_mut(at..at + L),
    ) {
        let mut v = [0i16; L];
        let mut up = [0i16; L];
        for i in 0..L {
            v[i] = i16::from(stored[i]);
            up[i] = i16::from(above[i]);
        }
        for i in 0..L {
            left[i] = (v[i] + predict(left[i], up[i], corner[i])) & 0xff;
        }
        for i in 0..L {
            row[i] = left[i] as u8;
        }
        corner = up;
        at += N;
    }
}

/// Whichever of the three neighbors is nearest to `left + up - corner`.
#[inline(always)]
pub(super) fn paeth(left: i16, up: i16, corner: i16) -> i16 {
    let (low, high) = (left.min(up), left.max(up));
    // Comparing the three distances comes down to this. The larger the corner is, the smaller is the prediction.
    let turn = 3 * corner - (left + up);
    let best = if high <= turn { low } else { corner };
    if turn <= low { high } else { best }
}

/// The same as [`paeth`]. Every pixel waits for the one on its left, so here as little as possible depends on that, though
/// it takes more steps in total.
#[inline(always)]
fn paeth_simd(left: i16, up: i16, corner: i16) -> i16 {
    let turn = 3 * corner - up;
    let low = (turn >> 1).min(turn - up);
    let high = ((turn + 1) >> 1).max(turn - up);
    let best = if left <= low { left.min(up) } else { corner };
    if left >= high { left.max(up) } else { best }
}

/// Turns stored samples into RGBA.
pub(super) struct Expand {
    depth: u8,
    channels: u8,
    /// Whether the rows come in seven passes.
    pub interlaced: bool,
    /// What each value of a palette or gray sample of up to 8 bits means.
    colors: Option<Box<[[u8; 4]; 256]>>,
    /// The color that is transparent, for pixels without alpha that have more than 8 bits.
    key: Option<[u16; 3]>,
}

impl Expand {
    pub fn new(header: &Header<'_>) -> Expand {
        let channels = [1, 0, 3, 1, 2, 0, 4][usize::from(header.color)];
        let depth = header.depth;
        let mut colors = None;
        let mut key = None;
        match header.color {
            3 => {
                // Missing colors are black.
                let mut table = Box::new([[0, 0, 0, 255]; 256]);
                for (entry, color) in table.iter_mut().zip(header.palette.as_chunks::<3>().0) {
                    entry[..3].copy_from_slice(color);
                }
                for (entry, alpha) in table.iter_mut().zip(header.transparency.unwrap_or(&[])) {
                    entry[3] = *alpha;
                }
                colors = Some(table);
            }
            0 => {
                key = header
                    .transparency
                    .and_then(|t| be16(t, 0))
                    .map(|gray| [gray; 3]);
                if depth <= 8 {
                    let largest = (1u32 << depth) - 1;
                    let mut table = Box::new([[0; 4]; 256]);
                    for (i, entry) in (0..=largest).zip(table.iter_mut()) {
                        let gray = (i * 255 / largest) as u8;
                        // Only the low bits of the key count.
                        let clear = key.is_some_and(|k| u32::from(k[0]) & largest == i);
                        *entry = [gray, gray, gray, if clear { 0 } else { 255 }];
                    }
                    colors = Some(table);
                }
            }
            2 => {
                key = header
                    .transparency
                    .and_then(|t| Some([be16(t, 0)?, be16(t, 2)?, be16(t, 4)?]))
                    .map(|k| if depth == 8 { k.map(|v| v & 0xff) } else { k });
            }
            _ => {}
        }
        Expand {
            depth,
            channels,
            interlaced: header.interlaced,
            colors,
            key,
        }
    }

    pub fn bits_per_pixel(&self) -> u32 {
        u32::from(self.depth) * u32::from(self.channels)
    }

    /// Fills `out` from the bytes of a row, which are enough for it.
    pub fn row(&self, row: &[u8], out: &mut [u8]) {
        let out = out.as_chunks_mut::<4>().0;
        if let Some(colors) = &self.colors {
            if self.depth == 8 {
                for (p, &i) in out.iter_mut().zip(row) {
                    *p = colors[usize::from(i)];
                }
                return;
            }
            let depth = usize::from(self.depth);
            let mask = (1u8 << depth) - 1;
            for (pixels, &byte) in out.chunks_mut(8 / depth).zip(row) {
                for (i, p) in pixels.iter_mut().enumerate() {
                    *p = colors[usize::from(byte >> (8 - depth - i * depth) & mask)];
                }
            }
            return;
        }
        match (self.channels, self.depth) {
            (2, 8) => {
                for (p, &[v, a]) in out.iter_mut().zip(row.as_chunks().0) {
                    *p = [v, v, v, a];
                }
            }
            (3, 8) => {
                for (p, &[r, g, b]) in out.iter_mut().zip(row.as_chunks().0) {
                    *p = [r, g, b, 255];
                }
                if let Some(key) = self.key {
                    for p in out {
                        if [p[0], p[1], p[2]].map(u16::from) == key {
                            p[3] = 0;
                        }
                    }
                }
            }
            (4, 8) => out.copy_from_slice(row.as_chunks().0),
            (1, _) => {
                for (p, &v) in out.iter_mut().zip(row.as_chunks().0) {
                    let v = u16::from_be_bytes(v);
                    *p = [narrow(v), narrow(v), narrow(v), self.alpha([v; 3])];
                }
            }
            (2, _) => {
                for (p, &[v0, v1, a0, a1]) in out.iter_mut().zip(row.as_chunks().0) {
                    let v = narrow(u16::from_be_bytes([v0, v1]));
                    *p = [v, v, v, narrow(u16::from_be_bytes([a0, a1]))];
                }
            }
            (3, _) => {
                for (p, &[r0, r1, g0, g1, b0, b1]) in out.iter_mut().zip(row.as_chunks().0) {
                    let c = [[r0, r1], [g0, g1], [b0, b1]].map(u16::from_be_bytes);
                    let [r, g, b] = c.map(narrow);
                    *p = [r, g, b, self.alpha(c)];
                }
            }
            _ => {
                for (p, wide) in out.iter_mut().zip(row.as_chunks::<8>().0) {
                    *p = std::array::from_fn(|i| {
                        narrow(u16::from_be_bytes([wide[i * 2], wide[i * 2 + 1]]))
                    });
                }
            }
        }
    }

    #[inline]
    fn alpha(&self, color: [u16; 3]) -> u8 {
        if self.key == Some(color) { 0 } else { 255 }
    }
}

/// The nearest 8-bit value.
#[inline]
fn narrow(v: u16) -> u8 {
    ((u32::from(v) * 255 + 32895) >> 16) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    #[test]
    fn narrow_rounds_to_nearest() {
        for v in 0..=u16::MAX {
            assert_eq!(narrow(v), (f64::from(v) / 257.0).round() as u8);
        }
    }

    #[test]
    fn filters_are_undone() {
        let mut random = Random::new(3);
        for bytes_per_pixel in [1, 2, 3, 4, 6, 8] {
            for pixels in 1..12 {
                let len = pixels * bytes_per_pixel;
                let [row, above] = [(); 2].map(|()| {
                    (0..len)
                        .map(|_| random.below(256) as u8)
                        .collect::<Vec<_>>()
                });
                for filter in 0..5 {
                    let mut stored = vec![filter];
                    for i in 0..len {
                        let [left, corner] = [&row, &above].map(|r| {
                            i16::from(if i < bytes_per_pixel {
                                0
                            } else {
                                r[i - bytes_per_pixel]
                            })
                        });
                        let up = i16::from(above[i]);
                        let predicted = [0, left, up, (left + up) / 2, paeth(left, up, corner)]
                            [usize::from(filter)];
                        stored.push(row[i].wrapping_sub(predicted as u8));
                    }
                    stored.extend([9; SPARE]);
                    let above: Vec<u8> = above.iter().copied().chain([7; SPARE]).collect();
                    let mut result = vec![0; len + SPARE];
                    unfilter(&stored, &above, &mut result, bytes_per_pixel).unwrap();
                    assert_eq!(
                        result[..len],
                        row,
                        "filter {filter}, {pixels} times {bytes_per_pixel}"
                    );
                }
            }
        }
    }

    #[test]
    fn paeth_is_the_one_of_the_standard() {
        for a in (0..=255i16).step_by(5) {
            for b in (0..=255).step_by(3) {
                for c in 0..=255 {
                    let [pa, pb, pc] = [a, b, c].map(|v| (a + b - c - v).abs());
                    let expected = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    assert_eq!(paeth(a, b, c), expected, "{a} {b} {c}");
                    assert_eq!(paeth_simd(a, b, c), expected, "{a} {b} {c}");
                }
            }
        }
    }
}
