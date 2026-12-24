//! Borders along the inside of rounded rectangles.

use crate::geom::{Affine, IRect, Point, RRect};
use crate::paint::{Border, Cap, Join, LineStyle, Stroke};
use crate::path::{Arc, Outline, Path, outline_rrect};
use crate::stroke::{MANY_DASHES, StrokeBuf, Stroker};
use crate::wide::{Map, Pos};

/// Border widths that make sense, or nothing if there is nothing to draw.
pub(crate) fn widths(border: &Border) -> Option<[f32; 4]> {
    // `max` also replaces what is not a number.
    let widths = border.widths.map(|w| w.max(0.0));
    widths.iter().any(|w| *w > 0.0).then_some(widths)
}

/// The shape between the outside and the inside of a border, for the non-zero rule.
pub(crate) fn outline_ring(
    shape: &RRect,
    [top, right, bottom, left]: [f32; 4],
    scale: f64,
    arc: &mut Arc,
    out: &mut dyn Outline,
) {
    outline_rrect(shape, scale, false, arc, out);
    let inner = shape.inset(top, right, bottom, left);
    if !inner.rect.is_empty() {
        outline_rrect(&inner, scale, true, arc, out);
    }
}

/// Whether each side has to be drawn on its own: with [`outline_dashes`] for its width, inside the ring and
/// [`side_area`].
pub(crate) fn varies(shape: &RRect, widths: [f32; 4]) -> bool {
    !shape.is_rect() && widths != [widths[0]; 4]
}

/// The part of a box that belongs to one of its sides: a trapezoid whose slanted lines go through the inner corners.
pub(crate) fn side_area(shape: &RRect, widths: [f32; 4], side: usize) -> [Point; 4] {
    let r = shape.rect;
    let [top, right, bottom, left] = widths;
    // From a corner through the corner of the inside, until halfway across the box.
    let line = |x: f32, y: f32, dx: f32, dy: f32| {
        let far = (r.width() * 0.5 / dx.abs()).min(r.height() * 0.5 / dy.abs());
        let far = if far.is_finite() { far } else { 0.0 };
        let p = Point::new(x, y);
        (p, p + Point::new(dx, dy) * far)
    };
    let corners = [
        line(r.left, r.top, left, top),
        line(r.right, r.top, -right, top),
        line(r.right, r.bottom, -right, -bottom),
        line(r.left, r.bottom, left, -bottom),
    ];
    let (a, b) = (corners[side % 4], corners[(side + 1) % 4]);
    [a.0, b.0, b.1, a.1]
}

/// The dashes or dots of a border, for the non-zero rule. For a rounded shape, `width` is that of the side, and the
/// line goes all around.
#[allow(clippy::too_many_arguments)]
pub(crate) fn outline_dashes(
    shape: &RRect,
    widths: [f32; 4],
    width: f32,
    style: LineStyle,
    m: &Affine,
    area: &IRect,
    buf: &mut StrokeBuf,
    out: &mut dyn Outline,
) {
    let [top, right, bottom, left] = widths;
    let middle = shape.inset(top * 0.5, right * 0.5, bottom * 0.5, left * 0.5);
    let r = middle.rect;
    if !shape.is_rect() {
        let mut path = Path::new();
        path.rrect(&middle);
        let length = length(&middle, &path, m);
        dashed(&path, width, length, true, style, m, area, buf, out);
        return;
    }
    // One line per side, from corner to corner, so that corners are always covered.
    let o = shape.rect;
    let p = Point::new;
    let sides = [
        (top, p(o.left, r.top), p(o.right, r.top)),
        (right, p(r.right, o.top), p(r.right, o.bottom)),
        (bottom, p(o.left, r.bottom), p(o.right, r.bottom)),
        (left, p(r.left, o.top), p(r.left, o.bottom)),
    ];
    for (width, from, to) in sides {
        let length = (Pos::from(to) - Pos::from(from)).length();
        // Also skips lengths that are not numbers.
        if !(width > 0.0 && length > 0.0 && length.is_finite()) {
            continue;
        }
        if !round(width, style) {
            straight(from, to, width, style, m, area, out);
            continue;
        }
        // Dots are drawn around points, half their size from the corners.
        let inset = (to - from) * (width.min(length as f32) * 0.5 / length as f32);
        let mut path = Path::new();
        path.move_to(from + inset);
        path.line_to(to - inset);
        let length = (length - f64::from(width)).max(0.0);
        dashed(&path, width, length, false, style, m, area, buf, out);
    }
}

/// Dots of narrow borders are squares, which look sharper.
fn round(width: f32, style: LineStyle) -> bool {
    style == LineStyle::Dotted && width > 3.0
}

/// Lengths of dashes and gaps before they are adjusted to the length of a line. The proportions are those that browsers
/// use.
fn pattern(width: f32, style: LineStyle) -> (f64, f64) {
    let w = f64::from(width);
    match style {
        LineStyle::Dotted if round(width, style) => (0.0, 2.0 * w),
        LineStyle::Dotted => (w, w),
        _ if width >= 3.0 => (2.0 * w, w),
        _ => (3.0 * w, 2.0 * w),
    }
}

/// The gap closest to `gap` that gives a whole number of dashes. A line that isn't closed starts and ends with a dash.
fn even_gap(length: f64, dash: f64, gap: f64, closed: bool) -> Option<f64> {
    let extra = if closed { 0.0 } else { gap };
    let few = ((length + extra) / (dash + gap)).floor();
    let gap_for = |dashes: f64| {
        let gaps = if closed { dashes } else { dashes - 1.0 };
        (gaps >= 1.0).then(|| (length - dashes * dash) / gaps)
    };
    let wide = gap_for(few);
    let narrow = gap_for(few + 1.0).filter(|g| *g > 0.0);
    match (wide, narrow) {
        (Some(w), Some(n)) if (w - gap).abs() < (n - gap).abs() => Some(w),
        (w, n) => n.or(w),
    }
}

/// Dashes along a line that is horizontal or vertical before the transform.
fn straight(
    from: Point,
    to: Point,
    width: f32,
    style: LineStyle,
    m: &Affine,
    area: &IRect,
    out: &mut dyn Outline,
) {
    let map = Map::new(m);
    let (from, to) = (Pos::from(from), Pos::from(to));
    let length = (to - from).length();
    let along = (to - from) * (1.0 / length);
    let side = Pos::new(-along.y, along.x) * (f64::from(width) * 0.5);
    let (dash, gap) = pattern(width, style);
    let gap = even_gap(length, dash, gap, false).unwrap_or(length);
    let period = dash + gap;
    // How a step along the line changes the coordinate in which it goes, or the one in which it goes farther.
    let device = map.turn(along);
    let is_horizontal = device.x.abs() >= device.y.abs();
    let origin = map.apply(from);
    let (start, scale, low, high) = if is_horizontal {
        (origin.x, device.x, area.left, area.right)
    } else {
        (origin.y, device.y, area.top, area.bottom)
    };
    // Dashes start and end between pixels if they can, because blurry ones all look different.
    let snap = m.is_upright() && dash * scale >= 0.999;
    // Where the gaps between tiny dots have to be adjusted, that is less visible in a corner than in the middle.
    let half = if dash * scale < 1.5 { 0.01 } else { 0.5 };
    let edge = |at: f64| {
        let at = if snap {
            ((start + at * scale + half).floor() - start) / scale
        } else {
            at
        };
        from + along * at
    };
    let mut add = |from: Pos, to: Pos| {
        out.start(from - side);
        out.line(to - side, false);
        out.line(to + side, false);
        out.line(from + side, false);
        out.end(true);
    };
    let count = ((length + gap) / period + 0.5).floor();
    if count > MANY_DASHES && period * device.length() < 1.0 || !scale.is_normal() {
        return add(from, to);
    }
    // Those that can be seen, and a few more: the slant of a thick line may bring its ends closer.
    let reach = f64::from(width) * map.scale() + 2.0 + 2.0 * period * scale.abs();
    let (a, b) = (
        (f64::from(low) - reach - start) / (period * scale),
        (f64::from(high) + reach - start) / (period * scale),
    );
    let first = a.min(b).floor().max(0.0);
    let end = (a.max(b).ceil() + 1.0).min(count);
    let mut i = first;
    while i < end {
        let at = i * period;
        add(edge(at), edge((at + dash).min(length)));
        i += 1.0;
    }
}

/// Dashes or dots along any path.
#[allow(clippy::too_many_arguments)]
fn dashed(
    path: &Path,
    width: f32,
    length: f64,
    closed: bool,
    style: LineStyle,
    m: &Affine,
    area: &IRect,
    buf: &mut StrokeBuf,
    out: &mut dyn Outline,
) {
    let round = round(width, style);
    let (dash, gap) = pattern(width, style);
    let pattern;
    let pattern = if let Some(gap) = even_gap(length, dash, gap, closed) {
        // A little less for an open line, so that rounding doesn't lose the last dot.
        pattern = [dash, if closed { gap } else { gap * 0.99999 }].map(|v| v as f32);
        &pattern[..]
    } else if round {
        pattern = [0.0, 2.0 * length as f32 + width];
        &pattern[..]
    } else {
        &[]
    };
    let stroke = Stroke {
        cap: if round { Cap::Round } else { Cap::Butt },
        join: Join::Miter,
        dash: pattern,
        ..Stroke::new(width)
    };
    let mut stroker = Stroker::new(&stroke, m, area, buf, out);
    path.flatten(&Map::new(m), &mut stroker);
}

/// Length of the outline of a rounded rectangle, which is also given as a path.
fn length(shape: &RRect, path: &Path, m: &Affine) -> f64 {
    if !shape.fits() {
        let mut sum = Length::default();
        path.flatten(&Map::new(m), &mut sum);
        return sum.length;
    }
    let [left, top, right, bottom] =
        [shape.rect.left, shape.rect.top, shape.rect.right, shape.rect.bottom].map(f64::from);
    let mut sum = 2.0 * (right - left + bottom - top);
    for r in shape.radii {
        // Ramanujan's approximation for a quarter of an ellipse instead of the two sides of its corner.
        let (a, b) = (f64::from(r.x), f64::from(r.y));
        let root = ((3.0 * a + b) * (a + 3.0 * b)).sqrt();
        sum += std::f64::consts::FRAC_PI_4 * (3.0 * (a + b) - root) - a - b;
    }
    sum
}

/// Adds up the lengths of lines.
#[derive(Default)]
struct Length {
    start: Pos,
    last: Pos,
    length: f64,
}

impl Outline for Length {
    fn start(&mut self, p: Pos) {
        (self.start, self.last) = (p, p);
    }

    fn line(&mut self, p: Pos, _smooth: bool) {
        self.length += (p - self.last).length();
        self.last = p;
    }

    fn end(&mut self, closed: bool) {
        if closed {
            self.line(self.start, false);
        }
    }

    fn is_hidden(&self, _: Pos, _: Pos, _: f64) -> bool {
        false
    }

    fn most_lines(&self) -> f64 {
        8192.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;

    #[test]
    fn lengths() {
        let length = |shape: &RRect| {
            let mut path = Path::new();
            path.rrect(shape);
            length(shape, &path, &Affine::IDENTITY)
        };
        let square = RRect::from(Rect::new(0.0, 0.0, 30.0, 20.0));
        assert_eq!(length(&square), 100.0);
        let circle = RRect::circle(Point::new(5.0, 5.0), 10.0);
        assert!((length(&circle) - std::f64::consts::TAU * 10.0).abs() < 1e-3);
        // The right side cuts off a third of the corner, and the lower side starts where it does.
        let part = RRect {
            rect: Rect::new(0.0, 0.0, 50.0, 100.0),
            radii: [Point::new(100.0, 100.0), Point::ZERO, Point::ZERO, Point::ZERO],
        };
        let sides = 50.0 + 7500.0_f64.sqrt();
        let arc = std::f64::consts::TAU * 100.0 / 6.0;
        assert!((length(&part) - sides - arc).abs() < 0.02);
    }

    #[test]
    fn gaps() {
        // 30 dashes and 29 gaps, or 31 and 30.
        assert_eq!(even_gap(60.0, 1.0, 1.0, false), Some(29.0 / 30.0));
        assert_eq!(even_gap(40.0, 8.0, 4.0, false), Some(8.0 / 3.0));
        assert_eq!(even_gap(100.0, 6.0, 4.0, true), Some(4.0));
        // Too short for a gap.
        assert_eq!(even_gap(5.0, 8.0, 4.0, false), None);
        assert_eq!(even_gap(0.0, 0.0, 8.0, false), None);
    }

    #[test]
    fn areas_of_sides() {
        let shape = RRect::uniform(Rect::new(0.0, 0.0, 60.0, 40.0), 9.0);
        let p = Point::new;
        let widths = [4.0, 8.0, 4.0, 0.0];
        let area = side_area(&shape, widths, 0);
        assert_eq!(
            area,
            [p(0.0, 0.0), p(60.0, 0.0), p(30.0, 15.0), p(0.0, 20.0)]
        );
        let area = side_area(&shape, widths, 1);
        assert_eq!(
            area,
            [p(60.0, 0.0), p(60.0, 40.0), p(30.0, 25.0), p(30.0, 15.0)]
        );
        // A corner without any border.
        assert_eq!(side_area(&shape, [0.0; 4], 2)[2], p(0.0, 40.0));
    }

    #[test]
    fn useless_widths() {
        let border = |widths| Border {
            widths,
            ..Border::default()
        };
        assert_eq!(widths(&border([0.0, -1.0, f32::NAN, 0.0])), None);
        assert_eq!(
            widths(&border([1.0, -1.0, f32::NAN, 0.0])),
            Some([1.0, 0.0, 0.0, 0.0])
        );
    }
}
