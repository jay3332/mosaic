//! Points, rectangles, rounded rectangles and transforms. y grows downward.

use crate::math;
use crate::wide::{Map, Pos};

/// A position, or a distance in both directions.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    /// To the right.
    pub x: f32,
    /// Down.
    pub y: f32,
}

impl Point {
    /// The origin.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// Makes a point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Distance from the origin.
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
}

impl std::ops::Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f32> for Point {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// A rectangle given by its edges. It is empty unless `left < right` and `top < bottom`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    /// Left edge.
    pub left: f32,
    /// Upper edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Lower edge.
    pub bottom: f32,
}

impl Rect {
    /// From a corner and a size.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    /// Distance between the left and right edge.
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    /// Distance between the upper and lower edge.
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// The middle.
    pub fn center(&self) -> Point {
        Point::new(
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        )
    }

    /// Whether nothing is inside. Also true if an edge is not a number.
    pub fn is_empty(&self) -> bool {
        !(self.left < self.right && self.top < self.bottom)
    }

    /// Moves the edges inward, or outward for negative amounts.
    pub fn inset(&self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            left: self.left + left,
            top: self.top + top,
            right: self.right - right,
            bottom: self.bottom - bottom,
        }
    }

    /// Moves the rectangle.
    pub fn translate(&self, by: Point) -> Self {
        self.inset(by.y, -by.x, -by.y, by.x)
    }

    /// The smallest rectangle of whole pixels around this one.
    pub fn outer(&self) -> IRect {
        if self.is_empty() {
            return IRect::EMPTY;
        }
        // Conversion to integers stops at their limits; a little less keeps later sums from overflowing.
        let limit = |v: f32| v.clamp(-1.0e9, 1.0e9) as i32;
        IRect {
            left: limit(self.left.floor()),
            top: limit(self.top.floor()),
            right: limit(self.right.ceil()),
            bottom: limit(self.bottom.ceil()),
        }
    }
}

/// A rectangle of whole pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct IRect {
    /// First column inside.
    pub left: i32,
    /// First row inside.
    pub top: i32,
    /// First column outside.
    pub right: i32,
    /// First row outside.
    pub bottom: i32,
}

impl IRect {
    /// No pixels.
    pub const EMPTY: Self = Self::new(0, 0, 0, 0);

    /// From a corner and a size.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    /// Number of columns.
    pub fn width(&self) -> usize {
        self.right.saturating_sub(self.left).max(0) as usize
    }

    /// Number of rows.
    pub fn height(&self) -> usize {
        self.bottom.saturating_sub(self.top).max(0) as usize
    }

    /// Whether there are no pixels.
    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// The pixels in both.
    pub fn intersect(&self, o: &Self) -> Self {
        let r = Self {
            left: self.left.max(o.left),
            top: self.top.max(o.top),
            right: self.right.min(o.right),
            bottom: self.bottom.min(o.bottom),
        };
        if r.is_empty() { Self::EMPTY } else { r }
    }

    /// The smallest rectangle around both.
    pub fn union(&self, o: &Self) -> Self {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        Self {
            left: self.left.min(o.left),
            top: self.top.min(o.top),
            right: self.right.max(o.right),
            bottom: self.bottom.max(o.bottom),
        }
    }

    /// Whether all pixels of `o` are inside.
    pub fn contains(&self, o: &Self) -> bool {
        o.is_empty()
            || (self.left <= o.left
                && self.top <= o.top
                && self.right >= o.right
                && self.bottom >= o.bottom)
    }

    /// Adds `by` pixels on every side.
    pub fn grow(&self, by: i32) -> Self {
        Self {
            left: self.left.saturating_sub(by),
            top: self.top.saturating_sub(by),
            right: self.right.saturating_add(by),
            bottom: self.bottom.saturating_add(by),
        }
    }
}

impl From<IRect> for Rect {
    fn from(r: IRect) -> Self {
        Self {
            left: r.left as f32,
            top: r.top as f32,
            right: r.right as f32,
            bottom: r.bottom as f32,
        }
    }
}

/// A rectangle with rounded corners.
///
/// Radii are in the order top left, top right, bottom right, bottom left. Each has a horizontal and a vertical part,
/// which differ inside a border that is not equally wide on all sides.
///
/// The constructors make sure that the radii fit. Inside of a border they may not, if a corner reaches as far as the
/// border on the opposite side. Every corner then takes away what is beyond its arc, and the shape is what is left.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RRect {
    /// The rectangle without rounding.
    pub rect: Rect,
    /// Radii of the corners.
    pub radii: [Point; 4],
}

impl RRect {
    /// A different radius for each corner: top left, top right, bottom right, bottom left. Radii that don't fit are
    /// reduced together, as in CSS.
    pub fn new(rect: Rect, radii: [f32; 4]) -> Self {
        Self::with_radii(rect, radii.map(|r| Point::new(r, r)))
    }

    /// Like `new`, with separate horizontal and vertical radii.
    pub fn with_radii(rect: Rect, radii: [Point; 4]) -> Self {
        Self { rect, radii }.fitted()
    }

    /// The same radius for every corner.
    pub fn uniform(rect: Rect, radius: f32) -> Self {
        Self::new(rect, [radius; 4])
    }

    /// A circle.
    pub fn circle(center: Point, radius: f32) -> Self {
        let rect = Rect::new(
            center.x - radius,
            center.y - radius,
            2.0 * radius,
            2.0 * radius,
        );
        Self::uniform(rect, radius)
    }

    /// Replaces radii that make no sense.
    fn cleaned(mut self) -> Self {
        for r in &mut self.radii {
            // A corner that is flat in one direction is not round at all. `max` also replaces NaN.
            *r = Point::new(r.x.max(0.0), r.y.max(0.0));
            if r.x == 0.0 || r.y == 0.0 {
                *r = Point::ZERO;
            }
        }
        self
    }

    /// The length of each side, and that of the two radii along it.
    fn sides(&self) -> [(f32, f32); 4] {
        let [tl, tr, br, bl] = self.radii;
        let (width, height) = (self.rect.width(), self.rect.height());
        [
            (width, tl.x + tr.x),
            (width, bl.x + br.x),
            (height, tl.y + bl.y),
            (height, tr.y + br.y),
        ]
    }

    /// Whether there is room for all corners, apart from rounding.
    pub fn fits(&self) -> bool {
        let r = self.rect;
        let size = |a: f32, b: f32| a.abs().max(b.abs());
        let (x, y) = (size(r.left, r.right), size(r.top, r.bottom));
        let [upper, lower, left, right] = self.sides();
        [(upper, x), (lower, x), (left, y), (right, y)]
            .iter()
            .all(|((side, sum), size)| sum - side <= 3e-7 * size)
    }

    /// Reduces all radii by the same factor until adjoining ones fit on their side.
    fn fitted(self) -> Self {
        let mut out = self.cleaned();
        let mut factor = 1.0_f32;
        for (side, sum) in out.sides() {
            if sum > side {
                factor = factor.min((side / sum).max(0.0));
            }
        }
        if factor < 1.0 {
            out.radii = out.radii.map(|r| r * factor);
        }
        out
    }

    /// Whether all corners are square.
    pub fn is_rect(&self) -> bool {
        self.radii == [Point::ZERO; 4]
    }

    /// The shape inside a border of the given widths: edges move inward and radii shrink by the same amounts.
    ///
    /// As in CSS, they don't shrink further if they no longer fit then: the border would be too thin along such a corner.
    pub fn inset(&self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        let less = |r: Point, x: f32, y: f32| Point::new(r.x - x, r.y - y);
        let [tl, tr, br, bl] = self.radii;
        Self {
            rect: self.rect.inset(top, right, bottom, left),
            radii: [
                less(tl, left, top),
                less(tr, right, top),
                less(br, right, bottom),
                less(bl, left, bottom),
            ],
        }
        .cleaned()
    }

    /// Grows (or shrinks) the shape the way CSS spreads shadows: square corners stay square, and small radii grow less.
    pub fn spread(&self, by: f32) -> Self {
        let grow = |r: f32| {
            if by > 0.0 && r < by {
                let k = r / by - 1.0;
                r + by * (1.0 + k * k * k)
            } else {
                r + by
            }
        };
        Self {
            rect: self.rect.inset(-by, -by, -by, -by),
            radii: self.radii.map(|r| {
                if r == Point::ZERO {
                    r
                } else {
                    Point::new(grow(r.x), grow(r.y))
                }
            }),
        }
        .cleaned()
    }

    /// Moves the shape.
    pub fn translate(&self, by: Point) -> Self {
        Self {
            rect: self.rect.translate(by),
            radii: self.radii,
        }
    }
}

impl From<Rect> for RRect {
    fn from(rect: Rect) -> Self {
        Self {
            rect,
            radii: [Point::ZERO; 4],
        }
    }
}

/// A combination of moving, scaling, turning and skewing: `(x, y)` goes to `(a x + c y + e, b x + d y + f)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Affine {
    /// Horizontal scale.
    pub a: f32,
    /// Vertical skew.
    pub b: f32,
    /// Horizontal skew.
    pub c: f32,
    /// Vertical scale.
    pub d: f32,
    /// Horizontal movement.
    pub e: f32,
    /// Vertical movement.
    pub f: f32,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// Changes nothing.
    pub const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    /// From its six numbers, in the order of CSS `matrix()`.
    pub const fn new(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// Moves.
    pub const fn translate(x: f32, y: f32) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, x, y)
    }

    /// Scales around the origin.
    pub const fn scale(x: f32, y: f32) -> Self {
        Self::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }

    /// Turns clockwise around the origin.
    pub fn rotate(degrees: f32) -> Self {
        let (sin, cos) = math::sin_cos(degrees.into());
        let (sin, cos) = (sin as f32, cos as f32);
        Self::new(cos, sin, -sin, cos, 0.0, 0.0)
    }

    /// Applies `self` around `center` instead of the origin.
    pub fn around(self, center: Point) -> Self {
        Self::translate(center.x, center.y)
            .then_inner(&self)
            .then_inner(&Self::translate(-center.x, -center.y))
    }

    /// The transform that applies `inner` first and then `self`.
    pub fn then_inner(&self, inner: &Self) -> Self {
        let (o, i) = (self, inner);
        Self {
            a: o.a * i.a + o.c * i.b,
            b: o.b * i.a + o.d * i.b,
            c: o.a * i.c + o.c * i.d,
            d: o.b * i.c + o.d * i.d,
            e: o.a * i.e + o.c * i.f + o.e,
            f: o.b * i.e + o.d * i.f + o.f,
        }
    }

    /// Where a point goes.
    pub fn apply(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// The transform that undoes this one, unless this one flattens everything to a line or point.
    pub fn invert(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = [self.a, self.b, self.c, self.d, self.e, self.f].map(f64::from);
        let det = a * d - b * c;
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let k = 1.0 / det;
        let v = [
            d * k,
            -b * k,
            -c * k,
            a * k,
            (c * f - d * e) * k,
            (b * e - a * f) * k,
        ]
        .map(|v| v as f32);
        v.iter()
            .all(|v| v.is_finite())
            .then(|| Self::new(v[0], v[1], v[2], v[3], v[4], v[5]))
    }

    /// Whether rectangles stay upright rectangles, neither turned nor mirrored.
    pub fn is_upright(&self) -> bool {
        self.b == 0.0 && self.c == 0.0 && self.a > 0.0 && self.d > 0.0
    }

    /// How much areas grow, as a scale of lengths.
    pub fn mean_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// The largest scale of a length in any direction, or a little more.
    pub fn max_scale(&self) -> f32 {
        Map::new(self).scale() as f32
    }

    /// The smallest and largest coordinates of a rectangle after the transform, in 1/256 pixel.
    ///
    /// That is how exact painting is, so whatever is inside of the rectangle is not painted beyond these.
    fn units(&self, r: &Rect) -> Option<[i64; 4]> {
        let m = Map::new(self);
        if r.is_empty() || !m.is_finite() {
            return None;
        }
        let corners = [
            (r.left, r.top),
            (r.right, r.top),
            (r.right, r.bottom),
            (r.left, r.bottom),
        ]
        .map(|(x, y)| {
            let p = m.apply(Pos::new(x.into(), y.into()));
            // Conversion to integers stops at their limits; less than that keeps later sums from overflowing.
            [p.x, p.y].map(|v| {
                let v = (v * 256.0 + 0.5).clamp(-1.0e15, 1.0e15);
                let toward_zero = v as i64;
                toward_zero - i64::from(toward_zero as f64 > v)
            })
        });
        let [mut left, mut top] = corners[0];
        let [mut right, mut bottom] = corners[0];
        for [x, y] in &corners[1..] {
            (left, right) = (left.min(*x), right.max(*x));
            (top, bottom) = (top.min(*y), bottom.max(*y));
        }
        Some([left, top, right, bottom])
    }

    /// The pixels that a rectangle touches after the transform, for the precision of 1/256 pixel that painting has.
    pub fn pixels(&self, r: &Rect) -> IRect {
        let limit = |v: i64| v.clamp(-1_000_000_000, 1_000_000_000) as i32;
        self.units(r)
            .map(|[left, top, right, bottom]| IRect {
                left: limit(left >> 8),
                top: limit(top >> 8),
                right: limit((right + 255) >> 8),
                bottom: limit((bottom + 255) >> 8),
            })
            .unwrap_or_default()
    }

    /// Like `pixels`, but only if the transform keeps the rectangle upright and none of them is covered only in part.
    pub fn whole_pixels(&self, r: &Rect) -> Option<IRect> {
        let whole = self.is_upright() && self.units(r)?.iter().all(|v| v & 255 == 0);
        whole.then(|| self.pixels(r))
    }

    /// The smallest upright rectangle around the transformed rectangle.
    pub fn bounds(&self, r: &Rect) -> Rect {
        if r.is_empty() {
            return Rect::default();
        }
        let corners = [
            self.apply(Point::new(r.left, r.top)),
            self.apply(Point::new(r.right, r.top)),
            self.apply(Point::new(r.right, r.bottom)),
            self.apply(Point::new(r.left, r.bottom)),
        ];
        let mut out = Rect {
            left: f32::INFINITY,
            top: f32::INFINITY,
            right: f32::NEG_INFINITY,
            bottom: f32::NEG_INFINITY,
        };
        for p in corners {
            out.left = out.left.min(p.x);
            out.top = out.top.min(p.y);
            out.right = out.right.max(p.x);
            out.bottom = out.bottom.max(p.y);
        }
        out
    }

    /// Moves the edges of a rectangle so that they are between pixels after this transform, if it keeps rectangles
    /// upright. Rectangles that share an edge still do afterwards. One that isn't empty keeps at least one pixel.
    pub fn snap(&self, r: &Rect) -> Rect {
        if !self.is_upright() || r.is_empty() {
            return *r;
        }
        let device = self.bounds(r);
        let round = |v: f32| (v + 0.5).floor();
        let snap = |low: f32, high: f32, scale: f32, shift: f32| {
            let low = round(low);
            let high = round(high).max(low + 1.0);
            ((low - shift) / scale, (high - shift) / scale)
        };
        let (left, right) = snap(device.left, device.right, self.a, self.e);
        let (top, bottom) = snap(device.top, device.bottom, self.d, self.f);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Rounds the width of a line down to whole pixels after this transform, but not to nothing.
    pub fn snap_width(&self, width: f32) -> f32 {
        let scale = self.mean_scale();
        if width > 0.0 && scale > 0.0 {
            // A little more, so that a width meant to be whole isn't rounded down.
            (width * scale + 0.001).floor().max(1.0) / scale
        } else {
            0.0
        }
    }

    /// Transforms a rounded rectangle, if it stays upright and has no round corners millions of pixels away.
    pub fn upright(&self, shape: &RRect) -> Option<RRect> {
        if !self.is_upright() {
            return None;
        }
        // Edges far outside of any picture are moved to where whole pixels can still be told apart.
        let limit = |v: f32| v.clamp(-1.0e6, 1.0e6);
        let r = self.bounds(&shape.rect);
        let near = Rect {
            left: limit(r.left),
            top: limit(r.top),
            right: limit(r.right),
            bottom: limit(r.bottom),
        };
        let out = RRect {
            rect: near,
            radii: shape.radii.map(|r| Point::new(r.x * self.a, r.y * self.d)),
        };
        if shape.is_rect() {
            Some(out)
        } else if near != r {
            None
        } else if shape.fits() {
            // They still have to after rounding.
            Some(out.fitted())
        } else {
            Some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radii_fit() {
        let r = RRect::uniform(Rect::new(0.0, 0.0, 100.0, 20.0), 50.0);
        assert_eq!(r.radii, [Point::new(10.0, 10.0); 4]);
        let r = RRect::new(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            [80.0, 40.0, 0.0, f32::NAN],
        );
        assert_eq!(r.radii[0], Point::new(80.0, 80.0) * (100.0 / 120.0));
        assert_eq!(r.radii[2..], [Point::ZERO; 2]);
        let r = RRect::uniform(Rect::new(0.0, 0.0, -5.0, 10.0), 4.0);
        assert!(r.radii.iter().all(|r| *r == Point::ZERO));
    }

    #[test]
    fn insets_shrink_radii() {
        let r = RRect::uniform(Rect::new(0.0, 0.0, 100.0, 100.0), 10.0).inset(2.0, 12.0, 1.0, 4.0);
        assert_eq!(r.rect, Rect::new(4.0, 2.0, 84.0, 97.0));
        assert_eq!(r.radii[0], Point::new(6.0, 8.0));
        assert_eq!(r.radii[1], Point::ZERO);
        assert_eq!(r.radii[3], Point::new(6.0, 9.0));
    }

    #[test]
    fn transforms() {
        let m = Affine::rotate(90.0).around(Point::new(10.0, 10.0));
        assert_eq!(m.apply(Point::new(20.0, 10.0)), Point::new(10.0, 20.0));
        let m = Affine::translate(3.0, 4.0)
            .then_inner(&Affine::rotate(33.0))
            .then_inner(&Affine::scale(2.0, 0.5));
        let p = Point::new(7.0, -5.0);
        let back = m.invert().unwrap().apply(m.apply(p)) - p;
        assert!(back.length() < 1e-4);
        assert!((m.mean_scale() - 1.0).abs() < 1e-6);
        assert!(m.max_scale() >= 2.0);
        assert!(Affine::scale(0.0, 1.0).invert().is_none());
        assert!(!Affine::scale(-1.0, 1.0).is_upright());
    }

    #[test]
    fn snapping() {
        let m = Affine::translate(0.25, 3.0).then_inner(&Affine::scale(1.5, 1.5));
        let (a, b) = (
            Rect::new(1.0, 1.0, 10.3, 5.0),
            Rect::new(11.3, 1.0, 7.0, 0.01),
        );
        let (sa, sb) = (m.bounds(&m.snap(&a)), m.bounds(&m.snap(&b)));
        for v in [sa.left, sa.top, sa.right, sa.bottom, sb.right, sb.bottom] {
            assert!((v - v.round()).abs() < 1e-4, "{v}");
        }
        assert!((sa.right - sb.left).abs() < 1e-4);
        assert!((sb.height() - 1.0).abs() < 1e-4);
        assert_eq!(m.snap_width(1.0) * 1.5, 1.0);
        assert_eq!(m.snap_width(2.0) * 1.5, 3.0);
        assert_eq!(m.snap_width(0.1) * 1.5, 1.0);
        assert_eq!(m.snap_width(0.0), 0.0);
    }

    #[test]
    fn pixel_bounds() {
        assert_eq!(
            Rect::new(0.5, -0.5, 1.0, 1.0).outer(),
            IRect::new(0, -1, 2, 2)
        );
        assert!(Rect::new(f32::NAN, 0.0, 1.0, 1.0).outer().is_empty());
        let huge = Rect::new(-1e30, -1e30, 2e30, 2e30).outer();
        assert!(huge.grow(1000).contains(&IRect::new(0, 0, 5000, 5000)));
        let (a, b) = (IRect::new(0, 0, 10, 10), IRect::new(5, 5, 10, 10));
        assert_eq!(a.intersect(&b), IRect::new(5, 5, 5, 5));
        assert_eq!(a.union(&b), IRect::new(0, 0, 15, 15));
        assert!(a.intersect(&IRect::new(20, 0, 5, 5)).is_empty());
    }
}
