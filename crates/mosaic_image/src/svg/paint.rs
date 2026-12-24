//! The colors of an area, and putting them on a canvas.

use super::raster::{Area, Mask};
use super::values::{Point, Transform};
use crate::color::mul255;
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

    /// Paints what `mask` covers, less where `clip` covers less.
    pub fn paint(&mut self, mask: &Mask, clip: Option<&Mask>, source: &Source) {
        let area = Area::of(mask);
        if area.is_empty() {
            return;
        }
        self.use_area(&area);
        let mut covered = vec![0; mask.width];
        for y in area.top..area.bottom {
            covered.copy_from_slice(mask.row(area.left, y));
            if let Some(clip) = clip {
                for (v, clip) in covered.iter_mut().zip(clip.row(area.left, y)) {
                    *v = mul255(*v, *clip);
                }
            }
            let row = self.row_mut(y, area.left, area.right);
            match source {
                Source::Color(color) => {
                    for (p, covered) in row.iter_mut().zip(&covered) {
                        blend(p, *color, *covered);
                    }
                }
                Source::Gradient(gradient) => {
                    for (i, (p, covered)) in row.iter_mut().zip(&covered).enumerate() {
                        if *covered > 0 {
                            let place = [(area.left + i) as f32 + 0.5, y as f32 + 0.5];
                            blend(p, gradient.color(place), *covered);
                        }
                    }
                }
            }
        }
    }

    /// Puts another canvas on top, less where the mask covers less, and empties it.
    pub fn put(&mut self, top: &mut Canvas, opacity: u8, mask: Option<&Mask>) {
        let area = std::mem::replace(&mut top.used, EMPTY);
        if area.is_empty() {
            return;
        }
        self.use_area(&area);
        for y in area.top..area.bottom {
            let row = self.row_mut(y, area.left, area.right);
            let from = top.row_mut(y, area.left, area.right);
            for (i, (p, color)) in row.iter_mut().zip(from).enumerate() {
                let color = std::mem::take(color);
                if color[3] > 0 {
                    blend(
                        p,
                        color,
                        mask.map_or(opacity, |mask| mul255(opacity, mask.at(area.left + i, y))),
                    );
                }
            }
        }
    }

    /// How opaque or how bright each pixel is, as a mask. Empties the canvas.
    pub fn take_mask(&mut self, uses_alpha: bool) -> Mask {
        let area = std::mem::replace(&mut self.used, EMPTY);
        if area.is_empty() {
            return Mask::default();
        }
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let mut data = Vec::with_capacity(width * height);
        for y in area.top..area.bottom {
            data.extend(self.row_mut(y, area.left, area.right).iter_mut().map(|p| {
                let [r, g, b, a] = std::mem::take(p);
                if uses_alpha {
                    return a;
                }
                // Premultiplied colors are already less bright where they are transparent.
                let [r, g, b] = [r, g, b].map(u32::from);
                ((r * 13933 + g * 46871 + b * 4732 + 32768) >> 16) as u8
            }));
        }
        Mask {
            x: area.left,
            y: area.top,
            width,
            height,
            data,
        }
    }

    fn use_area(&mut self, area: &Area) {
        self.used.left = self.used.left.min(area.left);
        self.used.top = self.used.top.min(area.top);
        self.used.right = self.used.right.max(area.right);
        self.used.bottom = self.used.bottom.max(area.bottom);
    }
}

/// Puts a premultiplied color on top of a pixel.
#[inline]
fn blend(p: &mut [u8; 4], color: [u8; 4], covered: u8) {
    let color = if covered == 255 {
        color
    } else {
        color.map(|v| mul255(v, covered))
    };
    let rest = 255 - color[3];
    // Both parts are rounded, but the sum of two that add up to at most 255 stays there.
    for i in 0..4 {
        p[i] = color[i].saturating_add(mul255(p[i], rest));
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
    /// Along a line from the first point to the second.
    Linear(Point, Point),
    /// Between two circles.
    Radial {
        from: Point,
        from_radius: f32,
        to: Point,
        to_radius: f32,
    },
}

pub(super) struct Gradient {
    /// From pixels to the coordinates of the shape.
    pub inverse: Transform,
    pub shape: Shape,
    pub spread: Spread,
    pub colors: Vec<[u8; 4]>,
}

/// The number of colors that are computed for a gradient.
const STEPS: usize = 1024;

impl Gradient {
    /// Computes the colors between stops, which have a place from 0 to 1 and a color that is not premultiplied.
    pub fn colors(stops: &[(f32, [u8; 4])]) -> Vec<[u8; 4]> {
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

    fn color(&self, place: Point) -> [u8; 4] {
        let [x, y] = self.inverse.apply(place);
        let t = match self.shape {
            Shape::Linear([x1, y1], [x2, y2]) => {
                let (dx, dy) = (x2 - x1, y2 - y1);
                ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy)
            }
            Shape::Radial {
                from,
                from_radius,
                to,
                to_radius,
            } => {
                // The largest circle between both, or continuing them, that goes through this point.
                let (px, py) = (x - from[0], y - from[1]);
                let (cx, cy, dr) = (to[0] - from[0], to[1] - from[1], to_radius - from_radius);
                let a = cx * cx + cy * cy - dr * dr;
                let b = px * cx + py * cy + from_radius * dr;
                let c = px * px + py * py - from_radius * from_radius;
                let (t1, t2) = if a.abs() < 1e-6 * dr * dr {
                    (c / (2.0 * b), c / (2.0 * b))
                } else {
                    let root = (b * b - a * c).sqrt();
                    ((b + root) / a, (b - root) / a)
                };
                let is_circle = |t: &f32| from_radius + t * dr >= 0.0;
                match [t1.max(t2), t1.min(t2)].into_iter().find(is_circle) {
                    Some(t) => t,
                    None => return [0; 4],
                }
            }
        };
        let t = match self.spread {
            Spread::Pad => t,
            Spread::Repeat => t - t.floor(),
            Spread::Reflect => 1.0 - (t.rem_euclid(2.0) - 1.0).abs(),
        };
        self.colors[(t.clamp(0.0, 1.0) * (STEPS - 1) as f32 + 0.5) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(shape: Shape, spread: Spread) -> Gradient {
        let colors = Gradient::colors(&[(0.0, [0, 0, 0, 255]), (1.0, [255; 4])]);
        Gradient {
            inverse: Transform::IDENTITY,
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
            let gradient = gradient(Shape::Linear([10.0, 0.0], [20.0, 0.0]), spread);
            let got = [5.0, 14.0, 25.0].map(|x| gradient.color([x, 77.0])[0]);
            assert!(
                got.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 1),
                "{got:?} {wanted:?}"
            );
        }
    }

    #[test]
    fn radial_gradients_go_from_the_focus_to_the_circle() {
        let shape = Shape::Radial {
            from: [3.0, 0.0],
            from_radius: 0.0,
            to: [0.0, 0.0],
            to_radius: 10.0,
        };
        let gradient = gradient(shape, Spread::Pad);
        assert_eq!(gradient.color([3.0, 0.0])[0], 0);
        for place in [
            [10.0, 0.0],
            [-10.0, 0.0],
            [0.0, 10.0],
            [6.0, 8.0],
            [40.0, 3.0],
        ] {
            assert!(gradient.color(place)[0] >= 254);
        }
        assert!(gradient.color([6.5, 0.0])[0].abs_diff(128) <= 1);
        assert!(gradient.color([-3.5, 0.0])[0].abs_diff(128) <= 1);
    }

    #[test]
    fn blending_keeps_colors_below_alpha() {
        for alpha in 0..=255u8 {
            for covered in [0, 1, 77, 128, 254, 255] {
                let mut p = [200, 13, 0, 201];
                blend(&mut p, [alpha, alpha / 2, 0, alpha], covered);
                assert!(p.iter().all(|v| *v <= p[3]));
                let mut p = [255; 4];
                blend(&mut p, [alpha, alpha / 2, 0, alpha], covered);
                assert_eq!(p[3], 255);
            }
        }
    }
}
