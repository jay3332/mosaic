//! Outlines of shapes.

use mosaic_paint::{Path, Point, RRect};

use super::{Outline, P};

fn pos(p: Point) -> P {
    [p.x.into(), p.y.into()]
}

/// How far a corner cuts into a row at a distance from its edge.
fn cut([rx, ry]: P, at: f64) -> f64 {
    if at >= ry || rx <= 0.0 || ry <= 0.0 {
        return 0.0;
    }
    let y = 1.0 - at / ry;
    rx * (1.0 - (1.0 - y * y).max(0.0).sqrt())
}

/// Where a row of a rounded rectangle starts and ends. Every corner takes away what is beyond its arc, whether or not
/// there is room for all of them.
pub fn row(shape: &RRect, y: f64) -> (f64, f64) {
    let r = shape.rect;
    let [left, top, right, bottom] = [r.left, r.top, r.right, r.bottom].map(f64::from);
    if y < top || y > bottom {
        return (0.0, 0.0);
    }
    let [tl, tr, br, bl] = shape.radii.map(pos);
    (
        left + cut(tl, y - top).max(cut(bl, bottom - y)),
        right - cut(tr, y - top).max(cut(br, bottom - y)),
    )
}

/// The rows at which something about a rounded rectangle changes, close enough together around its corners.
pub fn rows(shape: &RRect, steps: usize) -> Vec<f64> {
    let (top, bottom) = (f64::from(shape.rect.top), f64::from(shape.rect.bottom));
    let mut out = vec![top, bottom];
    for (i, r) in shape.radii.iter().enumerate() {
        for k in 0..=steps {
            // Closer together where the arc is flat.
            let part = 1.0 - (k as f64 / steps as f64 * std::f64::consts::FRAC_PI_2).cos();
            let down = f64::from(r.y) * part;
            out.push(if i < 2 { top + down } else { bottom - down });
        }
    }
    out.retain(|y| (top..=bottom).contains(y));
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// A rounded rectangle.
pub fn rrect(shape: &RRect, steps: usize) -> Outline {
    if shape.rect.is_empty() {
        return vec![];
    }
    let mut rows: Vec<(f64, f64, f64)> = rows(shape, steps)
        .into_iter()
        .map(|y| {
            let (left, right) = row(shape, y);
            (y, left, right)
        })
        .collect();
    // Where two corners meet, a row between two others is the last one.
    let mut ends = Vec::new();
    for pair in rows.windows(2) {
        let ((mut full, ..), (mut empty, ..)) = (pair[0], pair[1]);
        let has = |r: &(f64, f64, f64)| r.1 <= r.2;
        if has(&pair[0]) == has(&pair[1]) {
            continue;
        }
        if has(&pair[1]) {
            (full, empty) = (empty, full);
        }
        for _ in 0..60 {
            let middle = (full + empty) * 0.5;
            let (left, right) = row(shape, middle);
            if left <= right {
                full = middle;
            } else {
                empty = middle;
            }
        }
        let (left, right) = row(shape, full);
        ends.push((full, left, right));
    }
    rows.extend(ends);
    rows.retain(|r| r.1 <= r.2);
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let left = rows.iter().rev().map(|r| [r.1, r.0]);
    rows.iter().map(|r| [r.2, r.0]).chain(left).collect()
}

/// A line or curve.
#[derive(Clone, Copy, Debug)]
pub enum Segment {
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
}

/// One outline of a path.
#[derive(Clone, Debug)]
pub struct Figure {
    pub start: Point,
    pub segments: Vec<Segment>,
    pub closed: bool,
}

impl Figure {
    /// Adds it to a path.
    pub fn add_to(&self, path: &mut Path) {
        path.move_to(self.start);
        for s in &self.segments {
            match *s {
                Segment::Line(p) => path.line_to(p),
                Segment::Quad(c, p) => path.quad_to(c, p),
                Segment::Cubic(a, b, p) => path.cubic_to(a, b, p),
            }
        }
        if self.closed {
            path.close();
        }
    }

    /// Points along it, and whether the line has a corner there. Curves have `steps` lines.
    pub fn points(&self, steps: usize) -> Vec<(P, bool)> {
        let mut out = vec![(pos(self.start), true)];
        let mix = |a: P, b: P, t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        for s in &self.segments {
            let from = out[out.len() - 1].0;
            // More at both ends, where the direction matters for what is next to it.
            let near = |i: usize| match i {
                0 => 1e-4 / steps as f64,
                i if i == steps => 1.0 - 1e-4 / steps as f64,
                i => i as f64 / steps as f64,
            };
            for i in 0..=steps + 1 {
                let last = i > steps;
                let t = if last { 1.0 } else { near(i) };
                match *s {
                    Segment::Line(p) => {
                        if last {
                            out.push((pos(p), true));
                        }
                    }
                    Segment::Quad(c, p) => {
                        let (c, p) = (pos(c), pos(p));
                        out.push((mix(mix(from, c, t), mix(c, p, t), t), last));
                    }
                    Segment::Cubic(c, d, p) => {
                        let (c, d, p) = (pos(c), pos(d), pos(p));
                        let (a, b, c) = (mix(from, c, t), mix(c, d, t), mix(d, p, t));
                        out.push((mix(mix(a, b, t), mix(b, c, t), t), last));
                    }
                }
            }
        }
        out
    }

    /// The outline for filling.
    pub fn outline(&self, steps: usize) -> Outline {
        self.points(steps).into_iter().map(|p| p.0).collect()
    }
}
