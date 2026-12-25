//! Borders whose sides look different from each other.

use crate::border;
use crate::geom::{Point, RRect, Rect};
use crate::paint::{Border, LineStyle, Side};
use crate::painter::Painter;
use crate::path::{FillRule, Path};

/// Paints a border side by side, with those that look alike in one go.
pub(crate) fn paint<P: Painter + ?Sized>(painter: &mut P, shape: &RRect, sides: &[Side; 4]) {
    let asked = Border {
        widths: sides.map(|side| side.width),
        style: LineStyle::Solid,
    };
    let Some(widths) = border::widths(shape, &asked) else {
        return;
    };
    let every = |test: &dyn Fn(usize) -> bool| [0, 1, 2, 3].map(test);
    let mut waiting = every(&|i| widths[i] > 0.0 && sides[i].color.a > 0);
    for first in 0..4 {
        if !waiting[first] {
            continue;
        }
        let Side { style, color, .. } = sides[first];
        let group = every(&|i| waiting[i] && (sides[i].style, sides[i].color) == (style, color));
        let border = Border { widths, style };
        if (0..4).all(|i| group[i] || widths[i] == 0.0) {
            return painter.border(shape, &border, &color.into());
        }
        waiting = every(&|i| waiting[i] && !group[i]);
        let parts = Parts {
            shape,
            widths,
            goes_on: every(&|i| {
                let hides = sides[i].color.a == 255 && sides[i].style == LineStyle::Solid;
                // Those of the same path only touch: where two parts of a path overlap, their edges count twice.
                widths[i] == 0.0 || (waiting[i] && hides)
            }),
        };
        let members = (0..4).filter(|&i| group[i]);
        let mut path = Path::new();
        if style == LineStyle::Solid && shape.is_rect() {
            if let (1, Some(whole)) = (members.clone().count(), parts.whole(first)) {
                painter.fill_rrect(&whole.into(), &color.into());
                continue;
            }
            members.for_each(|side| add(&mut path, &parts.straight(side)));
            painter.fill_path(&path, FillRule::NonZero, &color.into());
            continue;
        }
        let pixel = 1.0 / painter.current_transform().mean_scale();
        let pixel = if pixel.is_finite() { pixel } else { 0.0 };
        members.for_each(|side| add(&mut path, &parts.area(side, pixel)));
        painter.save();
        painter.clip_path(&path, FillRule::NonZero);
        painter.border(shape, &border, &color.into());
        painter.restore();
    }
}

fn add(path: &mut Path, points: &[Point]) {
    let [first, rest @ ..] = points else { return };
    path.move_to(*first);
    rest.iter().for_each(|p| path.line_to(*p));
    path.close();
}

/// How a border is divided. Everything about sides is in the order top, right, bottom, left.
struct Parts<'a> {
    shape: &'a RRect,
    widths: [f32; 4],
    /// Whether what is next to a side may be painted together with it. Sides that both end at the line between them let a little of what is behind
    /// them through, so one goes on under the other if that hides it.
    goes_on: [bool; 4],
}

/// One end of a side.
struct End {
    /// The corner of the box.
    outer: Point,
    /// From there to the corner of the inside.
    line: Point,
    /// Radii of the corner: along the side, and across it.
    radii: Point,
    /// The side continues below the one that it meets here.
    goes_on: bool,
    /// Direction along the side, away from it.
    out: Point,
}

impl Parts<'_> {
    /// Both ends of a side in clockwise order, and the direction out of the box.
    fn ends(&self, side: usize) -> ([End; 2], Point) {
        let r = &self.shape.rect;
        let corners = [
            Point::new(r.left, r.top),
            Point::new(r.right, r.top),
            Point::new(r.right, r.bottom),
            Point::new(r.left, r.bottom),
        ];
        let along = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        let along = along.map(|(x, y)| Point::new(x, y));
        // Clockwise, the direction out of a side is that of the side before.
        let away = along[(side + 3) % 4];
        let end = |corner: usize, other: usize, out: Point| {
            let radii = self.shape.radii[corner];
            End {
                outer: corners[corner],
                line: out * -self.widths[other] + away * -self.widths[side],
                radii: if side.is_multiple_of(2) {
                    radii
                } else {
                    Point::new(radii.y, radii.x)
                },
                goes_on: self.goes_on[other],
                out,
            }
        };
        let (before, after) = ((side + 3) % 4, (side + 1) % 4);
        let start = end(side, before, along[side] * -1.0);
        ([start, end(after, after, along[side])], away)
    }

    /// A side of a box without round corners.
    fn straight(&self, side: usize) -> [Point; 4] {
        let ([start, end], away) = self.ends(side);
        let inner = |end: &End| {
            let across = away * -self.widths[side];
            end.outer + if end.goes_on { across } else { end.line }
        };
        [start.outer, end.outer, inner(&end), inner(&start)]
    }

    /// The same, if that is a rectangle.
    fn whole(&self, side: usize) -> Option<Rect> {
        let ([start, end], _) = self.ends(side);
        let [a, _, b, _] = self.straight(side);
        (start.goes_on && end.goes_on).then(|| Rect {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        })
    }

    /// The part of a box in which a side is, a little larger where only the border itself says what its edge looks like.
    fn area(&self, side: usize, pixel: f32) -> [Point; 6] {
        let ([start, end], away) = self.ends(side);
        let [top, right, bottom, left] = self.widths;
        let r = &self.shape.rect;
        // A line between two points of what the border goes around cuts off nothing of the border.
        let is_open =
            self.shape.fits() && !self.shape.inset(top, right, bottom, left).rect.is_empty();
        let half = Point::new(r.width() * 0.5, r.height() * 0.5);
        let bounds = |end: &End| {
            let least = |x: f32, y: f32| {
                // Division by 0 is meant: a line that doesn't go into a direction never gets anywhere.
                (x / end.line.x.abs()).min(y / end.line.y.abs())
            };
            let length = end.line.length();
            let far = least(half.x, half.y);
            let far = if is_open {
                let Point { x, y } = end.radii;
                let radii = if side.is_multiple_of(2) {
                    least(x, y)
                } else {
                    least(y, x)
                };
                far.min(radii.max(1.0) + pixel / length)
            } else {
                far
            };
            // At a right angle to the line, out of the side.
            let turned = Point::new(-end.line.y, end.line.x) * (1.0 / length);
            let turned = if turned.x * end.out.x + turned.y * end.out.y < 0.0 {
                turned * -1.0
            } else {
                turned
            };
            let more = if end.goes_on {
                turned * pixel
            } else {
                Point::ZERO
            };
            [
                end.outer - end.line * (pixel / length) + more,
                end.outer + away * pixel,
                end.outer + end.line * far + more,
            ]
        };
        let [a, b, c] = bounds(&start);
        let [f, e, d] = bounds(&end);
        [a, b, e, f, d, c]
    }
}
