//! The coverage of shapes, for renderers that mix the colors elsewhere, such as on a GPU.
//!
//! What this passes on is exactly what [`Canvas`](crate::Canvas) uses.

use crate::border::{self, Limits};
use crate::geom::{Affine, IRect, RRect, Rect};
use crate::kernels::Kernels;
use crate::mask::{Clip, Clipped, RowBuf};
use crate::paint::{Border, LineStyle, Stroke};
use crate::path::{Arc, FillRule, Outline, Path, outline_rrect};
use crate::raster::{Cover, Raster, Run, Sink};
use crate::stroke::{self, StrokeBuf, Stroker};
use crate::wide::{Map, Pos};

pub use crate::shadow::{BlurredBox, Part};

/// How much of some pixels a shape covers.
#[derive(Clone, Copy, Debug)]
pub struct Span<'a> {
    /// The pixels.
    pub area: IRect,
    /// The coverage of all of them, if `bytes` is empty.
    pub cover: u8,
    /// The coverage of each pixel of a row, the same for all rows.
    pub bytes: &'a [u8],
}

/// Computes coverage. Keeps its memory from one shape to the next.
///
/// All functions pass on what is inside `area`, from top to bottom and without overlap. Pixels that are left out aren't
/// covered.
#[derive(Default)]
pub struct Coverage {
    raster: Raster,
    arc: Arc,
    stroke: StrokeBuf,
    row: RowBuf,
}

/// Passes on runs as spans.
struct Spans<'a>(&'a mut dyn FnMut(Span));

impl Sink for Spans<'_> {
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
        for run in runs {
            let (cover, bytes) = match run.cover {
                Cover::Even(v) => (v, &[][..]),
                Cover::Bytes(_) => (0, run.bytes(bytes).unwrap_or_default()),
            };
            let area = IRect {
                left: run.x0,
                top: y0,
                right: run.x1,
                bottom: y1,
            };
            (self.0)(Span { area, cover, bytes });
        }
    }
}

impl Coverage {
    /// Makes one.
    pub fn new() -> Self {
        Self::default()
    }

    /// A filled path after a transform.
    pub fn fill(
        &mut self,
        path: &Path,
        rule: FillRule,
        m: &Affine,
        area: IRect,
        out: &mut dyn FnMut(Span),
    ) {
        self.raster.begin(area, m);
        path.flatten(&Map::new(m), &mut self.raster);
        self.raster.finish(rule, &mut Spans(out));
    }

    /// A line along a path after a transform.
    pub fn stroke(
        &mut self,
        path: &Path,
        stroke: &Stroke,
        m: &Affine,
        area: IRect,
        out: &mut dyn FnMut(Span),
    ) {
        self.raster.begin(area, m);
        let mut stroker = Stroker::new(stroke, m, &area, &mut self.stroke, &mut self.raster);
        path.flatten(&Map::new(m), &mut stroker);
        self.raster.finish(FillRule::NonZero, &mut Spans(out));
    }

    /// Everything that a line along a path may touch, before the transform.
    pub fn stroke_bounds(path: &Path, stroke: &Stroke) -> Rect {
        let r = stroke::reach(stroke);
        path.bounds().inset(-r, -r, -r, -r)
    }

    /// How many parts a border has that are painted one over the other.
    pub fn border_parts(shape: &RRect, border: &Border) -> usize {
        match border::widths(shape, border) {
            None => 0,
            Some(_) if border.style == LineStyle::Solid => 1,
            Some(widths) => match border::limits(shape, widths) {
                Limits::Sides => 4,
                _ => 1,
            },
        }
    }

    /// One part of a border along the inside of a rounded rectangle after a transform.
    pub fn border(
        &mut self,
        shape: &RRect,
        border: &Border,
        part: usize,
        m: &Affine,
        area: IRect,
        out: &mut dyn FnMut(Span),
    ) {
        let Some(widths) = border::widths(shape, border) else {
            return;
        };
        let Self {
            raster,
            arc,
            stroke,
            row,
        } = self;
        if border.style == LineStyle::Solid {
            raster.begin(area, m);
            border::outline_ring(shape, widths, Map::new(m).scale(), arc, raster);
            raster.finish(FillRule::NonZero, &mut Spans(out));
            return;
        }
        let mut dashes = |raster: &mut Raster, width: f32, area: IRect, sink: &mut dyn Sink| {
            raster.begin(area, m);
            border::outline_dashes(shape, widths, width, border.style, m, &area, stroke, raster);
            raster.finish(FillRule::NonZero, sink);
        };
        let limits = border::limits(shape, widths);
        if limits == Limits::None {
            dashes(raster, widths[0], area, &mut Spans(out));
            return;
        }
        let width = widths[part % 4];
        if width <= 0.0 {
            return;
        }
        let k = Kernels::best();
        let mut clip = Clip::rect(area);
        if limits == Limits::Sides {
            clip.intersect_shape(k, |area, sink| {
                raster.begin(area, m);
                let [first, rest @ ..] = border::side_area(shape, widths, part);
                raster.start(Pos::from(first));
                for p in rest {
                    raster.line(Pos::from(p), false);
                }
                raster.end(true);
                raster.finish(FillRule::NonZero, sink);
            });
        }
        clip.intersect_shape(k, |area, sink| {
            raster.begin(area, m);
            border::outline_ring(shape, widths, Map::new(m).scale(), arc, raster);
            raster.finish(FillRule::NonZero, sink);
        });
        let area = clip.bounds;
        if area.is_empty() {
            return;
        }
        let mut spans = Spans(out);
        match clip.mask(&area) {
            None => dashes(raster, width, area, &mut spans),
            Some(mask) => {
                let mut clipped = Clipped {
                    k,
                    mask,
                    invert: false,
                    row: std::mem::take(row),
                    out: &mut spans,
                };
                dashes(raster, width, area, &mut clipped);
                *row = clipped.row;
            }
        }
    }

    /// A filled rounded rectangle after a transform.
    pub fn rrect(&mut self, shape: &RRect, m: &Affine, area: IRect, out: &mut dyn FnMut(Span)) {
        self.raster.begin(area, m);
        outline_rrect(
            shape,
            Map::new(m).scale(),
            false,
            &mut self.arc,
            &mut self.raster,
        );
        self.raster.finish(FillRule::NonZero, &mut Spans(out));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Paint, Painter, Pixmap, Point, Renderer};

    /// Spans added up in a picture of white on black.
    fn picture(area: IRect, draw: impl FnOnce(&mut dyn FnMut(Span))) -> Vec<u8> {
        let mut out = vec![0; area.width() * area.height()];
        draw(&mut |span| {
            assert!(area.contains(&span.area) && !span.area.is_empty());
            for y in span.area.top..span.area.bottom {
                for x in span.area.left..span.area.right {
                    let at = (y - area.top) as usize * area.width() + (x - area.left) as usize;
                    let i = (x - span.area.left) as usize;
                    assert_eq!(out[at], 0);
                    out[at] = span.bytes.get(i).copied().unwrap_or(span.cover);
                }
            }
        });
        out
    }

    fn painted(area: IRect, draw: impl FnOnce(&mut dyn Painter)) -> Vec<u8> {
        let mut pixmap = Pixmap::new(area.right as u32, area.bottom as u32);
        draw(&mut Renderer::new().paint(&mut pixmap, area));
        (area.top..area.bottom)
            .flat_map(|y| (area.left..area.right).map(move |x| (x, y)))
            .map(|(x, y)| (pixmap.get(x, y) >> 24) as u8)
            .collect()
    }

    #[test]
    fn coverage_is_what_the_renderer_paints() {
        let area = IRect::new(3, 5, 90, 70);
        let m = Affine::translate(4.0, 2.5).then_inner(&Affine::rotate(8.0));
        let white: Paint = Color::WHITE.into();
        let mut c = Coverage::new();
        let mut path = Path::new();
        path.circle(Point::new(40.0, 40.0), 28.0);
        path.circle(Point::new(50.0, 30.0), 20.0);
        for rule in [FillRule::NonZero, FillRule::EvenOdd] {
            let ours = picture(area, |out| c.fill(&path, rule, &m, area, out));
            let theirs = painted(area, |p| {
                p.transform(&m);
                p.fill_path(&path, rule, &white);
            });
            assert_eq!(ours, theirs);
        }
        let stroke = Stroke {
            dash: &[7.0, 3.0],
            ..Stroke::new(4.0)
        };
        let ours = picture(area, |out| c.stroke(&path, &stroke, &m, area, out));
        let theirs = painted(area, |p| {
            p.transform(&m);
            p.stroke_path(&path, &stroke, &white);
        });
        assert_eq!(ours, theirs);

        let shape = RRect::uniform(Rect::new(10.0, 5.0, 60.0, 50.0), 12.0);
        let ours = picture(area, |out| c.rrect(&shape, &m, area, out));
        let theirs = painted(area, |p| {
            p.transform(&m);
            p.fill_rrect(&shape, &white);
        });
        assert_eq!(ours, theirs);
        for style in [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted] {
            for widths in [[5.0; 4], [5.0, 2.0, 8.0, 0.0]] {
                let border = Border { widths, style };
                let parts = Coverage::border_parts(&shape, &border);
                assert!(parts == 1 || (parts == 4 && style != LineStyle::Solid));
                let mut ours = vec![0; area.width() * area.height()];
                for part in 0..parts {
                    let one = picture(area, |out| c.border(&shape, &border, part, &m, area, out));
                    for (a, b) in ours.iter_mut().zip(one) {
                        *a = crate::kernels::over_px(
                            u32::from_le_bytes([*a; 4]),
                            u32::from_le_bytes([b; 4]),
                        ) as u8;
                    }
                }
                let theirs = painted(area, |p| {
                    p.transform(&m);
                    p.border(&shape, &border, &white);
                });
                assert_eq!(ours, theirs, "{border:?}");
            }
        }
        let nothing = Border::solid(0.0);
        assert_eq!(Coverage::border_parts(&shape, &nothing), 0);
    }
}
