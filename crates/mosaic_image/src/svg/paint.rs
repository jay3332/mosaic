//! The colors of an area, and putting them on a canvas.

use super::budget::Budget;
use super::raster::{Area, Mask, RUN, mul255};
use super::values::{Point, Transform};
use crate::{Error, filled};

/// Premultiplied pixels, all transparent at the start.
pub(super) struct Canvas {
    pub width: usize,
    pub pixels: Vec<[u8; 4]>,
    /// What has been painted on.
    pub used: Area,
}

const EMPTY: Area = Area {
    left: usize::MAX,
    top: usize::MAX,
    right: 0,
    bottom: 0,
};

impl Canvas {
    pub fn new(width: usize, height: usize) -> Result<Canvas, Error> {
        Ok(Canvas {
            width,
            pixels: filled(width * height, [0; 4])?,
            used: EMPTY,
        })
    }

    fn row_mut(&mut self, y: usize, from: usize, to: usize) -> &mut [[u8; 4]] {
        &mut self.pixels[y * self.width + from..y * self.width + to]
    }

    /// Paints pixels in row `y` from `x` on, as far as they are covered. Call `use_area` before. Returns how many steps
    /// it took.
    pub fn paint(
        &mut self,
        x: usize,
        y: usize,
        covered: &mut [u8],
        clip: Option<&Mask>,
        source: &Source,
    ) -> u64 {
        if let Some(clip) = clip {
            clip.reduce(x, y, covered);
        }
        let row = self.row_mut(y, x, x + covered.len());
        let mut steps = 0;
        each_run(row, covered, |i, pixels, covered| {
            let colors = match source {
                Source::Color(color) => {
                    if color[3] == 255 && covered.iter().fold(255, |a, v| a & v) == 255 {
                        *pixels = [*color; RUN];
                        steps += RUN as u64 / 8;
                        return;
                    }
                    [*color; RUN]
                }
                Source::Gradient(gradient) => {
                    steps += 4 * RUN as u64;
                    gradient.run([(x + i) as f32 + 0.5, y as f32 + 0.5])
                }
            };
            blend(pixels, &colors, covered);
            steps += RUN as u64;
        });
        steps
    }

    /// Puts another canvas on top, less where the mask covers less, and empties it.
    pub fn put(
        &mut self,
        top: &mut Canvas,
        opacity: u8,
        mask: Option<&Mask>,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let area = std::mem::replace(&mut top.used, EMPTY);
        if area.is_empty() {
            return Ok(());
        }
        self.use_area(&area);
        let mut covered = filled(area.width(), 0)?;
        for y in area.top..area.bottom {
            covered.fill(opacity);
            if let Some(mask) = mask {
                mask.reduce(area.left, y, &mut covered);
            }
            let row = self.row_mut(y, area.left, area.right);
            let from = top.row_mut(y, area.left, area.right);
            let mut steps = area.width() as u64 / 2;
            each_run(row, &covered, |i, pixels, covered| {
                let end = (i + RUN).min(from.len());
                let from = &mut from[i..end];
                let mut colors = [[0; 4]; RUN];
                colors[..from.len()].copy_from_slice(from);
                // A layer is as large as the picture, and most of it is empty.
                if colors.iter().fold(0, |a, color| a | color[3]) > 0 {
                    from.fill([0; 4]);
                    blend(pixels, &colors, covered);
                    steps += 2 * RUN as u64;
                }
            });
            budget.spend(steps)?;
        }
        Ok(())
    }

    /// How opaque or how bright each pixel is, as a mask. Empties the canvas.
    pub fn take_mask(&mut self, uses_alpha: bool, budget: &mut Budget) -> Result<Mask, Error> {
        let area = std::mem::replace(&mut self.used, EMPTY);
        budget.spend(2 * area.pixels())?;
        let mut mask = Mask::new(area, budget)?;
        for y in area.top..area.bottom {
            let row = self.row_mut(y, area.left, area.right);
            for (v, p) in mask.row_mut(area.left, y).iter_mut().zip(row) {
                let [r, g, b, a] = std::mem::take(p);
                // Premultiplied colors are already less bright where they are transparent.
                let [r, g, b] = [r, g, b].map(u32::from);
                let brightness = (r * 13933 + g * 46871 + b * 4732 + 32768) >> 16;
                *v = if uses_alpha { a } else { brightness as u8 };
            }
        }
        Ok(mask)
    }

    /// Remembers what is painted on.
    pub fn use_area(&mut self, area: &Area) {
        self.used.left = self.used.left.min(area.left);
        self.used.top = self.used.top.min(area.top);
        self.used.right = self.used.right.max(area.right);
        self.used.bottom = self.used.bottom.max(area.bottom);
    }
}

/// Goes through pixels that are covered, together with those next to them. Passes on the index of the first in a run.
#[inline]
fn each_run(
    row: &mut [[u8; 4]],
    covered: &[u8],
    mut f: impl FnMut(usize, &mut [[u8; 4]; RUN], &[u8; RUN]),
) {
    let (runs, rest) = row.as_chunks_mut();
    let (covered, covered_rest) = covered.as_chunks();
    for (i, (pixels, covered)) in runs.iter_mut().zip(covered).enumerate() {
        if *covered != [0; RUN] {
            f(i * RUN, pixels, covered);
        }
    }
    if !rest.is_empty() {
        let mut pixels = [[0; 4]; RUN];
        let mut covered = [0; RUN];
        pixels[..rest.len()].copy_from_slice(rest);
        covered[..rest.len()].copy_from_slice(covered_rest);
        f(runs.len() * RUN, &mut pixels, &covered);
        rest.copy_from_slice(&pixels[..rest.len()]);
    }
}

/// Puts premultiplied colors on top of pixels.
#[inline]
fn blend(pixels: &mut [[u8; 4]; RUN], colors: &[[u8; 4]; RUN], covered: &[u8; RUN]) {
    for ((p, color), covered) in pixels.iter_mut().zip(colors).zip(covered) {
        let color = color.map(|v| mul255(v, *covered));
        let rest = 255 - color[3];
        // Both parts are rounded, but the sum of two that add up to at most 255 stays there.
        for i in 0..4 {
            p[i] = color[i].saturating_add(mul255(p[i], rest));
        }
    }
}

/// Where colors come from. They are premultiplied.
pub(super) enum Source {
    Color([u8; 4]),
    Gradient(Gradient),
}

/// What happens outside of a gradient's range.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spread {
    Pad,
    Reflect,
    Repeat,
}

pub(super) enum Shape {
    /// To the right, from 0 to 1.
    Linear,
    /// Between two circles, of which the first is around 0. The second has a place and a radius relative to it.
    Radial {
        from_radius: f32,
        to: Point,
        growth: f32,
    },
}

pub(super) struct Gradient {
    /// From pixels to the coordinates of the shape.
    pub transform: Transform,
    pub shape: Shape,
    pub spread: Spread,
    pub colors: Vec<[u8; 4]>,
}

/// A place from 0 to 1, and a color that is not premultiplied.
pub(super) type Stop = (f32, [u8; 4]);

/// The number of colors that are computed for a gradient.
const STEPS: usize = 1024;

impl Gradient {
    /// Computes the colors between stops.
    pub fn colors(stops: &[Stop]) -> Vec<[u8; 4]> {
        let mut next = 0;
        let color = |i: usize| {
            let at = i as f32 / (STEPS - 1) as f32;
            while stops.get(next).is_some_and(|(place, _)| *place <= at) {
                next += 1;
            }
            let after = stops
                .get(next)
                .or(stops.last())
                .copied()
                .unwrap_or_default();
            let before = stops[..next].last().copied().unwrap_or(after);
            let t = if after.0 > before.0 {
                ((at - before.0) / (after.0 - before.0)).min(1.0)
            } else {
                0.0
            };
            let v = |i: usize| f32::from(before.1[i]) * (1.0 - t) + f32::from(after.1[i]) * t;
            let alpha = v(3) / 255.0;
            [0, 1, 2, 3].map(|i| ((if i == 3 { v(3) } else { v(i) * alpha }) + 0.5) as u8)
        };
        (0..STEPS).map(color).collect()
    }

    /// The colors at this place and at those to the right of it. Computed together, as processors do several at once.
    fn run(&self, [x, y]: Point) -> [[u8; 4]; RUN] {
        let places: [Point; RUN] = std::array::from_fn(|i| self.transform.apply([x + i as f32, y]));
        let t = match self.shape {
            Shape::Linear => places.map(|p| p[0]),
            Shape::Radial {
                from_radius,
                to: [cx, cy],
                growth: dr,
            } => {
                // The largest circle between both, or continuing them, that goes through this point.
                let a = cx * cx + cy * cy - dr * dr;
                let is_flat = a.abs() < 1e-6 * dr * dr;
                places.map(|[x, y]| {
                    let b = x * cx + y * cy + from_radius * dr;
                    let c = x * x + y * y - from_radius * from_radius;
                    let (t1, t2) = if is_flat {
                        (c / (2.0 * b), c / (2.0 * b))
                    } else {
                        let root = (b * b - a * c).sqrt();
                        ((b + root) / a, (b - root) / a)
                    };
                    let is_circle = |t: f32| from_radius + t * dr >= 0.0;
                    let (larger, smaller) = (t1.max(t2), t1.min(t2));
                    if is_circle(larger) {
                        larger
                    } else if is_circle(smaller) {
                        smaller
                    } else {
                        f32::NAN
                    }
                })
            }
        };
        let t = match self.spread {
            Spread::Pad => t,
            Spread::Repeat => t.map(|t| t - t.floor()),
            Spread::Reflect => t.map(|t| 1.0 - (t - 2.0 * (t * 0.5).floor() - 1.0).abs()),
        };
        let steps = t.map(|t| (t.clamp(0.0, 1.0) * (STEPS - 1) as f32 + 0.5) as usize);
        std::array::from_fn(|i| {
            if t[i].is_nan() {
                [0; 4]
            } else {
                self.colors[steps[i]]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(transform: Transform, shape: Shape, spread: Spread) -> Gradient {
        let colors = Gradient::colors(&[(0.0, [0, 0, 0, 255]), (1.0, [255; 4])]);
        Gradient {
            transform,
            shape,
            spread,
            colors,
        }
    }

    #[test]
    fn gradients_pass_through_their_stops() {
        let stops = [
            (0.25, [255, 0, 0, 255]),
            (0.5, [0, 0, 255, 0]),
            (0.5, [0, 255, 0, 255]),
            (0.4, [9, 9, 9, 255]),
        ];
        let colors = Gradient::colors(&stops);
        assert_eq!(colors[0], [255, 0, 0, 255]);
        assert_eq!(colors[STEPS / 4], [255, 0, 0, 255]);
        // Half transparent and halfway to blue.
        assert!(
            colors[STEPS * 3 / 8]
                .iter()
                .zip([64, 0, 64, 128])
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
        assert_eq!(Gradient::colors(&[]).len(), STEPS);
        assert_eq!(Gradient::colors(&stops[..1])[STEPS - 1], [255, 0, 0, 255]);
    }

    #[test]
    fn linear_gradients_spread() {
        for (spread, wanted) in [
            (Spread::Pad, [0, 102, 255]),
            (Spread::Repeat, [128, 102, 128]),
            (Spread::Reflect, [128, 102, 128]),
        ] {
            let gradient = gradient(
                Transform([0.1, 0.0, 0.0, 0.1, -1.0, 0.0]),
                Shape::Linear,
                spread,
            );
            let got = [5.0, 14.0, 25.0].map(|x| gradient.run([x, 77.0])[0][0]);
            assert!(
                got.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 1),
                "{got:?} {wanted:?}"
            );
        }
    }

    #[test]
    fn radial_gradients_go_from_the_focus_to_the_circle() {
        let shape = Shape::Radial {
            from_radius: 0.0,
            to: [-3.0, 0.0],
            growth: 10.0,
        };
        let gradient = gradient(Transform::translate(-3.0, 0.0), shape, Spread::Pad);
        assert_eq!(gradient.run([3.0, 0.0])[0][0], 0);
        for place in [
            [10.0, 0.0],
            [-10.0, 0.0],
            [0.0, 10.0],
            [6.0, 8.0],
            [40.0, 3.0],
        ] {
            assert!(gradient.run(place)[0][0] >= 254);
        }
        assert!(gradient.run([6.5, 0.0])[0][0].abs_diff(128) <= 1);
        assert!(gradient.run([-3.5, 0.0])[0][0].abs_diff(128) <= 1);
    }

    #[test]
    fn blending_keeps_colors_below_alpha() {
        for alpha in 0..=255u8 {
            for covered in [0, 1, 77, 128, 254, 255] {
                let on = |p: [u8; 4]| {
                    let mut pixels = [p; RUN];
                    let color = [alpha, alpha / 2, 0, alpha];
                    blend(&mut pixels, &[color; RUN], &[covered; RUN]);
                    pixels[0]
                };
                let p = on([200, 13, 0, 201]);
                assert!(p.iter().all(|v| *v <= p[3]));
                assert_eq!(on([255; 4])[3], 255);
            }
        }
    }
}
