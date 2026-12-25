//! Shapes made of lines and curves, and turning them into lines.

use crate::fingerprint::Fingerprint;
use crate::geom::{Affine, Point, RRect, Rect};
use crate::math;
use crate::wide::{Map, Pos};

/// How far a line may be from the curve it stands for, in pixels of the picture.
pub(crate) const TOLERANCE: f64 = 0.01;

/// The most lines that a single curve becomes without looking at whether they matter.
const MANY_LINES: i32 = 1024;

/// The most lines a single curve becomes. That is enough for ten billion pixels.
pub(crate) const MAX_LINES: f64 = (1 << 20) as f64;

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
        if !shape.fits() {
            return self.overlapping(shape);
        }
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

    /// Adds a rounded rectangle without enough room for its corners.
    fn overlapping(&mut self, shape: &RRect) {
        let near = |p: Pos| Point::new(p.x as f32, p.y as f32);
        let mut is_first = true;
        for (i, (corner, part)) in corners(shape).iter().zip(rests(shape)).enumerate() {
            let Some((from, to)) = part else { continue };
            let p = near(corner.at_angle(from));
            if std::mem::take(&mut is_first) {
                self.move_to(p);
            } else {
                self.line_to(p);
            }
            let start = i as f64 * 90.0 - 180.0 + from;
            self.ellipse(near(corner.center), shape.radii[i], 0.0, start, to - from);
        }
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

    /// The upright rectangle that this fills, apart from its corners, which may take up to `corner` of its sides. A painter
    /// that can't show such corners paints the rectangle.
    pub fn as_rect(&self, corner: f32) -> Option<Rect> {
        let all = self.bounds();
        // Which corner a point is at, in the order of going around.
        let place = |p: &Point| {
            let side = |v: f32, from: f32, to: f32| {
                let (before, after) = (v - from, to - v);
                (before.min(after) <= corner).then_some(after < before)
            };
            match (
                side(p.x, all.left, all.right)?,
                side(p.y, all.top, all.bottom)?,
            ) {
                (false, false) => Some(0u8),
                (true, false) => Some(1),
                (true, true) => Some(2),
                (false, true) => Some(3),
            }
        };
        let [Verb::Move, verbs @ ..] = &self.verbs[..] else {
            return None;
        };
        let verbs = verbs.strip_suffix(&[Verb::Close]).unwrap_or(verbs);
        let start = place(self.points.first()?)?;
        let (mut at, mut rest) = (start, &self.points[1..]);
        let mut turns = [0; 4];
        for verb in verbs {
            let count = match verb {
                Verb::Line => 1,
                Verb::Quad => 2,
                Verb::Cubic => 3,
                Verb::Move | Verb::Close => return None,
            };
            let (points, more) = rest.split_at_checked(count)?;
            rest = more;
            for point in points {
                let next = place(point)?;
                // From corner to corner it is straight.
                if next != at && count > 1 {
                    return None;
                }
                turns[usize::from((next + 4 - at) % 4)] += 1;
                at = next;
            }
        }
        turns[usize::from((start + 4 - at) % 4)] += 1;
        matches!(turns, [_, 4, 0, 0] | [_, 0, 0, 4]).then_some(all)
    }

    /// Turns every outline into points joined by lines.
    ///
    /// Curves stay within the tolerance of their true shape, measured after the transform `m`. The points themselves are
    /// not transformed.
    pub(crate) fn flatten(&self, m: &Map, out: &mut dyn Outline) {
        let mut points = self.points.iter().map(|p| Pos::from(*p));
        let mut next = || points.next().unwrap_or_default();
        let mut open = false;
        let (mut start, mut from) = (Pos::default(), Pos::default());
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
                    let (a, b) = (from - c * 2.0 + p, (c - from) * 2.0);
                    let at = |t: f64| (a * t + b) * t + from;
                    curve(from, p, m.turn(a).length() * 0.25, at, out);
                    from = p;
                }
                Verb::Cubic => {
                    let (c1, c2, p) = (next(), next(), next());
                    let bend = m
                        .turn(from - c1 * 2.0 + c2)
                        .length()
                        .max(m.turn(c1 - c2 * 2.0 + p).length());
                    let c = (c1 - from) * 3.0;
                    let b = (c2 - c1) * 3.0 - c;
                    let a = p - from - c - b;
                    let at = |t: f64| ((a * t + b) * t + c) * t + from;
                    curve(from, p, bend * 0.75, at, out);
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

/// Passes on the lines of a curve from `from` to `to`. It is at most `bend` pixels away from being straight, and a part of
/// it a square of that part closer (Wang's formula).
#[inline]
fn curve(from: Pos, to: Pos, bend: f64, at: impl Fn(f64) -> Pos, out: &mut dyn Outline) {
    let n = (bend / TOLERANCE)
        .sqrt()
        .ceil()
        .clamp(1.0, out.most_lines());
    // Not true for what isn't a number.
    if n > f64::from(MANY_LINES) && bend.is_finite() {
        let steps = Steps {
            at: &|i| at(f64::from(i) / n),
            off: &|steps| {
                let part = f64::from(steps) / n;
                bend * part * part
            },
        };
        // Something that wide or long has no visible ends.
        steps.lines((0, from), (n as i32, to), out);
        return out.line(to, false);
    }
    let width = out.half_width();
    if width == 0.0 || n == 1.0 {
        (1..n as i32).for_each(|i| out.line(at(f64::from(i) / n), true));
        return out.line(to, false);
    }
    // The first and last line are not quite in the direction in which the curve starts and ends. If that can be seen at the
    // sides of a wide line, very short ones are added.
    let end = 1.0 / (1024.0 * n);
    let turns = |short: Pos, long: Pos| {
        let square = |p: Pos| p.x * p.x + p.y * p.y;
        let by = short.cross(long) * width;
        by * by > 0.03 * 0.03 * square(short) * square(long)
    };
    let mut last = from;
    for i in 1..n as i32 {
        let p = at(f64::from(i) / n);
        if i == 1 {
            let short = at(end);
            if turns(short - from, p - from) {
                out.line(short, true);
            }
        }
        out.line(p, true);
        last = p;
    }
    let short = at(1.0 - end);
    if turns(short - to, last - to) {
        out.line(short, true);
    }
    out.line(to, false);
}

/// A curve that would become very many lines.
///
/// Most of them are far from what can be seen, where one line does as well as many: only how high it goes matters there.
struct Steps<'a> {
    /// The ends of the lines.
    at: &'a dyn Fn(i32) -> Pos,
    /// How far the curve is from a straight line during some steps, in pixels.
    off: &'a dyn Fn(i32) -> f64,
}

impl Steps<'_> {
    /// Passes on the points strictly between two others, as far as they matter.
    fn lines(&self, a: (i32, Pos), b: (i32, Pos), out: &mut dyn Outline) {
        let steps = b.0 - a.0;
        if steps > 1 && !out.is_hidden(a.1, b.1, (self.off)(steps)) {
            let middle = a.0 + steps / 2;
            let middle = (middle, (self.at)(middle));
            self.lines(a, middle, out);
            out.line(middle.1, true);
            self.lines(middle, b, out);
        }
    }
}

/// Receives outlines as points, in the coordinates of whatever is drawn.
pub(crate) trait Outline {
    /// A new outline starts at `p`.
    fn start(&mut self, p: Pos);
    /// A line to `p`. `smooth` tells that the outline goes on in nearly the same direction there, within a curve.
    fn line(&mut self, p: Pos, smooth: bool);
    /// The outline ends, and if `closed` it goes back to its start.
    fn end(&mut self, closed: bool);
    /// Whether anything that is at most `off` pixels away from the line between two points can be replaced by that line,
    /// because it is all above, below, to the left or to the right of what can be seen.
    fn is_hidden(&self, a: Pos, b: Pos, off: f64) -> bool;
    /// The most lines that a curve may have. Not all of them have to be passed on.
    fn most_lines(&self) -> f64 {
        MAX_LINES
    }
    /// If this is the middle of a line, half of the line's width in pixels. Then the directions in which curves start and
    /// end matter.
    fn half_width(&self) -> f64 {
        0.0
    }
}

/// Points on the round corner of a radius of 1 pixel.
#[derive(Clone, Copy)]
struct Quarter {
    /// Number of steps in each half of the quarter.
    half: f64,
    /// Slightly outside the circle, so that the lines between the points enclose the right area on average.
    out_by: f64,
}

impl Quarter {
    /// The points are r s^2 / 12 outside the circle, and the lines between them come half as close to its center. Each
    /// half of the quarter gets the same number of steps s, of which the first is the largest:
    /// 2 tan(22.5 degrees) / n.
    fn new(radius: f64) -> Self {
        let n = (0.828_43 * (radius / (12.0 * TOLERANCE)).sqrt())
            .ceil()
            .clamp(1.0, MAX_LINES);
        let step = std::f64::consts::FRAC_PI_4 / n;
        Self {
            half: n,
            out_by: 1.0 + step * step / 12.0,
        }
    }

    /// Cosine and sine of point `i` of `2 * half`, from 0 to 90 degrees.
    #[inline]
    fn at(&self, i: i32) -> Pos {
        // Half-angle formulas, with t up to tan(22.5 degrees).
        let point = |i: f64| {
            let t = i / self.half * 0.414_213_562_373_095_1;
            let k = self.out_by / (1.0 + t * t);
            Pos::new((1.0 - t * t) * k, 2.0 * t * k)
        };
        // The second half mirrors the first, so that round corners are symmetric.
        let i = f64::from(i);
        if i <= self.half {
            point(i)
        } else {
            let p = point(2.0 * self.half - i);
            Pos::new(p.y, p.x)
        }
    }

    /// How far the circle is from a straight line during some steps, as a part of the radius.
    fn off(&self, steps: i32) -> f64 {
        let step = 0.828_43 / self.half;
        let angle = step * f64::from(steps);
        angle * angle / 8.0 + step * step / 12.0
    }
}

/// Memory for the points of round corners.
#[derive(Default)]
pub(crate) struct Arc {
    points: Vec<Pos>,
}

/// A corner of a rounded rectangle.
#[derive(Clone, Copy)]
struct Corner {
    /// Of the ellipse that the arc is a part of.
    center: Pos,
    /// From there to where the arc starts and ends, clockwise.
    from: Pos,
    to: Pos,
}

impl Corner {
    /// The point for a cosine and sine.
    #[inline]
    fn at(&self, p: Pos) -> Pos {
        Pos::new(
            self.center.x + self.from.x * p.x + self.to.x * p.y,
            self.center.y + self.from.y * p.x + self.to.y * p.y,
        )
    }

    /// The point at an angle between 0 and 90 degrees.
    fn at_angle(&self, degrees: f64) -> Pos {
        let (sin, cos) = math::sin_cos(degrees);
        self.at(Pos::new(cos, sin))
    }

    /// Whether a point is beyond the arc.
    fn cuts(&self, p: Pos) -> bool {
        let d = p - self.center;
        // How far it is in both directions, as parts of the radii. One of the two is 0 in each direction.
        let part = |r: Pos| (d.x * r.x + d.y * r.y) / (r.x * r.x + r.y * r.y);
        let (a, b) = (part(self.from), part(self.to));
        a > 0.0 && b > 0.0 && a * a + b * b > 1.0 + 1e-9
    }
}

/// The corners of a rounded rectangle, clockwise from the upper left one.
fn corners(shape: &RRect) -> [Corner; 4] {
    let r = shape.rect;
    let [left, top, right, bottom] = [r.left, r.top, r.right, r.bottom].map(f64::from);
    let [tl, tr, br, bl] = shape.radii.map(Pos::from);
    let corner = |x, y, from: (f64, f64), to: (f64, f64)| Corner {
        center: Pos::new(x, y),
        from: Pos::new(from.0, from.1),
        to: Pos::new(to.0, to.1),
    };
    [
        corner(left + tl.x, top + tl.y, (-tl.x, 0.0), (0.0, -tl.y)),
        corner(right - tr.x, top + tr.y, (0.0, -tr.y), (tr.x, 0.0)),
        corner(right - br.x, bottom - br.y, (br.x, 0.0), (0.0, br.y)),
        corner(left + bl.x, bottom - bl.y, (0.0, bl.y), (-bl.x, 0.0)),
    ]
}

/// The first and last angle of what the other corners and sides leave of each corner.
///
/// What is inside all of them is convex, and its outline has their arcs in the same order as the rectangle. So whatever
/// is left of a corner is in one piece, and between them there are only straight lines.
fn rests(shape: &RRect) -> [Option<(f64, f64)>; 4] {
    let corners = corners(shape);
    let r = shape.rect;
    let [left, top, right, bottom] = [r.left, r.top, r.right, r.bottom].map(f64::from);
    // Rounding must not put the ends of an arc outside.
    let by = (right - left).max(bottom - top) * 1e-9;
    std::array::from_fn(|i| {
        let is_inside = |angle: f64| {
            let p = corners[i].at_angle(angle);
            let others = (0..4).filter(|&k| k != i);
            p.x >= left - by
                && p.x <= right + by
                && p.y >= top - by
                && p.y <= bottom + by
                && !others.into_iter().any(|k| corners[k].cuts(p))
        };
        const PARTS: i32 = 180;
        let angle = |i: i32| f64::from(i) * (90.0 / f64::from(PARTS));
        let first = (0..=PARTS).find(|&i| is_inside(angle(i)))?;
        let last = (first..=PARTS).rev().find(|&i| is_inside(angle(i)))?;
        // The exact place is between that and the one next to it.
        let end = |mut inside: f64, mut outside: f64| {
            for _ in 0..50 {
                let middle = (inside + outside) * 0.5;
                if is_inside(middle) {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            inside
        };
        let from = if first == 0 {
            0.0
        } else {
            end(angle(first), angle(first - 1))
        };
        let to = if last == PARTS {
            90.0
        } else {
            end(angle(last), angle(last + 1))
        };
        Some((from, to))
    })
}

/// Passes a rounded rectangle on as an outline, clockwise, or counterclockwise if `reverse`. It will be scaled by `scale`.
pub(crate) fn outline_rrect(
    shape: &RRect,
    scale: f64,
    reverse: bool,
    arc: &mut Arc,
    out: &mut dyn Outline,
) {
    if !shape.fits() {
        return outline_overlapping(shape, scale, reverse, out);
    }
    let mut corners = corners(shape);
    if reverse {
        corners.reverse();
    }
    let mut first = true;
    let mut last = f64::NAN;
    for mut c in corners {
        if reverse {
            std::mem::swap(&mut c.from, &mut c.to);
        }
        let from = c.center + c.from;
        if std::mem::take(&mut first) {
            out.start(from);
        } else {
            out.line(from, true);
        }
        let size = (c.from + c.to).size() * scale;
        if size > 0.0 {
            let to = c.center + c.to;
            let quarter = Quarter::new(size);
            let n = 2 * quarter.half as i32;
            if n > MANY_LINES {
                let steps = Steps {
                    at: &|i| c.at(quarter.at(i)),
                    off: &|steps| size * quarter.off(steps),
                };
                steps.lines((0, from), (n, to), out);
            } else {
                if size != last {
                    arc.points.clear();
                    arc.points.extend((1..n).map(|i| quarter.at(i)));
                    last = size;
                }
                arc.points.iter().for_each(|p| out.line(c.at(*p), true));
            }
            out.line(to, true);
        }
    }
    out.end(true);
}

/// Like [`outline_rrect`], for shapes without enough room for their corners.
#[cold]
fn outline_overlapping(shape: &RRect, scale: f64, reverse: bool, out: &mut dyn Outline) {
    let corners = corners(shape);
    let rests = rests(shape);
    let mut first = true;
    for i in 0..4 {
        let i = if reverse { 3 - i } else { i };
        let Some((mut from, mut to)) = rests[i] else {
            continue;
        };
        let c = corners[i];
        if reverse {
            (from, to) = (to, from);
        }
        let p = c.at_angle(from);
        if std::mem::take(&mut first) {
            out.start(p);
        } else {
            out.line(p, true);
        }
        let size = (c.from + c.to).size() * scale;
        if size > 0.0 && from != to {
            // As in `Quarter`.
            let angle = (to - from) * (std::f64::consts::PI / 180.0);
            let n = (angle.abs() * (size / (12.0 * TOLERANCE)).sqrt())
                .ceil()
                .clamp(1.0, 65536.0);
            let step = angle / n;
            let out_by = 1.0 + step * step / 12.0;
            for i in 1..n as i32 {
                let (sin, cos) = math::sin_cos(from + (to - from) * f64::from(i) / n);
                out.line(c.at(Pos::new(cos, sin) * out_by), true);
            }
            out.line(c.at_angle(to), true);
        }
    }
    if !first {
        out.end(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Collect {
        outlines: Vec<Vec<Pos>>,
        closed: Vec<bool>,
        /// Hides everything to the left of this.
        from: Option<f64>,
    }

    impl Outline for Collect {
        fn start(&mut self, p: Pos) {
            self.outlines.push(vec![p]);
        }
        fn line(&mut self, p: Pos, _: bool) {
            self.outlines.last_mut().unwrap().push(p);
        }
        fn end(&mut self, closed: bool) {
            self.closed.push(closed);
        }
        fn is_hidden(&self, a: Pos, b: Pos, off: f64) -> bool {
            self.from.is_some_and(|x| a.x.max(b.x) + off < x)
        }
    }

    fn flatten(path: &Path) -> Collect {
        let mut out = Collect::default();
        path.flatten(&Map::new(&Affine::IDENTITY), &mut out);
        out
    }

    /// Farthest distance of the lines from a circle, sampled at points and between them.
    fn off_circle(points: &[Pos], center: Pos, radius: f64) -> f64 {
        points
            .windows(2)
            .flat_map(|w| [w[0], (w[0] + w[1]) * 0.5])
            .map(|p| ((p - center).length() - radius).abs())
            .fold(0.0, f64::max)
    }

    #[test]
    fn circles_are_round() {
        let center = Pos::new(10.0, 20.0);
        for radius in [0.5, 3.0, 40.0, 900.0, 65536.0, 4194304.0] {
            let mut path = Path::new();
            path.circle(Point::new(10.0, 20.0), radius);
            let out = flatten(&path);
            assert_eq!(out.outlines.len(), 1);
            // The path has points with fewer digits, and cubic curves are no circles.
            let curve = f64::from(radius) * 4.4e-6;
            assert!(off_circle(&out.outlines[0], center, radius.into()) < 0.02 + curve);

            let shape = RRect::circle(Point::ZERO, radius);
            for reverse in [false, true] {
                let mut out = Collect::default();
                outline_rrect(&shape, 1.0, reverse, &mut Arc::default(), &mut out);
                let off = off_circle(&out.outlines[0], Pos::default(), radius.into());
                assert!(off < 0.012, "{radius}: {off}");
            }
        }
    }

    /// Only parts of huge curves can be seen. What can must be the same as if everything was passed on, with few lines for
    /// the rest.
    #[test]
    fn hidden_parts_need_few_lines() {
        let p = |x: f32, y: f32| Point::new(x, y);
        let mut wave = Path::new();
        wave.move_to(p(-1e5, 0.0));
        wave.cubic_to(p(-1e6, 3e6), p(3e6, -3e6), p(2e6, 1e5));
        wave.quad_to(p(-3e6, 1e6), p(1e4, 5e6));
        let mut circle = Path::new();
        circle.circle(p(0.0, 0.0), 2e6);
        let shape = RRect::circle(p(0.0, 0.0), 2e6);
        let draw_shape = |out: &mut Collect| {
            outline_rrect(&shape, 1.0, false, &mut Arc::default(), out);
        };
        let draw = |path: &Path, out: &mut Collect| path.flatten(&Map::new(&Affine::IDENTITY), out);
        let shapes: [&dyn Fn(&mut Collect); 3] = [
            &|out| draw(&wave, out),
            &|out| draw(&circle, out),
            &draw_shape,
        ];
        for (i, shape) in shapes.into_iter().enumerate() {
            let mut all = Collect::default();
            shape(&mut all);
            for from in [-1e6, 1.0, 1.99e6] {
                let mut some = Collect {
                    from: Some(from),
                    ..Collect::default()
                };
                shape(&mut some);
                let visible = |c: &Collect| -> Vec<Pos> {
                    c.outlines
                        .concat()
                        .into_iter()
                        .filter(|p| p.x >= from)
                        .collect()
                };
                let (a, b) = (visible(&all), visible(&some));
                assert!(a.len() > 100, "{i} {from}: {}", a.len());
                // Points next to hidden parts may be left out.
                assert!(
                    b.len() + 8 >= a.len(),
                    "{i} {from}: {} {}",
                    a.len(),
                    b.len()
                );
                let mut rest = a.iter();
                assert!(b.iter().all(|p| rest.any(|q| p == q)), "{i} {from}");
                let hidden = some.outlines.concat().len() - b.len();
                assert!(hidden < 500, "{i} {from}: {hidden}");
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
        let p = Pos::new;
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
            assert!(off_circle(&out.outlines[0], Pos::new(5.0, 0.0), 5.0) < 0.02);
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
        assert_eq!(out.outlines[0][0], Pos::new(10.0, 0.0));
        assert!((path.current() - Point::new(0.0, 10.0)).length() < 1e-5);
        assert!(off_circle(&out.outlines[0], Pos::default(), 10.0) < 0.02);
    }

    #[test]
    fn rectangles_are_known() {
        let p = Point::new;
        let all = Rect {
            left: 10.0,
            top: 20.0,
            right: 30.0,
            bottom: 90.0,
        };
        let mut plain = Path::new();
        plain.rect(all);
        assert_eq!(plain.as_rect(0.0), Some(all));
        let mut round = Path::new();
        round.rrect(&RRect::new(all, [4.0; 4]));
        assert_eq!(round.as_rect(4.0), Some(all));
        assert_eq!(round.as_rect(3.0), None);
        // A bar of a chart, round at its end only, in both directions and without an end of the outline.
        for turn in [false, true] {
            let x = |x: f32| if turn { 40.0 - x } else { x };
            let mut bar = Path::new();
            bar.move_to(p(x(10.0), 90.0));
            bar.line_to(p(x(10.0), 24.0));
            bar.quad_to(p(x(10.0), 20.0), p(x(14.0), 20.0));
            bar.line_to(p(x(26.0), 20.0));
            bar.quad_to(p(x(30.0), 20.0), p(x(30.0), 24.0));
            bar.line_to(p(x(30.0), 90.0));
            assert_eq!(bar.as_rect(4.0), Some(all));
            bar.close();
            assert_eq!(bar.as_rect(4.0), Some(all));
            // Two of them are more than one rectangle.
            let two = bar.clone();
            bar.verbs.extend(two.verbs);
            bar.points.extend(two.points);
            assert_eq!(bar.as_rect(4.0), None);
        }
        let shape = |points: &[(f32, f32)]| {
            let mut path = Path::new();
            path.move_to(p(points[0].0, points[0].1));
            points[1..]
                .iter()
                .for_each(|&(x, y)| path.line_to(p(x, y)));
            path.close();
            path
        };
        let not = [
            shape(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0)]),
            shape(&[(0.0, 0.0), (50.0, 50.0), (50.0, 0.0), (0.0, 50.0)]),
            shape(&[(0.0, 0.0), (25.0, 0.0), (50.0, 50.0), (0.0, 50.0)]),
            shape(&[(0.0, 0.0), (50.0, 0.0)]),
            shape(&[(0.0, 0.0), (f32::NAN, 0.0), (50.0, 50.0), (0.0, 50.0)]),
            Path::new(),
        ];
        for path in not {
            assert_eq!(path.as_rect(4.0), None, "{path:?}");
        }
        // Its points are at the corners, but it is a leaf.
        let mut leaf = Path::new();
        leaf.move_to(p(0.0, 0.0));
        leaf.quad_to(p(50.0, 0.0), p(50.0, 50.0));
        leaf.quad_to(p(0.0, 50.0), p(0.0, 0.0));
        assert_eq!(leaf.as_rect(4.0), None);
        let mut circle = Path::new();
        circle.circle(p(50.0, 50.0), 20.0);
        assert_eq!(circle.as_rect(4.0), None);
    }
}
