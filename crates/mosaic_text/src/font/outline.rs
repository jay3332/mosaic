//! Glyph shapes as paths.

use super::{EMBOLDEN, Font, SLANT};
use read_fonts::{
    model::glyph::outline::{DrawMemory, DrawOptions, OutlineGlyph, PathSink},
    types::GlyphId,
};

/// Receives a path. Coordinates are in px from the glyph's origin on the baseline, with y going down.
pub trait OutlineSink {
    /// Starts a contour.
    fn move_to(&mut self, x: f32, y: f32);
    /// A line to a point.
    fn line_to(&mut self, x: f32, y: f32);
    /// A quadratic curve through a control point.
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32);
    /// A cubic curve through two control points.
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32);
    /// Ends a contour, with a line back to its start if needed.
    fn close(&mut self);
}

/// Applies `x' = xx*x + xy*y + dx`, `y' = yx*x + yy*y + dy`.
pub(super) struct Placed<'a> {
    pub sink: &'a mut dyn OutlineSink,
    pub matrix: [f32; 6],
}

impl Placed<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let [xx, yx, xy, yy, dx, dy] = self.matrix;
        (xx * x + xy * y + dx, yx * x + yy * y + dy)
    }
}

impl PathSink for Placed<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.sink.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.sink.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let ((cx, cy), (x, y)) = (self.at(cx, cy), self.at(x, y));
        self.sink.quad_to(cx, cy, x, y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let ((ax, ay), (bx, by), (x, y)) = (self.at(ax, ay), self.at(bx, by), self.at(x, y));
        self.sink.cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        self.sink.close();
    }
}

/// The box around the shape of a glyph in px, with y going up.
#[cfg_attr(not(feature = "shaping"), allow(dead_code))]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Extent {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[cfg(feature = "shaping")]
impl Extent {
    pub const fn middle(&self) -> (f32, f32) {
        (
            f32::midpoint(self.left, self.right),
            f32::midpoint(self.top, self.bottom),
        )
    }
}

/// Finds the box around a shape. For cubic curves it can be a little too large.
#[cfg(feature = "shaping")]
#[derive(Default)]
struct Measure {
    extent: Option<Extent>,
    pen: (f32, f32),
}

#[cfg(feature = "shaping")]
impl Measure {
    fn add(&mut self, x: f32, y: f32) {
        let y = -y;
        let extent = self.extent.get_or_insert(Extent {
            left: x,
            right: x,
            top: y,
            bottom: y,
        });
        extent.left = extent.left.min(x);
        extent.right = extent.right.max(x);
        extent.top = extent.top.max(y);
        extent.bottom = extent.bottom.min(y);
    }
}

#[cfg(feature = "shaping")]
impl OutlineSink for Measure {
    fn move_to(&mut self, x: f32, y: f32) {
        self.line_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
        self.pen = (x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // Where the curve turns around, if it does.
        let turn = |a: f32, b: f32, c: f32| {
            let t = (a - b) / (a - 2.0 * b + c);
            if t > 0.0 && t < 1.0 {
                (a * (1.0 - t) + b * t) * (1.0 - t) + (b * (1.0 - t) + c * t) * t
            } else {
                a
            }
        };
        self.add(turn(self.pen.0, cx, x), turn(self.pen.1, cy, y));
        self.line_to(x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.add(ax, ay);
        self.add(bx, by);
        self.line_to(x, y);
    }
    fn close(&mut self) {}
}

impl Font {
    /// The box around a glyph, before it is slanted. None for one without a shape.
    #[cfg(feature = "shaping")]
    pub(crate) fn extent(&self, glyph: u32, size: f32) -> Option<Extent> {
        let mut measure = Measure::default();
        self.send(glyph, size, 0.0, &mut measure);
        measure.extent
    }

    /// How far a point moves to the right for each px that it is above the baseline.
    pub(crate) const fn slant(&self) -> f32 {
        if self.slanted { SLANT } else { 0.0 }
    }

    /// Sends the shape of a glyph at a size to `sink`. Returns false for a glyph without one, such as a space.
    ///
    /// Curves are not hinted, so a glyph may be placed at any fraction of a pixel; [`subpixel`](crate::subpixel)
    /// picks one of four.
    pub fn outline(&self, glyph: u32, size: f32, sink: &mut dyn OutlineSink) -> bool {
        self.send(glyph, size, self.slant(), sink)
    }

    fn send(&self, glyph: u32, size: f32, slant: f32, sink: &mut dyn OutlineSink) -> bool {
        let Some(model) = self.model() else {
            missing(size, sink);
            return true;
        };
        let outline = model.outline_glyphs().get(GlyphId::new(glyph));
        if outline.is_none() && self.hvgl.is_none() {
            return false;
        }
        let scale = size / f32::from(model.units_per_em());
        let mut counted = Counted { sink, any: false };
        let mut placed = Placed {
            sink: &mut counted,
            matrix: [scale, 0.0, slant * scale, -scale, 0.0, 0.0],
        };
        // A damaged glyph draws the part before the damage, as other renderers do.
        if self.emboldened {
            let mut bold = Embolden::default();
            self.draw(outline.as_ref(), glyph, &mut bold);
            bold.finish(EMBOLDEN * f32::from(model.units_per_em()), &mut placed);
        } else {
            self.draw(outline.as_ref(), glyph, &mut placed);
        }
        counted.any
    }

    fn draw(&self, outline: Option<&OutlineGlyph>, glyph: u32, sink: &mut impl PathSink) {
        if let Some(outline) = outline {
            let _ = outline.draw(&DrawOptions::new(), DrawMemory::Scratch, sink);
        } else if let Some(hvgl) = &self.hvgl {
            let _ = hvgl.draw(glyph, sink);
        }
    }
}

/// A box, for a machine without fonts.
fn missing(size: f32, sink: &mut dyn OutlineSink) {
    let (left, right, top) = (size * 0.08, size * 0.52, size * -0.7);
    let line = size * 0.05;
    for (x0, y0, x1, y1) in [
        (left, 0.0, right, top),
        // The inside goes the other way around, which makes it a hole.
        (right - line, -line, left + line, top + line),
    ] {
        sink.move_to(x0, y0);
        sink.line_to(x1, y0);
        sink.line_to(x1, y1);
        sink.line_to(x0, y1);
        sink.close();
    }
}

/// Notices whether anything was drawn.
struct Counted<'a> {
    sink: &'a mut dyn OutlineSink,
    any: bool,
}

impl OutlineSink for Counted<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.any = true;
        self.sink.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.sink.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.sink.quad_to(cx, cy, x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.sink.cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        self.sink.close();
    }
}

/// Collects an outline in font units, to make its strokes thicker.
#[derive(Default)]
struct Embolden {
    points: Vec<(f32, f32)>,
    /// How many points each step uses.
    verbs: Vec<u8>,
    /// Where each contour starts in the lists above.
    contours: Vec<(usize, usize)>,
}

impl Embolden {
    /// Moves every point, control points included, away from the inside of the shape.
    fn finish(&self, by: f32, out: &mut Placed<'_>) {
        // TrueType outlines turn clockwise and leave the outside on the left; PostScript ones are the other way.
        let area: f32 = (0..self.contours.len())
            .map(|n| {
                let points = self.contour(n).0;
                let next = points.iter().skip(1).chain(points.first());
                points
                    .iter()
                    .zip(next)
                    .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                    .sum::<f32>()
            })
            .sum();
        let side = if area > 0.0 { -1.0 } else { 1.0 };
        for n in 0..self.contours.len() {
            let (mut points, verbs) = self.contour(n);
            // The start is there twice when the last step goes back to it.
            if points.len() > 1 && points.first() == points.last() {
                points = &points[..points.len() - 1];
            }
            if points.len() < 3 {
                continue;
            }
            let moved = spread(points, by, side);
            let at = |i: usize| moved[i % moved.len()];
            let start = at(0);
            out.move_to(start.0, start.1);
            let mut i = 1;
            for verb in verbs {
                let (a, b, c) = (at(i), at(i + 1), at(i + 2));
                match verb {
                    1 => out.line_to(a.0, a.1),
                    2 => out.quad_to(a.0, a.1, b.0, b.1),
                    _ => out.curve_to(a.0, a.1, b.0, b.1, c.0, c.1),
                }
                i += usize::from(*verb);
            }
            out.close();
        }
    }

    fn contour(&self, n: usize) -> (&[(f32, f32)], &[u8]) {
        let (points, verbs) = self.contours[n];
        let (points_end, verbs_end) = self
            .contours
            .get(n + 1)
            .copied()
            .unwrap_or((self.points.len(), self.verbs.len()));
        (
            &self.points[points..points_end],
            &self.verbs[verbs..verbs_end],
        )
    }
}

/// Moves the corners of a closed polygon so that its edges are `by / 2` further out, then shifts it by as much, so
/// that it keeps its place on the baseline and at the left. The outside is to the left when `side` is 1.
fn spread(points: &[(f32, f32)], by: f32, side: f32) -> Vec<(f32, f32)> {
    let half = by / 2.0;
    let n = points.len();
    // The nearest different point in a direction; repeated points have no direction of their own.
    let edge = |i: usize, step: usize| {
        (1..n).find_map(|k| {
            let (from, to) = (points[i], points[(i + k * step) % n]);
            let (x, y) = (to.0 - from.0, to.1 - from.1);
            let len = x.hypot(y);
            (len > 0.0).then_some((x / len, y / len, len))
        })
    };
    (0..n)
        .map(|i| {
            let (x, y) = points[i];
            let (Some((bx, by, before)), Some((ax, ay, after))) = (edge(i, n - 1), edge(i, 1))
            else {
                return (x + half, y + half);
            };
            // Directions of travel into and out of the point.
            let (inx, iny) = (-bx, -by);
            let cos = inx * ax + iny * ay;
            // Moving by `(n1 + n2) / (1 + cos)` keeps both edges parallel to where they were. A point that turns
            // back on itself would move far away; it stays.
            let mut reach = if cos > -0.9375 {
                side * half / (1.0 + cos)
            } else {
                0.0
            };
            let (nx, ny) = (-iny - ay, inx + ax);
            // Not further than the shorter edge, or small details would turn inside out.
            let distance = (nx.hypot(ny) * reach).abs();
            let limit = before.min(after).max(half);
            if distance > limit {
                reach *= limit / distance;
            }
            (x + nx * reach + half, y + ny * reach + half)
        })
        .collect()
}

impl PathSink for Embolden {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push((self.points.len(), self.verbs.len()));
        self.points.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.points.push((x, y));
        self.verbs.push(1);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.points.extend([(cx, cy), (x, y)]);
        self.verbs.push(2);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.points.extend([(ax, ay), (bx, by), (x, y)]);
        self.verbs.push(3);
    }
    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontDb, TextStyle};

    /// Bounds and signed area of the polygon through all points.
    #[derive(Default)]
    struct Shape {
        points: Vec<(f32, f32)>,
        contours: usize,
        closed: usize,
        area: f32,
        start: (f32, f32),
        last: (f32, f32),
    }
    impl Shape {
        fn to(&mut self, x: f32, y: f32) {
            self.area += self.last.0 * y - x * self.last.1;
            self.last = (x, y);
            self.points.push((x, y));
        }
        fn bounds(&self) -> [f32; 4] {
            let all = |f: fn(f32, f32) -> f32, of: fn(&(f32, f32)) -> f32| {
                self.points.iter().map(of).reduce(f).unwrap()
            };
            [
                all(f32::min, |p| p.0),
                all(f32::min, |p| p.1),
                all(f32::max, |p| p.0),
                all(f32::max, |p| p.1),
            ]
        }
    }
    impl OutlineSink for Shape {
        fn move_to(&mut self, x: f32, y: f32) {
            self.contours += 1;
            (self.start, self.last) = ((x, y), (x, y));
            self.points.push((x, y));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.to(x, y);
        }
        fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
            self.to(cx, cy);
            self.to(x, y);
        }
        fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
            self.to(ax, ay);
            self.to(bx, by);
            self.to(x, y);
        }
        fn close(&mut self) {
            self.closed += 1;
            let (x, y) = self.start;
            self.to(x, y);
        }
    }

    fn shape(font: &Font, c: char, size: f32) -> Shape {
        let mut shape = Shape::default();
        assert!(
            font.outline(font.glyph(c).unwrap(), size, &mut shape),
            "{c}"
        );
        assert_eq!(shape.contours, shape.closed);
        shape
    }

    #[test]
    fn glyphs_have_the_right_size_and_way_up() {
        let mut db = FontDb::bundled();
        let id = db.find(&TextStyle::default());
        let font = db.font(id);
        let h = shape(font, 'H', 100.0);
        let [left, top, right, bottom] = h.bounds();
        assert!(
            bottom.abs() < 0.1 && (top + font.metrics(100.0).cap_height).abs() < 0.6,
            "{:?}",
            h.bounds()
        );
        assert!(left > 0.0 && right < font.advance(font.glyph('H').unwrap(), 100.0));
        // Twice the size is twice as large.
        let twice = shape(font, 'H', 200.0).bounds();
        assert!((twice[2] - 2.0 * right).abs() < 0.01);
        assert_eq!(shape(font, 'o', 100.0).contours, 2);
        assert!(shape(font, 'g', 100.0).bounds()[3] > 10.0);
        assert!(!font.outline(font.glyph(' ').unwrap(), 100.0, &mut Shape::default()));
    }

    #[test]
    fn weight_makes_strokes_thicker() {
        let mut db = FontDb::bundled();
        let light = db.find(&TextStyle {
            weight: 300,
            ..TextStyle::default()
        });
        let bold = db.find(&TextStyle {
            weight: 800,
            ..TextStyle::default()
        });
        let ink = |id| shape(db.font(id), 'l', 100.0).area.abs();
        assert!(ink(bold) > 1.5 * ink(light));
    }

    #[test]
    fn synthetic_styles() {
        let model = read_fonts::model::Font::new(crate::assets::INTER, 0).unwrap();
        let setup = super::super::Setup {
            weight: 400,
            optical: 28,
            slant_axis: false,
            slanted: false,
            emboldened: false,
            named: false,
            signs: crate::font::Signs::Plain,
        };
        let plain = Font::new(&model, setup);
        let slanted = Font::new(
            &model,
            super::super::Setup {
                slanted: true,
                ..setup
            },
        );
        let bold = Font::new(
            &model,
            super::super::Setup {
                emboldened: true,
                ..setup
            },
        );

        let [_, top, right, _] = shape(&plain, 'l', 100.0).bounds();
        let slanted = shape(&slanted, 'l', 100.0).bounds();
        assert!(
            (slanted[2] - right - -top * SLANT).abs() < 0.1,
            "the top moves to the right"
        );

        // Strokes grow by the same amount everywhere, including around the hole of the o, which shrinks.
        for c in ['l', 'H', 'o', 'e', '8', 'W', '%', 'g'] {
            let (thin, thick) = (shape(&plain, c, 1000.0), shape(&bold, c, 1000.0));
            assert_eq!(thin.contours, thick.contours);
            let (a, b) = (thin.bounds(), thick.bounds());
            let grown = 1000.0 * EMBOLDEN;
            assert!(
                (b[2] - b[0] - (a[2] - a[0]) - grown).abs() < 12.0,
                "{c}: {a:?} {b:?}"
            );
            assert!(
                (b[3] - b[1] - (a[3] - a[1]) - grown).abs() < 12.0,
                "{c}: {a:?} {b:?}"
            );
            assert!(
                (a[0] - b[0]).abs() < 8.0,
                "{c} stays at the left: {a:?} {b:?}"
            );
            assert!(
                thick.area.abs() > thin.area.abs() * 1.05,
                "{c} has more ink"
            );
        }
        let l = plain.glyph('l').unwrap();
        assert!((bold.advance(l, 100.0) - plain.advance(l, 100.0) - 100.0 * EMBOLDEN).abs() < 1e-3);
    }

    #[test]
    fn a_machine_without_fonts_shows_boxes() {
        let mut shape = Shape::default();
        assert!(Font::none().outline(0, 16.0, &mut shape));
        assert_eq!(shape.contours, 2);
    }
}
