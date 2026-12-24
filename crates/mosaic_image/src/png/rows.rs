//! From the bytes of a PNG row to RGBA pixels.

use super::Header;
use crate::{Error, be16};

/// Undoes the filter named by the first byte of `row`. `above` is the row before it, or zeros.
pub(super) fn unfilter(row: &mut [u8], above: &[u8], bytes_per_pixel: usize) -> Result<(), Error> {
    let (Some((&mut filter, row)), Some((_, above))) = (row.split_first_mut(), above.split_first()) else {
        return Ok(());
    };
    match (filter, bytes_per_pixel) {
        (0, _) => {}
        (2, _) => {
            for (v, up) in row.iter_mut().zip(above) {
                *v = v.wrapping_add(*up);
            }
        }
        // A constant size lets the compiler keep a whole pixel in registers.
        (1 | 3 | 4, 1) => unfilter_pixels::<1>(filter, row, above),
        (1 | 3 | 4, 2) => unfilter_pixels::<2>(filter, row, above),
        (1 | 3 | 4, 3) => unfilter_pixels::<3>(filter, row, above),
        (1 | 3 | 4, 4) => unfilter_pixels::<4>(filter, row, above),
        (1 | 3 | 4, 6) => unfilter_pixels::<6>(filter, row, above),
        (1 | 3 | 4, _) => unfilter_pixels::<8>(filter, row, above),
        _ => return Err(Error::Corrupt("a row has an unknown filter")),
    }
    Ok(())
}

fn unfilter_pixels<const N: usize>(filter: u8, row: &mut [u8], above: &[u8]) {
    let pixels = row.as_chunks_mut::<N>().0.iter_mut().zip(above.as_chunks::<N>().0);
    let mut left = [0u8; N];
    let mut corner = [0u8; N];
    match filter {
        1 => {
            for (p, _) in pixels {
                for i in 0..N {
                    left[i] = left[i].wrapping_add(p[i]);
                }
                *p = left;
            }
        }
        3 => {
            for (p, up) in pixels {
                for i in 0..N {
                    let average = (u16::from(left[i]) + u16::from(up[i])) >> 1;
                    left[i] = p[i].wrapping_add(average as u8);
                }
                *p = left;
            }
        }
        _ => {
            for (p, up) in pixels {
                for i in 0..N {
                    left[i] = p[i].wrapping_add(paeth(left[i], up[i], corner[i]));
                }
                *p = left;
                corner = *up;
            }
        }
    }
}

/// Whichever of the three neighbors is nearest to `left + up - corner`.
#[inline]
pub(super) fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let (a, b, c) = (i16::from(left), i16::from(up), i16::from(corner));
    let (pa, pb) = (b - c, a - c);
    let pc = (pa + pb).abs();
    let (pa, pb) = (pa.abs(), pb.abs());
    // Selects without branches, which would be mispredicted all the time.
    let best = if pb < pa { b } else { a };
    let distance = pa.min(pb);
    (if pc < distance { c } else { best }) as u8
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
                key = header.transparency.and_then(|t| be16(t, 0)).map(|gray| [gray; 3]);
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
        Expand { depth, channels, interlaced: header.interlaced, colors, key }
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

    #[test]
    fn narrow_rounds_to_nearest() {
        for v in 0..=u16::MAX {
            assert_eq!(narrow(v), (f64::from(v) / 257.0).round() as u8);
        }
    }

    #[test]
    fn paeth_is_the_one_of_the_standard() {
        for a in (0..=255u8).step_by(5) {
            for b in (0..=255u8).step_by(3) {
                for c in 0..=255u8 {
                    let p = i32::from(a) + i32::from(b) - i32::from(c);
                    let [pa, pb, pc] = [a, b, c].map(|v| (p - i32::from(v)).abs());
                    let expected = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    assert_eq!(paeth(a, b, c), expected, "{a} {b} {c}");
                }
            }
        }
    }
}
