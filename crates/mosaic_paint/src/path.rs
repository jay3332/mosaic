//! Shapes made of lines and curves, and turning them into lines.

use crate::fingerprint::Fingerprint;
use crate::geom::{Affine, Point, RRect, Rect};
use crate::math;

/// How far a line may be from the curve it stands for, in pixels of the picture.
pub(crate) const TOLERANCE: f32 = 0.01;

/// The most lines a single curve becomes.
const MAX_LINES: f32 = 1024.0;

/// Which points are inside a path that crosses itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FillRule {
    /// Those the outline goes around, counting turns to the left against turns to the right.
    #[default]
    NonZero,
    /// Those the outline goes around an odd number of times.
    EvenOdd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verb {
    Move,
    Line,
    Quad,
    Cubic,
    Close,
}

/// A shape made of lines and curves.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Path {
    verbs: Vec<Verb>,
    points: Vec<Point>,
}

impl Path {
    /// An empty path.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// Removes everything, keeping the memory.
    pub fn clear(&mut self) {
        self.verbs.clear();
        self.points.clear();
    }

    /// Starts a new outline.
    pub fn move_to(&mut self, p: Point) {
        self.verbs.push(Verb::Move);
        self.points.push(p);
    }

    /// A curve or line without a start continues where the last outline was closed, or starts at its first point.
    fn start(&mut self, p: Point) {
        match self.verbs.last() {
            None => self.move_to(p),
            Some(Verb::Close) => {
                let start = self.last_start();
                self.move_to(start);
            }
            Some(_) => {}
        }
    }

    /// Where the last outline starts.
    fn last_start(&self) -> Point {
        let mut at = self.points.len();
        for verb in self.verbs.iter().rev() {
            at -= verb.points();
            if *verb == Verb::Move {
                break;
            }
        }
        self.points.get(at).copied().unwrap_or_default()
    }

    /// The end of the last line or curve.
    pub fn current(&self) -> Point {
        match self.verbs.last() {
            Some(Verb::Close) => self.last_start(),
            _ => self.points.last().copied().unwrap_or_default(),
        }
    }

    /// Adds a line.
    pub fn line_to(&mut self, p: Point) {
        self.start(p);
        self.verbs.push(Verb::Line);
        self.points.push(p);
    }

    /// Adds a quadratic curve.
    pub fn quad_to(&mut self, control: Point, p: Point) {
        self.start(control);
        self.verbs.push(Verb::Quad);
        self.points.extend([control, p]);
    }

    /// Adds a cubic curve.
    pub fn cubic_to(&mut self, control1: Point, control2: Point, p: Point) {
        self.start(control1);
        self.verbs.push(Verb::Cubic);
        self.points.extend([control1, control2, p]);
    }

    /// Joins the end of the current outline to its start.
    pub fn close(&mut self) {
        if !matches!(self.verbs.last(), None | Some(Verb::Close)) {
            self.verbs.push(Verb::Close);
        }
    }

    /// Adds a rectangle.
    pub fn rect(&mut self, r: Rect) {
        self.move_to(Point::new(r.left, r.top));
        self.line_to(Point::new(r.right, r.top));
        self.line_to(Point::new(r.right, r.bottom));
        self.line_to(Point::new(r.left, r.bottom));
        self.close();
    }

    /// Adds a rounded rectangle, clockwise from the left end of its upper side.
    pub fn rrect(&mut self, shape: &RRect) {
        let r = shape.rect;
        let [tl, tr, br, bl] = shape.radii;
        let corner = |x: f32, y: f32| Point::new(x, y);
        self.move_to(corner(r.left + tl.x, r.top));
        self.line_to(corner(r.right - tr.x, r.top));
        self.quarters(corner(r.right - tr.x, r.top + tr.y), tr, -90.0, 90.0);
        self.line_to(corner(r.right, r.bottom - br.y));
        self.quarters(corner(r.right - br.x, r.bottom - br.y), br, 0.0, 90.0);
        self.line_to(corner(r.left + bl.x, r.bottom));
        self.quarters(corner(r.left + bl.x, r.bottom - bl.y), bl, 90.0, 90.0);
        self.line_to(corner(r.left, r.top + tl.y));
        self.quarters(corner(r.left + tl.x, r.top + tl.y), tl, 180.0, 90.0);
        self.close();
    }

    /// Adds a circle.
    pub fn circle(&mut self, center: Point, radius: f32) {
        self.move_to(Point::new(center.x + radius, center.y));
        self.quarters(center, Point::new(radius, radius), 0.0, 360.0);
        self.close();
    }

    /// Adds part of a circle, joined to what came before by a line. 0 degrees points right, and angles grow clockwise.
    pub fn arc(&mut self, center: Point, radius: f32, start: f32, sweep: f32) {
        let (sin, cos) = math::sin_cos(start.into());
        let from = Point::new(
            center.x + radius * cos as f32,
            center.y + radius * sin as f32,
        );
        if self.verbs.last().is_none_or(|v| *v == Verb::Close) {
            self.move_to(from);
        } else {
            self.line_to(from);
        }
        self.quarters(
            center,
            Point::new(radius, radius),
            start,
            sweep.clamp(-360.0, 360.0),
        );
    }

    /// Part of an upright ellipse from the current point, as cubic curves of at most 45 degrees.
    fn quarters(&mut self, center: Point, radius: Point, start: f32, sweep: f32) {
        self.ellipse(center, radius, 0.0, start.into(), sweep.into());
    }

    fn ellipse(&mut self, center: Point, radius: Point, turn: f64, start: f64, sweep: f64) {
        if radius.x == 0.0 && radius.y == 0.0 {
            return;
        }
        let n = (sweep.abs() / 45.0 - 1e-6).ceil().max(1.0);
        let step = sweep / n;
        let (sin4, cos4) = math::sin_cos(step / 4.0);
        let handle = 4.0 / 3.0 * sin4 / cos4;
        let (turn_sin, turn_cos) = math::sin_cos(turn);
        let place = |x: f64, y: f64| {
            let (x, y) = (x * f64::from(radius.x), y * f64::from(radius.y));
            Point::new(
                (f64::from(center.x) + x * turn_cos - y * turn_sin) as f32,
                (f64::from(center.y) + x * turn_sin + y * turn_cos) as f32,
            )
        };
        let (mut sin, mut cos) = math::sin_cos(start);
        for i in 1..=n as i32 {
            let (next_sin, next_cos) = math::sin_cos(start + step * f64::from(i));
            self.cubic_to(
                place(cos - handle * sin, sin + handle * cos),
                place(next_cos + handle * next_sin, next_sin - handle * next_cos),
                place(next_cos, next_sin),
            );
            (sin, cos) = (next_sin, next_cos);
        }
    }

    /// Adds an arc given by its end, as in SVG.
    pub fn arc_to(&mut self, radius: Point, turn: f32, large: bool, clockwise: bool, end: Point) {
        let from = self.current();
        let (mut rx, mut ry) = (f64::from(radius.x).abs(), f64::from(radius.y).abs());
        if from == end {
            return;
        }
        if rx == 0.0 || ry == 0.0 {
            return self.line_to(end);
        }
        // SVG 2, appendix B.2.4.
        let (sin, cos) = math::sin_cos(turn.into());
        let half = (end - from) * -0.5;
        let (dx, dy) = (f64::from(half.x), f64::from(half.y));
        let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let too_far = (x / rx) * (x / rx) + (y / ry) * (y / ry);
        if too_far > 1.0 {
            rx *= too_far.sqrt();
            ry *= too_far.sqrt();
        }
        let part = rx * rx * y * y + ry * ry * x * x;
        let mut k = ((rx * rx * ry * ry - part) / part).max(0.0).sqrt();
        if large == clockwise {
            k = -k;
        }
        let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
        let center = Point::new(
            (cos * cx - sin * cy + f64::from(from.x + end.x) * 0.5) as f32,
            (sin * cx + cos * cy + f64::from(from.y + end.y) * 0.5) as f32,
        );
        let start = math::atan2((y - cy) / ry, (x - cx) / rx);
        let stop = math::atan2((-y - cy) / ry, (-x - cx) / rx);
        let mut sweep = stop - start;
        if clockwise && sweep < 0.0 {
            sweep += 360.0;
        } else if !clockwise && sweep > 0.0 {
            sweep -= 360.0;
        }
        self.ellipse(
            center,
            Point::new(rx as f32, ry as f32),
            turn.into(),
            start,
            sweep,
        );
        // The end is given, so it is reached exactly.
        if let Some(last) = self.points.last_mut() {
            *last = end;
        }
    }

    /// Transforms all points.
    pub fn transform(&mut self, m: &Affine) {
        for p in &mut self.points {
            *p = m.apply(*p);
        }
    }

    /// The same for equal paths, and practically never for others.
    pub fn fingerprint(&self) -> u64 {
        let mut all = Fingerprint::new(self.verbs.len() as u64);
        for verbs in self.verbs.chunks(16) {
            all.add(verbs.iter().fold(0, |bits, v| bits << 4 | *v as u64));
        }
        for p in &self.points {
            all.add(u64::from(p.x.to_bits()) | u64::from(p.y.to_bits()) << 32);
        }
        all.value()
    }

    /// The smallest upright rectangle around all points, including control points.
    pub fn bounds(&self) -> Rect {
        let mut out = Rect {
            left: f32::INFINITY,
            top: f32::INFINITY,
            right: f32::NEG_INFINITY,
            bottom: f32::NEG_INFINITY,
        };
        for p in &self.points {
            out.left = out.left.min(p.x);
            out.top = out.top.min(p.y);
            out.right = out.right.max(p.x);
            out.bottom = out.bottom.max(p.y);
        }
        if self.points.is_empty() {
            Rect::default()
        } else {
            out
        }
    }

    /// Turns every outline into points joined by lines, transformed by `m`.
    ///
    /// Curves stay within `tolerance` of their true shape, measured after the transform.
    pub(crate) fn flatten(&self, m: &Affine, tolerance: f32, out: &mut dyn Outline) {
        let mut points = self.points.iter().map(|p| m.apply(*p));
        let mut next = || points.next().unwrap_or_default();
        let mut open = false;
        let (mut start, mut from) = (Point::ZERO, Point::ZERO);
        for verb in &self.verbs {
            match verb {
                Verb::Move => {
                    if open {
                        out.end(false);
                    }
                    start = next();
                    from = start;
                    open = true;
                    out.start(start);
                }
                Verb::Line => {
                    from = next();
                    out.line(from, false);
                }
                Verb::Quad => {
                    let (c, p) = (next(), next());
                    let bend = (from - c * 2.0 + p).length();
                    let n = count(bend * 0.25, tolerance);
                    let (a, b) = (from - c * 2.0 + p, (c - from) * 2.0);
                    for i in 1..n {
                        let t = i as f32 / n as f32;
                        out.line((a * t + b) * t + from, true);
                    }
                    out.line(p, false);
                    from = p;
                }
                Verb::Cubic => {
                    let (c1, c2, p) = (next(), next(), next());
                    let bend = (from - c1 * 2.0 + c2)
                        .length()
                        .max((c1 - c2 * 2.0 + p).length());
                    let n = count(bend * 0.75, tolerance);
                    let c = (c1 - from) * 3.0;
                    let b = (c2 - c1) * 3.0 - c;
                    let a = p - from - c - b;
                    for i in 1..n {
                        let t = i as f32 / n as f32;
                        out.line(((a * t + b) * t + c) * t + from, true);
                    }
                    out.line(p, false);
                    from = p;
                }
                Verb::Close => {
                    out.end(true);
                    from = start;
                    open = false;
                }
            }
        }
        if open {
            out.end(false);
        }
    }
}

impl Verb {
    fn points(self) -> usize {
        match self {
            Self::Move | Self::Line => 1,
            Self::Quad => 2,
            Self::Cubic => 3,
            Self::Close => 0,
        }
    }
}

/// Number of lines for a curve that is `bend` away from being straight (Wang's formula).
fn count(bend: f32, tolerance: f32) -> i32 {
    (bend / tolerance).sqrt().ceil().clamp(1.0, MAX_LINES) as i32
}

/// Receives outlines as points.
pub(crate) trait Outline {
    /// A new outline starts at `p`.
    fn start(&mut self, p: Point);
    /// A line to `p`. `smooth` tells that the outline goes on in nearly the same direction there, within a curve.
    fn line(&mut self, p: Point, smooth: bool);
    /// The outline ends, and if `closed` it goes back to its start.
    fn end(&mut self, closed: bool);
}

/// The points between the ends of a quarter circle: pairs of cosine and sine, from 0 to 90 degrees without those.
pub(crate) fn quarter_circle(radius: f32, out: &mut Vec<Point>) {
    out.clear();
    // The points are r s^2 / 12 outside the circle, see below, and the lines between them come half as close to its
    // center. Each half of the quarter gets the same number of steps s, of which the first is the largest:
    // 2 tan(22.5 degrees) / n.
    let n = (0.828_43 * (radius / (12.0 * TOLERANCE)).sqrt())
        .ceil()
        .clamp(1.0, 256.0) as usize;
    // Slightly outside the circle, so that the lines between the points enclose the right area on average.
    let step = std::f32::consts::FRAC_PI_4 / n as f32;
    let out_by = 1.0 + step * step / 12.0;
    let half = |i: usize| {
        // Half-angle formulas, with t up to tan(22.5 degrees).
        let t = i as f32 / n as f32 * 0.414_213_57;
        let k = out_by / (1.0 + t * t);
        Point::new((1.0 - t * t) * k, 2.0 * t * k)
    };
    out.extend((1..=n).map(half));
    // The second half mirrors the first, so that round corners are symmetric.
    out.extend((1..n).rev().map(|i| {
        let p = half(i);
        Point::new(p.y, p.x)
    }));
}

/// Passes a transformed rounded rectangle on as an outline, clockwise, or counterclockwise if `reverse`.
pub(crate) fn outline_rrect(
    shape: &RRect,
    m: &Affine,
    reverse: bool,
    arc: &mut Vec<Point>,
    out: &mut dyn Outline,
) {
    let r = shape.rect;
    let [tl, tr, br, bl] = shape.radii;
    let scale = m.max_scale();
    // The corner's center, and the directions from there to where its arc starts and ends.
    let corners = [
        (tl, r.left + tl.x, r.top + tl.y, (-1.0, 0.0), (0.0, -1.0)),
        (tr, r.right - tr.x, r.top + tr.y, (0.0, -1.0), (1.0, 0.0)),
        (br, r.right - br.x, r.bottom - br.y, (1.0, 0.0), (0.0, 1.0)),
        (bl, r.left + bl.x, r.bottom - bl.y, (0.0, 1.0), (-1.0, 0.0)),
    ];
    let mut first = true;
    let mut last = f32::NAN;
    for i in 0..4 {
        let (radius, x, y, mut from, mut to) = corners[if reverse { 3 - i } else { i }];
        if reverse {
            (from, to) = (to, from);
        }
        let mut point = |cos: f32, sin: f32| {
            let p = m.apply(Point::new(
                x + radius.x * (from.0 * cos + to.0 * sin),
                y + radius.y * (from.1 * cos + to.1 * sin),
            ));
            if first {
                out.start(p);
                first = false;
            } else {
                out.line(p, true);
            }
        };
        point(1.0, 0.0);
        let size = radius.x.max(radius.y) * scale;
        if size > 0.0 {
            if size != last {
                quarter_circle(size, arc);
                last = size;
            }
            arc.iter().for_each(|p| point(p.x, p.y));
            point(0.0, 1.0);
        }
    }
    out.end(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Collect {
        outlines: Vec<Vec<Point>>,
        closed: Vec<bool>,
    }

    impl Outline for Collect {
        fn start(&mut self, p: Point) {
            self.outlines.push(vec![p]);
        }
        fn line(&mut self, p: Point, _: bool) {
            self.outlines.last_mut().unwrap().push(p);
        }
        fn end(&mut self, closed: bool) {
            self.closed.push(closed);
        }
    }

    fn flatten(path: &Path) -> Collect {
        let mut out = Collect::default();
        path.flatten(&Affine::IDENTITY, TOLERANCE, &mut out);
        out
    }

    /// Farthest distance of the lines from a circle, sampled at points and between them.
    fn off_circle(points: &[Point], center: Point, radius: f32) -> f32 {
        points
            .windows(2)
            .flat_map(|w| [w[0], (w[0] + w[1]) * 0.5])
            .map(|p| ((p - center).length() - radius).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn circles_are_round() {
        for radius in [0.5, 3.0, 40.0, 900.0] {
            let mut path = Path::new();
            path.circle(Point::new(10.0, 20.0), radius);
            let out = flatten(&path);
            assert_eq!(out.outlines.len(), 1);
            assert!(off_circle(&out.outlines[0], Point::new(10.0, 20.0), radius) < 0.02);

            let shape = RRect::circle(Point::new(10.0, 20.0), radius);
            for reverse in [false, true] {
                let mut out = Collect::default();
                outline_rrect(&shape, &Affine::IDENTITY, reverse, &mut vec![], &mut out);
                let off = off_circle(&out.outlines[0], Point::new(10.0, 20.0), radius);
                assert!(off < 0.012, "{radius}: {off}");
            }
        }
    }

    #[test]
    fn outlines_continue_after_closing() {
        let p = |x, y| Point::new(x, y);
        let mut path = Path::new();
        path.move_to(p(1.0, 1.0));
        path.line_to(p(5.0, 1.0));
        path.close();
        path.close();
        assert_eq!(path.current(), p(1.0, 1.0));
        path.line_to(p(1.0, 9.0));
        path.move_to(p(3.0, 3.0));
        let out = flatten(&path);
        assert_eq!(out.outlines[0], [p(1.0, 1.0), p(5.0, 1.0)]);
        assert_eq!(out.outlines[1], [p(1.0, 1.0), p(1.0, 9.0)]);
        assert_eq!(out.outlines[2], [p(3.0, 3.0)]);
        assert_eq!(out.closed, [true, false, false]);
        path.clear();
        assert!(path.is_empty() && path.bounds().is_empty());
    }

    #[test]
    fn arcs_by_their_end() {
        // A half circle, and one whose radius is too small for the distance.
        for radius in [5.0, 1.0] {
            let mut path = Path::new();
            path.move_to(Point::new(0.0, 0.0));
            path.arc_to(
                Point::new(radius, radius),
                0.0,
                false,
                true,
                Point::new(10.0, 0.0),
            );
            let out = flatten(&path);
            assert!(off_circle(&out.outlines[0], Point::new(5.0, 0.0), 5.0) < 0.02);
            assert_eq!(path.current(), Point::new(10.0, 0.0));
            // Clockwise from left to right goes over the top.
            assert!(out.outlines[0].iter().all(|p| p.y <= 0.001));
        }
    }

    #[test]
    fn arcs_by_angles() {
        let mut path = Path::new();
        path.arc(Point::new(0.0, 0.0), 10.0, 0.0, 90.0);
        let out = flatten(&path);
        assert_eq!(out.outlines[0][0], Point::new(10.0, 0.0));
        assert!((path.current() - Point::new(0.0, 10.0)).length() < 1e-5);
        assert!(off_circle(&out.outlines[0], Point::ZERO, 10.0) < 0.02);
    }
}
