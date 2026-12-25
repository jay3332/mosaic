//! Outlines: path data, simple shapes, and curves as many short lines.

use super::values::{Point, Scanner, Transform};

/// The most lines a curve becomes.
const MAX_LINES: f32 = 256.0;

/// How far the handles of a curve that covers a quarter of a circle are from its ends, as a part of the radius.
const ROUND: f32 = 0.552_284_8;

/// Subpaths made of straight lines.
#[derive(Clone, Default)]
pub(super) struct Lines {
    pub points: Vec<Point>,
    /// For each subpath, the index after its last point, and whether it is closed.
    pub parts: Vec<(usize, bool)>,
}

impl Lines {
    /// The subpaths, and whether each is closed.
    pub fn parts(&self) -> impl Iterator<Item = (&[Point], bool)> {
        let mut start = 0;
        self.parts.iter().map(move |&(end, is_closed)| {
            let points = &self.points[start..end];
            start = end;
            (points, is_closed)
        })
    }

    /// Adds a closed subpath.
    pub fn push(&mut self, points: impl IntoIterator<Item = Point>) {
        self.points.extend(points);
        self.parts.push((self.points.len(), true));
    }

    /// How long all subpaths are together.
    pub fn length(&self) -> f32 {
        let lengths = self.parts().map(|(points, is_closed)| {
            let first = points.first().filter(|_| is_closed);
            let ends = points.iter().skip(1).chain(first);
            let lines = points.iter().zip(ends);
            lines
                .map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
                .sum::<f32>()
        });
        lengths.sum()
    }

    /// How much memory this takes, in points.
    pub fn size(&self) -> usize {
        self.points.len() + 2 * self.parts.len()
    }

    pub fn transformed(&self, transform: &Transform) -> Lines {
        Lines {
            points: self.points.iter().map(|&p| transform.apply(p)).collect(),
            parts: self.parts.clone(),
        }
    }

    /// The smallest and the largest coordinates after a transform.
    pub fn bounds(&self, transform: &Transform) -> [f32; 4] {
        let start = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        self.points.iter().fold(start, |[l, t, r, b], &p| {
            let [x, y] = transform.apply(p);
            [l.min(x), t.min(y), r.max(x), b.max(y)]
        })
    }
}

/// Turns shapes into lines. Points stay where they are, but how fine curves are depends on `size`, by how much the
/// result will be scaled.
pub(super) struct Outline {
    lines: Lines,
    /// Where the open subpath started, and where it is now.
    start: Point,
    at: Point,
    is_open: bool,
    /// How many lines a curve needs per square root of its deviation from a line.
    fineness: f32,
    /// How many lines a curve needs per radian that it turns by.
    lines_per_turn: f32,
    /// The size at which path data ends, which can be a bit more in the end.
    limit: usize,
}

/// By how many radians a line through these points turns.
fn turn(points: &[Point]) -> f32 {
    let mut last = None;
    let directions = points
        .windows(2)
        .map(|p| [p[1][0] - p[0][0], p[1][1] - p[0][1]]);
    let turns = directions.filter(|d| *d != [0.0; 2]).map(|d| {
        let [x, y] = last.replace(d).unwrap_or(d);
        (x * d[1] - y * d[0]).atan2(x * d[0] + y * d[1]).abs()
    });
    turns.sum()
}

impl Outline {
    /// `size` is how many pixels a unit has, and `width` is the width in units of the pen that will follow the lines.
    /// Path data ends when the lines are larger than `limit`.
    pub fn new(size: f32, width: f32, limit: usize) -> Outline {
        // The error of a line is an eighth of the second derivative. A tenth of a pixel is not visible.
        let fineness = (size.max(1e-6) / (8.0 * 0.1)).sqrt();
        // The end of a line is askew by half of the turn per line, which matters at the sides of a wide pen.
        let lines_per_turn = 1.5 * width * size;
        Outline {
            lines: Lines::default(),
            start: [0.0; 2],
            at: [0.0; 2],
            is_open: false,
            fineness,
            lines_per_turn,
            limit,
        }
    }

    pub fn finish(mut self) -> Lines {
        self.end(false);
        self.lines
    }

    fn end(&mut self, is_closed: bool) {
        if self.is_open {
            self.lines.parts.push((self.lines.points.len(), is_closed));
            self.is_open = false;
        }
    }

    pub fn move_to(&mut self, p: Point) {
        self.end(false);
        self.start = p;
        self.at = p;
    }

    /// Starts a subpath if there is none.
    fn open(&mut self) {
        if !self.is_open {
            self.lines.points.push(self.at);
            self.is_open = true;
        }
    }

    pub fn line_to(&mut self, p: Point) {
        self.open();
        self.lines.points.push(p);
        self.at = p;
    }

    pub fn curve_to(&mut self, a: Point, b: Point, to: Point) {
        self.open();
        let from = self.at;
        let bend = |p: Point, q: Point, r: Point| {
            (p[0] - 2.0 * q[0] + r[0]).hypot(p[1] - 2.0 * q[1] + r[1])
        };
        // Six times the largest one is the largest second derivative.
        let bend = 6.0 * bend(from, a, b).max(bend(a, b, to));
        let mut count = bend.sqrt() * self.fineness;
        if self.lines_per_turn > 0.0 {
            count = count.max(turn(&[from, a, b, to]) * self.lines_per_turn);
        }
        let count = count.ceil().clamp(1.0, MAX_LINES) as u32;
        for i in 1..count {
            let t = i as f32 / count as f32;
            let s = 1.0 - t;
            let [w0, w1, w2, w3] = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
            let v = |i: usize| w0 * from[i] + w1 * a[i] + w2 * b[i] + w3 * to[i];
            self.lines.points.push([v(0), v(1)]);
        }
        self.lines.points.push(to);
        self.at = to;
    }

    fn quad_to(&mut self, a: Point, to: Point) {
        let near = |p: Point| {
            [
                p[0] + (a[0] - p[0]) * (2.0 / 3.0),
                p[1] + (a[1] - p[1]) * (2.0 / 3.0),
            ]
        };
        self.curve_to(near(self.at), near(to), to);
    }

    pub fn close(&mut self) {
        self.open();
        self.end(true);
        self.at = self.start;
    }

    /// A part of an ellipse from the current point, as path data describes it.
    fn arc_to(&mut self, radii: Point, angle: f32, is_large: bool, is_clockwise: bool, to: Point) {
        let from = self.at;
        let [mut rx, mut ry] = radii.map(f32::abs);
        if rx == 0.0 || ry == 0.0 {
            return self.line_to(to);
        }
        if from == to {
            return;
        }
        // Turned so that the axes of the ellipse are horizontal and vertical, around the middle of both points.
        let (sin, cos) = angle.to_radians().sin_cos();
        let [dx, dy] = [(from[0] - to[0]) / 2.0, (from[1] - to[1]) / 2.0];
        let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let (u, v) = (x / rx, y / ry);
        let distance = u * u + v * v;
        // Radii that are too small to reach both points grow.
        let grow = distance.sqrt().max(1.0);
        (rx, ry) = (rx * grow, ry * grow);
        let offset = (1.0 / distance - 1.0).max(0.0).sqrt()
            * if is_large == is_clockwise { -1.0 } else { 1.0 };
        // The center for a circle with radius 1, and the points around it.
        let (u, v) = (u / grow, v / grow);
        let (cu, cv) = (offset * v, -offset * u);
        let first = (v - cv).atan2(u - cu);
        let mut sweep = (-v - cv).atan2(-u - cu) - first;
        let full = std::f32::consts::TAU;
        if is_clockwise && sweep < 0.0 {
            sweep += full;
        } else if !is_clockwise && sweep > 0.0 {
            sweep -= full;
        }
        let middle = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
        let map = Transform([
            cos * rx,
            sin * rx,
            -sin * ry,
            cos * ry,
            middle[0],
            middle[1],
        ])
        .after(Transform::translate(cu, cv));
        // Cubic curves that cover up to a quarter each.
        let count = (sweep.abs() / (full / 4.0) - 1e-3).ceil().max(1.0);
        let step = sweep / count;
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..count as u32 {
            let (s0, c0) = (first + step * i as f32).sin_cos();
            let (s1, c1) = (first + step * (i + 1) as f32).sin_cos();
            let end = if i + 1 == count as u32 {
                to
            } else {
                map.apply([c1, s1])
            };
            let a = map.apply([c0 - handle * s0, s0 + handle * c0]);
            self.curve_to(a, map.apply([c1 + handle * s1, s1 - handle * c1]), end);
        }
    }

    pub fn ellipse(&mut self, [x, y]: Point, [rx, ry]: Point) {
        // Dashes start on the right, and go clockwise.
        let place = |[u, v]: Point| [x + u * rx, y + v * ry];
        self.move_to([x + rx, y]);
        for [u, v] in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]] {
            let (a, b) = (
                [u - ROUND * v, v + ROUND * u],
                [u * ROUND - v, v * ROUND + u],
            );
            self.curve_to(place(a), place(b), place([-v, u]));
        }
        self.close();
    }

    /// A rectangle with rounded corners.
    pub fn rect(&mut self, [x, y]: Point, [w, h]: Point, [rx, ry]: Point) {
        if rx <= 0.0 || ry <= 0.0 {
            self.move_to([x, y]);
            for p in [[x + w, y], [x + w, y + h], [x, y + h]] {
                self.line_to(p);
            }
            return self.close();
        }
        let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
        self.move_to([x + rx, y]);
        let (hx, hy) = (rx * (1.0 - ROUND), ry * (1.0 - ROUND));
        let (right, bottom) = (x + w, y + h);
        self.line_to([right - rx, y]);
        self.curve_to([right - hx, y], [right, y + hy], [right, y + ry]);
        self.line_to([right, bottom - ry]);
        self.curve_to(
            [right, bottom - hy],
            [right - hx, bottom],
            [right - rx, bottom],
        );
        self.line_to([x + rx, bottom]);
        self.curve_to([x + hx, bottom], [x, bottom - hy], [x, bottom - ry]);
        self.line_to([x, y + ry]);
        self.curve_to([x, y + hy], [x + hx, y], [x + rx, y]);
        self.close();
    }

    /// Draws path data up to the first thing that is wrong.
    pub fn data(&mut self, text: &str) {
        let mut scanner = Scanner::new(text);
        let mut command = b'?';
        // The last handle, if the last command was a curve, for commands that continue it smoothly.
        let mut handle = None;
        while let Some(c) = scanner.peek().filter(|_| self.lines.size() <= self.limit) {
            if c.is_ascii_alphabetic() {
                command = c;
                scanner.next();
            } else if matches!(command, b'?' | b'z' | b'Z') {
                return;
            }
            if self.command(command, &mut scanner, &mut handle).is_none() {
                return;
            }
            // Further points after a move are lines.
            command = match command {
                b'M' => b'L',
                b'm' => b'l',
                c => c,
            };
        }
    }

    fn command(
        &mut self,
        command: u8,
        scanner: &mut Scanner<'_>,
        handle: &mut Option<(u8, Point)>,
    ) -> Option<()> {
        let kind = command.to_ascii_uppercase();
        let at = self.at;
        let origin = if command.is_ascii_lowercase() {
            at
        } else {
            [0.0; 2]
        };
        let mut point = || Some([origin[0] + scanner.number()?, origin[1] + scanner.number()?]);
        // The last handle mirrored at the current point, if it is of the same kind of curve.
        let mirrored = |wanted: u8| match *handle {
            Some((kind, h)) if kind == wanted => [2.0 * at[0] - h[0], 2.0 * at[1] - h[1]],
            _ => at,
        };
        let mut next = None;
        match kind {
            b'M' => {
                let p = point()?;
                self.move_to(p);
            }
            b'L' => {
                let p = point()?;
                self.line_to(p);
            }
            b'H' => {
                let x = scanner.number()?;
                self.line_to([origin[0] + x, at[1]]);
            }
            b'V' => {
                let y = scanner.number()?;
                self.line_to([at[0], origin[1] + y]);
            }
            b'C' | b'S' => {
                let a = if kind == b'C' {
                    point()?
                } else {
                    mirrored(b'C')
                };
                let (b, to) = (point()?, point()?);
                self.curve_to(a, b, to);
                next = Some((b'C', b));
            }
            b'Q' | b'T' => {
                let a = if kind == b'Q' {
                    point()?
                } else {
                    mirrored(b'Q')
                };
                let to = point()?;
                self.quad_to(a, to);
                next = Some((b'Q', a));
            }
            b'A' => {
                let (radii, angle) = ([scanner.number()?, scanner.number()?], scanner.number()?);
                let (is_large, is_clockwise) = (scanner.flag()?, scanner.flag()?);
                let to = [origin[0] + scanner.number()?, origin[1] + scanner.number()?];
                self.arc_to(radii, angle, is_large, is_clockwise, to);
            }
            b'Z' => self.close(),
            _ => return None,
        }
        *handle = next;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Lines {
        let mut outline = Outline::new(100.0, 0.0, 10_000);
        outline.data(text);
        outline.finish()
    }

    #[test]
    fn path_data_continues_where_it_was() {
        let result = lines("m1 1 2 0v2H0zl-1-1M5,5L6 6 7 x L 0 0");
        let parts: Vec<_> = result
            .parts()
            .map(|(points, is_closed)| (points.to_vec(), is_closed))
            .collect();
        assert_eq!(
            parts[0],
            (vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [0.0, 3.0]], true)
        );
        assert_eq!(parts[1], (vec![[1.0, 1.0], [0.0, 0.0]], false));
        assert_eq!(parts[2], (vec![[5.0, 5.0], [6.0, 6.0]], false));
        assert_eq!(parts.len(), 3);
    }

    #[test]
    fn round_shapes_have_their_radius() {
        // A full circle from two arcs, the flags without separators, and an ellipse.
        let circle = lines("M10 0A10 10 0 11-10 0A10 10 0 0110 0z");
        let mut outline = Outline::new(100.0, 0.0, 10_000);
        outline.ellipse([0.0, 0.0], [10.0, 10.0]);
        for result in [circle, outline.finish()] {
            assert!(result.points.len() > 40);
            assert!(
                result
                    .points
                    .iter()
                    .all(|p| (p[0].hypot(p[1]) - 10.0).abs() < 0.01)
            );
            assert!(
                result
                    .bounds(&Transform::IDENTITY)
                    .iter()
                    .all(|v| (v.abs() - 10.0).abs() < 0.01)
            );
        }
        // Radii that are too small grow, and the sweep decides on which side the arc is.
        let half = lines("M0 0A1 1 0 0 1 10 0");
        assert!(
            (half.bounds(&Transform::IDENTITY)[1] + 5.0).abs() < 0.01
                && half.bounds(&Transform::IDENTITY)[3].abs() < 0.01
        );
        let turned = lines("M0 0A5 2.5 90 0 0 0 10");
        assert!(
            (turned.bounds(&Transform::IDENTITY)[0] + 2.5).abs() < 0.01
                && turned.bounds(&Transform::IDENTITY)[2].abs() < 0.01
        );
    }

    #[test]
    fn smooth_curves_mirror_the_last_handle() {
        let same = |a: &str, b: &str| {
            let (a, b) = (lines(a), lines(b));
            assert_eq!(a.points.len(), b.points.len());
            assert!(
                a.points
                    .iter()
                    .zip(&b.points)
                    .all(|(p, q)| (p[0] - q[0]).abs() + (p[1] - q[1]).abs() < 1e-4)
            );
        };
        same("M0 0C1 2 3 4 5 5S8 8 9 9", "M0 0c1 2 3 4 5 5C7 6 8 8 9 9");
        same("M0 0S1 5 9 9", "M0 0C0 0 1 5 9 9");
        same("M0 0Q1 2 5 5T9 9", "M0 0Q1 2 5 5Q9 8 9 9");
        same("M0 0C1 2 3 4 5 5T9 9", "M0 0C1 2 3 4 5 5Q5 5 9 9");
    }
}
