//! Transforms with the precision needed far from the origin.

use mosaic_paint::{Affine, Point};

/// A linear map.
#[derive(Clone, Copy)]
pub(crate) struct Map {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Map {
    /// From the picture to coordinates in which the transform has been undone.
    pub fn inverse(m: &Affine) -> Option<Self> {
        let [a, b, c, d, e, f] = [m.a, m.b, m.c, m.d, m.e, m.f].map(f64::from);
        let det = a * d - b * c;
        let k = 1.0 / det;
        let ok = det != 0.0 && k.is_finite() && [a, b, c, d, e, f].iter().all(|v| v.is_finite());
        ok.then_some(Self {
            a: d * k,
            b: -b * k,
            c: -c * k,
            d: a * k,
            e: (c * f - d * e) * k,
            f: (b * e - a * f) * k,
        })
    }

    /// Moves the origin to `p`, and then scales.
    pub fn then(self, p: Point, x: f64, y: f64) -> Self {
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        Self {
            a: self.a * x,
            b: self.b * y,
            c: self.c * x,
            d: self.d * y,
            e: (self.e - px) * x,
            f: (self.f - py) * y,
        }
    }

    /// The new first coordinate is `x * a + y * b`, and the second always 0.
    pub fn along(self, a: f64, b: f64) -> Self {
        Self {
            a: self.a * a + self.b * b,
            b: 0.0,
            c: self.c * a + self.d * b,
            d: 0.0,
            e: self.e * a + self.f * b,
            f: 0.0,
        }
    }

    /// Whether positions can be computed without overflowing.
    pub fn is_sensible(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|v| v.abs() < 1e12)
    }

    /// How coordinates change per pixel, and what they are at the upper left corner of a pixel. Nothing if those aren't
    /// numbers.
    pub fn near(&self, (x, y): (i32, i32)) -> Option<([f32; 4], [f64; 2])> {
        let (x, y) = (f64::from(x), f64::from(y));
        let at = [
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        ];
        let slopes = [self.a, self.b, self.c, self.d].map(|v| v as f32);
        let ok = slopes.iter().all(|v| v.is_finite()) && at.iter().all(|v| v.is_finite());
        ok.then_some((slopes, at))
    }
}
