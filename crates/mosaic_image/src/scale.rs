//! Other sizes of a picture.
//!
//! Smaller ones are averages over the area that each new pixel covers, computed in linear light, so that fine detail
//! keeps its brightness. Larger ones are cubic (Catmull-Rom), computed on stored values, where overshoot shows least.

use std::ops::Range;

use crate::color::{Srgb, is_opaque, mul255, srgb, unpremultiply};
use crate::{Error, MOST_PIXELS, Pixels, reserved, zeroed};

/// Makes a picture smaller while its rows arrive.
pub(crate) struct Shrink {
    /// The size of what arrives, in eighths of its columns and rows.
    source: (u64, u64),
    target: (u32, u32),
    /// The new rows that are still to come.
    rows: u32,
    /// The old columns of each new one.
    spans: Vec<Span>,
    /// The incoming row in linear light, premultiplied.
    linear: Vec<[f32; 4]>,
    /// The incoming row at its new width.
    narrow: Vec<[f32; 4]>,
    /// Sum for the new row that is being filled.
    sum: Vec<[f32; 4]>,
    /// What was in `sum` before the last [`MANY`] rows, if a new row can have more: small numbers get lost in a large sum.
    total: Vec<[f64; 4]>,
    /// How many rows are in `sum`.
    added: usize,
    /// How much of the new row is still missing, in units of 1 / `target.1` eighths of old rows.
    missing: u64,
    /// How much of the first old row belongs to new ones that aren't asked for.
    skip: u64,
    data: Vec<u8>,
    srgb: &'static Srgb,
}

/// How many values are added with 32 bits.
const MANY: usize = 4096;

/// The old columns that a new one covers: some completely, and those before and after them in part.
struct Span {
    start: usize,
    end: usize,
    /// How much the partly covered ones count, and 0 if there are none.
    before: f32,
    after: f32,
}

impl Shrink {
    /// From a picture with `columns` and the size `source`, which is in eighths, so that a part of the last column and row can
    /// be outside of it. `target` must not be larger in any direction, and not zero. Only its `rows` are made, for which
    /// the old rows from [`first_row`](Self::first_row) on are needed.
    pub fn new(
        columns: u32,
        source: (u64, u64),
        target: (u32, u32),
        rows: Range<u32>,
    ) -> Result<Shrink, Error> {
        let from = source.0;
        // An old column, in units of 1 / `target.0` eighths of one, so that everything is a whole number.
        let one = 8 * u64::from(target.0);
        let mut spans = reserved(target.0 as usize)?;
        for i in 0..u64::from(target.0) {
            let (start, end) = (i * from, (i + 1) * from);
            spans.push(Span {
                start: start.div_ceil(one) as usize,
                end: (end / one) as usize,
                before: (start.next_multiple_of(one) - start) as f32 / from as f32,
                after: (end % one) as f32 / from as f32,
            });
        }
        let new = target.0 as usize;
        let is_many = source.1 / u64::from(target.1) >= 8 * MANY as u64;
        Ok(Shrink {
            source,
            target,
            rows: rows.end - rows.start,
            spans,
            linear: zeroed(columns as usize)?,
            narrow: zeroed(new)?,
            sum: zeroed(new)?,
            total: zeroed(if is_many { new } else { 0 })?,
            added: 0,
            missing: source.1,
            skip: u64::from(rows.start) * source.1 % (8 * u64::from(target.1)),
            data: reserved(new * (rows.end - rows.start) as usize * 4)?,
            srgb: srgb(),
        })
    }

    /// The first old row that a new one needs.
    fn first_row(height: u32, new_height: u32, row: u32) -> usize {
        (u64::from(row) * u64::from(height) / u64::from(new_height)) as usize
    }

    /// Takes the next row of straight RGBA pixels.
    pub fn row(&mut self, row: &[u8]) {
        let pixels = row.as_chunks::<4>().0;
        if is_opaque(row) {
            self.narrow_opaque(pixels);
        } else {
            self.narrow_any(pixels);
        }

        let old = self.source.1;
        let mut left = 8 * u64::from(self.target.1) - std::mem::take(&mut self.skip);
        while left > 0 && self.rows > 0 {
            let part = left.min(self.missing);
            let weight = part as f32 / old as f32;
            for (sum, v) in self.sum.iter_mut().zip(&self.narrow) {
                for i in 0..4 {
                    sum[i] += v[i] * weight;
                }
            }
            self.added += 1;
            if self.added == MANY {
                self.added = 0;
                for (total, sum) in self.total.iter_mut().zip(&mut self.sum) {
                    let sum = std::mem::take(sum);
                    *total = std::array::from_fn(|i| total[i] + f64::from(sum[i]));
                }
            }
            left -= part;
            self.missing -= part;
            if self.missing == 0 {
                self.push_row();
                self.missing = old;
            }
        }
    }

    fn narrow_opaque(&mut self, row: &[[u8; 4]]) {
        let whole = (8 * u64::from(self.target.0)) as f32 / self.source.0 as f32;
        for (span, out) in self.spans.iter().zip(&mut self.narrow) {
            let mut sum = [0.0; 3];
            for row in row[span.start..span.end].chunks(MANY) {
                let mut part = [0.0; 3];
                for &[r, g, b, _] in row {
                    part[0] += self.srgb.linear(r);
                    part[1] += self.srgb.linear(g);
                    part[2] += self.srgb.linear(b);
                }
                sum = std::array::from_fn(|i| sum[i] + part[i] * whole);
            }
            let mut add = |p: [u8; 4], weight: f32| {
                for (sum, v) in sum.iter_mut().zip(p) {
                    *sum += self.srgb.linear(v) * weight;
                }
            };
            if span.before > 0.0 {
                add(row[span.start - 1], span.before);
            }
            if span.after > 0.0 {
                add(row[span.end], span.after);
            }
            *out = [sum[0], sum[1], sum[2], 1.0];
        }
    }

    fn narrow_any(&mut self, row: &[[u8; 4]]) {
        for (p, out) in row.iter().zip(&mut self.linear) {
            let alpha = f32::from(p[3]) * (1.0 / 255.0);
            let [r, g, b] = [p[0], p[1], p[2]].map(|v| self.srgb.linear(v) * alpha);
            *out = [r, g, b, alpha];
        }
        let whole = (8 * u64::from(self.target.0)) as f32 / self.source.0 as f32;
        for (span, out) in self.spans.iter().zip(&mut self.narrow) {
            let mut sum = [0.0f32; 4];
            for row in self.linear[span.start..span.end].chunks(MANY) {
                let mut part = [0.0f32; 4];
                for p in row {
                    for i in 0..4 {
                        part[i] += p[i];
                    }
                }
                sum = std::array::from_fn(|i| sum[i] + part[i] * whole);
            }
            let mut add = |p: [f32; 4], weight: f32| {
                for i in 0..4 {
                    sum[i] += p[i] * weight;
                }
            };
            if span.before > 0.0 {
                add(self.linear[span.start - 1], span.before);
            }
            if span.after > 0.0 {
                add(self.linear[span.end], span.after);
            }
            *out = sum;
        }
    }

    fn push_row(&mut self) {
        for (sum, total) in self.sum.iter_mut().zip(&mut self.total) {
            let total = std::mem::take(total);
            *sum = std::array::from_fn(|i| (total[i] + f64::from(sum[i])) as f32);
        }
        self.added = 0;
        self.rows -= 1;
        for sum in &mut self.sum {
            let sum = std::mem::take(sum);
            let alpha = (sum[3] * 255.0 + 0.5) as u8;
            let pixel = if alpha == 255 {
                let [r, g, b, _] = self.srgb.stored(sum);
                [r, g, b, 255]
            } else if alpha == 0 {
                [0; 4]
            } else {
                let [r, g, b, _] = self.srgb.stored(sum.map(|v| v / sum[3]));
                [mul255(r, alpha), mul255(g, alpha), mul255(b, alpha), alpha]
            };
            self.data.extend_from_slice(&pixel);
        }
    }

    /// The smaller picture, which lacks data when rows are missing.
    pub fn finish(self) -> Pixels {
        Pixels {
            width: self.target.0,
            height: self.target.1,
            data: self.data,
        }
    }
}

/// Makes a picture larger or smaller, or both. Sizes of zero count as one.
///
/// Fails only when there is not enough memory, or `data` of the picture does not fit its size.
pub fn resample(pixels: &Pixels, width: u32, height: u32) -> Result<Pixels, Error> {
    if !pixels.is_valid() {
        return Err(Error::Corrupt("size and data of the pixels disagree"));
    }
    let (width, height) = (width.max(1), height.max(1));
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err(Error::OutOfMemory);
    }
    let small = (width.min(pixels.width), height.min(pixels.height));
    if small == (pixels.width, pixels.height) {
        return enlarge(pixels, width, height);
    }
    let shrunk = shrink(pixels, small)?;
    if small == (width, height) {
        Ok(shrunk)
    } else {
        enlarge(&shrunk, width, height)
    }
}

fn shrink(pixels: &Pixels, target: (u32, u32)) -> Result<Pixels, Error> {
    Ok(shrink_rows(pixels, target, 0..target.1)?.finish())
}

/// Brings a smaller picture up to date after some rows of the large one have changed.
pub(crate) fn update(small: &mut Pixels, pixels: &Pixels, rows: Range<usize>) -> Result<(), Error> {
    let (old, new) = (u64::from(pixels.height), u64::from(small.height));
    let start = (rows.start as u64 * new / old) as u32;
    let end = (rows.end as u64 * new).div_ceil(old) as u32;
    if start < end {
        let part = shrink_rows(pixels, (small.width, small.height), start..end)?;
        let at = start as usize * small.width as usize * 4;
        small.data[at..at + part.data.len()].copy_from_slice(&part.data);
    }
    Ok(())
}

fn shrink_rows(pixels: &Pixels, target: (u32, u32), rows: Range<u32>) -> Result<Shrink, Error> {
    let first = Shrink::first_row(pixels.height, target.1, rows.start);
    let size = (u64::from(pixels.width) * 8, u64::from(pixels.height) * 8);
    let mut shrink = Shrink::new(pixels.width, size, target, rows)?;
    let stride = pixels.width as usize * 4;
    let mut straight: Vec<u8> = zeroed(stride)?;
    for row in pixels.data.chunks_exact(stride).skip(first) {
        if shrink.rows == 0 {
            break;
        }
        if is_opaque(row) {
            shrink.row(row);
            continue;
        }
        for (p, out) in row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(straight.as_chunks_mut::<4>().0)
        {
            *out = unpremultiply(*p);
        }
        shrink.row(&straight);
    }
    Ok(shrink)
}

/// The four old places that a new one is made of, and how much each counts.
#[derive(Clone, Copy)]
struct Cubic {
    from: [u32; 4],
    weights: [f32; 4],
}

fn cubics(old: u32, new: u32) -> Result<Vec<Cubic>, Error> {
    let mut cubics = reserved(new as usize)?;
    let last = i64::from(old) - 1;
    cubics.extend((0..new).map(|i| {
        let place = (f64::from(i) + 0.5) * f64::from(old) / f64::from(new) - 0.5;
        let before = place.floor();
        let t = (place - before) as f32;
        let from = [-1, 0, 1, 2].map(|d| (before as i64 + d).clamp(0, last) as u32);
        let weights = [
            t * (-0.5 + t * (1.0 - 0.5 * t)),
            1.0 + t * t * (-2.5 + 1.5 * t),
            t * (0.5 + t * (2.0 - 1.5 * t)),
            t * t * (-0.5 + 0.5 * t),
        ];
        Cubic { from, weights }
    }));
    Ok(cubics)
}

/// To a size that is not smaller in any direction.
fn enlarge(pixels: &Pixels, width: u32, height: u32) -> Result<Pixels, Error> {
    if (width, height) == (pixels.width, pixels.height) {
        return pixels.try_clone();
    }
    let (columns, rows) = (cubics(pixels.width, width)?, cubics(pixels.height, height)?);
    let mut data: Vec<u8> = zeroed(width as usize * height as usize * 4)?;
    // The last four old rows at their new width. Row `y` is in place `y % 4`.
    let mut wide: Vec<Vec<[f32; 4]>> = Vec::new();
    for _ in 0..4 {
        wide.push(zeroed(width as usize)?);
    }
    let mut present = [u32::MAX; 4];
    let stride = pixels.width as usize * 4;
    for (out, cubic) in data.chunks_exact_mut(width as usize * 4).zip(&rows) {
        for y in cubic.from {
            let place = y as usize % 4;
            if present[place] != y {
                present[place] = y;
                let row = pixels.data[y as usize * stride..][..stride]
                    .as_chunks::<4>()
                    .0;
                widen(row, &columns, &mut wide[place]);
            }
        }
        let [a, b, c, d] = cubic.from.map(|y| wide[y as usize % 4].as_slice());
        let w = cubic.weights;
        for ((((out, a), b), c), d) in out
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(a)
            .zip(b)
            .zip(c)
            .zip(d)
        {
            let mut v = [0.0f32; 4];
            for i in 0..4 {
                v[i] = (a[i] * w[0] + b[i] * w[1] + c[i] * w[2] + d[i] * w[3] + 0.5).max(0.0);
            }
            let alpha = v[3] as u8;
            // A premultiplied color can't be larger than its alpha.
            *out = [
                (v[0] as u8).min(alpha),
                (v[1] as u8).min(alpha),
                (v[2] as u8).min(alpha),
                alpha,
            ];
        }
    }
    Ok(Pixels {
        width,
        height,
        data,
    })
}

fn widen(row: &[[u8; 4]], columns: &[Cubic], out: &mut [[f32; 4]]) {
    for (cubic, out) in columns.iter().zip(out) {
        let [a, b, c, d] = cubic.from.map(|x| row[x as usize]);
        let w = cubic.weights;
        for i in 0..4 {
            out[i] = f32::from(a[i]) * w[0]
                + f32::from(b[i]) * w[1]
                + f32::from(c[i]) * w[2]
                + f32::from(d[i]) * w[3];
        }
    }
}

/// The picture at half its size, half of that, and so on until one pixel is left. The picture itself is not included.
pub fn mipmaps(pixels: &Pixels) -> Result<Vec<Pixels>, Error> {
    if !pixels.is_valid() {
        return Err(Error::Corrupt("size and data of the pixels disagree"));
    }
    let mut levels: Vec<Pixels> = Vec::new();
    loop {
        let last = levels.last().unwrap_or(pixels);
        if (last.width, last.height) == (1, 1) {
            return Ok(levels);
        }
        let next = shrink(last, ((last.width / 2).max(1), (last.height / 2).max(1)))?;
        levels.push(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    fn picture(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Pixels {
        let data = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| pixel(x, y))
            .collect();
        Pixels {
            width,
            height,
            data,
        }
    }

    fn noise(width: u32, height: u32, seed: u64) -> Pixels {
        let mut random = Random::new(seed);
        picture(width, height, |_, _| {
            let [r, g, b, a] = random.next().to_be_bytes();
            [mul255(r, a), mul255(g, a), mul255(b, a), a]
        })
    }

    const SIZES: [(u32, u32); 12] = [
        (1, 1),
        (1, 9),
        (2, 2),
        (5, 3),
        (7, 40),
        (8, 8),
        (9, 1),
        (16, 16),
        (17, 15),
        (31, 33),
        (40, 7),
        (64, 48),
    ];

    #[test]
    fn one_color_stays_the_same_at_every_size() {
        for color in [
            [0, 0, 0, 0],
            [255; 4],
            [1, 2, 3, 255],
            [10, 100, 128, 128],
            [200, 13, 77, 255],
            [0, 1, 1, 1],
        ] {
            let pixels = picture(16, 9, |_, _| color);
            for (w, h) in SIZES {
                let result = resample(&pixels, w, h).unwrap();
                assert_eq!((result.width, result.height), (w, h));
                assert!(result.is_valid());
                let same = |p: &[u8; 4]| {
                    p.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1) && p[3] == color[3]
                };
                assert!(
                    result.data.as_chunks::<4>().0.iter().all(same),
                    "{color:?} at {w}x{h}"
                );
            }
        }
    }

    #[test]
    fn colors_never_exceed_their_alpha_and_opaque_stays_opaque() {
        for (i, (w, h)) in SIZES.into_iter().enumerate() {
            let mut pixels = noise(w, h, i as u64 + 1);
            for (w, h) in SIZES {
                let result = resample(&pixels, w, h).unwrap();
                assert!(
                    result
                        .data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|[r, g, b, a]| r <= a && g <= a && b <= a)
                );
            }
            pixels
                .data
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p[3] = 255);
            for (w, h) in SIZES {
                assert!(resample(&pixels, w, h).unwrap().is_opaque());
            }
        }
    }

    #[test]
    fn smaller_pixels_are_averages_of_light() {
        // Black and white stripes have half the light, which is 187.5 and not 128 when stored.
        let stripes = picture(
            8,
            8,
            |x, _| if x % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] },
        );
        let result = resample(&stripes, 4, 4).unwrap();
        assert!(
            result
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|v| matches!(v, 187 | 188)))
        );

        // Any size gives the average over the exact area.
        let pixels = noise(23, 17, 5);
        let light = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        for (w, h) in [(1, 1), (3, 2), (10, 17), (22, 5), (23, 16)] {
            let result = resample(&pixels, w, h).unwrap();
            for (i, got) in result.data.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (f64::from(i as u32 % w), f64::from(i as u32 / w));
                let (sx, sy) = (23.0 / f64::from(w), 17.0 / f64::from(h));
                let mut sum = [0.0; 4];
                for (j, p) in pixels.data.as_chunks::<4>().0.iter().enumerate() {
                    let cover = |at: usize, start: f64, size: f64| {
                        let at = at as f64;
                        ((at + 1.0).min((start + 1.0) * size) - at.max(start * size)).max(0.0)
                            / size
                    };
                    let weight = cover(j % 23, x, sx) * cover(j / 23, y, sy);
                    let alpha = f64::from(p[3]) / 255.0;
                    let [r, g, b, _] = unpremultiply(*p);
                    for (sum, v) in sum.iter_mut().zip([
                        light(r) * alpha,
                        light(g) * alpha,
                        light(b) * alpha,
                        alpha,
                    ]) {
                        *sum += v * weight;
                    }
                }
                let alpha = sum[3];
                assert!((f64::from(got[3]) - alpha * 255.0).abs() < 0.51);
                for i in 0..3 {
                    let v = sum[i] / alpha;
                    let v = if v <= 0.0031308 {
                        v * 12.92
                    } else {
                        1.055 * v.powf(1.0 / 2.4) - 0.055
                    };
                    assert!(
                        (f64::from(got[i]) - v * alpha * 255.0).abs() < 1.3,
                        "{w}x{h} pixel {i}: {got:?} {sum:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn larger_pictures_are_smooth_and_centered() {
        // A straight slope stays one, except at the edges.
        let slope = picture(16, 1, |x, _| [x as u8 * 16, 0, 0, 255]);
        let result = resample(&slope, 64, 3).unwrap();
        for x in 8..56 {
            let wanted = ((x as f32 + 0.5) / 4.0 - 0.5) * 16.0;
            assert!((f32::from(result.data[x * 4]) - wanted).abs() <= 1.0);
        }
        // Mirrored input gives mirrored output, so nothing is shifted.
        let pixels = noise(9, 7, 3);
        let mirror = |p: &Pixels| {
            picture(p.width, p.height, |x, y| {
                let i = ((p.height - 1 - y) * p.width + p.width - 1 - x) as usize * 4;
                [p.data[i], p.data[i + 1], p.data[i + 2], p.data[i + 3]]
            })
        };
        for (w, h) in [(18, 14), (31, 9), (4, 20), (5, 3)] {
            let (a, b) = (
                resample(&mirror(&pixels), w, h).unwrap(),
                mirror(&resample(&pixels, w, h).unwrap()),
            );
            assert!(
                a.data.iter().zip(&b.data).all(|(a, b)| a.abs_diff(*b) <= 1),
                "{w}x{h}"
            );
        }
    }

    #[test]
    fn mipmaps_halve_down_to_one_pixel() {
        let sizes: Vec<_> = mipmaps(&noise(13, 4, 1))
            .unwrap()
            .iter()
            .map(|p| (p.width, p.height))
            .collect();
        assert_eq!(sizes, [(6, 2), (3, 1), (1, 1)]);
        assert!(mipmaps(&noise(1, 1, 1)).unwrap().is_empty());
        assert!(mipmaps(&Pixels::default()).is_err());
        assert!(
            resample(
                &Pixels {
                    width: 2,
                    height: 2,
                    data: vec![0; 15]
                },
                1,
                1
            )
            .is_err()
        );
    }
}
