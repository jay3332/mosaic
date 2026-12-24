//! Blurring pictures.
//!
//! The pixels around each one are weighed with a gaussian, first in rows and then in columns. Large blurs first make the
//! picture smaller, blur that, and enlarge it again; no detail is lost that the blur wouldn't remove. So the work for a
//! pixel is limited, and is least for large blurs. The smaller picture's grid is fixed to the origin, so that a part of a
//! picture is blurred exactly like the whole.
//!
//! A white box on black differs from what a true gaussian gives by at most 1.6 levels of 255, or 3 for deviations of 6
//! pixels and more. The graphics renderer does the same.

use crate::geom::IRect;
use crate::kernels::{Kernels, Texture, Weights};
use crate::math;

/// Pictures are made smaller until the deviation is less than this many pixels.
const SHARP: f32 = 6.0;
/// Larger deviations make no visible difference.
pub(crate) const MAX_SIGMA: f32 = 500.0;

/// What is beyond the edges.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Beyond {
    /// Transparent pixels.
    Nothing,
    /// The picture mirrored.
    Mirror,
}

/// A picture being blurred, and memory for that.
#[derive(Default)]
pub(crate) struct Blur {
    /// The pixels, before and after.
    pub pixels: Vec<u32>,
    turned: Vec<u32>,
    line: Vec<u32>,
    wide: Vec<u32>,
    few: Vec<u32>,
    small: Vec<u32>,
    mirrored: Vec<Between>,
}

/// Where to find a pixel that is beyond the edges: between the centers of two pixels.
#[derive(Clone, Copy)]
struct Between {
    /// Its place, counted from the first one before the row.
    to: usize,
    pixels: [usize; 2],
    /// How much of the second pixel it gets, from 0 to 255.
    part: u32,
}

impl Between {
    fn read(self, row: &[u32]) -> u32 {
        let [a, b] = self.pixels.map(|x| row[x]);
        if self.part == 0 {
            return a;
        }
        let mix = |a: u32, b: u32| {
            let half = 0x80_0080;
            let sum = (a & 0xff_00ff) * (256 - self.part) + (b & 0xff_00ff) * self.part;
            ((sum + half) >> 8) & 0xff_00ff
        };
        mix(a, b) | mix(a >> 8, b >> 8) << 8
    }
}

/// A row of pixels to blur, or a column.
#[derive(Clone, Copy)]
struct Line {
    pixels: usize,
    /// How often its size was halved.
    halved: u32,
    /// Where the picture starts and ends, in pixels before they were halved. Smaller pictures have pixels that are only
    /// partly in it.
    from: usize,
    to: usize,
}

impl Line {
    /// For pixels `from` to `to` of the smaller size.
    fn new(area: (i32, i32), small: (i32, i32), halved: u32) -> Self {
        let first = small.0 << halved;
        Self {
            pixels: (small.1 - small.0) as usize,
            halved,
            from: (area.0 - first) as usize,
            to: (area.1 - first) as usize,
        }
    }

    /// The `pad` places before the first pixel and after the last one, mirrored at the ends of the picture. So are pixels
    /// with their centers beyond an end.
    fn mirrored(&self, pad: usize, out: &mut Vec<Between>) {
        out.clear();
        // In halves of pixels before they were halved.
        let (from, to) = (2 * self.from as i64, 2 * self.to as i64);
        let (pad, n) = (pad as i64, self.pixels as i64);
        let center = |x: i64| (2 * x + 1) << self.halved;
        let first = i64::from(center(0) < from);
        let last = n - i64::from(center(n - 1) > to);
        out.extend((-pad..first).chain(last..n + pad).map(|x| {
            let there_and_back = 2 * (to - from);
            let along = (center(x) - from).rem_euclid(there_and_back);
            let at = from + along.min(there_and_back - along) - center(0);
            let size = 2 << self.halved;
            let between = at.div_euclid(size);
            Between {
                to: (x + pad) as usize,
                pixels: [between, between + 1].map(|x| x.clamp(0, n - 1) as usize),
                part: ((at.rem_euclid(size) << 8) / size) as u32,
            }
        }));
    }
}

/// How often to halve the size, and the deviation that is left to do then.
fn halvings(sigma: f32) -> (u32, f32) {
    let sigma = sigma.min(MAX_SIGMA);
    let (mut n, mut small) = (0, sigma);
    while small >= SHARP {
        small *= 0.5;
        n += 1;
    }
    if n > 0 {
        // Averaging squares of s pixels has a variance of s^2 / 12, and enlarging with linear interpolation s^2 / 6.
        small = (small * small - 0.25).sqrt();
    }
    (n, small)
}

/// The same for the picture after it has been made smaller.
fn small_reach(sigma: f32) -> usize {
    (sigma * 3.0).ceil() as usize
}

/// How far away pixels have an influence.
pub(crate) fn reach(sigma: f32) -> i32 {
    if !visible(sigma) {
        return 0;
    }
    let (n, small) = halvings(sigma);
    let reach = small_reach(small) as i32;
    if n == 0 { reach } else { (reach + 2) << n }
}

/// Whether blurring changes anything.
pub(crate) fn visible(sigma: f32) -> bool {
    sigma > 0.05
}

impl Blur {
    /// Blurs `pixels`, which are those of `area`. Weights are of a gaussian with a standard deviation of `sigma` pixels.
    pub fn run(&mut self, k: &Kernels, area: IRect, sigma: f32, beyond: Beyond) {
        if !visible(sigma) || area.is_empty() {
            return;
        }
        let (n, sigma) = halvings(sigma);
        let weights = Weights::new(small_reach(sigma), |x| {
            let x = x as f64 / f64::from(sigma);
            math::exp(-0.5 * x * x)
        });
        if n == 0 {
            let mut pixels = std::mem::take(&mut self.pixels);
            self.both(k, &mut pixels, &area, &area, 0, &weights, beyond);
            self.pixels = pixels;
        } else {
            let small = self.shrink(k, area, n, beyond);
            let mut pixels = std::mem::take(&mut self.small);
            self.both(k, &mut pixels, &area, &small, n, &weights, beyond);
            enlarge(k, &pixels, small, &mut self.pixels, area, n);
            self.small = pixels;
        }
    }

    /// Blurs rows and then columns of a picture that covers `area` with the pixels in `small`.
    #[allow(clippy::too_many_arguments)]
    fn both(
        &mut self,
        k: &Kernels,
        pixels: &mut [u32],
        area: &IRect,
        small: &IRect,
        halved: u32,
        weights: &Weights,
        beyond: Beyond,
    ) {
        let mut turned = std::mem::take(&mut self.turned);
        if turned.len() < pixels.len() {
            turned.resize(pixels.len(), 0);
        }
        let part = &mut turned[..pixels.len()];
        let row = Line::new((area.left, area.right), (small.left, small.right), halved);
        let column = Line::new((area.top, area.bottom), (small.top, small.bottom), halved);
        self.rows(k, pixels, part, row, column.pixels, weights, beyond);
        self.rows(k, part, pixels, column, row.pixels, weights, beyond);
        self.turned = turned;
    }

    /// Blurs rows, which become columns.
    #[allow(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        k: &Kernels,
        from: &[u32],
        to: &mut [u32],
        row: Line,
        height: usize,
        weights: &Weights,
        beyond: Beyond,
    ) {
        let lines = k.lines();
        let width = row.pixels;
        let pad = weights.reach();
        self.mirrored.clear();
        if beyond == Beyond::Mirror {
            row.mirrored(pad, &mut self.mirrored);
        }
        let length = (width + 2 * pad) * lines;
        self.line.clear();
        self.line.resize(length, 0);
        if self.wide.len() < 2 * length {
            self.wide.resize(2 * length, 0);
        }
        // Kernels always take the same number of rows. If there are fewer, the last one is repeated.
        let is_short = height < lines;
        if is_short {
            self.few.resize(width * lines, 0);
        }
        let mut y = 0;
        while y < height {
            // Some rows may be done twice at the end, with the same result.
            let first = y.min(height.saturating_sub(lines));
            for l in 0..lines {
                let row = &from[(first + l).min(height - 1) * width..][..width];
                let line = &mut self.line[pad * lines..];
                for (to, p) in line[l..].iter_mut().step_by(lines).zip(row) {
                    *to = *p;
                }
                for place in &self.mirrored {
                    self.line[place.to * lines + l] = place.read(row);
                }
            }
            if is_short {
                k.weigh_lines(
                    &self.line,
                    &mut self.wide,
                    &mut self.few,
                    lines,
                    width,
                    weights,
                );
                for (to, from) in to.chunks_mut(height).zip(self.few.chunks(lines)) {
                    to.copy_from_slice(&from[..height]);
                }
            } else {
                let to = &mut to[first..];
                k.weigh_lines(&self.line, &mut self.wide, to, height, width, weights);
            }
            y += lines;
        }
    }

    /// Makes a picture 2^n times smaller in `small`. Returns the area of its pixels on the smaller grid.
    fn shrink(&mut self, k: &Kernels, area: IRect, n: u32, beyond: Beyond) -> IRect {
        let size = 1 << n;
        let small = IRect {
            left: area.left >> n,
            top: area.top >> n,
            right: (area.right + size - 1) >> n,
            bottom: (area.bottom + size - 1) >> n,
        };
        // Halved once while copying whole squares of 2^n pixels, and then in place.
        let (mut width, mut height) = (small.width() << n, small.height() << n);
        let (left, top) = (
            (area.left - (small.left << n)) as usize,
            (area.top - (small.top << n)) as usize,
        );
        let from_width = area.width();
        let line = &mut self.line;
        line.clear();
        line.resize(width * 2, 0);
        self.small.clear();
        self.small.resize(width * height / 4, 0);
        let rows = self.pixels.chunks_exact(from_width);
        // Squares that are partly outside get the average of what is inside, by repeating that.
        let (before, after) = match beyond {
            Beyond::Nothing => (Vec::new(), Vec::new()),
            Beyond::Mirror => {
                let first = (size as usize - top).min(rows.len());
                let last = (top + rows.len() - 1) % size as usize + 1;
                (
                    average_row(rows.clone().take(first)),
                    average_row(rows.clone().rev().take(last)),
                )
            }
        };
        let whole = left..left + from_width;
        for (y, to) in self.small.chunks_exact_mut(width / 2).enumerate() {
            for (l, line) in line.chunks_exact_mut(width).enumerate() {
                let row = match (2 * y + l).checked_sub(top) {
                    None => &before[..],
                    Some(y) => rows.clone().nth(y).unwrap_or(&after),
                };
                if row.is_empty() {
                    line.fill(0);
                    continue;
                }
                line[whole.clone()].copy_from_slice(row);
                let (before, after) = match beyond {
                    Beyond::Nothing => (0, 0),
                    Beyond::Mirror => {
                        let first = (size as usize).min(whole.end);
                        let last = (width - size as usize).max(left);
                        (average(&line[left..first]), average(&line[last..whole.end]))
                    }
                };
                line[..left].fill(before);
                line[whole.end..].fill(after);
            }
            let (top, bottom) = line.split_at(width);
            k.halve(to, top, bottom);
        }
        (width, height) = (width / 2, height / 2);
        for _ in 1..n {
            for y in 0..height / 2 {
                line[..2 * width].copy_from_slice(&self.small[2 * y * width..][..2 * width]);
                let (top, bottom) = line[..2 * width].split_at(width);
                let to = &mut self.small[y * width / 2..][..width / 2];
                k.halve(to, top, bottom);
            }
            (width, height) = (width / 2, height / 2);
        }
        self.small.truncate(width * height);
        small
    }
}

/// The average of a few pixels.
fn average(pixels: &[u32]) -> u32 {
    let mut sums = [0; 4];
    for p in pixels {
        for (sum, v) in sums.iter_mut().zip(p.to_le_bytes()) {
            *sum += u32::from(v);
        }
    }
    let n = pixels.len() as u32;
    u32::from_le_bytes(sums.map(|sum| ((sum + n / 2) / n) as u8))
}

/// The average of each column.
fn average_row<'a>(rows: impl ExactSizeIterator<Item = &'a [u32]>) -> Vec<u32> {
    let n = rows.len() as u32;
    let mut sums = Vec::new();
    for row in rows {
        sums.resize(row.len(), [0; 4]);
        for (sums, p) in sums.iter_mut().zip(row) {
            for (sum, v) in sums.iter_mut().zip(p.to_le_bytes()) {
                *sum += u32::from(v);
            }
        }
    }
    sums.iter()
        .map(|sums| u32::from_le_bytes(sums.map(|sum| ((sum + n / 2) / n) as u8)))
        .collect()
}

/// Makes a picture 2^n times larger again.
fn enlarge(k: &Kernels, from: &[u32], small: IRect, to: &mut [u32], area: IRect, n: u32) {
    let Some(texture) = Texture::new(from, small.width(), small.height()) else {
        return;
    };
    // Position of a pixel's center on the smaller grid, in 32.32 fixed point.
    let place = |at: i32, first: i32| {
        let center = (2 * i64::from(at) + 1) << (31 - n);
        center - (1 << 31) - (i64::from(first) << 32)
    };
    let step = 1_i64 << (32 - n);
    let u = place(area.left, small.left);
    for (y, row) in (area.top..).zip(to.chunks_exact_mut(area.width())) {
        k.bilinear(row, &texture, [u, place(y, small.top)], [step, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    fn blurred(area: IRect, pixels: &[u32], sigma: f32, beyond: Beyond) -> Vec<u32> {
        let mut all = Vec::new();
        for k in Kernels::available() {
            let mut blur = Blur {
                pixels: pixels.to_vec(),
                ..Blur::default()
            };
            blur.run(k, area, sigma, beyond);
            all.push(blur.pixels);
        }
        assert!(all.iter().all(|p| *p == all[0]));
        all.swap_remove(0)
    }

    #[test]
    fn a_box_becomes_a_gaussian() {
        let sigmas = [
            0.2, 1.0, 1.5, 2.4, 3.9, 5.2, 5.99, 6.0, 8.5, 11.9, 12.0, 16.0, 24.0, 40.0, 50.0,
        ];
        for sigma in sigmas {
            let r = reach(sigma);
            let mut worst: f64 = 0.0;
            // White boxes in all places relative to the grid of the smaller picture. The last one is a single edge in
            // each direction for everything that is looked at.
            for (by, size) in [(0, 1.0), (1, 2.0), (3, 3.0), (7, 0.1), (0, 100.0)] {
                let size = ((sigma * size) as i32 + 1).min(2 * r);
                let whole = IRect::new(by - r - 2, by - r - 2, size + 2 * r + 4, size + 2 * r + 4);
                let width = whole.width();
                let mut pixels = vec![0; width * width];
                for row in pixels
                    .chunks_exact_mut(width)
                    .skip(r as usize + 2)
                    .take(size as usize)
                {
                    row[r as usize + 2..][..size as usize].fill(u32::MAX);
                }
                let out = blurred(whole, &pixels, sigma, Beyond::Nothing);
                // What a true gaussian gives for a row through the box.
                let weight = |x: i32| math::exp(-0.5 * (f64::from(x) / f64::from(sigma)).powi(2));
                let far = 8 * r;
                let sums: Vec<f64> = (-far..=far)
                    .scan(0.0, |sum, x| {
                        *sum += weight(x);
                        Some(*sum)
                    })
                    .collect();
                let up_to = |x: i32| sums[(x + far) as usize] / sums[2 * far as usize];
                let ideal: Vec<f64> = (0..width as i32)
                    .map(|x| up_to(x - r - 2) - up_to(x - r - 2 - size))
                    .collect();
                for (row, y) in out.chunks_exact(width).zip(&ideal) {
                    for (p, x) in row.iter().zip(&ideal) {
                        let [red, g, b, a] = p.to_le_bytes();
                        assert!(red == g && g == b && b == a);
                        worst = worst.max((f64::from(a) - x * y * 255.0).abs());
                    }
                }
            }
            let limit = match halvings(sigma).0 {
                0 => 1.6,
                1 => 2.0,
                _ => 3.0,
            };
            assert!(worst < limit, "{sigma}: {worst}");
        }
    }

    #[test]
    fn parts_equal_the_whole() {
        let mut random = Random::new(5);
        for sigma in [1.0, 5.0, 9.0, 30.0] {
            let whole = IRect::new(-31, -17, 200, 150);
            // Only the middle has content, so that the blur stays inside.
            let r = reach(sigma);
            let content = whole.grow(-r.min(60));
            let pixel = |x: i32, y: i32, random: &mut Random| {
                let inside = content.contains(&IRect::new(x, y, 1, 1));
                if inside { random.premultiplied() } else { 0 }
            };
            let pixels: Vec<u32> = (whole.top..whole.bottom)
                .flat_map(|y| (whole.left..whole.right).map(move |x| (x, y)))
                .map(|(x, y)| pixel(x, y, &mut random))
                .collect();
            let out = blurred(whole, &pixels, sigma, Beyond::Nothing);
            // What is wanted, and what is needed for it.
            let part = IRect::new(20, 30, 21, 13);
            let input = part.grow(r).intersect(&whole);
            let crop = |from: &[u32], area: &IRect, r: &IRect| -> Vec<u32> {
                (r.top..r.bottom)
                    .flat_map(|y| {
                        let at = (y - area.top) as usize * area.width();
                        let x = (r.left - area.left) as usize;
                        from[at + x..at + x + r.width()].to_vec()
                    })
                    .collect()
            };
            let small = blurred(
                input,
                &crop(&pixels, &whole, &input),
                sigma,
                Beyond::Nothing,
            );
            assert_eq!(
                crop(&small, &input, &part),
                crop(&out, &whole, &part),
                "{sigma}"
            );
        }
    }

    #[test]
    fn mirrored_edges_keep_an_even_color() {
        for sigma in [0.3, 2.0, 4.0, 11.0, 300.0] {
            for (w, h) in [(1, 1), (5, 1), (1, 7), (33, 20)] {
                let pixels = vec![0xff20_4060; w * h];
                let area = IRect::new(3, -2, w as i32, h as i32);
                assert_eq!(blurred(area, &pixels, sigma, Beyond::Mirror), pixels);
            }
        }
    }

    #[test]
    fn places_beyond_the_edges() {
        let places = |line: Line, pad: usize| {
            let mut out = Vec::new();
            line.mirrored(pad, &mut out);
            out.iter()
                .map(|b| {
                    let [first, second] = b.pixels.map(|x| x as f32);
                    let part = b.part as f32 / 256.0;
                    (b.to, first + (second - first) * part)
                })
                .collect::<Vec<_>>()
        };
        let whole = Line::new((-5, -2), (-5, -2), 0);
        assert_eq!(
            places(whole, 4),
            [
                (0, 2.0),
                (1, 2.0),
                (2, 1.0),
                (3, 0.0),
                (7, 2.0),
                (8, 1.0),
                (9, 0.0),
                (10, 0.0)
            ]
        );
        // Pixels 3 to 10 on a grid of 4, of which there are three: mirrored at 0.75 and 2.5, so that the center of the
        // first one is outside.
        let small = Line::new((3, 10), (0, 3), 2);
        assert_eq!(
            places(small, 2),
            [(0, 1.5), (1, 1.5), (2, 0.5), (5, 1.0), (6, 0.5)]
        );
    }

    #[test]
    fn nothing_to_do() {
        assert_eq!(reach(0.0), 0);
        assert_eq!(reach(f32::NAN), 0);
        assert_eq!(
            blurred(IRect::new(0, 0, 1, 1), &[7], 0.0, Beyond::Nothing),
            [7]
        );
        assert_eq!(blurred(IRect::EMPTY, &[], 5.0, Beyond::Mirror), []);
    }
}
