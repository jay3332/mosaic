//! Outlines of lines with a thickness.
//!
//! Each side of a line becomes an outline that goes around it clockwise. Where the line crosses itself the outline goes
//! around twice, which the non-zero rule treats as inside, so the parts of a line need not be separated.

use crate::geom::{Affine, IRect, Point, Rect};
use crate::math;
use crate::paint::{Cap, Join, Stroke};
use crate::path::{Outline, TOLERANCE};

/// More dashes than this can't be told apart; the line is drawn without gaps.
pub(crate) const MAX_DASHES: f32 = 100_000.0;

#[derive(Clone, Copy, Debug)]
struct Vertex {
    at: Point,
    /// Within a curve, where the direction changes only a little.
    smooth: bool,
}

/// Memory for lines, kept from one to the next.
#[derive(Default)]
pub(crate) struct StrokeBuf {
    line: Vec<Vertex>,
    dash: Vec<Vertex>,
    first: Vec<Vertex>,
}

/// Receives lines and passes on their outlines.
pub(crate) struct Stroker<'a> {
    stroke: &'a Stroke<'a>,
    half: f32,
    /// Largest step of a round corner, in degrees.
    step: f64,
    m: Affine,
    /// Pixels that will be looked at.
    area: Rect,
    buf: &'a mut StrokeBuf,
    out: &'a mut dyn Outline,
}

/// The distance on each side of a path that its line may reach.
pub(crate) fn reach(stroke: &Stroke) -> f32 {
    let longest = match stroke.join {
        Join::Miter => stroke.miter_limit.max(1.5),
        _ => 1.5,
    };
    stroke.width * 0.5 * longest
}

impl<'a> Stroker<'a> {
    /// Lines are given in coordinates without `m`, which transforms their outlines. Those that can't touch `area` are
    /// left out.
    pub fn new(
        stroke: &'a Stroke<'a>,
        m: &Affine,
        area: &IRect,
        buf: &'a mut StrokeBuf,
        out: &'a mut dyn Outline,
    ) -> Self {
        let half = stroke.width * 0.5;
        let radius = f64::from(half * m.max_scale()).max(0.01);
        // As in `quarter_circle`: with steps of an angle s, points are r s^2 / 12 outside the circle.
        let step = (12.0 * f64::from(TOLERANCE) / radius).sqrt() * (180.0 / std::f64::consts::PI);
        Self {
            stroke,
            half,
            step: step.clamp(0.1, 60.0),
            m: *m,
            area: (*area).into(),
            buf,
            out,
        }
    }

    fn dashes(&mut self, closed: bool) {
        let line = std::mem::take(&mut self.buf.line);
        let pattern = self.stroke.dash;
        let total: f32 = pattern.iter().map(|d| d.max(0.0)).sum();
        let ends = line.iter().skip(1).chain(line.first().filter(|_| closed));
        let segments = line.iter().zip(ends);
        let length: f32 = segments.clone().map(|(a, b)| (b.at - a.at).length()).sum();
        // Also false for sums that are not numbers.
        let sensible = total > 0.0 && total.is_finite() && length / total < MAX_DASHES;
        if !sensible || line.len() < 2 {
            self.outline(&line, None, closed);
            self.buf.line = line;
            return;
        }
        // An odd number of lengths is used twice, once for dashes and once for gaps.
        let count = pattern.len() * (1 + pattern.len() % 2);
        let nth = |i: usize| pattern[i % pattern.len()].max(0.0);
        let period = total * (count / pattern.len()) as f32;
        let offset = self.stroke.dash_offset;
        let offset = if offset.is_finite() { offset } else { 0.0 };
        let mut left = offset - (offset / period).floor() * period;
        if !(left > 0.0 && left < period) {
            left = 0.0;
        }
        let mut i = 0;
        for _ in 0..count {
            if left > 0.0 && left >= nth(i) {
                left -= nth(i);
                i = (i + 1) % count;
            }
        }
        // What is left of the current dash or gap.
        let mut left = (nth(i) - left).max(0.0);
        let mut on = i % 2 == 0;
        // The dash at the start of a closed line continues the one at its end.
        let mut is_first = on && closed;
        let mut dash = std::mem::take(&mut self.buf.dash);
        let mut first = std::mem::take(&mut self.buf.first);
        dash.clear();
        first.clear();
        if on {
            dash.push(line[0]);
        }
        let mut direction = Point::new(1.0, 0.0);
        for (from, to) in segments {
            let step = to.at - from.at;
            let length = step.length();
            if length == 0.0 {
                continue;
            }
            direction = step * (1.0 / length);
            let mut done = 0.0;
            while length - done > left {
                done += left;
                let at = Vertex {
                    at: from.at + direction * done,
                    smooth: false,
                };
                if on {
                    dash.push(at);
                    if is_first {
                        std::mem::swap(&mut dash, &mut first);
                        is_first = false;
                    } else {
                        self.outline(&dash, Some(direction), false);
                    }
                    dash.clear();
                } else {
                    dash.push(at);
                }
                on = !on;
                i = (i + 1) % count;
                left = nth(i);
            }
            left -= length - done;
            if on {
                dash.push(*to);
            }
        }
        if on && is_first {
            // One dash is as long as the whole line.
            self.outline(&line, None, closed);
        } else if on && !first.is_empty() {
            // The first point of `first` is the last one of `dash`.
            dash.extend_from_slice(&first[1..]);
            self.outline(&dash, Some(direction), false);
        } else {
            if on {
                self.outline(&dash, Some(direction), false);
            }
            if !first.is_empty() {
                self.outline(&first, None, false);
            }
        }
        self.buf.line = line;
        self.buf.dash = dash;
        self.buf.first = first;
    }

    fn emit(&mut self, start: &mut bool, p: Point) {
        let p = self.m.apply(p);
        if std::mem::take(start) {
            self.out.start(p);
        } else {
            self.out.line(p, true);
        }
    }

    /// Whether no part of a line is in the visible area.
    fn invisible(&self, line: &[Vertex]) -> bool {
        let reach = reach(self.stroke) * self.m.max_scale() + 1.0;
        let a = self.area.inset(-reach, -reach, -reach, -reach);
        let all = |f: &dyn Fn(Point) -> bool| line.iter().all(|v| f(self.m.apply(v.at)));
        all(&|p| p.x < a.left)
            || all(&|p| p.x > a.right)
            || all(&|p| p.y < a.top)
            || all(&|p| p.y > a.bottom)
    }

    /// Passes on the outline of one line. `direction` is that of a line without length.
    fn outline(&mut self, line: &[Vertex], direction: Option<Point>, closed: bool) {
        if self.invisible(line) {
            return;
        }
        // Points in the same place give no direction.
        let same = |a: &Vertex, b: &Vertex| a.at == b.at;
        let mut points: Vec<Vertex> = Vec::with_capacity(line.len());
        for v in line {
            match points.last_mut() {
                Some(last) if same(last, v) => last.smooth &= v.smooth,
                _ => points.push(*v),
            }
        }
        while closed && points.len() > 1 && same(&points[0], &points[points.len() - 1]) {
            points.pop();
        }
        let n = points.len();
        let mut start = true;
        if n < 2 {
            let Some(point) = points.first() else { return };
            let d = direction.unwrap_or(Point::new(1.0, 0.0));
            if self.stroke.cap != Cap::Butt {
                self.cap(&mut start, point.at, d);
                self.cap(&mut start, point.at, d * -1.0);
                self.out.end(true);
            }
            return;
        }
        let segment = |i: usize| {
            let step = points[(i + 1) % n].at - points[i % n].at;
            let length = step.length();
            (step * (1.0 / length), length)
        };
        let corner = |i: usize, back: bool| {
            let (before, after) = (segment((i + n - 1) % n), segment(i));
            let turned = |(d, l): (Point, f32)| (d * -1.0, l);
            if back {
                (points[i], turned(after), turned(before))
            } else {
                (points[i], before, after)
            }
        };
        if closed && n > 2 {
            for i in 0..n {
                let (p, a, b) = corner(i, false);
                self.join(&mut start, p, a, b, false);
            }
            self.out.end(true);
            start = true;
            for i in (0..n).rev() {
                let (p, a, b) = corner(i, true);
                self.join(&mut start, p, a, b, true);
            }
        } else {
            for i in 1..n - 1 {
                let (p, a, b) = corner(i, false);
                self.join(&mut start, p, a, b, false);
            }
            self.cap(&mut start, points[n - 1].at, segment(n - 2).0);
            for i in (1..n - 1).rev() {
                let (p, a, b) = corner(i, true);
                self.join(&mut start, p, a, b, true);
            }
            self.cap(&mut start, points[0].at, segment(0).0 * -1.0);
        }
        self.out.end(true);
    }

    /// The side to the left of a direction.
    fn normal(&self, d: Point) -> Point {
        Point::new(d.y, -d.x) * self.half
    }

    /// From the left side of a line's end around to the right side.
    fn cap(&mut self, start: &mut bool, p: Point, d: Point) {
        let side = self.normal(d);
        self.emit(start, p + side);
        match self.stroke.cap {
            Cap::Butt => {}
            Cap::Square => {
                self.emit(start, p + side + d * self.half);
                self.emit(start, p - side + d * self.half);
            }
            Cap::Round => self.round(start, p, side, 180.0),
        }
        self.emit(start, p - side);
    }

    /// The points strictly between the ends of an arc around `p`, clockwise from `p + from`.
    fn round(&mut self, start: &mut bool, p: Point, from: Point, degrees: f64) {
        let n = (degrees / self.step).ceil();
        if n > 1.0 {
            let (sin, cos) = math::sin_cos(degrees / n);
            let (mut x, mut y) = (f64::from(from.x), f64::from(from.y));
            // Slightly outside the circle, so that the lines between the points enclose the right area on average.
            let angle = degrees / n * (std::f64::consts::PI / 180.0);
            let out = 1.0 + angle * angle / 12.0;
            for _ in 1..n as i32 {
                (x, y) = (x * cos - y * sin, x * sin + y * cos);
                let to = Point::new((x * out) as f32, (y * out) as f32);
                self.emit(start, p + to);
            }
        }
    }

    /// The left side of a corner between two directions, given with the lengths of their lines. `back` is set on the way
    /// back along the other side.
    fn join(&mut self, start: &mut bool, v: Vertex, a: (Point, f32), b: (Point, f32), back: bool) {
        let (p, (da, la), (db, lb)) = (v.at, a, b);
        let (na, nb) = (self.normal(da), self.normal(db));
        let cos = da.x * db.x + da.y * db.y;
        let sin = da.x * db.y - da.y * db.x;
        self.emit(start, p + na);
        // For a line that turns back on itself, only one of the sides is the outer one.
        if sin < 0.0 || sin == 0.0 && (cos > 0.0 || back) {
            // The inner side. Its parts overlap; if the lines are too short for that, going through the corner itself
            // keeps the outline from turning inside out.
            if cos <= 0.0 || la.min(lb) <= -sin * self.half {
                self.emit(start, p);
            }
        } else {
            // Curves are round. Usually their points are close enough together that nothing needs to be added.
            let join = match v.smooth {
                true if cos > 0.0 && f64::from(sin) < self.step * 0.017 => Join::Bevel,
                true => Join::Round,
                false => self.stroke.join,
            };
            match join {
                Join::Bevel => {}
                Join::Round => self.round(start, p, na, math::atan2(sin.into(), cos.into())),
                Join::Miter => {
                    let limit = self.stroke.miter_limit;
                    if limit * limit * (1.0 + cos) >= 2.0 {
                        self.emit(start, p + (na + nb) * (1.0 / (1.0 + cos)));
                    }
                }
            }
        }
        self.emit(start, p + nb);
    }
}

impl Outline for Stroker<'_> {
    fn start(&mut self, p: Point) {
        self.buf.line.clear();
        self.line(p, false);
    }

    fn line(&mut self, p: Point, smooth: bool) {
        // Keeps lengths finite. `max` also replaces what is not a number.
        #[allow(clippy::manual_clamp)]
        let limit = |v: f32| v.max(-1.0e7).min(1.0e7);
        let at = Point::new(limit(p.x), limit(p.y));
        self.buf.line.push(Vertex { at, smooth });
    }

    fn end(&mut self, closed: bool) {
        // `!(a > b)` instead of `a <= b`, for widths that are not numbers.
        if !(self.half > 0.0 && self.half.is_finite()) {
            return;
        }
        if self.stroke.dash.is_empty() {
            let line = std::mem::take(&mut self.buf.line);
            self.outline(&line, None, closed);
            self.buf.line = line;
        } else {
            self.dashes(closed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::RRect;
    use crate::path::{FillRule, Path};
    use crate::raster::{Cover, Raster, Run, Sink};

    const CLIP: IRect = IRect::new(-100, -100, 400, 400);

    /// Total area covered, in pixels.
    #[derive(Default)]
    struct Area(f64);

    impl Sink for Area {
        fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
            for run in runs {
                let sum = match run.cover {
                    Cover::Even(v) => f64::from(v) * f64::from(run.x1 - run.x0),
                    Cover::Bytes(_) => run
                        .bytes(bytes)
                        .unwrap()
                        .iter()
                        .map(|&v| f64::from(v))
                        .sum(),
                };
                self.0 += sum / 255.0 * f64::from(y1 - y0);
            }
        }
    }

    fn area(path: &Path, stroke: &Stroke) -> f64 {
        let mut raster = Raster::default();
        raster.begin(CLIP);
        let mut buf = StrokeBuf::default();
        let mut stroker = Stroker::new(stroke, &Affine::IDENTITY, &CLIP, &mut buf, &mut raster);
        path.flatten(&Affine::IDENTITY, TOLERANCE, &mut stroker);
        let mut area = Area::default();
        raster.finish(FillRule::NonZero, &mut area);
        area.0
    }

    fn check(path: &Path, stroke: &Stroke, expected: f64) {
        let area = area(path, stroke);
        assert!(
            (area - expected).abs() < 0.03 + expected * 0.002,
            "{stroke:?}: {area} instead of {expected}"
        );
    }

    fn line(points: &[(f32, f32)], close: bool) -> Path {
        let mut path = Path::new();
        path.move_to(Point::new(points[0].0, points[0].1));
        for p in &points[1..] {
            path.line_to(Point::new(p.0, p.1));
        }
        if close {
            path.close();
        }
        path
    }

    const PI: f64 = std::f64::consts::PI;

    #[test]
    fn caps() {
        let path = line(&[(10.0, 10.0), (40.0, 50.0)], false);
        let stroke = |cap| Stroke {
            cap,
            ..Stroke::new(8.0)
        };
        check(&path, &stroke(Cap::Butt), 400.0);
        check(&path, &stroke(Cap::Square), 464.0);
        check(&path, &stroke(Cap::Round), 400.0 + 16.0 * PI);
        // A line without length still has round or square ends.
        let dot = line(&[(10.0, 10.0), (10.0, 10.0)], false);
        check(&dot, &stroke(Cap::Butt), 0.0);
        check(&dot, &stroke(Cap::Square), 64.0);
        check(&dot, &stroke(Cap::Round), 16.0 * PI);
    }

    #[test]
    fn joins() {
        let corner = [(10.0, 60.0), (60.0, 60.0), (60.0, 10.0)];
        for points in [corner, [corner[2], corner[1], corner[0]]] {
            let path = line(&points, false);
            let stroke = |join, miter_limit| Stroke {
                join,
                miter_limit,
                ..Stroke::new(10.0)
            };
            let sides = 1000.0 - 25.0;
            check(&path, &stroke(Join::Miter, 4.0), sides + 25.0);
            check(&path, &stroke(Join::Miter, 1.0), sides + 12.5);
            check(&path, &stroke(Join::Bevel, 4.0), sides + 12.5);
            check(&path, &stroke(Join::Round, 4.0), sides + 25.0 * PI / 4.0);
        }
    }

    #[test]
    fn closed_lines() {
        let path = line(&[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)], true);
        check(&path, &Stroke::new(6.0), 200.0 * 6.0);
        let mut circle = Path::new();
        circle.circle(Point::new(50.0, 50.0), 40.0);
        check(
            &circle,
            &Stroke::new(10.0),
            PI * (45.0 * 45.0 - 35.0 * 35.0),
        );
        // Wider than the circle's radius: a disc without a hole.
        check(&circle, &Stroke::new(90.0), PI * 85.0 * 85.0);
        let mut small = Path::new();
        small.circle(Point::new(50.0, 50.0), 3.0);
        check(&small, &Stroke::new(20.0), PI * 13.0 * 13.0);
    }

    #[test]
    fn turning_back() {
        let there_and_back = line(&[(10.0, 10.0), (50.0, 10.0), (30.0, 10.0)], false);
        let stroke = |join| Stroke {
            join,
            ..Stroke::new(8.0)
        };
        check(&there_and_back, &stroke(Join::Miter), 320.0);
        check(&there_and_back, &stroke(Join::Round), 320.0 + 8.0 * PI);
        // Very short pieces in a sharp corner.
        let short = line(
            &[(10.0, 10.0), (50.0, 10.0), (50.5, 10.5), (10.0, 11.0)],
            false,
        );
        let area = area(&short, &stroke(Join::Round));
        assert!((area - 320.0 - 40.0 - 8.0 * PI).abs() < 8.0, "{area}");
    }

    #[test]
    fn dashes() {
        let path = line(&[(0.0, 0.0), (100.0, 0.0)], false);
        let stroke = |dash, dash_offset| Stroke {
            dash,
            dash_offset,
            ..Stroke::new(4.0)
        };
        check(&path, &stroke(&[10.0, 10.0], 0.0), 200.0);
        check(&path, &stroke(&[10.0, 20.0], 0.0), 160.0);
        check(&path, &stroke(&[10.0, 20.0], 5.0), 140.0);
        check(&path, &stroke(&[10.0, 20.0], -5.0), 140.0);
        check(&path, &stroke(&[10.0], 0.0), 200.0);
        check(&path, &stroke(&[1000.0, 1.0], 0.0), 400.0);
        // Patterns without any length are ignored.
        for dash in [&[0.0_f32, 0.0][..], &[f32::NAN], &[f32::INFINITY], &[1e-9]] {
            check(&path, &stroke(dash, 0.0), 400.0);
        }
        let dots = Stroke {
            cap: Cap::Round,
            ..stroke(&[0.0, 25.0], 0.0)
        };
        check(&path, &dots, 4.0 * 4.0 * PI);
    }

    #[test]
    fn dashes_continue_around_corners_and_over_the_start() {
        let mut path = Path::new();
        path.rrect(&RRect::from(Rect::new(0.0, 0.0, 50.0, 50.0)));
        let stroke = |dash, dash_offset| Stroke {
            dash,
            dash_offset,
            ..Stroke::new(4.0)
        };
        // Dashes centered on all corners. The one at the start is not in two parts, or it would lack its corner.
        check(&path, &stroke(&[20.0, 30.0], 10.0), 4.0 * 20.0 * 4.0);
        // One dash for the whole outline.
        check(&path, &stroke(&[500.0, 1.0], 0.0), 200.0 * 4.0);
    }

    #[test]
    fn curves_have_even_width() {
        // The area of a line along a smooth curve is its length times its width.
        let mut path = Path::new();
        path.arc(Point::new(100.0, 100.0), 80.0, -20.0, 200.0);
        let length = 80.0 * PI * 200.0 / 180.0;
        for width in [0.5, 3.0, 40.0] {
            check(&path, &Stroke::new(width), length * f64::from(width));
        }
    }
}
