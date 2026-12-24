//! Borders along the inside of rounded rectangles.

use crate::geom::{Affine, IRect, Point, RRect};
use crate::paint::{Border, Cap, Join, LineStyle, Stroke};
use crate::path::{Outline, Path, TOLERANCE, outline_rrect};
use crate::stroke::{MAX_DASHES, StrokeBuf, Stroker};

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
    m: &Affine,
    arc: &mut Vec<Point>,
    out: &mut dyn Outline,
) {
    outline_rrect(shape, m, false, arc, out);
    let inner = shape.inset(top, right, bottom, left);
    if !inner.rect.is_empty() {
        outline_rrect(&inner, m, true, arc, out);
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
        dashed(
            &path,
            width,
            length(&middle),
            true,
            style,
            m,
            area,
            buf,
            out,
        );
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
        let length = (to - from).length();
        // Also skips lengths that are not numbers.
        if !(width > 0.0 && length > 0.0) {
            continue;
        }
        if !round(width, style) {
            straight(from, to, width, style, m, out);
            continue;
        }
        // Dots are drawn around points, half their size from the corners.
        let inset = (to - from) * (width.min(length) * 0.5 / length);
        let mut path = Path::new();
        path.move_to(from + inset);
        path.line_to(to - inset);
        let length = (length - 2.0 * inset.length()).max(0.0);
        dashed(&path, width, length, false, style, m, area, buf, out);
    }
}

/// Dots of narrow borders are squares, which look sharper.
fn round(width: f32, style: LineStyle) -> bool {
    style == LineStyle::Dotted && width > 3.0
}

/// Lengths of dashes and gaps before they are adjusted to the length of a line. The proportions are those that browsers
/// use.
fn pattern(width: f32, style: LineStyle) -> (f32, f32) {
    match style {
        LineStyle::Dotted if round(width, style) => (0.0, 2.0 * width),
        LineStyle::Dotted => (width, width),
        _ if width >= 3.0 => (2.0 * width, width),
        _ => (3.0 * width, 2.0 * width),
    }
}

/// The gap closest to `gap` that gives a whole number of dashes. A line that isn't closed starts and ends with a dash.
fn even_gap(length: f32, dash: f32, gap: f32, closed: bool) -> Option<f32> {
    let extra = if closed { 0.0 } else { gap };
    let few = ((length + extra) / (dash + gap)).floor();
    let gap_for = |dashes: f32| {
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
    out: &mut dyn Outline,
) {
    let length = (to - from).length();
    let along = (to - from) * (1.0 / length);
    let side = Point::new(-along.y, along.x) * (width * 0.5);
    let (dash, gap) = pattern(width, style);
    let gap = even_gap(length, dash, gap, false).unwrap_or(length);
    // Dashes start and end between pixels if they can, because blurry ones all look different.
    let device = m.apply(from + along) - m.apply(from);
    let scale = device.length();
    let snap = m.is_upright() && dash * scale >= 0.999;
    let (horizontal, origin) = (device.x != 0.0, m.apply(from));
    let edge = |at: f32| {
        let p = m.apply(from + along * at);
        if !snap {
            return p;
        }
        // Where the gaps between tiny dots have to be adjusted, that is less visible in a corner than in the middle.
        let half = if dash * scale < 1.5 { 0.01 } else { 0.5 };
        let round = |v: f32| (v + half).floor();
        if horizontal {
            Point::new(round(p.x), origin.y)
        } else {
            Point::new(origin.x, round(p.y))
        }
    };
    let side = m.apply(from + side) - origin;
    let count = ((length + gap) / (dash + gap) + 0.5).floor();
    let (dash, count) = if count < MAX_DASHES {
        (dash, count as i32)
    } else {
        (length, 1)
    };
    for i in 0..count {
        let at = i as f32 * (dash + gap);
        let (a, b) = (edge(at), edge((at + dash).min(length)));
        out.start(a - side);
        out.line(b - side, false);
        out.line(b + side, false);
        out.line(a + side, false);
        out.end(true);
    }
}

/// Dashes or dots along any path.
#[allow(clippy::too_many_arguments)]
fn dashed(
    path: &Path,
    width: f32,
    length: f32,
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
        pattern = [dash, if closed { gap } else { gap * 0.9999 }];
        &pattern[..]
    } else if round {
        pattern = [0.0, 2.0 * length + width];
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
    let tolerance = TOLERANCE / m.max_scale().max(1e-6);
    let mut stroker = Stroker::new(&stroke, m, area, buf, out);
    path.flatten(&Affine::IDENTITY, tolerance, &mut stroker);
}

/// Length of the outline of a rounded rectangle.
fn length(shape: &RRect) -> f32 {
    let mut sum = 2.0 * (shape.rect.width() + shape.rect.height());
    for r in shape.radii {
        // Ramanujan's approximation for a quarter of an ellipse instead of the two sides of its corner.
        let (a, b) = (r.x, r.y);
        let root = ((3.0 * a + b) * (a + 3.0 * b)).sqrt();
        sum += std::f32::consts::FRAC_PI_4 * (3.0 * (a + b) - root) - a - b;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;

    #[test]
    fn lengths() {
        let square = RRect::from(Rect::new(0.0, 0.0, 30.0, 20.0));
        assert_eq!(length(&square), 100.0);
        let circle = RRect::circle(Point::new(5.0, 5.0), 10.0);
        assert!((length(&circle) - std::f32::consts::TAU * 10.0).abs() < 1e-3);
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
