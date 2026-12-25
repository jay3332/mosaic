//! Painting with several threads.

use std::sync::{Mutex, PoisonError};

use crate::canvas::Renderer;
use crate::computed::Computed;
use crate::geom::{Affine, IRect, RRect};
use crate::glyph::PlacedGlyph;
use crate::kernels::Kernels;
use crate::paint::{Border, Layer, Paint, Shadow, Stroke};
use crate::painter::Painter;
use crate::path::{FillRule, Path};
use crate::pixmap::Pixmap;

/// Bands lower than this cost more in repeated work than they save.
const MIN_BAND: usize = 32;

/// A renderer that splits pictures into horizontal bands and paints them at the same time.
///
/// Every band repeats all calls, but skips what is outside of it. This pays off for large areas with gradients, blurs
/// or many layers; starting threads takes about as long as painting a few simple boxes. The pixels are the same as
/// those of a single [`Renderer`].
pub struct ParallelRenderer {
    renderers: Vec<Renderer>,
}

/// The pixels of some whole rows, and which rows those are.
struct Band<'a> {
    pixels: &'a mut [u32],
    bounds: IRect,
}

impl ParallelRenderer {
    /// A renderer that uses at most this many threads, including the one that calls it.
    pub fn new(threads: usize) -> Self {
        Self::with_kernels(threads, Kernels::best())
    }

    /// Like `new`, with certain kernels.
    pub fn with_kernels(threads: usize, k: &'static Kernels) -> Self {
        let renderer = |_| Renderer::with_kernels(k);
        Self {
            renderers: (0..threads.max(1)).map(renderer).collect(),
        }
    }

    /// Paints the part of a picture inside `area` by calling `draw` for every band, which must do the same each time.
    ///
    /// If anything uses [`Painter::backdrop_blur`] or an effect, which look at pixels painted before, a single thread paints
    /// everything except what functions compute. To find that out, `draw` is called once more with a painter that does nothing.
    pub fn paint(
        &mut self,
        pixmap: &mut Pixmap,
        area: IRect,
        draw: &(dyn Fn(&mut dyn Painter) + Sync),
    ) {
        let bounds = pixmap.bounds();
        let area = area.intersect(&bounds);
        let threads = self.renderers.len();
        // More bands than threads, because some have more to do than others.
        let height = area.height().div_ceil(threads * 3).max(MIN_BAND);
        let alone = threads == 1 || area.height() <= height || {
            let mut probe = Probe::new(area);
            draw(&mut probe);
            probe.looks_back
        };
        if alone {
            if let Some(first) = self.renderers.first_mut() {
                first.threads = threads;
                draw(&mut first.paint(pixmap, area));
                first.threads = 1;
            }
            return;
        }
        let width = bounds.width();
        let rows =
            &mut pixmap.pixels_mut()[area.top as usize * width..area.bottom as usize * width];
        let bands: Vec<Band> = rows
            .chunks_mut(height * width)
            .zip((area.top..).step_by(height))
            .map(|(pixels, top)| Band {
                bounds: IRect::new(0, top, width as i32, (pixels.len() / width) as i32),
                pixels,
            })
            .collect();
        // Every thread takes the next band until none is left. If the system can't start more threads, those that are
        // there do more.
        let bands = Mutex::new(bands.into_iter());
        let work = |renderer: &mut Renderer| {
            loop {
                let next = bands.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some(band) = next else { return };
                draw(&mut renderer.paint_rows(band.pixels, band.bounds, area));
            }
        };
        let Some((own, others)) = self.renderers.split_first_mut() else {
            return;
        };
        std::thread::scope(|scope| {
            for renderer in others {
                let thread = std::thread::Builder::new().name("mosaic paint".into());
                if thread.spawn_scoped(scope, || work(renderer)).is_err() {
                    break;
                }
            }
            work(own);
        });
    }
}

/// Finds out whether pixels painted before are used.
struct Probe {
    area: IRect,
    m: Affine,
    saved: Vec<Affine>,
    /// Number of saved transforms at the start of each layer.
    layers: Vec<usize>,
    looks_back: bool,
}

impl Probe {
    fn new(area: IRect) -> Self {
        Self {
            area,
            m: Affine::IDENTITY,
            saved: Vec::new(),
            layers: Vec::new(),
            looks_back: false,
        }
    }
}

impl Painter for Probe {
    fn save(&mut self) {
        self.saved.push(self.m);
    }

    fn restore(&mut self) {
        if self.saved.len() > self.layers.last().copied().unwrap_or(0) {
            self.m = self.saved.pop().unwrap_or(self.m);
        }
    }

    fn transform(&mut self, m: &Affine) {
        self.m = self.m.then_inner(m);
    }

    fn current_transform(&self) -> Affine {
        self.m
    }

    fn clip_bounds(&self) -> IRect {
        self.area
    }

    fn clip_rrect(&mut self, _: &RRect) {}

    fn clip_path(&mut self, _: &Path, _: FillRule) {}

    fn fill_rrect(&mut self, _: &RRect, _: &Paint) {}

    fn border(&mut self, _: &RRect, _: &Border, _: &Paint) {}

    fn shadow(&mut self, _: &RRect, _: &Shadow) {}

    fn fill_path(&mut self, _: &Path, _: FillRule, _: &Paint) {}

    fn stroke_path(&mut self, _: &Path, _: &Stroke, _: &Paint) {}

    fn glyphs(&mut self, _: &[PlacedGlyph], _: &Paint) {}

    fn backdrop_blur(&mut self, _: &RRect, _: f32) {
        self.looks_back = true;
    }

    fn computed(&mut self, computed: &Computed) {
        self.looks_back |= computed.is_effect;
    }

    fn push_layer(&mut self, _: &Layer) {
        self.saved.push(self.m);
        self.layers.push(self.saved.len());
    }

    fn pop_layer(&mut self) {
        if let Some(depth) = self.layers.pop() {
            self.saved.truncate(depth);
            self.m = self.saved.pop().unwrap_or(self.m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::geom::{Point, Rect};

    #[test]
    fn bands_equal_the_whole() {
        let draw = |p: &mut dyn Painter| {
            p.fill_rect(Rect::new(0.0, 0.0, 300.0, 400.0), Color::rgb(240, 240, 250));
            p.push_layer(&Layer {
                blur: 6.0,
                opacity: 0.7,
                ..Layer::new(Rect::new(20.0, 20.0, 200.0, 300.0))
            });
            p.transform(&Affine::rotate(10.0).around(Point::new(100.0, 150.0)));
            let shape = RRect::uniform(Rect::new(40.0, 40.0, 150.0, 230.0), 30.0);
            p.fill_rrect(&shape, &Color::rgb(200, 40, 90).into());
            p.pop_layer();
            let shape = RRect::uniform(Rect::new(150.0, 100.0, 120.0, 220.0), 10.0);
            let shadow = Shadow {
                blur: 30.0,
                offset: Point::new(0.0, 10.0),
                color: Color::BLACK,
                ..Shadow::default()
            };
            p.shadow(&shape, &shadow);
        };
        let area = IRect::new(0, 3, 299, 390);
        let mut expected = Pixmap::new(300, 400);
        draw(&mut Renderer::new().paint(&mut expected, area));
        for threads in [0, 1, 2, 3, 8] {
            let mut pixmap = Pixmap::new(300, 400);
            ParallelRenderer::new(threads).paint(&mut pixmap, area, &draw);
            assert!(pixmap.pixels() == expected.pixels(), "{threads}");
        }
        // Nothing to paint.
        let mut empty = Pixmap::new(0, 0);
        ParallelRenderer::new(4).paint(&mut empty, area, &draw);
    }

    #[test]
    fn blurred_backdrops_see_everything() {
        let draw = |p: &mut dyn Painter| {
            p.fill_rect(Rect::new(0.0, 90.0, 200.0, 30.0), Color::BLACK);
            p.save();
            p.backdrop_blur(
                &RRect::uniform(Rect::new(10.0, 10.0, 180.0, 180.0), 9.0),
                15.0,
            );
            p.restore();
        };
        let mut expected = Pixmap::new(200, 200);
        let area = expected.bounds();
        draw(&mut Renderer::new().paint(&mut expected, area));
        let mut pixmap = Pixmap::new(200, 200);
        ParallelRenderer::new(4).paint(&mut pixmap, area, &draw);
        assert!(pixmap.pixels() == expected.pixels());
    }
}
