//! What a `Canvas` paints: lines as braille dots, eight in a cell, and areas as blocks.

use mosaic_paint::{
    Affine, Border, Canvas, Color, Computed, FillRule, IRect, Layer, Paint, Painter, Path, Pixmap,
    PlacedGlyph, Point, RRect, Rect, Renderer, Shadow, Stroke,
};
use mosaic_scene::{CellPainter, CellsDrawing, CellsText};

use super::dots::{ACROSS, DOWN};
use super::{Drawer, common};
use crate::grid::{Cell, text};

/// Px of a dot.
const DOT: f32 = 4.0;

/// From this thickness in dots on, a line is an area.
const THICK: f32 = 2.0;

/// Paints lines and small things into one picture, and larger ones into another. The third is black where an area is in
/// front of the lines that are there, and white where it is the other way round.
struct Split<'a> {
    lines: Canvas<'a>,
    areas: Canvas<'a>,
    order: Canvas<'a>,
    /// Where the drawing begins, in dots.
    start: Point,
}

impl<'a> Split<'a> {
    fn both(&mut self, f: impl Fn(&mut Canvas<'a>)) {
        f(&mut self.lines);
        f(&mut self.areas);
        f(&mut self.order);
    }

    /// Paints something where it belongs. The dots of a chart would get lost among areas.
    fn put(&mut self, bounds: &Rect, paint: &Paint<'_>, f: impl Fn(&mut Canvas<'a>, &Paint<'_>)) {
        let bounds = self.lines.current_transform().bounds(bounds);
        self.put_as(bounds.width().min(bounds.height()) < 2.5, paint, f);
    }

    fn put_as(
        &mut self,
        is_line: bool,
        paint: &Paint<'_>,
        f: impl Fn(&mut Canvas<'a>, &Paint<'_>),
    ) {
        if is_line {
            f(&mut self.lines, paint);
            f(&mut self.order, &Color::WHITE.into());
            return;
        }
        f(&mut self.areas, paint);
        if matches!(paint, Paint::Color(color) if color.a == 255) {
            f(&mut self.order, &Color::BLACK.into());
        }
    }

    /// A rectangle whose edges are between dots, unless it is turned. Half of a dot would be another color beside it.
    fn on_dots(&self, rect: &Rect) -> Rect {
        let m = self.lines.current_transform();
        if m.b != 0.0 || m.c != 0.0 || m.a <= 0.0 || m.d <= 0.0 {
            return *rect;
        }
        // Something thin is a line, and what is there is at least one step.
        let side = |from: f32, to: f32, scale: f32, by: f32, step: f32| {
            let on = |v: f32| ((v * scale + by) / step).round() * step;
            match (to - from) * scale < 1.0 {
                true => (from, to),
                false => {
                    let last = on(to).max(on(from) + step);
                    ((on(from) - by) / scale, (last - by) / scale)
                }
            }
        };
        let (left, right) = side(rect.left, rect.right, m.a, m.e, 1.0);
        let is_whole = |x: f32| (x * m.a + m.e).round() as i32 % ACROSS == 0;
        // Characters for a quarter of a cell are as wide as it. With other corners there would be horns.
        let step = if is_whole(left) && is_whole(right) {
            1.0
        } else {
            2.0
        };
        let (top, bottom) = side(rect.top, rect.bottom, m.d, m.f, step);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Moves a thin line that is level or upright, such as one of a grid, so that it fills one row of dots rather than half
    /// of two.
    fn to_dots(&self, bounds: &Rect, width: f32) -> Option<Affine> {
        let m = self.lines.current_transform();
        let is_turned = m.b != 0.0 || m.c != 0.0 || m.a == 0.0 || m.d == 0.0;
        if is_turned || width * m.mean_scale() > 1.5 {
            return None;
        }
        let from = m.apply(Point::new(bounds.left, bounds.top));
        let to = m.apply(Point::new(bounds.right, bounds.bottom));
        // One between two dots is in the first, so that one at the end of a chart is still in it.
        let by = |from: f32, to: f32, scale: f32, first: f32| match (from - to).abs() < 0.05 {
            true => ((from - 0.05).floor().max(first) + 0.5 - from) / scale,
            false => 0.0,
        };
        let x = by(from.x, to.x, m.a, self.start.x);
        let y = by(from.y, to.y, m.d, self.start.y);
        (x != 0.0 || y != 0.0).then(|| Affine::translate(x, y))
    }

    /// How large a dot is in what is painted now.
    fn dot(&self) -> f32 {
        1.0 / self.lines.current_transform().mean_scale().max(1e-3)
    }

    /// Lines are never thinner than a dot.
    fn thick(&self, width: f32) -> f32 {
        width.max(self.dot())
    }
}

impl Painter for Split<'_> {
    fn save(&mut self) {
        self.both(|c| c.save());
    }

    fn restore(&mut self) {
        self.both(|c| c.restore());
    }

    fn transform(&mut self, m: &Affine) {
        self.both(|c| c.transform(m));
    }

    fn current_transform(&self) -> Affine {
        self.lines.current_transform()
    }

    fn clip_bounds(&self) -> IRect {
        self.lines.clip_bounds()
    }

    fn clip_rrect(&mut self, shape: &RRect) {
        self.both(|c| c.clip_rrect(shape));
    }

    fn clip_path(&mut self, path: &Path, rule: FillRule) {
        self.both(|c| c.clip_path(path, rule));
    }

    fn fill_rrect(&mut self, shape: &RRect, paint: &Paint<'_>) {
        let mut shape = *shape;
        shape.rect = self.on_dots(&shape.rect);
        let dot = self.dot();
        if shape.radii.iter().all(|r| r.x <= dot && r.y <= dot) {
            // So small a corner looks like a mistake.
            shape = RRect::new(shape.rect, [0.0; 4]);
        }
        self.put(&shape.rect, paint, |c, paint| c.fill_rrect(&shape, paint));
    }

    // Drawings have no boxes with borders and shadows.
    fn border(&mut self, _: &RRect, _: &Border, _: &Paint<'_>) {}

    fn shadow(&mut self, _: &RRect, _: &Shadow) {}

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint<'_>) {
        // Such as a bar that is only round at its end.
        if let Some(rect) = path.as_rect(self.dot() * 1.01) {
            return self.fill_rrect(&RRect::new(rect, [0.0; 4]), paint);
        }
        self.put(&path.bounds(), paint, |c, paint| {
            c.fill_path(path, rule, paint)
        });
    }

    fn stroke_path(&mut self, path: &Path, stroke: &Stroke<'_>, paint: &Paint<'_>) {
        let stroke = Stroke {
            width: self.thick(stroke.width),
            ..*stroke
        };
        let is_line = stroke.width * self.lines.current_transform().mean_scale() < THICK;
        match self.to_dots(&path.bounds(), stroke.width) {
            Some(m) => self.put_as(is_line, paint, |c, paint| {
                c.save();
                c.transform(&m);
                c.stroke_path(path, &stroke, paint);
                c.restore();
            }),
            None => self.put_as(is_line, paint, |c, paint| {
                c.stroke_path(path, &stroke, paint)
            }),
        }
    }

    fn computed(&mut self, computed: &Computed<'_>) {
        self.areas.computed(computed);
    }

    // Letters are characters, and come separately.
    fn glyphs(&mut self, _: &[PlacedGlyph], _: &Paint<'_>) {}

    fn backdrop_blur(&mut self, _: &RRect, _: f32) {}

    fn push_layer(&mut self, layer: &Layer) {
        let layer = Layer {
            blur: 0.0,
            ..*layer
        };
        self.both(|c| c.push_layer(&layer));
    }

    fn pop_layer(&mut self) {
        self.both(|c| c.pop_layer());
    }
}

impl Drawer<'_> {
    pub(super) fn draw_drawing(&mut self, drawing: &mut CellsDrawing<'_>) {
        let part = common(&drawing.clip, &drawing.clip, self.grid.bounds());
        if part.is_empty() {
            return;
        }
        let size = (
            ((part.right - part.left) * ACROSS) as u32,
            ((part.bottom - part.top) * DOWN) as u32,
        );
        let [mut lines, mut areas, mut order] = [(); 3].map(|()| Pixmap::new(size.0, size.1));
        let bounds = lines.bounds();
        let [mut first, mut second, mut third] = [(); 3].map(|()| Renderer::new());
        let mut split = Split {
            lines: first.paint(&mut lines, bounds),
            areas: second.paint(&mut areas, bounds),
            order: third.paint(&mut order, bounds),
            start: Point::new(
                ((drawing.area.left - part.left) * ACROSS) as f32,
                ((drawing.area.top - part.top) * DOWN) as f32,
            ),
        };
        let mut to_dots = Affine::scale(1.0 / DOT, 1.0 / DOT);
        to_dots.e = -(part.left * ACROSS) as f32;
        to_dots.f = -(part.top * DOWN) as f32;
        split.transform(&to_dots);
        // Letters go over everything, so that they can be read.
        let mut texts: Vec<(i32, i32, Cell)> = Vec::new();
        drawing.paint(&mut split, &mut |line| self.write_apart(line, &mut texts));
        drop(split);
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                self.put_dots(x, y, part, [&lines, &areas, &order]);
            }
        }
        let mut texts = texts.into_iter().peekable();
        while let Some((x, y, cell)) = texts.next() {
            let is_rest =
                |(column, _, next): &(i32, i32, Cell)| *column == x + 1 && next.text == text::REST;
            let rest = texts.next_if(is_rest);
            self.grid.cut(y, x, x + 1 + i32::from(rest.is_some()));
            for (x, y, cell) in [Some((x, y, cell)), rest].into_iter().flatten() {
                if let Some(to) = self.grid.get_mut(x, y) {
                    *to = Cell { bg: to.bg, ..cell };
                }
            }
        }
    }

    /// Turns letters into cells without putting them anywhere yet.
    fn write_apart(&mut self, line: &CellsText<'_>, out: &mut Vec<(i32, i32, Cell)>) {
        let bounds = self.grid.bounds();
        if line.row < 0 || line.row >= bounds.bottom {
            return;
        }
        // The usual way, into a row that is put back afterwards.
        let before = self.grid.row(line.row, 0, bounds.right).to_vec();
        let row = self.grid.row_mut(line.row, 0, bounds.right);
        row.iter_mut().for_each(|cell| cell.text = text::BLANK);
        self.text(line);
        let row = self.grid.row_mut(line.row, 0, bounds.right);
        for (x, (cell, old)) in (0..).zip(row.iter_mut().zip(before)) {
            if cell.text != text::BLANK {
                out.push((x, line.row, *cell));
            }
            *cell = old;
        }
    }
}
