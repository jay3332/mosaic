//! From lines to the area that a pen covers. The result is made of simple pieces that turn the same way, as they may overlap.

use super::budget::Budget;
use super::path::Lines;
use super::values::Point;
use crate::Error;

/// How two lines meet.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Join {
    Miter,
    Round,
    Bevel,
}

/// How a line ends.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cap {
    Butt,
    Round,
    Square,
}

pub(super) struct Pen {
    pub width: f32,
    pub join: Join,
    pub cap: Cap,
    /// How far a sharp corner may reach, as a multiple of the width.
    pub miter: f32,
}

impl Pen {
    /// How far from a line what is drawn can be.
    pub fn reach(&self) -> f32 {
        let corner = if self.join == Join::Miter {
            self.miter
        } else {
            1.0
        };
        // Square ends reach as far as the corners of a square.
        self.width / 2.0 * corner.max(std::f32::consts::SQRT_2)
    }
}

/// The most dashes on a path. More would not be visible as such.
const MAX_DASHES: f32 = 100_000.0;

/// Cuts lines into dashes. `pattern` has the lengths of dashes and gaps in turn, and starts at `offset`.
pub(super) fn dash(lines: &Lines, pattern: &[f32], offset: f32) -> Option<Lines> {
    // An odd number of lengths is used twice, so that dashes and gaps swap.
    let count = if pattern.len() % 2 == 1 {
        pattern.len() * 2
    } else {
        pattern.len()
    };
    let sum: f32 = pattern.iter().sum::<f32>() * (count / pattern.len().max(1)) as f32;
    let is_wrong = |v: &f32| !v.is_finite() || *v < 0.0;
    if !sum.is_finite() || sum <= 0.0 || pattern.iter().any(is_wrong) {
        return None;
    }
    let length = |a: Point, b: Point| (b[0] - a[0]).hypot(b[1] - a[1]);
    let mut result = Lines::default();
    let mut left = MAX_DASHES;
    for (points, is_closed) in lines.parts() {
        let around = points
            .iter()
            .copied()
            .chain(points.first().copied().filter(|_| is_closed));
        let total: f32 = around
            .clone()
            .zip(around.clone().skip(1))
            .map(|(a, b)| length(a, b))
            .sum();
        left -= (total / sum + 1.0) * count as f32;
        if left.is_nan() || left <= 0.0 {
            return None;
        }
        // Where the pattern starts.
        let mut index = 0;
        let mut rest = offset.rem_euclid(sum);
        while rest > 0.0 && rest >= pattern[index % pattern.len()] && index < count {
            rest -= pattern[index % pattern.len()];
            index += 1;
        }
        let mut until_next = pattern[index % pattern.len()] - rest;
        let mut from: Option<Point> = None;
        for to in around {
            let Some(mut at) = from.replace(to) else {
                if index.is_multiple_of(2) {
                    result.points.push(to);
                }
                continue;
            };
            let mut distance = length(at, to);
            while distance > until_next {
                let t = until_next / distance;
                at = [at[0] + (to[0] - at[0]) * t, at[1] + (to[1] - at[1]) * t];
                distance -= until_next;
                result.points.push(at);
                if index.is_multiple_of(2) {
                    result.parts.push((result.points.len(), false));
                }
                index = (index + 1) % count;
                until_next = pattern[index % pattern.len()];
            }
            until_next -= distance;
            if index.is_multiple_of(2) {
                result.points.push(to);
            }
        }
        if index.is_multiple_of(2) {
            result.parts.push((result.points.len(), false));
        }
    }
    Some(result)
}

/// How large the pieces of a stroke can get before they are passed on.
const MAX_PIECES: usize = 1 << 17;

/// Covers lines with a pen. Curves have an error of at most `tolerance`. Returns the last pieces of the result. Those
/// before them go to `add`, so that no stroke takes much memory.
pub(super) fn stroke(
    lines: &Lines,
    pen: &Pen,
    tolerance: f32,
    budget: &mut Budget,
    add: &mut dyn FnMut(&Lines, &mut Budget) -> Result<(), Error>,
) -> Result<Lines, Error> {
    let radius = pen.width / 2.0;
    // Round parts are made of triangles with this angle.
    let step = 2.0 * (1.0 - (tolerance / radius).min(0.5)).acos();
    let mut pieces = Pieces {
        out: Lines::default(),
        radius,
        tolerance,
        step: step.max(0.02),
    };
    let mut points: Vec<Point> = Vec::new();
    let mut directions: Vec<Direction> = Vec::new();
    for (part, is_closed) in lines.parts() {
        budget.spend(20 + 80 * part.len() as u64)?;
        // Only points that differ have a direction between them.
        points.clear();
        points.extend_from_slice(part);
        points.dedup();
        if is_closed && points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let is_closed = is_closed && points.len() > 1;
        directions.clear();
        let next = points
            .iter()
            .skip(1)
            .chain(points.first().filter(|_| is_closed));
        directions.extend(points.iter().zip(next).map(|(a, b)| {
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let length = x.hypot(y);
            Direction {
                d: [x / length, y / length],
                length,
            }
        }));
        let (Some(&start), Some(&end)) = (points.first(), points.last()) else {
            continue;
        };
        let (Some(&first), Some(&last)) = (directions.first(), directions.last()) else {
            // A single point still has caps, which make it a dot.
            pieces.cap(start, [-1.0, 0.0], pen.cap);
            pieces.cap(start, [1.0, 0.0], pen.cap);
            pieces.pass_on(MAX_PIECES, budget, add)?;
            continue;
        };
        let (last_sides, mut sides) = if is_closed {
            pieces.join(start, last, first, pen)
        } else {
            pieces.cap(start, [-first.d[0], -first.d[1]], pen.cap);
            pieces.cap(end, last.d, pen.cap);
            (pieces.sides(end, last.d), pieces.sides(start, first.d))
        };
        for (i, &direction) in directions.iter().enumerate() {
            let (end, next) = match directions.get(i + 1) {
                Some(&next) => pieces.join(points[i + 1], direction, next, pen),
                None => (last_sides, sides),
            };
            pieces.push(&[sides[0], sides[1], end[1], end[0]]);
            sides = next;
            pieces.pass_on(MAX_PIECES, budget, add)?;
        }
    }
    budget.spend(5 * pieces.out.points.len() as u64)?;
    Ok(pieces.out)
}

/// Where a line goes, and how far.
#[derive(Clone, Copy)]
struct Direction {
    d: Point,
    length: f32,
}

/// The points to the left and to the right of a line.
type Sides = [Point; 2];

struct Pieces {
    out: Lines,
    radius: f32,
    tolerance: f32,
    step: f32,
}

impl Pieces {
    /// Empties the result if it is larger than `limit`.
    fn pass_on(
        &mut self,
        limit: usize,
        budget: &mut Budget,
        add: &mut dyn FnMut(&Lines, &mut Budget) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if self.out.size() > limit {
            budget.spend(5 * self.out.points.len() as u64)?;
            add(&self.out, budget)?;
            self.out.points.clear();
            self.out.parts.clear();
        }
        Ok(())
    }

    /// Adds a polygon, and turns it if necessary.
    fn push(&mut self, points: &[Point]) {
        let next = points.iter().cycle().skip(1);
        // Relative to the first point, as large coordinates would lose what matters.
        let [x, y] = points[0];
        let area: f32 = points
            .iter()
            .zip(next)
            .map(|(a, b)| (a[0] - x) * (b[1] - y) - (b[0] - x) * (a[1] - y))
            .sum();
        if area < 0.0 {
            self.out.push(points.iter().rev().copied());
        } else {
            self.out.push(points.iter().copied());
        }
    }

    /// The points next to `p`, for a line with this direction.
    fn sides(&self, p: Point, d: Point) -> Sides {
        let (x, y) = (d[1] * self.radius, d[0] * self.radius);
        [[p[0] - x, p[1] + y], [p[0] + x, p[1] - y]]
    }

    /// Fills the gap at the outside of a corner. Returns where the line before it has to end, and the one after it has to
    /// start.
    fn join(&mut self, p: Point, before: Direction, after: Direction, pen: &Pen) -> (Sides, Sides) {
        let ([ax, ay], [bx, by]) = (before.d, after.d);
        let (cross, dot) = (ax * by - ay * bx, ax * bx + ay * by);
        let (mut end, mut start) = (self.sides(p, before.d), self.sides(p, after.d));
        // The index of the side at the outside.
        let outside = usize::from(cross > 0.0);
        // Where the sides of both lines meet.
        let factor = 1.0 / (1.0 + dot);
        let meet = |side: usize| {
            [0, 1].map(|i| p[i] + (end[side][i] - p[i] + start[side][i] - p[i]) * factor)
        };
        let mut middle = p;
        // On the inside the pieces overlap, unless the lines are long enough to end where their sides meet. Where pieces
        // overlap, pixels at their edges are covered too much.
        if self.radius * cross.abs() * factor <= 0.5 * before.length.min(after.length) {
            middle = meet(1 - outside);
            // Lines that make up a curve need nothing between them.
            let is_smooth =
                dot > 0.0 && self.radius * ((2.0 * factor).sqrt() - 1.0) <= self.tolerance;
            let tip = if is_smooth { Some(meet(outside)) } else { None };
            for sides in [&mut end, &mut start] {
                sides[1 - outside] = middle;
                sides[outside] = tip.unwrap_or(sides[outside]);
            }
            if is_smooth {
                return (end, start);
            }
        }
        let (from, to) = (end[outside], start[outside]);
        match pen.join {
            Join::Round => {
                let angle = dot.clamp(-1.0, 1.0).acos();
                self.fan(
                    p,
                    middle,
                    from,
                    to,
                    if outside == 1 { angle } else { -angle },
                );
            }
            // The length of the tip follows from half of the angle.
            Join::Miter if 2.0 <= pen.miter * pen.miter * (1.0 + dot) => {
                let tip = [0, 1].map(|i| p[i] + (from[i] - p[i] + to[i] - p[i]) * factor);
                self.push(&[middle, from, tip, to]);
            }
            _ if cross != 0.0 => self.push(&[middle, from, to]),
            _ => {}
        }
        (end, start)
    }

    /// The part of a circle around `p` that `from` passes when it turns by `angle`, up to `to`, and back to `middle`.
    fn fan(&mut self, p: Point, middle: Point, from: Point, to: Point, angle: f32) {
        let count = (angle.abs() / self.step).ceil().max(1.0);
        let (sin, cos) = (angle / count).sin_cos();
        let mut points = vec![middle, from];
        let mut d = [from[0] - p[0], from[1] - p[1]];
        for _ in 1..count as u32 {
            d = [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos];
            points.push([p[0] + d[0], p[1] + d[1]]);
        }
        points.push(to);
        self.push(&points);
    }

    /// The end of a line that arrives in the given direction.
    fn cap(&mut self, p: Point, d: Point, cap: Cap) {
        let [left, right] = self.sides(p, d);
        let ahead = [d[0] * self.radius, d[1] * self.radius];
        let add = |p: Point| [p[0] + ahead[0], p[1] + ahead[1]];
        match cap {
            Cap::Butt => {}
            Cap::Square => self.push(&[left, right, add(right), add(left)]),
            Cap::Round => self.fan(p, p, left, right, -std::f32::consts::PI),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::path::Outline;
    use super::super::raster::{Area, tests::draw};
    use super::*;

    const ALL: Area = Area {
        left: 0,
        top: 0,
        right: 40,
        bottom: 40,
    };

    fn lines(data: &str) -> Lines {
        let mut outline = Outline::new(10.0, 1.0, 10_000);
        outline.data(data);
        outline.finish()
    }

    /// The covered area in pixels.
    fn area(data: &str, join: Join, cap: Cap) -> f32 {
        let pen = Pen {
            width: 4.0,
            join,
            cap,
            miter: 4.0,
        };
        let mut add = |_: &Lines, _: &mut Budget| unreachable!("there are few pieces");
        let pieces = stroke(&lines(data), &pen, 0.05, &mut Budget::small(), &mut add).unwrap();
        let mask = draw(&pieces, false, ALL);
        mask.data.iter().map(|&v| f32::from(v) / 255.0).sum()
    }

    #[test]
    fn strokes_have_the_right_area() {
        let circle = std::f32::consts::PI * 4.0;
        let line = "M10 10h20";
        for (data, join, cap, wanted) in [
            (line, Join::Miter, Cap::Butt, 80.0),
            (line, Join::Miter, Cap::Square, 96.0),
            (line, Join::Miter, Cap::Round, 80.0 + circle),
            ("M10 10z", Join::Miter, Cap::Round, circle),
            ("M10 10L10 10", Join::Miter, Cap::Square, 16.0),
            ("M10 10z", Join::Miter, Cap::Butt, 0.0),
            // A right angle: two lines that share a corner, and what the join adds at the outside.
            ("M10 10h10v10", Join::Bevel, Cap::Butt, 80.0 - 4.0 + 2.0),
            ("M10 10h10v10", Join::Miter, Cap::Butt, 80.0),
            (
                "M10 10h10v10",
                Join::Round,
                Cap::Butt,
                80.0 - 4.0 + circle / 4.0,
            ),
            ("M10 10v10h10", Join::Miter, Cap::Butt, 80.0),
            // A square has four, and the closing line may be there or not.
            ("M10 10h10v10h-10z", Join::Miter, Cap::Round, 160.0),
            ("M10 10h10v10h-10v-10z", Join::Miter, Cap::Round, 160.0),
            // Back the same way: there is no direction for a tip.
            ("M10 10h10h-10", Join::Miter, Cap::Butt, 40.0),
            ("M10 10h10h-10", Join::Round, Cap::Butt, 40.0 + circle / 2.0),
            // Too sharp for a tip.
            ("M10 10h10l-10 .1", Join::Miter, Cap::Butt, 40.5),
            (
                "M8 20A12 12 0 0 1 32 20A12 12 0 0 1 8 20z",
                Join::Miter,
                Cap::Butt,
                std::f32::consts::PI * 96.0,
            ),
        ] {
            let got = area(data, join, cap);
            assert!(
                (got - wanted).abs() < 0.02 * wanted + 0.1,
                "{data}: {got} and not {wanted}"
            );
        }
    }

    #[test]
    fn dashes_go_on_around_corners() {
        let dashes = |data: &str, pattern: &[f32], offset| {
            let result = dash(&lines(data), pattern, offset).unwrap();
            result
                .parts()
                .map(|(points, _)| points.to_vec())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            dashes("M0 0h10v10", &[4.0, 3.0], 0.0),
            [
                vec![[0.0, 0.0], [4.0, 0.0]],
                vec![[7.0, 0.0], [10.0, 0.0], [10.0, 1.0]],
                vec![[10.0, 4.0], [10.0, 8.0]]
            ]
        );
        // An odd pattern swaps dashes and gaps, and an offset can be negative.
        assert_eq!(
            dashes("M0 0h7", &[2.0], 1.0),
            [[[0.0, 0.0], [1.0, 0.0]], [[3.0, 0.0], [5.0, 0.0]]]
        );
        assert_eq!(
            dashes("M0 0h7", &[2.0], -1.0),
            [[[1.0, 0.0], [3.0, 0.0]], [[5.0, 0.0], [7.0, 0.0]]]
        );
        // Dashes without a length are dots.
        assert_eq!(
            dashes("M0 0h5", &[0.0, 3.0], 0.0),
            [[[0.0, 0.0], [0.0, 0.0]], [[3.0, 0.0], [3.0, 0.0]]]
        );
        for pattern in [&[][..], &[0.0], &[1.0, -1.0], &[f32::NAN], &[1e-9]] {
            assert!(dash(&lines("M0 0h1000"), pattern, 0.0).is_none());
        }
    }
}
