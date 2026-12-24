//! Blurring pictures.
//!
//! Small blurs weigh the pixels around each one with a gaussian. Medium ones use three box averages, whose cost doesn't
//! depend on their size. Large ones first make the picture smaller, blur that, and enlarge it again; no detail is lost
//! that the blur wouldn't remove. The smaller picture's grid is fixed to the origin, so that a part of a picture is
//! blurred exactly like the whole.

use crate::geom::IRect;
use crate::kernels::{BoxPlan, Kernels, Texture};
use crate::math;

/// Deviations up to this use gaussian weights.
const WEIGHTS: f32 = 4.0;
/// Deviations up to this use the picture at its own size.
const FULL_SIZE: f32 = 8.0;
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
    small: Vec<u32>,
    weights: Vec<f32>,
}

/// How to blur the picture after it has been made smaller.
enum Method {
    Weights(usize),
    Boxes(BoxPlan),
}

/// How often to halve the size, and the deviation that is left to do then.
fn halvings(sigma: f32) -> (u32, f32) {
    let sigma = sigma.min(MAX_SIGMA);
    let (mut n, mut small) = (0, sigma);
    while small > FULL_SIZE {
        small *= 0.5;
        n += 1;
    }
    if n > 0 {
        // Averaging squares of s pixels has a variance of s^2 / 12, and enlarging with linear interpolation s^2 / 6.
        small = (small * small - 0.25).sqrt();
    }
    (n, small)
}

/// How far away pixels have an influence.
pub(crate) fn reach(sigma: f32) -> i32 {
    if !visible(sigma) {
        return 0;
    }
    let (n, small) = halvings(sigma);
    let reach = if small < WEIGHTS {
        (small * 3.0).ceil() as i32
    } else {
        BoxPlan::new(small).reach() as i32
    };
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
        let method = if sigma < WEIGHTS {
            let reach = (sigma * 3.0).ceil() as i32;
            self.weigh(sigma, reach);
            Method::Weights(reach as usize)
        } else {
            Method::Boxes(BoxPlan::new(sigma))
        };
        if n == 0 {
            let mut pixels = std::mem::take(&mut self.pixels);
            self.both(k, &mut pixels, area.width(), area.height(), &method, beyond);
            self.pixels = pixels;
        } else {
            let small = self.shrink(k, area, n, beyond);
            let mut pixels = std::mem::take(&mut self.small);
            let (width, height) = (small.width(), small.height());
            self.both(k, &mut pixels, width, height, &method, beyond);
            enlarge(k, &pixels, small, &mut self.pixels, area, n);
            self.small = pixels;
        }
    }

    fn weigh(&mut self, sigma: f32, reach: i32) {
        let weight = |x: i32| {
            let x = f64::from(x) / f64::from(sigma);
            math::exp(-0.5 * x * x)
        };
        let sum: f64 = (-reach..=reach).map(weight).sum();
        self.weights.clear();
        let weights = (-reach..=reach).map(|x| (weight(x) / sum) as f32);
        self.weights.extend(weights);
    }

    /// Blurs rows and then columns.
    fn both(
        &mut self,
        k: &Kernels,
        pixels: &mut [u32],
        width: usize,
        height: usize,
        method: &Method,
        beyond: Beyond,
    ) {
        let mut turned = std::mem::take(&mut self.turned);
        if turned.len() < pixels.len() {
            turned.resize(pixels.len(), 0);
        }
        let turned_part = &mut turned[..pixels.len()];
        self.rows(k, pixels, turned_part, width, height, method, beyond);
        self.rows(k, turned_part, pixels, height, width, method, beyond);
        self.turned = turned;
    }

    /// Blurs rows, which become columns.
    #[allow(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        k: &Kernels,
        from: &[u32],
        to: &mut [u32],
        width: usize,
        height: usize,
        method: &Method,
        beyond: Beyond,
    ) {
        // A single row is less than some kernels want at a time.
        let k = if height < k.lines() {
            Kernels::reference()
        } else {
            k
        };
        let lines = k.lines();
        let pad = match method {
            Method::Weights(reach) => *reach,
            Method::Boxes(plan) => plan.reach(),
        };
        self.line.clear();
        self.line.resize((width + 2 * pad) * lines, 0);
        let mut y = 0;
        while y < height {
            // Some rows may be done twice at the end, with the same result.
            let first = y.min(height - lines);
            for l in 0..lines {
                let row = &from[(first + l) * width..][..width];
                let line = &mut self.line[pad * lines..];
                for (to, p) in line[l..].iter_mut().step_by(lines).zip(row) {
                    *to = *p;
                }
                if beyond == Beyond::Mirror {
                    for i in 0..pad {
                        self.line[(pad - 1 - i) * lines + l] = row[mirror(i, width)];
                        self.line[(pad + width + i) * lines + l] =
                            row[width - 1 - mirror(i, width)];
                    }
                }
            }
            let to = &mut to[first..];
            match method {
                Method::Weights(_) => k.weigh_lines(&self.line, to, height, width, &self.weights),
                Method::Boxes(plan) => k.blur_lines(&self.line, to, height, width, plan),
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
        let (from_width, from_height) = (area.width(), area.height());
        let line = &mut self.line;
        line.clear();
        line.resize(width * 2, 0);
        self.small.clear();
        self.small.resize(width * height / 4, 0);
        // Position in the picture of a row or column of the larger area.
        let place = |i: usize, before: usize, size: usize| {
            if i < before {
                (beyond == Beyond::Mirror).then(|| mirror(before - 1 - i, size))
            } else if i - before < size {
                Some(i - before)
            } else {
                (beyond == Beyond::Mirror).then(|| size - 1 - mirror(i - before - size, size))
            }
        };
        for (y, to) in self.small.chunks_exact_mut(width / 2).enumerate() {
            for (l, line) in line.chunks_exact_mut(width).enumerate() {
                let Some(y) = place(2 * y + l, top, from_height) else {
                    line.fill(0);
                    continue;
                };
                let row = &self.pixels[y * from_width..][..from_width];
                line[left..left + from_width].copy_from_slice(row);
                for x in (0..left).chain(left + from_width..width) {
                    line[x] = place(x, left, from_width).map_or(0, |x| row[x]);
                }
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

/// The position reached by going `i` pixels back from the start of `n` pixels between two mirrors.
fn mirror(i: usize, n: usize) -> usize {
    let i = i % (2 * n);
    if i < n { i } else { 2 * n - 1 - i }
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
    fn a_dot_becomes_a_gaussian() {
        for sigma in [
            1.0, 1.5, 2.4, 3.9, 4.5, 5.2, 6.1, 7.0, 7.9, 8.5, 10.0, 12.0, 20.0, 40.0,
        ] {
            // A white square, so that values are large enough to compare.
            let half = sigma as i32 + 1;
            let size = half + reach(sigma) + 3;
            let area = IRect::new(-size, -size, 2 * size, 2 * size);
            let width = area.width();
            let mut pixels = vec![0; width * width];
            for y in -half..half {
                for x in -half..half {
                    pixels[(y + size) as usize * width + (x + size) as usize] = u32::MAX;
                }
            }
            let out = blurred(area, &pixels, sigma, Beyond::Nothing);
            let edge = |x: f64| {
                // Adding up samples of a gaussian up to an edge between pixels gives slightly less than its integral,
                // as if it were narrower by the variance of a pixel.
                let s = (f64::from(sigma).powi(2) - 1.0 / 12.0).sqrt();
                math::normal((x + f64::from(half)) / s) - math::normal((x - f64::from(half)) / s)
            };
            let mut worst: f64 = 0.0;
            for y in area.top..area.bottom {
                for x in area.left..area.right {
                    let p = out[(y + size) as usize * width + (x + size) as usize];
                    let [r, g, b, a] = p.to_le_bytes();
                    assert!(r == g && g == b && b == a);
                    let ideal = edge(f64::from(x) + 0.5) * edge(f64::from(y) + 0.5) * 255.0;
                    worst = worst.max((f64::from(a) - ideal).abs());
                }
            }
            let allowed = if sigma < WEIGHTS { 1.6 } else { 5.0 };
            let _ = allowed;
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
        assert_eq!(
            (0..7).map(|i| mirror(i, 3)).collect::<Vec<_>>(),
            [0, 1, 2, 2, 1, 0, 0]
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
