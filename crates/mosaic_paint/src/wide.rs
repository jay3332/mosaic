//! Positions with more digits, for computing outlines.
//!
//! An outline stays in the coordinates it was given in, and only the rasterizer transforms it. That way a line can start
//! and end anywhere a [`Point`] can be and still go through the right pixels.

use crate::geom::{Affine, Point};

/// A position, or a distance in both directions.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Pos {
    pub x: f64,
    pub y: f64,
}

impl Pos {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Distance from the origin.
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    /// The larger of the distances from both axes.
    pub fn size(self) -> f64 {
        self.x.abs().max(self.y.abs())
    }

    /// The area between two directions, positive if `o` is clockwise from this one.
    pub fn cross(self, o: Self) -> f64 {
        self.x * o.y - self.y * o.x
    }
}

impl From<Point> for Pos {
    fn from(p: Point) -> Self {
        Self::new(p.x.into(), p.y.into())
    }
}

impl std::ops::Add for Pos {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Pos {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f64> for Pos {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// An [`Affine`] for such positions.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Map {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Map {
    pub fn new(m: &Affine) -> Self {
        let [a, b, c, d, e, f] = [m.a, m.b, m.c, m.d, m.e, m.f].map(f64::from);
        Self { a, b, c, d, e, f }
    }

    /// Where a point goes.
    #[inline]
    pub fn apply(&self, p: Pos) -> Pos {
        Pos::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// What a distance becomes.
    #[inline]
    pub fn turn(&self, p: Pos) -> Pos {
        Pos::new(
            self.a * p.x + self.c * p.y,
            self.b * p.x + self.d * p.y,
        )
    }

    /// Where the origin goes.
    pub fn origin(&self) -> Pos {
        Pos::new(self.e, self.f)
    }

    /// How much areas grow, negative if they are mirrored.
    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// The largest scale of a length in any direction, or a little more.
    pub fn scale(&self) -> f64 {
        let x = self.a * self.a + self.b * self.b;
        let y = self.c * self.c + self.d * self.d;
        if self.a * self.c + self.b * self.d == 0.0 {
            x.max(y).sqrt()
        } else {
            (x + y).sqrt()
        }
    }

    pub fn is_finite(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|v| v.is_finite())
    }

    /// Where a point comes from. Nothing if this flattens everything to a line or point.
    pub fn undo(&self, p: Pos) -> Option<Pos> {
        let k = 1.0 / self.determinant();
        let d = p - self.origin();
        k.is_finite().then(|| {
            Pos::new(
                (self.d * d.x - self.c * d.y) * k,
                (self.a * d.y - self.b * d.x) * k,
            )
        })
    }
}
