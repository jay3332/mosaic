//! The software renderer.

use crate::blur::{self, Beyond, Blur};
use crate::border::{self, Limits};
use crate::compose::{Compose, Scratch, Shader, Surface};
use crate::computed::Computed;
use crate::geom::{Affine, IRect, RRect, Rect};
use crate::glyph::PlacedGlyph;
use crate::kernels::{Blend, Kernels, Ramp};
use crate::mask::{Clip, Clipped, Mask, RowBuf};
use crate::paint::{Border, Layer, LineStyle, Paint, Shadow, Stroke};
use crate::painter::Painter;
use crate::path::{Arc, FillRule, Path, outline_rrect};
use crate::raster::{Cover, Raster, Run, Sink};
use crate::shadow::{self, Shadows};
use crate::stroke::{self, StrokeBuf, Stroker};
use crate::target::{Order, Target};
use crate::wide::Map;

/// Shadows of larger corners are blurred as pictures.
const MAX_CORNER: f32 = 400.0;

/// The memory of a renderer: buffers and computed shadows, kept from frame to frame.
pub struct Renderer {
    k: &'static Kernels,
    tools: Tools,
    scratch: Scratch,
    ramp: Ramp,
    blur: Blur,
    shadows: Shadows,
    /// Pixels of finished layers, all transparent.
    pool: Vec<Vec<u32>>,
    computed: Vec<u32>,
    /// How many may compute pixels.
    pub(crate) threads: usize,
}

/// What turns shapes into coverage.
#[derive(Default)]
struct Tools {
    raster: Raster,
    arc: Arc,
    stroke: StrokeBuf,
    cutout: Mask,
    row: RowBuf,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// A renderer for this processor.
    pub fn new() -> Self {
        Self::with_kernels(Kernels::best())
    }

    /// A renderer that uses certain kernels. All of them give the same pixels.
    pub fn with_kernels(k: &'static Kernels) -> Self {
        Self {
            k,
            tools: Tools::default(),
            scratch: Scratch::default(),
            ramp: Ramp::default(),
            blur: Blur::default(),
            shadows: Shadows::default(),
            pool: Vec::new(),
            computed: Vec::new(),
            threads: 1,
        }
    }

    /// Starts painting the part of a picture inside `area`. The other pixels stay as they are.
    ///
    /// `target` is a [`Pixmap`](crate::Pixmap) or a [`Target`].
    ///
    /// Painting only a part gives the same pixels as painting everything, with one exception: see
    /// [`Painter::backdrop_blur`].
    pub fn paint<'a>(&'a mut self, target: impl Into<Target<'a>>, area: IRect) -> Canvas<'a> {
        let Target {
            pixels,
            bounds,
            stride,
            order,
        } = target.into();
        Canvas {
            r: self,
            base: Surface {
                pixels,
                bounds,
                stride,
            },
            order,
            touched: IRect::EMPTY,
            layers: Vec::new(),
            state: State {
                m: Affine::IDENTITY,
                clip: Clip::rect(bounds.intersect(&area)),
            },
            saved: Vec::new(),
        }
    }
}

/// Where the colors for a shape come from.
enum Ink<'a> {
    Paint(&'a Paint<'a>),
    /// Pixels that are in place already, for a part of the picture. They can take the place of what is there.
    Pixels {
        pixels: &'a [u32],
        bounds: IRect,
        replace: bool,
        opacity: u8,
    },
}

#[derive(Clone)]
struct State {
    m: Affine,
    clip: Clip,
}

/// A layer that is being painted.
struct Open {
    pixels: Vec<u32>,
    /// The part of the picture that `pixels` is.
    bounds: IRect,
    touched: IRect,
    opacity: u8,
    blend: Blend,
    /// In pixels.
    sigma: f32,
    /// The state to go back to.
    outer: State,
    /// Number of saved states when the layer started.
    depth: usize,
}

impl Open {
    fn surface(&mut self) -> Surface<'_> {
        Surface {
            pixels: &mut self.pixels,
            bounds: self.bounds,
            stride: self.bounds.width(),
        }
    }
}

/// A picture being painted by a [`Renderer`]. Layers that are still open when it goes away are finished.
pub struct Canvas<'a> {
    r: &'a mut Renderer,
    base: Surface<'a>,
    /// Of all pixels, also those of layers.
    order: Order,
    touched: IRect,
    layers: Vec<Open>,
    state: State,
    saved: Vec<State>,
}

impl Canvas<'_> {
    /// The smallest rectangle around everything painted so far, not counting open layers.
    pub fn touched(&self) -> IRect {
        self.touched
    }

    /// Paints the coverage that `draw` passes on. Nothing outside `area` may be covered.
    fn compose(
        &mut self,
        ink: &Ink,
        area: IRect,
        draw: impl FnOnce(&mut Tools, &Kernels, &mut dyn Sink),
    ) {
        let m = self.state.m;
        let Renderer {
            k,
            tools,
            scratch,
            ramp,
            ..
        } = &mut *self.r;
        let shader = match *ink {
            Ink::Paint(Paint::Color(color)) if color.a == 0 => None,
            Ink::Paint(Paint::Color(color)) => Some(Shader::solid(self.order.pixel(*color))),
            Ink::Paint(Paint::Gradient(gradient)) => {
                let opaque = gradient.ramp(ramp);
                if self.order == Order::Bgra {
                    ramp.swap_rb();
                }
                Shader::gradient(&gradient.shape, ramp, opaque, &m)
            }
            Ink::Paint(Paint::Image(image)) => Shader::image(image, &m, &area, self.order),
            Ink::Pixels {
                pixels,
                bounds,
                replace: true,
                opacity,
            } => Some(Shader::replacement(pixels, bounds, opacity)),
            Ink::Pixels {
                pixels,
                bounds,
                opacity,
                ..
            } => Some(Shader::pixels(pixels, bounds, false, opacity)),
        };
        let Some(shader) = shader else { return };
        let (mut surface, touched) = target(&mut self.base, &mut self.touched, &mut self.layers);
        let mut compose = Compose {
            k,
            surface: &mut surface,
            shader: &shader,
            blend: Blend::Normal,
            scratch,
            touched,
        };
        compose.through(self.state.clip.mask(&area), |sink| draw(tools, k, sink));
    }

    /// The pixels a shape within `bounds` may touch.
    fn visible(&self, bounds: &Rect) -> IRect {
        let area = self.state.m.pixels(bounds);
        area.intersect(&self.state.clip.bounds)
    }

    /// What [`Painter::computed`] does.
    pub(crate) fn paint_computed(&mut self, computed: &Computed) {
        let visible = self.visible(&computed.rect);
        let opacity = (computed.opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        if visible.is_empty() || opacity == 0 {
            return;
        }
        let m = self.state.m;
        let mut pixels = std::mem::take(&mut self.r.computed);
        let threads = self.r.threads;
        // Functions read and write red first.
        let is_turned = self.order == Order::Bgra;
        if computed.is_effect {
            let area = self.behind(&computed.rect);
            if is_turned {
                self.r.k.swap_rb(&mut self.r.blur.pixels);
            }
            let behind = Some((&self.r.blur.pixels[..], area));
            computed.pixels(&m, visible, behind, threads, &mut pixels);
        } else {
            computed.pixels(&m, visible, None, threads, &mut pixels);
        }
        if is_turned {
            self.r.k.swap_rb(&mut pixels);
        }
        let ink = Ink::Pixels {
            pixels: &pixels,
            bounds: visible,
            replace: computed.is_effect,
            opacity,
        };
        self.fill_shape(&computed.rect.into(), &ink);
        self.r.computed = pixels;
    }

    /// Copies what has been painted behind a rectangle to the pixels in `self.r.blur`, and gives the part of the picture that they are. It doesn't
    /// depend on the part that is painted.
    fn behind(&mut self, rect: &Rect) -> IRect {
        let area = self.state.m.pixels(rect);
        let area = area.intersect(&self.state.clip.outer);
        let (surface, _) = target(&mut self.base, &mut self.touched, &mut self.layers);
        gather(&surface, area, &mut self.r.blur.pixels);
        area
    }

    /// Fills whatever `outline` draws, by the non-zero rule.
    fn fill(
        &mut self,
        ink: &Ink,
        area: IRect,
        outline: impl FnOnce(&mut Raster, &mut Arc, &mut StrokeBuf, &Affine),
    ) {
        if area.is_empty() {
            return;
        }
        let m = self.state.m;
        self.compose(ink, area, |tools, _, sink| {
            tools.raster.begin(area, &m);
            outline(&mut tools.raster, &mut tools.arc, &mut tools.stroke, &m);
            tools.raster.finish(FillRule::NonZero, sink);
        });
    }

    /// Fills a rounded rectangle.
    fn fill_shape(&mut self, shape: &RRect, ink: &Ink) {
        if let Some(r) = self.whole_pixels(shape) {
            let area = r.intersect(&self.state.clip.bounds);
            if !area.is_empty() {
                let run = Run {
                    x0: area.left,
                    x1: area.right,
                    cover: Cover::Even(255),
                };
                self.compose(ink, area, |_, _, sink| {
                    sink.rows(area.top, area.bottom, &[run], &[]);
                });
            }
            return;
        }
        let area = self.visible(&shape.rect);
        self.fill(ink, area, |raster, arc, _, m| {
            outline_rrect(shape, Map::new(m).scale(), false, arc, raster);
        });
    }

    /// The rectangle of whole pixels that a shape is after the transform, if it is one.
    fn whole_pixels(&self, shape: &RRect) -> Option<IRect> {
        shape
            .is_rect()
            .then(|| self.state.m.whole_pixels(&shape.rect))?
    }

    /// A shadow by painting a shape and blurring the picture, for shapes that are turned or have very large corners.
    fn general_shadow(&mut self, shape: &RRect, caster: &RRect, shadow: &Shadow, sigma: f32) {
        let m = self.state.m;
        let reach = blur::reach(sigma);
        let outside = if shadow.inset { shape } else { caster };
        let area = m.pixels(&outside.rect).grow(1 + reach);
        if area.intersect(&self.state.clip.bounds).is_empty() {
            return;
        }
        self.save();
        // Clipping to the inside of the shape, or to what the shape leaves.
        let mut outline = Path::new();
        let mut rule = FillRule::NonZero;
        if !shadow.inset {
            outline.rect(around(&m, &area));
            rule = FillRule::EvenOdd;
        }
        let edge = if shadow.covered && !shadow.inset {
            let by = 1.0 / m.mean_scale();
            shape.inset(by, by, by, by)
        } else {
            *shape
        };
        if !edge.rect.is_empty() {
            outline.rrect(&edge);
        }
        self.clip_path(&outline, rule);
        self.open(area, 255, Blend::Normal, sigma);
        let color = Paint::Color(shadow.color);
        if shadow.inset {
            let mut hole = Path::new();
            hole.rect(around(&m, &area));
            hole.rrect(caster);
            self.fill_path(&hole, FillRule::EvenOdd, &color);
        } else {
            self.fill_rrect(caster, &color);
        }
        self.pop_layer();
        self.restore();
    }

    /// Starts a layer. Nothing outside `area`, in pixels of the picture, will be painted on it.
    fn open(&mut self, area: IRect, opacity: u8, blend: Blend, sigma: f32) {
        // What blurs its backdrop looks at the edges of this, so they must not depend on the part that is painted.
        let clip = self.state.clip.outer;
        // Pixels outside the clip can still be blurred into it.
        let reach = blur::reach(sigma);
        let inside = if opacity == 0 || self.state.clip.bounds.is_empty() {
            IRect::EMPTY
        } else {
            area.intersect(&clip.grow(reach))
        };
        let bounds = if inside.is_empty() {
            IRect::EMPTY
        } else {
            inside.grow(reach).intersect(&clip.grow(reach))
        };
        let mut pixels = self.r.pool.pop().unwrap_or_default();
        let n = bounds.width() * bounds.height();
        if pixels.len() < n {
            pixels.resize(n, 0);
        }
        self.layers.push(Open {
            pixels,
            bounds,
            touched: IRect::EMPTY,
            opacity,
            blend,
            sigma,
            outer: self.state.clone(),
            depth: self.saved.len(),
        });
        self.state.clip = Clip::rect(inside);
    }

    /// Paints the pixels in `self.r.blur`, or of a layer, onto the current surface.
    fn copy(&mut self, from: Option<&Open>, area: IRect, visible: IRect, shape: Option<&RRect>) {
        let m = self.state.m;
        let Renderer {
            k,
            tools,
            scratch,
            blur,
            ..
        } = &mut *self.r;
        let (shader, blend) = match from {
            Some(layer) => {
                let (pixels, bounds) = if layer.sigma > 0.0 {
                    (&blur.pixels, area)
                } else {
                    (&layer.pixels, layer.bounds)
                };
                let shader = Shader::pixels(pixels, bounds, false, layer.opacity);
                (shader, layer.blend)
            }
            // What is behind a shape is replaced by its blurred version, even where it isn't opaque.
            None => (Shader::replacement(&blur.pixels, area, 255), Blend::Normal),
        };
        let (mut surface, touched) = target(&mut self.base, &mut self.touched, &mut self.layers);
        let mut compose = Compose {
            k,
            surface: &mut surface,
            shader: &shader,
            blend,
            scratch,
            touched,
        };
        let mask = self.state.clip.mask(&visible);
        match shape {
            None => compose.rect(visible, mask),
            Some(shape) => compose.through(mask, |sink| {
                tools.raster.begin(visible, &m);
                let scale = Map::new(&m).scale();
                outline_rrect(shape, scale, false, &mut tools.arc, &mut tools.raster);
                tools.raster.finish(FillRule::NonZero, sink);
            }),
        }
    }
}

/// Passes the coverage of an upright shadow to `sink`, without what `cutout` covers.
struct ShadowShape {
    shape: RRect,
    sigma: f32,
    area: IRect,
    inset: bool,
}

impl ShadowShape {
    fn draw(&self, shadows: &mut Shadows, k: &Kernels, tools: &mut Tools, sink: &mut dyn Sink) {
        let Tools {
            raster,
            arc,
            cutout,
            row,
            ..
        } = tools;
        let mut part = Clipped {
            k,
            mask: cutout,
            invert: !self.inset,
            row: std::mem::take(row),
            out: sink,
        };
        if blur::visible(self.sigma) {
            shadows.blurred(
                k,
                &self.shape,
                self.sigma,
                self.area,
                self.inset,
                &mut |y0, y1, row| part.rows(y0, y1, row.runs, row.bytes),
            );
        } else {
            raster.begin(self.area, &Affine::IDENTITY);
            outline_rrect(&self.shape, 1.0, false, arc, raster);
            if self.inset {
                let around = Rect::from(self.area.grow(1)).into();
                outline_rrect(&around, 1.0, false, arc, raster);
                raster.finish(FillRule::EvenOdd, &mut part);
            } else {
                raster.finish(FillRule::NonZero, &mut part);
            }
        }
        *row = part.row;
    }
}

/// Covers whole pixels that are inside a shape, all but those near its corners.
fn cut_middle(shape: &RRect, area: &IRect, out: &mut dyn Sink) {
    let r = shape.rect;
    let [tl, tr, br, bl] = shape.radii;
    let (upper, lower) = (r.top + tl.y.max(tr.y), r.bottom - bl.y.max(br.y));
    // Upper and lower corners may be next to each other.
    let (left, right) = (tl.x.max(bl.x), tr.x.max(br.x));
    let (above, below) = if upper <= lower {
        ((tl.x, tr.x), (bl.x, br.x))
    } else {
        ((left, right), (left, right))
    };
    let first = upper.ceil() as i32;
    let last = (lower.floor() as i32).max(first);
    // Above, between and below the corners.
    for (top, bottom, (left, right)) in [
        (r.top.ceil() as i32, first, above),
        (first, last, (0.0, 0.0)),
        (last, r.bottom.floor() as i32, below),
    ] {
        let part = IRect {
            left: (r.left + left).ceil() as i32,
            top,
            right: (r.right - right).floor() as i32,
            bottom,
        }
        .intersect(area);
        if !part.is_empty() {
            let run = Run {
                x0: part.left,
                x1: part.right,
                cover: Cover::Even(255),
            };
            out.rows(part.top, part.bottom, &[run], &[]);
        }
    }
}

/// A rectangle around some pixels of the picture, in the coordinates before `m`.
fn around(m: &Affine, area: &IRect) -> Rect {
    m.invert()
        .map(|inverse| inverse.bounds(&(*area).into()))
        .unwrap_or_default()
}

impl Painter for Canvas<'_> {
    fn save(&mut self) {
        self.saved.push(self.state.clone());
    }

    fn restore(&mut self) {
        let depth = self.layers.last().map_or(0, |l| l.depth);
        if self.saved.len() > depth
            && let Some(state) = self.saved.pop()
        {
            self.state = state;
        }
    }

    fn transform(&mut self, m: &Affine) {
        self.state.m = self.state.m.then_inner(m);
    }

    fn current_transform(&self) -> Affine {
        self.state.m
    }

    fn clip_bounds(&self) -> IRect {
        self.state.clip.bounds
    }

    fn clip_rrect(&mut self, shape: &RRect) {
        if let Some(r) = self.whole_pixels(shape) {
            self.state.clip.intersect_rect(&r);
            return;
        }
        let m = self.state.m;
        self.state.clip.intersect_rect(&m.pixels(&shape.rect));
        let Tools { raster, arc, .. } = &mut self.r.tools;
        self.state.clip.intersect_shape(self.r.k, |area, sink| {
            raster.begin(area, &m);
            outline_rrect(shape, Map::new(&m).scale(), false, arc, raster);
            raster.finish(FillRule::NonZero, sink);
        });
    }

    fn clip_path(&mut self, path: &Path, rule: FillRule) {
        let m = self.state.m;
        self.state.clip.intersect_rect(&m.pixels(&path.bounds()));
        let raster = &mut self.r.tools.raster;
        self.state.clip.intersect_shape(self.r.k, |area, sink| {
            raster.begin(area, &m);
            path.flatten(&Map::new(&m), raster);
            raster.finish(rule, sink);
        });
    }

    fn fill_rrect(&mut self, shape: &RRect, paint: &Paint) {
        self.fill_shape(shape, &Ink::Paint(paint));
    }

    fn border(&mut self, shape: &RRect, border: &Border, paint: &Paint) {
        let Some(widths) = border::widths(shape, border) else {
            return;
        };
        let area = self.visible(&shape.rect);
        if border.style == LineStyle::Solid {
            self.fill(&Ink::Paint(paint), area, |raster, arc, _, m| {
                border::outline_ring(shape, widths, Map::new(m).scale(), arc, raster);
            });
            return;
        }
        let dashes = |canvas: &mut Self, width: f32| {
            let area = area.intersect(&canvas.state.clip.bounds);
            canvas.fill(&Ink::Paint(paint), area, |raster, _, buf, m| {
                border::outline_dashes(shape, widths, width, border.style, m, &area, buf, raster);
            });
        };
        let limits = border::limits(shape, widths);
        let parts = match limits {
            Limits::None => return dashes(self, widths[0]),
            Limits::Ring => 1,
            Limits::Sides => 4,
        };
        for (side, width) in widths.into_iter().enumerate().take(parts) {
            if width > 0.0 {
                let outer = self.state.clone();
                self.state.clip.intersect_rect(&area);
                if limits == Limits::Sides {
                    let mut path = Path::new();
                    let [first, rest @ ..] = border::side_area(shape, widths, side);
                    path.move_to(first);
                    rest.into_iter().for_each(|p| path.line_to(p));
                    self.clip_path(&path, FillRule::NonZero);
                }
                let Tools { raster, arc, .. } = &mut self.r.tools;
                self.state.clip.intersect_shape(self.r.k, |area, sink| {
                    raster.begin(area, &outer.m);
                    border::outline_ring(shape, widths, Map::new(&outer.m).scale(), arc, raster);
                    raster.finish(FillRule::NonZero, sink);
                });
                dashes(self, width);
                self.state = outer;
            }
        }
    }

    fn shadow(&mut self, shape: &RRect, shadow: &Shadow) {
        let m = self.state.m;
        let blur = shadow.blur.max(0.0);
        let spread = if shadow.inset {
            -shadow.spread
        } else {
            shadow.spread
        };
        let caster = shape.spread(spread).translate(shadow.offset);
        let sigma = blur * 0.5 * m.mean_scale();
        if shadow.color.a == 0 || shape.rect.is_empty() || !sigma.is_finite() {
            return;
        }
        if caster.rect.is_empty() {
            // Shrunk to nothing: no shadow outside, and nothing but shadow inside.
            if shadow.inset {
                self.fill_rrect(shape, &Paint::Color(shadow.color));
            }
            return;
        }
        let upright = m.upright(shape).zip(m.upright(&caster)).filter(|(_, c)| {
            // The work and memory for a corner grow with the square of its radius.
            c.radii.iter().all(|r| r.x.max(r.y) <= MAX_CORNER) && c.fits()
        });
        let Some((shape, caster)) = upright else {
            return self.general_shadow(shape, &caster, shadow, sigma);
        };
        if shape.rect.is_empty() || caster.rect.is_empty() {
            return;
        }
        let clip = self.state.clip.bounds;
        let area = if shadow.inset {
            shape.rect.outer().intersect(&clip)
        } else {
            let reach = if blur::visible(sigma) {
                shadow::reach(sigma)
            } else {
                0
            };
            caster.rect.outer().grow(reach).intersect(&clip)
        };
        if area.is_empty() {
            return;
        }
        // Coverage of the shape itself, which limits the shadow or is left out of it.
        let Tools {
            raster,
            arc,
            cutout,
            ..
        } = &mut self.r.tools;
        cutout.clear();
        if shadow.covered && !shadow.inset {
            cut_middle(&shape, &area, cutout);
        } else {
            raster.begin(area, &Affine::IDENTITY);
            outline_rrect(&shape, 1.0, false, arc, raster);
            raster.finish(FillRule::NonZero, cutout);
        }
        let shape = ShadowShape {
            shape: caster,
            sigma,
            area,
            inset: shadow.inset,
        };
        let mut shadows = std::mem::take(&mut self.r.shadows);
        self.compose(
            &Ink::Paint(&Paint::Color(shadow.color)),
            area,
            |tools, k, sink| {
                shape.draw(&mut shadows, k, tools, sink);
            },
        );
        self.r.shadows = shadows;
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        let area = self.visible(&path.bounds());
        if area.is_empty() {
            return;
        }
        let m = self.state.m;
        self.compose(&Ink::Paint(paint), area, |tools, _, sink| {
            tools.raster.begin(area, &m);
            path.flatten(&Map::new(&m), &mut tools.raster);
            tools.raster.finish(rule, sink);
        });
    }

    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint) {
        let r = stroke::reach(stroke);
        let bounds = path.bounds().inset(-r, -r, -r, -r);
        let area = self.visible(&bounds);
        self.fill(&Ink::Paint(paint), area, |raster, _, buf, m| {
            let mut stroker = Stroker::new(stroke, m, &area, buf, raster);
            path.flatten(&Map::new(m), &mut stroker);
        });
    }

    fn glyphs(&mut self, glyphs: &[PlacedGlyph], paint: &Paint) {
        let clip = self.state.clip.bounds;
        let area = glyphs
            .iter()
            .fold(IRect::EMPTY, |all, g| all.union(&g.bounds()))
            .intersect(&clip);
        if area.is_empty() {
            return;
        }
        if let Paint::Color(color) = paint
            && self.state.clip.mask(&area).is_none()
        {
            let color = self.order.pixel(*color);
            let (mut surface, touched) =
                target(&mut self.base, &mut self.touched, &mut self.layers);
            *touched = touched.union(&area);
            for g in glyphs {
                surface.glyph(self.r.k, g, &clip, color);
            }
            return;
        }
        self.compose(&Ink::Paint(paint), area, |_, _, sink| {
            for g in glyphs {
                let all = g.bounds();
                let part = all.intersect(&area);
                let run = Run {
                    x0: part.left,
                    x1: part.right,
                    cover: Cover::Bytes(0),
                };
                for y in part.top..part.bottom {
                    let row = g.mask.row((y - all.top) as u32);
                    sink.rows(y, y + 1, &[run], &row[(part.left - all.left) as usize..]);
                }
            }
        });
    }

    fn backdrop_blur(&mut self, shape: &RRect, sigma: f32) {
        let sigma = sigma * self.state.m.mean_scale();
        let visible = self.visible(&shape.rect);
        if !blur::visible(sigma) || visible.is_empty() {
            return;
        }
        let area = self.behind(&shape.rect);
        self.r.blur.run(self.r.k, area, sigma, Beyond::Mirror);
        self.copy(None, area, visible, Some(shape));
    }

    fn computed(&mut self, computed: &Computed) {
        computed.paint(self);
    }

    fn push_layer(&mut self, layer: &Layer) {
        let area = self.state.m.pixels(&layer.bounds);
        let opacity = (layer.opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let sigma = layer.blur * self.state.m.mean_scale();
        let sigma = if blur::visible(sigma) { sigma } else { 0.0 };
        self.open(area, opacity, layer.blend, sigma);
    }

    fn pop_layer(&mut self) {
        let Some(mut layer) = self.layers.pop() else {
            return;
        };
        self.saved.truncate(layer.depth);
        self.state = layer.outer.clone();
        if !layer.touched.is_empty() {
            let touched = layer.touched;
            let mut area = touched;
            if layer.sigma > 0.0 {
                area = area.grow(blur::reach(layer.sigma)).intersect(&layer.bounds);
                let blur = &mut self.r.blur;
                gather(&layer.surface(), area, &mut blur.pixels);
                blur.run(self.r.k, area, layer.sigma, Beyond::Nothing);
            }
            let visible = area.intersect(&self.state.clip.bounds);
            self.copy(Some(&layer), area, visible, None);
            // The next layer finds only transparent pixels.
            let mut surface = layer.surface();
            for y in touched.top..touched.bottom {
                surface.span(y, touched.left, touched.right).fill(0);
            }
        }
        self.r.pool.push(layer.pixels);
    }
}

/// What is being painted on, and the rectangle that keeps track of where.
fn target<'b>(
    base: &'b mut Surface,
    touched: &'b mut IRect,
    layers: &'b mut [Open],
) -> (Surface<'b>, &'b mut IRect) {
    match layers.last_mut() {
        None => (
            Surface {
                pixels: base.pixels,
                ..*base
            },
            touched,
        ),
        Some(layer) => (
            Surface {
                pixels: &mut layer.pixels,
                bounds: layer.bounds,
                stride: layer.bounds.width(),
            },
            &mut layer.touched,
        ),
    }
}

/// Copies some pixels of a surface without gaps.
fn gather(from: &Surface, area: IRect, to: &mut Vec<u32>) {
    to.clear();
    to.reserve(area.width() * area.height());
    for y in area.top..area.bottom {
        let at = from.index(area.left, y);
        to.extend_from_slice(&from.pixels[at..at + area.width()]);
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        while !self.layers.is_empty() {
            self.pop_layer();
        }
    }
}
