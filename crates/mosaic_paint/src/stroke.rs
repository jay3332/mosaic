//! Outlines of lines with a thickness.
//!
//! Each side of a line becomes an outline that goes around it clockwise. Where the line crosses itself the outline goes
//! around twice, which the non-zero rule treats as inside, so the parts of a line need not be separated.

use crate::geom::{Affine, IRect};
use crate::math;
use crate::paint::{Cap, Join, Stroke};
use crate::path::{MAX_LINES, Outline, TOLERANCE};
use crate::raster::is_beside;
use crate::wide::{Map, Pos};

/// A line whose dashes need more points than this is drawn without gaps. Only those that may be in sight count.
const MANY_POINTS: f64 = 1e6;

/// Pixels. Areas are assumed to be no wider for that.
const LARGEST_AREA: f64 = 1e5;

/// The most dashes whose places can still be computed. Lines that are longer are drawn without gaps.
const MAX_DASHES: f64 = 1e12;

/// Lines are cut if they go farther than this many pixels: their sides would be lost to rounding.
const FAR: f64 = 1e9;

#[derive(Clone, Copy, Debug)]
struct Vertex {
    at: Pos,
    /// Within a curve, where the direction changes only a little.
    smooth: bool,
    /// Whether the curve is known to turn less tightly here than the line is wide.
    gentle: bool,
    /// The direction of the curve, if this is the end of a line and that is known better than from its points.
    direction: Option<Pos>,
}

impl Vertex {
    fn new(at: Pos, smooth: bool) -> Self {
        Self {
            at,
            smooth,
            gentle: false,
            direction: None,
        }
    }
}

/// Memory for lines, kept from one to the next.
#[derive(Default)]
pub(crate) struct StrokeBuf {
    line: Vec<Vertex>,
    dash: Vec<Vertex>,
    first: Vec<Vertex>,
    points: Vec<Vertex>,
    /// Direction and length of each line between points.
    steps: Vec<(Pos, f64)>,
    changes: Vec<f64>,
}

/// Receives lines and passes on their outlines.
pub(crate) struct Stroker<'a> {
    stroke: &'a Stroke<'a>,
    half: f64,
    /// Largest step of a round corner, in degrees.
    step: f64,
    /// What will be applied to the outlines.
    m: Map,
    /// Pixels that will be looked at.
    area: IRect,
    /// How many pixels away from the path its line may reach.
    reach: f64,
    /// Coordinates that are farther from the origin than this are cut.
    far: f64,
    buf: &'a mut StrokeBuf,
    out: &'a mut dyn Outline,
}

/// Where dashes start and end along a line.
struct Pattern<'a> {
    /// The length after which everything repeats.
    period: f64,
    /// How much of the first period is before the line.
    offset: f64,
    /// Where dashes start and end by turns, from the start of a period.
    changes: &'a [f64],
}

/// The start or end of a dash.
#[derive(Clone, Copy)]
struct Change {
    period: f64,
    /// Even if a dash starts there.
    index: usize,
}

impl Change {
    fn ends_dash(self) -> bool {
        self.index % 2 == 1
    }
}

impl<'a> Pattern<'a> {
    fn new(stroke: &Stroke, changes: &'a mut Vec<f64>) -> Self {
        let mut period = 0.0;
        changes.clear();
        // An odd number of lengths is used twice, once for dashes and once for gaps.
        for _ in 0..1 + stroke.dash.len() % 2 {
            for &length in stroke.dash {
                changes.push(period);
                // `max` also replaces what is not a number.
                period += f64::from(length.max(0.0));
            }
        }
        let offset = f64::from(stroke.dash_offset);
        let offset = offset - (offset / period).floor() * period;
        Self {
            period,
            offset: if offset > 0.0 && offset < period {
                offset
            } else {
                0.0
            },
            changes,
        }
    }

    /// The distance of a change from the start of the line. Not added up along the line, so that nothing is lost on the
    /// way, and so that changes can be skipped.
    fn at(&self, c: Change) -> f64 {
        c.period * self.period + self.changes[c.index] - self.offset
    }

    fn after(&self, c: Change) -> Change {
        if c.index + 1 < self.changes.len() {
            Change {
                index: c.index + 1,
                ..c
            }
        } else {
            Change {
                period: c.period + 1.0,
                index: 0,
            }
        }
    }

    /// The first change after the start of the line. If a dash has just started there, that is its end, even if the dash
    /// has no length.
    fn first(&self) -> Change {
        let mut c = Change {
            period: 0.0,
            index: 0,
        };
        let mut before = -1.0;
        while self.at(c) < 0.0 || self.at(c) == 0.0 && !(c.ends_dash() && before == 0.0) {
            before = self.at(c);
            c = self.after(c);
        }
        c
    }

    /// The start of the last whole period before a distance, or `c` if that comes later.
    fn skip(&self, c: Change, to: f64) -> Change {
        let period = ((to + self.offset) / self.period).floor() - 1.0;
        if period > c.period {
            Change { period, index: 0 }
        } else {
            c
        }
    }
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
    /// Lines are given in coordinates without `m`, and so are the outlines, to which it is applied later. Those that can't
    /// touch `area` are left out.
    pub fn new(
        stroke: &'a Stroke<'a>,
        m: &Affine,
        area: &IRect,
        buf: &'a mut StrokeBuf,
        out: &'a mut dyn Outline,
    ) -> Self {
        let half = f64::from(stroke.width) * 0.5;
        let m = Map::new(m);
        let scale = m.scale();
        let radius = (half * scale).max(0.01);
        // As in `Quarter`: with steps of an angle s, points are r s^2 / 12 outside the circle.
        let step = (12.0 * TOLERANCE / radius).sqrt() * (180.0 / std::f64::consts::PI);
        Self {
            stroke,
            half,
            step: step.clamp(1e-3, 60.0),
            m,
            area: *area,
            reach: f64::from(reach(stroke)) * scale + 1.0,
            far: FAR / scale,
            buf,
            out,
        }
    }

    /// The part of a line that may be seen, as numbers from 0 to 1, or a little more. `reach` is how far from the line.
    fn visible(&self, from: Pos, to: Pos, reach: f64) -> Option<(f64, f64)> {
        let a = &self.area;
        let (from, to) = (self.m.apply(from), self.m.apply(to));
        let (mut start, mut end) = (0.0_f64, 1.0_f64);
        for (p, d, low, high) in [
            (from.x, to.x - from.x, a.left, a.right),
            (from.y, to.y - from.y, a.top, a.bottom),
        ] {
            let (low, high) = (f64::from(low) - reach, f64::from(high) + reach);
            if d == 0.0 {
                if p < low || p > high {
                    return None;
                }
            } else {
                let (a, b) = ((low - p) / d, (high - p) / d);
                (start, end) = (start.max(a.min(b)), end.min(a.max(b)));
            }
        }
        (start <= end).then_some((start, end))
    }

    fn dashes(&mut self, closed: bool) {
        let mut line = std::mem::take(&mut self.buf.line);
        // Dashes may be shorter than the lines of a curve, so that this can't be seen from them.
        for i in 1..line.len().saturating_sub(1) {
            if !line[i].smooth {
                continue;
            }
            let (a, b) = (line[i].at - line[i - 1].at, line[i + 1].at - line[i].at);
            let (la, lb) = (a.length(), b.length());
            line[i].gentle = (la + lb) * la * lb > 2.0 * a.cross(b).abs() * self.half;
        }
        let mut changes = std::mem::take(&mut self.buf.changes);
        let ends = line.iter().skip(1).chain(line.first().filter(|_| closed));
        let segments = line.iter().zip(ends);
        let length: f64 = segments.clone().map(|(a, b)| (b.at - a.at).length()).sum();
        let pattern = Pattern::new(self.stroke, &mut changes);
        // Those of extremely wide lines may all be in sight. This must not depend on the area.
        let reach = self.half * self.m.scale() * 1.5 + 1.0;
        let in_sight = |(a, b): (&Vertex, &Vertex)| {
            let step = b.at - a.at;
            let part = (LARGEST_AREA + 2.0 * reach) / self.m.turn(step).length();
            step.length() * part.min(1.0)
        };
        let points = match self.stroke.cap {
            Cap::Round => 4.0 + 360.0 / self.step,
            _ => 4.0,
        };
        let is_little = |length: f64| length / pattern.period * points < MANY_POINTS;
        // Also false for lengths that are not numbers.
        let sensible = pattern.period.is_finite()
            && length / pattern.period < MAX_DASHES
            && (is_little(length) || is_little(segments.clone().map(in_sight).sum()));
        if !sensible || line.len() < 2 {
            self.outline(&line, None, closed);
            self.buf.line = line;
            self.buf.changes = changes;
            return;
        }
        let mut next = pattern.first();
        let mut on = next.ends_dash();
        // The dash at the start of a closed line continues the one at its end.
        let mut is_first = on && closed;
        let mut dash = std::mem::take(&mut self.buf.dash);
        let mut first = std::mem::take(&mut self.buf.first);
        dash.clear();
        first.clear();
        if on {
            dash.push(line[0]);
        }
        let radius = self.half * self.m.scale();
        let mut direction = Pos::new(1.0, 0.0);
        let mut end = 0.0;
        for (i, (from, to)) in segments.enumerate() {
            let step = to.at - from.at;
            let length = step.length();
            if length == 0.0 {
                continue;
            }
            direction = step * (1.0 / length);
            let start = end;
            end += length;
            // Where dashes may be seen. A little more, for rounding.
            let (seen_from, seen_to) = self
                .visible(from.at, to.at, reach)
                .map(|(a, b)| (start + a * length, start + b * length + 1e-12 * end))
                .unwrap_or((end, start));
            let mut curved = None;
            loop {
                if !on {
                    // Dashes that can't be seen are left out.
                    let until = if pattern.at(next) <= seen_to {
                        seen_from
                    } else {
                        end
                    };
                    next = pattern.skip(next, until - 1e-12 * end);
                }
                let at = pattern.at(next);
                if at >= end {
                    break;
                }
                let is_end = on;
                on = !on;
                next = pattern.after(next);
                let p = from.at + direction * (at - start);
                // Within a curve, the ends of a wide dash would be turned visibly if they were upright on its lines.
                let turned = curved
                    .get_or_insert_with(|| tangents(&line, closed, i))
                    .map(|(a, b)| a + (b - a) * ((at - start) / length))
                    .map(|d| d * (1.0 / d.length()))
                    .filter(|d| d.cross(direction).abs() * radius > 0.03);
                dash.push(Vertex {
                    direction: turned,
                    ..Vertex::new(p, false)
                });
                if is_end {
                    self.finish_dash(&mut dash, &mut first, &mut is_first, direction);
                }
            }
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
        self.buf.changes = changes;
    }

    /// Passes on the outline of a dash, or keeps the first one of a closed line.
    fn finish_dash(
        &mut self,
        dash: &mut Vec<Vertex>,
        first: &mut Vec<Vertex>,
        is_first: &mut bool,
        direction: Pos,
    ) {
        if std::mem::take(is_first) {
            std::mem::swap(dash, first);
        } else {
            self.outline(dash, Some(direction), false);
        }
        dash.clear();
    }

    fn emit(&mut self, start: &mut bool, p: Pos) {
        if std::mem::take(start) {
            self.out.start(p);
        } else {
            self.out.line(p, true);
        }
    }

    /// Whether no part of a line is in the visible area.
    fn invisible(&self, line: &[Vertex]) -> bool {
        let Some(first) = line.first() else {
            return true;
        };
        let mut low = self.m.apply(first.at);
        let mut high = low;
        for v in &line[1..] {
            let p = self.m.apply(v.at);
            low = Pos::new(low.x.min(p.x), low.y.min(p.y));
            high = Pos::new(high.x.max(p.x), high.y.max(p.y));
        }
        is_beside(&self.area, low, high, self.reach)
    }

    /// Passes on the outline of one line. `direction` is that of a line without length.
    fn outline(&mut self, line: &[Vertex], direction: Option<Pos>, closed: bool) {
        if self.invisible(line) {
            return;
        }
        // Points in the same place give no direction, and those that are not only because of rounding a wrong one.
        let square = |p: Pos| p.x * p.x + p.y * p.y;
        let same = |a: &Vertex, b: &Vertex| square(b.at - a.at) <= 1e-20 * square(a.at);
        let mut points = std::mem::take(&mut self.buf.points);
        points.clear();
        for v in line {
            match points.last_mut() {
                Some(last) if same(last, v) => {
                    last.smooth &= v.smooth;
                    last.direction = last.direction.or(v.direction);
                }
                _ => points.push(*v),
            }
        }
        while closed && points.len() > 1 && same(&points[0], &points[points.len() - 1]) {
            points.pop();
        }
        let far = self.far;
        if points
            .iter()
            .all(|v| v.at.x.abs() < far && v.at.y.abs() < far)
        {
            self.sides(&points, direction, closed);
        } else {
            self.cut(&points, closed);
        }
        self.buf.points = points;
    }

    /// Passes on the outlines of those parts of a line that are not extremely far away.
    #[cold]
    fn cut(&mut self, points: &[Vertex], closed: bool) {
        // A box around everything whose place can be computed after the transform, and around everything from where the
        // line's thickness reaches that.
        let by = 4.0e6;
        let around =
            [(-by, -by), (by, -by), (by, by), (-by, by)].map(|(x, y)| self.m.undo(Pos::new(x, y)));
        let [Some(a), Some(b), Some(c), Some(d)] = around else {
            // The transform leaves no area.
            return;
        };
        let reach = f64::from(reach(self.stroke));
        let sides = |v: [f64; 4]| {
            let (low, high) = v
                .iter()
                .fold((v[0], v[0]), |(l, h), v| (l.min(*v), h.max(*v)));
            (low - reach, high + reach)
        };
        let (x, y) = (sides([a.x, b.x, c.x, d.x]), sides([a.y, b.y, c.y, d.y]));
        let is_inside = |p: Pos| p.x >= x.0 && p.x <= x.1 && p.y >= y.0 && p.y <= y.1;
        // A closed line begins and ends at a point that is cut off.
        let first = points.iter().position(|v| !is_inside(v.at));
        let (first, n) = match first {
            Some(i) if closed => (i, points.len()),
            None => return self.sides(points, None, closed),
            _ => (0, points.len() - 1),
        };
        let mut part: Vec<Vertex> = Vec::new();
        for i in 0..n {
            let ends = [first + i, first + i + 1].map(|i| points[i % points.len()]);
            let Some([from, to]) = part_inside(ends.map(|v| v.at), x, y) else {
                continue;
            };
            if part.is_empty() {
                part.push(Vertex {
                    at: from,
                    ..ends[0]
                });
            }
            part.push(Vertex { at: to, ..ends[1] });
            if !is_inside(ends[1].at) {
                self.sides(&part, None, false);
                part.clear();
            }
        }
        if !part.is_empty() {
            self.sides(&part, None, false);
        }
    }

    /// Passes on both sides of a line whose points are all in different places.
    fn sides(&mut self, points: &[Vertex], direction: Option<Pos>, closed: bool) {
        let n = points.len();
        let mut start = true;
        if n < 2 {
            let Some(point) = points.first() else { return };
            let d = direction.unwrap_or(Pos::new(1.0, 0.0));
            if self.stroke.cap != Cap::Butt {
                self.cap(&mut start, point.at, d);
                self.cap(&mut start, point.at, d * -1.0);
                self.out.end(true);
            }
            return;
        }
        let mut steps = std::mem::take(&mut self.buf.steps);
        steps.clear();
        let ends = points[1..].iter().chain(points.first().filter(|_| closed));
        steps.extend(points.iter().zip(ends).map(|(a, b)| {
            let step = b.at - a.at;
            let length = step.length();
            (step * (1.0 / length), length)
        }));
        let corner = |i: usize, back: bool| {
            let before = steps[if i > 0 { i } else { n } - 1];
            let after = steps[i];
            let turned = |(d, l): (Pos, f64)| (d * -1.0, l);
            if back {
                (points[i], turned(after), turned(before))
            } else {
                (points[i], before, after)
            }
        };
        if closed {
            for i in 0..n {
                let (p, a, b) = corner(i, false);
                self.join(&mut start, p, a, b, false);
            }
            // Between two points, there and back again is all the way around already.
            if n > 2 {
                self.out.end(true);
                start = true;
                for i in (0..n).rev() {
                    let (p, a, b) = corner(i, true);
                    self.join(&mut start, p, a, b, true);
                }
            }
        } else {
            for i in 1..n - 1 {
                let (p, a, b) = corner(i, false);
                self.join(&mut start, p, a, b, false);
            }
            let end = &points[n - 1];
            self.cap(&mut start, end.at, end.direction.unwrap_or(steps[n - 2].0));
            for i in (1..n - 1).rev() {
                let (p, a, b) = corner(i, true);
                self.join(&mut start, p, a, b, true);
            }
            let end = &points[0];
            self.cap(
                &mut start,
                end.at,
                end.direction.unwrap_or(steps[0].0) * -1.0,
            );
        }
        self.out.end(true);
        self.buf.steps = steps;
    }

    /// The side to the left of a direction.
    fn normal(&self, d: Pos) -> Pos {
        Pos::new(d.y, -d.x) * self.half
    }

    /// From the left side of a line's end around to the right side.
    fn cap(&mut self, start: &mut bool, p: Pos, d: Pos) {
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
    fn round(&mut self, start: &mut bool, p: Pos, from: Pos, degrees: f64) {
        let n = (degrees / self.step).ceil();
        if n > 1.0 {
            let (sin, cos) = math::sin_cos(degrees / n);
            // Slightly outside the circle, so that the lines between the points enclose the right area on average.
            let angle = degrees / n * (std::f64::consts::PI / 180.0);
            let out = 1.0 + angle * angle / 12.0;
            let mut to = from * out;
            for _ in 1..n as i32 {
                to = Pos::new(to.x * cos - to.y * sin, to.x * sin + to.y * cos);
                self.emit(start, p + to);
            }
        }
    }

    /// The left side of a corner between two directions, given with the lengths of their lines. `back` is set on the way
    /// back along the other side.
    fn join(&mut self, start: &mut bool, v: Vertex, a: (Pos, f64), b: (Pos, f64), back: bool) {
        let (p, (da, la), (db, lb)) = (v.at, a, b);
        let (na, nb) = (self.normal(da), self.normal(db));
        let cos = da.x * db.x + da.y * db.y;
        let sin = da.cross(db);
        self.emit(start, p + na);
        // For a line that turns back on itself, only one of the sides is the outer one.
        if sin < 0.0 || sin == 0.0 && (cos > 0.0 || back) {
            // The inner side. Its parts overlap; if the lines are too short for that, going through the corner itself
            // keeps the outline from turning inside out.
            let by = -sin * self.half;
            if v.smooth {
                // Within a curve single lines may be short, as long as it doesn't turn more tightly than the line is
                // wide. If it does, there would be gaps on the far side of the center. The triangle between both lines
                // fills them.
                if cos <= 0.0 || !v.gentle && la + lb <= 2.0 * by {
                    self.emit(start, p);
                    self.emit(start, p + nb);
                    self.emit(start, p + na);
                    self.emit(start, p);
                }
            } else if cos <= 0.0 || la.min(lb) <= by {
                self.emit(start, p);
            }
        } else {
            // Curves are round. Usually their points are close enough together that nothing needs to be added.
            let join = match v.smooth {
                true if cos > 0.0 && sin < self.step * 0.017 => Join::Bevel,
                true => Join::Round,
                false => self.stroke.join,
            };
            match join {
                Join::Bevel => {}
                Join::Round => self.round(start, p, na, math::atan2(sin, cos)),
                Join::Miter => {
                    let limit = f64::from(self.stroke.miter_limit.max(0.0));
                    if limit * limit * (1.0 + cos) >= 2.0 {
                        self.emit(start, p + (na + nb) * (1.0 / (1.0 + cos)));
                    }
                }
            }
        }
        self.emit(start, p + nb);
    }
}

/// The directions of a curve where one of its lines starts and ends. `None` for lines that are not part of a curve.
fn tangents(line: &[Vertex], closed: bool, i: usize) -> Option<(Pos, Pos)> {
    let n = line.len();
    let (from, to) = (&line[i], &line[(i + 1) % n]);
    // An open line has nothing before its start and after its end.
    let has_start = from.smooth && i > 0;
    let has_end = to.smooth && (closed || i + 2 < n);
    if !has_start && !has_end {
        return None;
    }
    let step = |i: usize| {
        let d = line[(i + 1) % n].at - line[i % n].at;
        let length = d.length();
        (length > 0.0).then(|| (d * (1.0 / length), length))
    };
    let (d, length) = step(i)?;
    // At a point of a circle, the direction is between those of both lines, and closer to that of the shorter one.
    let with = |other: usize| {
        let (e, other) = step(other)?;
        Some((e * length + d * other) * (1.0 / (length + other)))
    };
    let start = if has_start { with(i - 1) } else { None };
    let end = if has_end { with(i + 1) } else { None };
    match (start, end) {
        (Some(a), Some(b)) => Some((a, b)),
        (Some(a), None) => Some((a, d * 2.0 - a)),
        (None, Some(b)) => Some((d * 2.0 - b, b)),
        (None, None) => None,
    }
}

/// The part of a line inside a rectangle, which is given by its limits in both directions.
fn part_inside([a, b]: [Pos; 2], x: (f64, f64), y: (f64, f64)) -> Option<[Pos; 2]> {
    let is_beyond = |a: f64, b: f64, (low, high)| a.max(b) < low || a.min(b) > high;
    if is_beyond(a.x, b.x, x) {
        return None;
    }
    // With the equation of the line, so that places on it are exact even if both ends are far away.
    let d = b - a;
    let off = a.cross(b);
    let [a, b] = [a, b].map(|p| {
        let v = p.x.clamp(x.0, x.1);
        if v == p.x {
            p
        } else {
            Pos::new(v, (d.y * v - off) / d.x)
        }
    });
    if is_beyond(a.y, b.y, y) {
        return None;
    }
    Some([a, b].map(|p| {
        let v = p.y.clamp(y.0, y.1);
        if v == p.y {
            p
        } else {
            Pos::new((d.x * v + off) / d.y, v)
        }
    }))
}

impl Outline for Stroker<'_> {
    fn start(&mut self, p: Pos) {
        self.buf.line.clear();
        self.line(p, false);
    }

    fn line(&mut self, p: Pos, smooth: bool) {
        // Keeps lengths finite. `max` also replaces what is not a number.
        #[allow(clippy::manual_clamp)]
        let limit = |v: f64| v.max(-1e60).min(1e60);
        let at = Pos::new(limit(p.x), limit(p.y));
        self.buf.line.push(Vertex::new(at, smooth));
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

    fn is_hidden(&self, a: Pos, b: Pos, off: f64) -> bool {
        // Dashes depend on the length of the whole line.
        self.stroke.dash.is_empty()
            && is_beside(
                &self.area,
                self.m.apply(a),
                self.m.apply(b),
                self.reach + off,
            )
    }

    fn most_lines(&self) -> f64 {
        // There must not be too many if nothing can be left out: with dashes, or if all of the line may be in sight.
        if self.stroke.dash.is_empty() && self.reach < 4.0e6 {
            MAX_LINES
        } else {
            8192.0
        }
    }

    fn half_width(&self) -> f64 {
        // At the point of a miter, a wrong direction shows as many times more as it is farther away.
        let far = match self.stroke.join {
            Join::Miter => f64::from(self.stroke.miter_limit).max(1.0),
            _ => 1.0,
        };
        self.half * self.m.scale() * far
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Point, RRect, Rect};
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
        raster.begin(CLIP, &Affine::IDENTITY);
        let mut buf = StrokeBuf::default();
        let mut stroker = Stroker::new(stroke, &Affine::IDENTITY, &CLIP, &mut buf, &mut raster);
        path.flatten(&Map::new(&Affine::IDENTITY), &mut stroker);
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

    /// What can be seen of a line does not depend on how long it is.
    #[test]
    fn long_lines() {
        // Its length is a whole number, and there is a dash after the origin.
        let long = |k: f32| line(&[(-3.0 * k, -4.0 * k), (3.0 * k, 4.0 * k)], false);
        let expected = |stroke: &Stroke| area(&long(256.0), stroke);
        for dash in [&[][..], &[8.0, 8.0], &[1.0, 3.0, 5.0, 7.0]] {
            let stroke = Stroke {
                dash,
                ..Stroke::new(5.0)
            };
            let expected = expected(&stroke);
            assert!(expected > 500.0);
            for power in [12, 20, 21, 24, 35, 90, 125] {
                let k = (power as f32).exp2();
                let dashes = 5.0 * f64::from(k) * 2.0 / 16.0;
                if dashes >= MAX_DASHES && !dash.is_empty() {
                    continue;
                }
                let area = area(&long(k), &stroke);
                assert!(
                    (area - expected).abs() < 0.1,
                    "2^{power}: {area} {expected}"
                );
            }
        }
        // Too many dashes to say where they are, and too small ones to see.
        let whole = area(&long(256.0), &Stroke::new(5.0));
        for (k, size) in [(1e30, 8.0), (65536.0, 1e-3)] {
            let dash = [size, size];
            let stroke = Stroke {
                dash: &dash,
                ..Stroke::new(5.0)
            };
            check(&long(k), &stroke, whole);
        }
    }

    /// Counts points.
    #[derive(Default)]
    struct Count(usize);

    impl Outline for Count {
        fn start(&mut self, _: Pos) {
            self.0 += 1;
        }
        fn line(&mut self, _: Pos, _: bool) {
            self.0 += 1;
        }
        fn end(&mut self, _: bool) {}
        fn is_hidden(&self, _: Pos, _: Pos, _: f64) -> bool {
            false
        }
    }

    #[test]
    fn no_line_needs_too_many_points() {
        for (length, width, period, times) in [
            (1e9, 1e37, 5.0, 1),
            (1e9, 1e7, 5.0, 1),
            (2e4, 1e7, 5.0, 2000),
            (3e38, 1e30, 1e27, 1),
            (1e9, 2.0, 1e-3, 1),
            (1e9, 2.0, 3.0, 1),
            (500.0, 3.0, 1e-20, 1),
        ] {
            for cap in [Cap::Butt, Cap::Round] {
                let dash = [period, period];
                let stroke = Stroke {
                    dash: &dash,
                    cap,
                    ..Stroke::new(width)
                };
                let there_and_back = [(-length, 3.0), (length, 5.0)].repeat(times);
                let path = line(&there_and_back, false);
                let (mut count, mut buf) = (Count::default(), StrokeBuf::default());
                let m = Affine::IDENTITY;
                let mut stroker = Stroker::new(&stroke, &m, &CLIP, &mut buf, &mut count);
                path.flatten(&Map::new(&m), &mut stroker);
                let most = MANY_POINTS as usize * 11 / 10;
                assert!(
                    (4..most).contains(&count.0),
                    "{length} {stroke:?}: {}",
                    count.0
                );
            }
        }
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

    /// A limit below 0 is the same as 0.
    #[test]
    fn a_negative_limit_leaves_no_points() {
        let corner = line(&[(0.0, 0.0), (30.0, 0.0), (0.0, 20.0)], false);
        let area = |miter_limit| {
            let stroke = Stroke {
                miter_limit,
                ..Stroke::new(6.0)
            };
            area(&corner, &stroke)
        };
        assert!(area(4.0) > area(0.0) + 1.0);
        assert_eq!(area(-4.0), area(0.0));
    }
}
