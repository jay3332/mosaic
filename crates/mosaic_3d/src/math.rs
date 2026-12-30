//! Vectors, turns and matrices, and the functions that the standard library takes from the platform.
//!
//! `f32::sin` and its like may differ in the last bit between platforms, and then so would pictures. Everything here is
//! made of additions, multiplications, divisions and square roots, which are the same everywhere.

use std::f64::consts::{FRAC_PI_2, PI};
use std::ops::{Add, AddAssign, Div, Index, Mul, MulAssign, Neg, Sub, SubAssign};

/// A position, a direction, a size, or a color in linear light.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[allow(missing_docs)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Short for [`Vec3::new`].
pub const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    /// All zero.
    pub const ZERO: Self = vec3(0.0, 0.0, 0.0);
    /// All one.
    pub const ONE: Self = vec3(1.0, 1.0, 1.0);
    /// To the right.
    pub const X: Self = vec3(1.0, 0.0, 0.0);
    /// Up.
    pub const Y: Self = vec3(0.0, 1.0, 0.0);
    /// Towards a viewer who looks ahead.
    pub const Z: Self = vec3(0.0, 0.0, 1.0);

    /// From three numbers.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        vec3(x, y, z)
    }

    /// The same number three times.
    pub const fn splat(v: f32) -> Self {
        vec3(v, v, v)
    }

    /// The sum of the products of all parts.
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    /// A vector at right angles to both. X cross Y is Z.
    pub fn cross(self, o: Self) -> Self {
        vec3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    /// The length.
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The same direction with length 1, or zero if there is no direction.
    pub fn normalized(self) -> Self {
        self.normalized_or(Self::ZERO)
    }

    /// The same direction with length 1, or something else if there is no direction.
    pub fn normalized_or(self, other: Self) -> Self {
        let square = self.dot(self);
        if square > 1e-24 && square < 1e24 {
            return self * (1.0 / square.sqrt());
        }
        // The largest part first, so that squares neither vanish nor become infinite.
        let largest = self.abs().largest();
        if !(largest > 0.0 && largest.is_finite()) {
            return other;
        }
        let v = self * (1.0 / largest);
        if !v.is_finite() {
            // `largest` is too small for its inverse.
            return (self * 1e20).normalized_or(other);
        }
        v * (1.0 / v.length())
    }

    /// The smaller one of each part.
    pub fn min(self, o: Self) -> Self {
        vec3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    /// The larger one of each part.
    pub fn max(self, o: Self) -> Self {
        vec3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }

    /// Without signs.
    pub fn abs(self) -> Self {
        vec3(self.x.abs(), self.y.abs(), self.z.abs())
    }

    /// The largest part.
    pub fn largest(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }

    /// The smallest part.
    pub fn smallest(self) -> f32 {
        self.x.min(self.y).min(self.z)
    }

    /// Between this at 0 and the other at 1.
    pub fn mix(self, o: Self, t: f32) -> Self {
        self + (o - self) * t
    }

    /// Whether no part is infinite or not a number.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// Two directions that are at right angles to this one, which has length 1, and to each other.
    pub fn across(self) -> (Self, Self) {
        // Duff and others, "Building an Orthonormal Basis, Revisited", 2017.
        let sign = if self.z < 0.0 { -1.0 } else { 1.0 };
        let a = -1.0 / (sign + self.z);
        let b = self.x * self.y * a;
        (
            vec3(1.0 + sign * self.x * self.x * a, sign * b, -sign * self.x),
            vec3(b, sign + self.y * self.y * a, -self.y),
        )
    }

    /// The three numbers.
    pub const fn array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// The three numbers and a fourth.
    pub const fn with(self, w: f32) -> [f32; 4] {
        [self.x, self.y, self.z, w]
    }
}

impl From<[f32; 3]> for Vec3 {
    fn from([x, y, z]: [f32; 3]) -> Self {
        vec3(x, y, z)
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul for Vec3 {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        vec3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        vec3(self.x * k, self.y * k, self.z * k)
    }
}

impl Div for Vec3 {
    type Output = Self;
    fn div(self, o: Self) -> Self {
        vec3(self.x / o.x, self.y / o.y, self.z / o.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        vec3(-self.x, -self.y, -self.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, o: Self) {
        *self = *self - o;
    }
}

impl MulAssign<f32> for Vec3 {
    fn mul_assign(&mut self, k: f32) {
        *self = *self * k;
    }
}

impl Index<usize> for Vec3 {
    type Output = f32;
    fn index(&self, i: usize) -> &f32 {
        match i {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }
}

/// A turn around the origin, as a quaternion of length 1: `x`, `y`, `z`, `w`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Turn(pub [f32; 4]);

impl Default for Turn {
    fn default() -> Self {
        Self::NONE
    }
}

impl Turn {
    /// No turn at all.
    pub const NONE: Self = Self([0.0, 0.0, 0.0, 1.0]);

    /// Around an axis, counterclockwise for someone whom the axis points at.
    pub fn around(axis: Vec3, degrees: f32) -> Self {
        let axis = axis.normalized();
        if axis == Vec3::ZERO {
            return Self::NONE;
        }
        let (sin, cos) = sin_cos(f64::from(degrees) * 0.5);
        Self((axis * sin as f32).with(cos as f32))
    }

    /// Around the axis to the right.
    pub fn x(degrees: f32) -> Self {
        Self::around(Vec3::X, degrees)
    }

    /// Around the axis that goes up.
    pub fn y(degrees: f32) -> Self {
        Self::around(Vec3::Y, degrees)
    }

    /// Around the axis towards the viewer.
    pub fn z(degrees: f32) -> Self {
        Self::around(Vec3::Z, degrees)
    }

    /// The turn after which something that looked towards -Z looks in a direction, with its upper side as far up as
    /// possible.
    pub fn looking(direction: Vec3, up: Vec3) -> Self {
        let back = (-direction).normalized();
        if back == Vec3::ZERO {
            return Self::NONE;
        }
        // Straight up or down: any side can be the upper one, so take the one with which right stays right.
        let right = up
            .cross(back)
            .normalized_or((Vec3::X - back * back.x).normalized_or(Vec3::Z));
        Self::from_axes(right, back.cross(right), back)
    }

    /// The shortest turn after which what pointed up points in a direction.
    fn rising(direction: Vec3) -> Self {
        let d = direction.normalized_or(Vec3::Y);
        // Half of the turn is that to the middle between both, whose parts are these.
        let aside = d.x * d.x + d.z * d.z;
        let up = if d.y < 0.0 {
            // The same without the difference of two nearly equal numbers.
            aside / (1.0 - d.y)
        } else {
            1.0 + d.y
        };
        if aside == 0.0 && d.y < 0.0 {
            return Self([1.0, 0.0, 0.0, 0.0]);
        }
        Self([d.z, 0.0, -d.x, up]).normalized()
    }

    /// The turn that takes the axes to these three, which have length 1 and right angles to each other.
    pub fn from_axes(x: Vec3, y: Vec3, z: Vec3) -> Self {
        // Shepperd's method: divides by the largest part, so that the result is exact.
        let trace = x.x + y.y + z.z;
        let q = if trace > 0.0 {
            [y.z - z.y, z.x - x.z, x.y - y.x, 1.0 + trace]
        } else if x.x >= y.y && x.x >= z.z {
            [1.0 + x.x - y.y - z.z, x.y + y.x, z.x + x.z, y.z - z.y]
        } else if y.y >= z.z {
            [x.y + y.x, 1.0 + y.y - x.x - z.z, y.z + z.y, z.x - x.z]
        } else {
            [z.x + x.z, y.z + z.y, 1.0 + z.z - x.x - y.y, x.y - y.x]
        };
        Self(q).normalized()
    }

    /// With length 1, or no turn if there is nothing to go by.
    pub fn normalized(self) -> Self {
        let length = self.dot(self).sqrt();
        if !(length > 1e-30 && length.is_finite()) {
            return Self::NONE;
        }
        Self(self.0.map(|v| v / length))
    }

    /// The sum of the products of all parts: 1 or -1 for equal turns.
    pub fn dot(self, o: Self) -> f32 {
        let (a, b) = (self.0, o.0);
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
    }

    /// The turn back.
    pub fn inverse(self) -> Self {
        let [x, y, z, w] = self.0;
        Self([-x, -y, -z, w])
    }

    /// Where a point is after the turn.
    pub fn apply(self, v: Vec3) -> Vec3 {
        let [x, y, z, w] = self.0;
        let q = vec3(x, y, z);
        let t = q.cross(v) * 2.0;
        v + t * w + q.cross(t)
    }

    /// Between this at 0 and the other at 1, on the shorter way with an even speed.
    pub fn mix(self, o: Self, t: f32) -> Self {
        let mut cos = self.dot(o);
        let sign = if cos < 0.0 { -1.0 } else { 1.0 };
        cos *= sign;
        let (a, b) = if cos > 0.9995 {
            (1.0 - t, t)
        } else {
            // In degrees, because sines are.
            let angle = acos(f64::from(cos));
            let sin = sin_cos(angle).0;
            let part = |t: f32| (sin_cos(angle * f64::from(t)).0 / sin) as f32;
            (part(1.0 - t), part(t))
        };
        let (p, q) = (self.0, o.0);
        Self(std::array::from_fn(|i| p[i] * a + q[i] * b * sign)).normalized()
    }
}

/// First the turn on the right, then the one on the left.
impl Mul for Turn {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (self.0, o.0);
        Self([
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }
}

/// Where something is: first `scale` applies, then `turn`, then `at`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    /// The position of its origin.
    pub at: Vec3,
    /// How it is turned.
    pub turn: Turn,
    /// How many times larger it is along each of its axes.
    pub scale: Vec3,
}

impl Default for Place {
    fn default() -> Self {
        Self::ORIGIN
    }
}

impl From<Vec3> for Place {
    fn from(at: Vec3) -> Self {
        Self { at, ..Self::ORIGIN }
    }
}

impl Place {
    /// At the origin, neither turned nor larger.
    pub const ORIGIN: Self = Self {
        at: Vec3::ZERO,
        turn: Turn::NONE,
        scale: Vec3::ONE,
    };

    /// At a position.
    pub const fn at(x: f32, y: f32, z: f32) -> Self {
        Self {
            at: vec3(x, y, z),
            ..Self::ORIGIN
        }
    }

    /// That of a [`Mesh::cylinder`](crate::Mesh::cylinder) with a radius of 1 and a height of 1 that goes from one point to
    /// another with a radius, as a rod.
    pub fn rod(from: Vec3, to: Vec3, radius: f32) -> Self {
        let way = to - from;
        Self {
            at: from.mix(to, 0.5),
            turn: Turn::rising(way),
            scale: vec3(radius, way.length(), radius),
        }
    }

    /// The same, but turned like this.
    #[must_use]
    pub const fn turned(self, turn: Turn) -> Self {
        Self { turn, ..self }
    }

    /// The same, but as many times as large in all directions.
    #[must_use]
    pub const fn scaled(self, scale: f32) -> Self {
        Self {
            scale: Vec3::splat(scale),
            ..self
        }
    }

    /// As a matrix.
    pub fn matrix(&self) -> Matrix {
        let axis = |v: Vec3, k: f32| self.turn.apply(v) * k;
        Matrix {
            x: axis(Vec3::X, self.scale.x),
            y: axis(Vec3::Y, self.scale.y),
            z: axis(Vec3::Z, self.scale.z),
            at: self.at,
        }
    }

    /// The place that has this matrix, if there is one. Otherwise its axes get right angles.
    pub fn from_matrix(m: &Matrix) -> Self {
        let mirror = if m.determinant() < 0.0 { -1.0 } else { 1.0 };
        let scale = vec3(m.x.length() * mirror, m.y.length(), m.z.length());
        let (x, z) = (m.x * mirror, m.z);
        // In something flat, one of the axes has no length, but follows from the others.
        let other = match x.normalized_or(z.normalized()) {
            Vec3::ZERO => Vec3::Y,
            other => other.across().0,
        };
        let y = m.y.normalized_or(z.cross(x).normalized_or(other));
        let z = x
            .cross(y)
            .normalized_or((z - y * y.dot(z)).normalized_or(y.across().0));
        Self {
            at: m.at,
            turn: Turn::from_axes(y.cross(z), y, z),
            scale,
        }
    }

    /// Between this at 0 and the other at 1.
    #[must_use]
    pub fn mix(&self, o: &Self, t: f32) -> Self {
        Self {
            at: self.at.mix(o.at, t),
            turn: self.turn.mix(o.turn, t),
            scale: self.scale.mix(o.scale, t),
        }
    }
}

/// Takes points to other points and keeps parallel lines parallel: the images of the three axes, and of the origin.
#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(missing_docs)]
pub struct Matrix {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
    pub at: Vec3,
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Matrix {
    /// Leaves everything where it is.
    pub const IDENTITY: Self = Self {
        x: Vec3::X,
        y: Vec3::Y,
        z: Vec3::Z,
        at: Vec3::ZERO,
    };

    /// Where a point goes.
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.x * p.x + self.y * p.y + self.z * p.z + self.at
    }

    /// Where a difference between two points goes.
    pub fn vector(&self, v: Vec3) -> Vec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// The matrix for normals, which has no position: multiplied with this one it gives the determinant.
    ///
    /// Unlike the inverse it always exists. It keeps outer sides outside even if this one mirrors, if the result is
    /// multiplied with the sign of the determinant.
    pub fn normals(&self) -> Self {
        Self {
            x: self.y.cross(self.z),
            y: self.z.cross(self.x),
            z: self.x.cross(self.y),
            at: Vec3::ZERO,
        }
    }

    /// How many times larger volumes become. Negative if it mirrors.
    pub fn determinant(&self) -> f32 {
        self.x.dot(self.y.cross(self.z))
    }

    /// The matrix that goes back, unless this one makes everything flat, or so nearly that only rounding says how flat.
    pub fn inverse(&self) -> Option<Self> {
        // In 64 bits, because positions can be far away from each other.
        let wide = |v: Vec3| v.array().map(f64::from);
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (x, y, z, at) = (wide(self.x), wide(self.y), wide(self.z), wide(self.at));
        let rows = [cross(y, z), cross(z, x), cross(x, y)];
        let volume = dot(x, rows[0]);
        let k = 1.0 / volume;
        // The volume that these lengths have at right angles.
        let most = (dot(x, x) * dot(y, y) * dot(z, z)).sqrt();
        if volume.abs() <= most * 1e-4 || !k.is_finite() {
            return None;
        }
        let column = |i: usize| {
            vec3(
                (rows[0][i] * k) as f32,
                (rows[1][i] * k) as f32,
                (rows[2][i] * k) as f32,
            )
        };
        let back = |row: [f64; 3]| (-dot(row, at) * k) as f32;
        let inverse = Self {
            x: column(0),
            y: column(1),
            z: column(2),
            at: vec3(back(rows[0]), back(rows[1]), back(rows[2])),
        };
        inverse.is_finite().then_some(inverse)
    }

    /// Whether all numbers are finite.
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.at.is_finite()
    }

    /// The largest factor by which it makes a length longer, or a little more than that.
    pub fn largest_scale(&self) -> f32 {
        // The norm of Frobenius is an upper limit, but three times too large for a uniform scale. If the axes stay at right
        // angles, which they nearly always do, the longest one is exact.
        let (x, y, z) = (self.x.dot(self.x), self.y.dot(self.y), self.z.dot(self.z));
        let skew = self.x.dot(self.y).abs() + self.y.dot(self.z).abs() + self.z.dot(self.x).abs();
        (x.max(y).max(z) + skew).sqrt()
    }

    /// The three rows with four numbers each, as shaders get them.
    pub fn rows(&self) -> [[f32; 4]; 3] {
        let row = |i: usize| [self.x[i], self.y[i], self.z[i], self.at[i]];
        [row(0), row(1), row(2)]
    }
}

/// First the matrix on the right, then the one on the left.
impl Mul for Matrix {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self {
            x: self.vector(o.x),
            y: self.vector(o.y),
            z: self.vector(o.z),
            at: self.point(o.at),
        }
    }
}

/// Takes points in the world to a picture: four rows with four numbers each.
///
/// The results are `x`, `y` and `z` times `w`. Within the picture, `x` and `y` go from -1 to 1, to the right and up, and
/// `z` goes from 0 at the nearest visible distance to 1 at the farthest.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Projection(pub [[f32; 4]; 4]);

impl Projection {
    /// After a matrix that takes the world to the space of a viewer, who looks towards -Z. `x` and `y` are how much of
    /// what is one unit away and one unit wide fits, `near` and `far` the visible distances.
    pub fn perspective(view: &Matrix, x: f32, y: f32, near: f32, far: f32) -> Self {
        let [a, b, c] = view.rows();
        let depth = far / (far - near);
        Self([
            a.map(|v| v * x),
            b.map(|v| v * y),
            std::array::from_fn(|i| -c[i] * depth - if i == 3 { near * depth } else { 0.0 }),
            c.map(|v| -v),
        ])
    }

    /// The same for parallel rays. `x` and `y` are how much of the picture one unit takes.
    pub fn parallel(view: &Matrix, x: f32, y: f32, near: f32, far: f32) -> Self {
        let [a, b, c] = view.rows();
        let depth = 1.0 / (far - near);
        Self([
            a.map(|v| v * x),
            b.map(|v| v * y),
            std::array::from_fn(|i| -c[i] * depth - if i == 3 { near * depth } else { 0.0 }),
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// Where a point goes, multiplied with `w`, which is the fourth number.
    pub fn apply(&self, p: Vec3) -> [f32; 4] {
        self.0.map(|r| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3])
    }
}

/// A box along the axes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bounds {
    /// The corner with the smallest numbers.
    pub min: Vec3,
    /// The corner with the largest numbers.
    pub max: Vec3,
}

impl Default for Bounds {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Bounds {
    /// Contains nothing.
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    /// Around some points.
    pub fn of(points: impl IntoIterator<Item = Vec3>) -> Self {
        points.into_iter().fold(Self::EMPTY, Self::with)
    }

    /// Large enough for one more point.
    #[must_use]
    pub fn with(self, p: Vec3) -> Self {
        Self {
            min: self.min.min(p),
            max: self.max.max(p),
        }
    }

    /// Around both.
    #[must_use]
    pub fn union(self, o: Self) -> Self {
        Self {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        !(self.min.x <= self.max.x && self.min.y <= self.max.y && self.min.z <= self.max.z)
    }

    /// The point in the middle.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// From one corner to the opposite one.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// The radius of the ball around it.
    pub fn radius(&self) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        self.size().length() * 0.5
    }

    /// The eight corners.
    pub fn corners(&self) -> [Vec3; 8] {
        let pick = |i: usize, bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
        std::array::from_fn(|i| {
            vec3(
                pick(i, 0, self.min.x, self.max.x),
                pick(i, 1, self.min.y, self.max.y),
                pick(i, 2, self.min.z, self.max.z),
            )
        })
    }

    /// Around what this becomes.
    #[must_use]
    pub fn transformed(&self, m: &Matrix) -> Self {
        if self.is_empty() {
            return Self::EMPTY;
        }
        // Arvo's method: every axis adds its smaller product to one side and its larger one to the other.
        let mut out = Self {
            min: m.at,
            max: m.at,
        };
        for (axis, a, b) in [
            (m.x, self.min.x, self.max.x),
            (m.y, self.min.y, self.max.y),
            (m.z, self.min.z, self.max.z),
        ] {
            let (a, b) = (axis * a, axis * b);
            out.min += a.min(b);
            out.max += a.max(b);
        }
        out
    }
}

/// The largest value in a box of something that changes evenly: how much with X, Y and Z, and what it is at the origin.
pub(crate) fn most([x, y, z, rest]: [f32; 4], min: Vec3, max: Vec3) -> f32 {
    let far = |k: f32, min: f32, max: f32| if k > 0.0 { k * max } else { k * min };
    far(x, min.x, max.x) + far(y, min.y, max.y) + far(z, min.z, max.z) + rest
}

/// The places of items in the order of their keys, the smallest first, and those with equal keys as they come.
///
/// Every type that is sorted takes 5 kB in a program, so this sorts one that is for everything.
pub(crate) fn order(keys: impl Iterator<Item = f32>) -> Vec<usize> {
    let mut all: Vec<u64> = keys
        .enumerate()
        .map(|(i, key)| {
            // The bits of floating-point numbers are in order already, only negative ones are the wrong way around.
            let bits = key.to_bits();
            let bits = if bits >> 31 == 0 {
                bits | 1 << 31
            } else {
                !bits
            };
            u64::from(bits) << 32 | i as u64
        })
        .collect();
    all.sort_unstable();
    all.into_iter().map(|v| v as u32 as usize).collect()
}

/// Sine and cosine of an angle in degrees. Exact for multiples of 90.
pub fn sin_cos(degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() {
        return (0.0, 1.0);
    }
    // Reduced in degrees, where whole turns are exact.
    let degrees = degrees % 360.0;
    let quarter = (degrees / 90.0 + 0.5).floor();
    let x = (degrees - quarter * 90.0) * (PI / 180.0);
    let x2 = x * x;
    // Taylor series; at 45 degrees the first omitted terms are below 1e-15.
    let (mut sin, mut cos) = (1.0, 1.0);
    let mut n = 15.0;
    while n > 1.0 {
        sin = 1.0 - sin * x2 / (n * (n - 1.0));
        cos = 1.0 - cos * x2 / ((n - 1.0) * (n - 2.0));
        n -= 2.0;
    }
    sin *= x;
    match (quarter as i32).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// Tangent of an angle in degrees.
pub fn tan(degrees: f32) -> f32 {
    let (sin, cos) = sin_cos(f64::from(degrees));
    (sin / cos) as f32
}

/// Arc tangent of `y / x` in the right quadrant, in degrees, `-180.0..=180.0`.
pub fn atan2(y: f64, x: f64) -> f64 {
    let (ax, ay) = (x.abs(), y.abs());
    let (low, high) = if ax < ay { (ax, ay) } else { (ay, ax) };
    if high == 0.0 {
        return 0.0;
    }
    // atan(q) = 2 atan(q / (1 + sqrt(1 + q^2))), twice, leaves an argument below 0.2.
    let mut q = low / high;
    for _ in 0..2 {
        q /= 1.0 + (1.0 + q * q).sqrt();
    }
    let q2 = q * q;
    let mut sum = 0.0;
    let mut n = 21.0;
    while n > 0.0 {
        sum = 1.0 / n - sum * q2;
        n -= 2.0;
    }
    let mut angle = 4.0 * sum * q;
    if ax < ay {
        angle = FRAC_PI_2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    let angle = angle * (180.0 / PI);
    if y < 0.0 { -angle } else { angle }
}

/// Arc cosine in degrees, `0.0..=180.0`.
pub fn acos(x: f64) -> f64 {
    let x = x.clamp(-1.0, 1.0);
    atan2(((1.0 - x) * (1.0 + x)).sqrt(), x)
}

/// The largest whole number that isn't above `x`. The one of the standard library is a call into another library on
/// processors that may lack an instruction for it.
pub(crate) fn floor(x: f32) -> f32 {
    // Larger numbers have no digits behind the point.
    if x.abs() < 8_388_608.0 {
        let whole = x as i32 as f32;
        if whole > x { whole - 1.0 } else { whole }
    } else {
        x
    }
}

/// 2 to the power of `x`.
pub fn exp2(x: f32) -> f32 {
    if x.is_nan() {
        return x;
    }
    let x = x.clamp(-126.0, 127.999);
    // The next one is too large for a number, while the result isn't yet.
    let whole = floor(x + 0.5).min(127.0);
    let f = x - whole;
    // Within half a unit in the last place of a series for e^(f ln 2), for |f| <= 0.5.
    let p = 1.0
        + f * (std::f32::consts::LN_2
            + f * (0.240_226_5
                + f * (0.055_504_11
                    + f * (0.009_618_129 + f * (0.001_333_356 + f * 0.000_154_035)))));
    p * f32::from_bits(((whole as i32 + 127) as u32) << 23)
}

/// The logarithm to the base of 2 of a positive number. Of 0 and what is below, it is -127.
pub fn log2(x: f32) -> f32 {
    if x < f32::MIN_POSITIVE || x.is_nan() {
        return -127.0;
    }
    // x = m * 2^e with m between sqrt(1/2) and sqrt(2).
    let bits = x.to_bits();
    let e = ((bits.wrapping_sub(0x3f35_04f3)) as i32) >> 23;
    let m = f32::from_bits(bits.wrapping_sub((e as u32) << 23));
    // ln m = 2 atanh((m - 1) / (m + 1)).
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let p = s * (2.885_39 + s2 * (0.961_797 + s2 * (0.577_078 + s2 * (0.412_199 + s2 * 0.32))));
    e as f32 + p
}

/// `x` to the power of `y`, for `x` that isn't negative.
pub fn pow(x: f32, y: f32) -> f32 {
    if x <= 0.0 {
        return if y == 0.0 { 1.0 } else { 0.0 };
    }
    exp2(log2(x) * y)
}

/// Linear light for a value of sRGB, both in `0.0..=1.0`.
pub fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        pow((v + 0.055) / 1.055, 2.4)
    }
}

/// The value of sRGB for linear light, both in `0.0..=1.0`.
pub fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * pow(v, 1.0 / 2.4) - 0.055
    }
}

/// A 16-bit floating-point number, rounded to the nearest. What is too large becomes the largest one.
pub fn to_half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let a = v.abs();
    if a.is_nan() {
        return 0;
    }
    if a >= 65504.0 {
        return sign | 0x7bff;
    }
    if a < 6.103_515_6e-5 {
        // Too small for a leading 1: counts steps of 2^-24. `as` cuts off, so half a step is added.
        return sign | (a * 16_777_216.0 + 0.5) as u16;
    }
    // The bits that are left out round what stays, to even if they are exactly a half.
    let rest = bits & 0x1fff;
    let kept = (bits & 0x7fff_ffff) >> 13;
    let up = u32::from(rest > 0x1000 || rest == 0x1000 && kept & 1 == 1);
    sign | (kept + up - (112 << 10)) as u16
}

/// The number for 16 bits. Infinite ones and what is not a number are never made by [`to_half`].
pub fn from_half(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let (e, m) = (u32::from(h >> 10 & 31), u32::from(h & 0x3ff));
    if e == 0 {
        return sign * m as f32 / 16_777_216.0;
    }
    sign * f32::from_bits((e + 112) << 23 | m << 13)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn turns() {
        assert!(close(Turn::y(90.0).apply(Vec3::X), -Vec3::Z));
        assert!(close(Turn::x(90.0).apply(Vec3::Y), Vec3::Z));
        assert!(close(Turn::z(90.0).apply(Vec3::X), Vec3::Y));
        let both = Turn::y(90.0) * Turn::x(90.0);
        assert!(close(both.apply(Vec3::Y), Vec3::X));
        assert!(close(both.inverse().apply(Vec3::X), Vec3::Y));
        assert_eq!(Turn::around(Vec3::ZERO, 40.0), Turn::NONE);
        // Half of the way, and the shorter one of both.
        let half = Turn::y(10.0).mix(Turn::y(50.0), 0.5);
        assert!(close(half.apply(Vec3::X), Turn::y(30.0).apply(Vec3::X)));
        let other = Turn(Turn::y(50.0).0.map(|v| -v));
        let half = Turn::y(10.0).mix(other, 0.5);
        assert!(close(half.apply(Vec3::X), Turn::y(30.0).apply(Vec3::X)));
    }

    #[test]
    fn axes_give_the_turn_that_made_them() {
        for i in 0..200 {
            let f = i as f32;
            let turn = Turn::x(f * 37.0) * Turn::y(f * 61.0) * Turn::z(f * 13.0);
            let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| turn.apply(a));
            let back = Turn::from_axes(axes[0], axes[1], axes[2]);
            assert!(back.dot(turn).abs() > 0.999_999, "{i}: {turn:?} {back:?}");
        }
    }

    #[test]
    fn looking() {
        for d in [
            vec3(1.0, 2.0, 3.0),
            vec3(0.0, 1.0, 0.0),
            vec3(0.0, -4.0, 0.0),
            vec3(0.0, 0.0, 1.0),
        ] {
            let turn = Turn::looking(d, Vec3::Y);
            assert!(close(turn.apply(-Vec3::Z), d.normalized()), "{d:?}");
            assert!(turn.apply(Vec3::Y).y >= -1e-6);
            assert!(turn.apply(Vec3::X).y.abs() < 1e-6);
        }
    }

    #[test]
    fn rods_go_from_one_point_to_another() {
        let points = [
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 3.0, 0.0),
            vec3(0.0, -2.0, 0.0),
            vec3(1e-4, -2.0, 0.0),
            vec3(1.0, -4e3, 2.0),
            vec3(-3.0, 0.0, 0.5),
        ];
        for from in points {
            for to in points {
                let m = Place::rod(from, to, 0.25).matrix();
                let near =
                    |a: Vec3, b: Vec3| (a - b).length() <= 1e-6 * (from.length() + to.length());
                assert!(near(m.point(vec3(0.0, -0.5, 0.0)), from), "{from:?} {to:?}");
                assert!(near(m.point(vec3(0.0, 0.5, 0.0)), to), "{from:?} {to:?}");
                assert!((m.x.length() - 0.25).abs() < 1e-6 && (m.z.length() - 0.25).abs() < 1e-6);
                assert!(m.determinant() >= 0.0);
            }
        }
    }

    #[test]
    fn flat_matrices_give_the_place_that_made_them() {
        for i in 0..200 {
            let f = i as f32;
            for hidden in 0..8 {
                let axis = |bit: u32, v: f32| if hidden & bit == 0 { v } else { 0.0 };
                let place = Place {
                    at: vec3(1.0, 2.0, 3.0),
                    turn: Turn::x(f * 37.0) * Turn::y(f * 61.0) * Turn::z(f * 13.0),
                    scale: vec3(axis(1, 2.0), axis(2, 0.5), axis(4, 3.0)),
                };
                let m = place.matrix();
                let back = Place::from_matrix(&m);
                let own = back.matrix();
                let same = close(own.x, m.x) && close(own.y, m.y) && close(own.z, m.z);
                assert!(same, "{i} {hidden}: {m:?} {own:?}");
                let length = back.turn.dot(back.turn);
                assert!((length - 1.0).abs() < 1e-4, "{i} {hidden}: {length}");
            }
        }
    }

    #[test]
    fn matrices() {
        let place = Place {
            at: vec3(3.0, -2.0, 5.0),
            turn: Turn::around(vec3(1.0, 2.0, -1.0), 77.0),
            scale: vec3(2.0, -0.5, 3.0),
        };
        let m = place.matrix();
        assert!((m.determinant() + 3.0).abs() < 1e-4);
        let back = m.inverse().unwrap();
        let p = vec3(0.3, 0.7, -9.0);
        assert!(close(back.point(m.point(p)), p));
        assert!(close((back * m).point(p), p));
        assert!((m.largest_scale() - 3.0).abs() < 1e-3);
        // Normals stay at right angles to surfaces.
        let (a, b) = (vec3(1.0, 2.0, 0.5), vec3(-3.0, 0.2, 1.0));
        let n = m.normals().vector(a.cross(b));
        assert!(n.dot(m.vector(a)).abs() < 1e-4 && n.dot(m.vector(b)).abs() < 1e-4);
        assert_eq!(Place::ORIGIN.scaled(0.0).matrix().inverse(), None);
        // Something turned in something flat isn't exactly flat, because numbers are rounded.
        for i in 0..100 {
            let flat = |y: f32| Place {
                turn: Turn::x(i as f32 * 7.0) * Turn::z(i as f32 * 3.0),
                scale: vec3(1.3, y, 0.7),
                ..Place::ORIGIN
            };
            let inner = Place::ORIGIN.turned(Turn::y(33.0) * Turn::x(i as f32 * 11.0));
            let m = |y: f32| flat(y).matrix() * inner.matrix();
            assert_eq!(m(0.0).inverse(), None);
            let back = m(0.01).inverse().unwrap();
            assert!((back.point(m(0.01).point(p)) - p).length() < 0.02);
        }
    }

    #[test]
    fn projections() {
        let p = Projection::perspective(&Matrix::IDENTITY, 1.0, 2.0, 0.5, 10.0);
        let at = |x, y, z| {
            let [x, y, z, w] = p.apply(vec3(x, y, z));
            [x / w, y / w, z / w]
        };
        assert!((at(0.0, 0.0, -0.5)[2]).abs() < 1e-6);
        assert!((at(0.0, 0.0, -10.0)[2] - 1.0).abs() < 1e-6);
        assert_eq!(at(2.0, 1.0, -2.0)[..2], [1.0, 1.0]);
        let p = Projection::parallel(&Matrix::IDENTITY, 1.0, 1.0, 1.0, 3.0);
        assert_eq!(p.apply(vec3(0.5, 0.0, -2.0)), [0.5, 0.0, 0.5, 1.0]);
    }

    #[test]
    fn boxes() {
        let b = Bounds::of([vec3(-1.0, 0.0, 0.0), vec3(1.0, 2.0, 3.0)]);
        assert!(Bounds::EMPTY.is_empty() && !b.is_empty());
        let m = Place::at(1.0, 0.0, 0.0).turned(Turn::y(30.0)).matrix();
        let around = b.transformed(&m);
        let exact = Bounds::of(b.corners().map(|c| m.point(c)));
        assert!(close(around.min, exact.min) && close(around.max, exact.max));
        assert!(Bounds::EMPTY.transformed(&m).is_empty());
    }

    #[test]
    fn directions_of_extreme_length() {
        for k in [1e-44, 1e-30, 1e-10, 1.0, 1e18, 1e38] {
            let v = vec3(k, 0.0, 0.0).normalized();
            assert!((v.x - 1.0).abs() < 1e-3, "{k} {v:?}");
        }
        assert_eq!(vec3(f32::NAN, 0.0, 0.0).normalized(), Vec3::ZERO);
        assert_eq!(vec3(f32::INFINITY, 0.0, 0.0).normalized(), Vec3::ZERO);
    }

    #[test]
    fn powers() {
        for i in -1200..1200 {
            let x = i as f32 * 0.1;
            let right = f64::from(x).exp2();
            assert!((f64::from(exp2(x)) / right - 1.0).abs() < 2e-7, "{x}");
        }
        for i in 1..4000 {
            let x = i as f32 * i as f32 * 0.001;
            let right = f64::from(x).log2();
            let off = (f64::from(log2(x)) - right).abs();
            assert!(off < 4e-7 * right.abs().max(1.0), "{x} {off}");
        }
        assert_eq!(log2(1.0), 0.0);
        assert_eq!(pow(0.0, 2.0), 0.0);
    }

    #[test]
    fn colors_come_back() {
        for i in 0..=255 {
            let v = i as f32 / 255.0;
            let back = to_srgb(to_linear(v)) * 255.0;
            assert!((back - i as f32).abs() < 0.01, "{i} {back}");
        }
        assert!((to_srgb(1.0) - 1.0).abs() < 1e-6 && (to_linear(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn halves() {
        for h in 0..0x7c00_u16 {
            assert_eq!(to_half(from_half(h)), h);
            assert_eq!(to_half(-from_half(h)), h | 0x8000);
        }
        assert_eq!(from_half(0x3c00), 1.0);
        assert_eq!(to_half(1e9), 0x7bff);
        assert_eq!(to_half(f32::NAN), 0);
        // Between two of them, the nearer one.
        assert_eq!(to_half(1.0 + 0.0004), 0x3c00);
        assert_eq!(to_half(1.0 + 0.0006), 0x3c01);
    }

    #[test]
    fn arcs() {
        for i in 0..=1800 {
            let d = f64::from(i) * 0.1;
            assert!((acos(sin_cos(d).1) - d).abs() < 1e-5, "{d}");
        }
    }
}
