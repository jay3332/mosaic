//! Pictures that a function computes.

use std::any::Any;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::geom::{Affine, IRect, Point, Rect};
use crate::image::Image;
use crate::painter::Painter;
use crate::pixmap::Pixmap;
use crate::sampled::{Sampled, around, mix, straight};

/// Fewer pixels than this aren't worth another thread.
const MIN_PIXELS: usize = 4096;

/// A rectangle with a color for every pixel from a function: a `draw` with `pixel`, or an `effect`.
///
/// Every renderer has a function that paints one, and so every program does. So that those that never make one don't get larger, all the
/// code for it is only reached through what is in here.
#[derive(Clone, Copy)]
pub struct Computed<'a> {
    /// The view that is painted.
    pub rect: Rect,
    /// The function for graphics cards. Without it, or if a card refuses it, the processor computes the pixels.
    pub shader: Option<PixelShader<'a>>,
    /// What the shader reads besides the position: 32-bit words in the order that it wants them.
    pub values: &'a [f32],
    /// The pictures that it reads, in the order that the shader wants them.
    pub pictures: &'a [Sampled<'a>],
    /// The function itself, for the middle of a pixel as a position in the view. If it stops, this gives the color for that.
    pub reference: Reference<'a>,
    /// Whether it is an effect. Its colors take the place of what is behind it, and it sees that in its [`Backdrop`], as
    /// [`backdrop_blur`](crate::Painter::backdrop_blur) does.
    pub is_effect: bool,
    /// How much of it can be seen, up to 1. An effect takes the place of what is behind it only that much.
    pub opacity: f32,
    code: &'static Code,
}

/// Gives the color for a position.
#[derive(Clone, Copy)]
pub enum Reference<'a> {
    /// Several threads can ask it at the same time.
    Shared(&'a (dyn Fn(Point, &Backdrop) -> Color + Sync)),
    /// Only the thread that paints can ask it.
    Own(&'a dyn Fn(Point, &Backdrop) -> Color),
}

/// What only programs with a [`Computed`] need.
struct Code {
    paint: fn(&mut Canvas, &Computed),
    as_image: fn(&Computed, &mut dyn Painter),
}

/// The texts of a shader, as `mosaic_shader::Pixel` makes them.
#[derive(Clone, Copy)]
pub struct PixelShader<'a> {
    /// A number that no shader with other texts has.
    pub key: u64,
    /// For vertices, and for pixels.
    pub glsl: [&'a str; 2],
    /// With `vertex_main` and `fragment_main`.
    pub metal: &'a str,
    /// The words that `mosaic_spirv` makes of `glsl`, for Vulkan. Without them it computes the pixels like the processor.
    pub spirv: [&'a [u32]; 2],
    /// What runs it: `mosaic_gpu::SHADERS`.
    pub runner: &'static (dyn Any + Send + Sync),
}

impl fmt::Debug for PixelShader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PixelShader").field(&self.key).finish()
    }
}

/// What a function sees: for an effect what was painted behind it before, and its pictures.
#[derive(Clone, Copy)]
pub struct Backdrop<'a> {
    /// Premultiplied, without gaps.
    pixels: &'a [u32],
    /// The size in pixels. 0 if there is nothing.
    width: usize,
    height: usize,
    /// From the view to these pixels.
    m: Affine,
    pictures: &'a [Sampled<'a>],
}

impl Backdrop<'_> {
    /// Nothing.
    pub const NONE: Self = Self {
        pixels: &[],
        width: 0,
        height: 0,
        m: Affine::IDENTITY,
        pictures: &[],
    };

    /// The color at a position in the view, mixed from the four nearest pixels. The outermost pixels go on beyond the edges.
    ///
    /// Shaders do the same with the same numbers.
    pub fn at(&self, p: Point) -> Color {
        if self.width == 0 || self.height == 0 {
            return Color::CLEAR;
        }
        let p = self.m.apply(p);
        let (left, right, across) = around(p.x, self.width);
        let (top, bottom, down) = around(p.y, self.height);
        let pixel = |x: usize, y: usize| {
            let pixel = self.pixels.get(y * self.width + x).copied();
            pixel.unwrap_or(0).to_le_bytes().map(f32::from)
        };
        let (a, b) = (pixel(left, top), pixel(right, top));
        let (c, d) = (pixel(left, bottom), pixel(right, bottom));
        straight([0, 1, 2, 3].map(|i| mix(mix(a[i], b[i], across), mix(c[i], d[i], across), down)))
    }

    /// The picture with this number in [`Computed::pictures`].
    pub fn picture(&self, number: usize) -> Sampled<'_> {
        self.pictures.get(number).copied().unwrap_or_default()
    }
}

impl<'a> Computed<'a> {
    /// One without a shader that isn't an effect.
    pub fn new(rect: Rect, reference: Reference<'a>) -> Self {
        Self {
            rect,
            shader: None,
            values: &[],
            pictures: &[],
            reference,
            is_effect: false,
            opacity: 1.0,
            code: &Code {
                paint: |canvas, computed| canvas.paint_computed(computed),
                as_image: |computed, p| computed.paint_as_image(p),
            },
        }
    }

    /// The opacity as a byte. 0 if there is nothing to see, also because the rectangle has no size in numbers.
    pub fn visible(&self) -> u8 {
        let (width, height) = (self.rect.width(), self.rect.height());
        if !width.is_finite() || !height.is_finite() {
            return 0;
        }
        (self.opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
    }

    /// Paints it with the software renderer.
    pub(crate) fn paint(&self, canvas: &mut Canvas) {
        (self.code.paint)(canvas, self);
    }

    /// Lets the processor compute the pixels, and paints them as a picture. An effect paints nothing, because it is unknown what is behind it.
    pub fn as_image(&self, p: &mut dyn Painter) {
        (self.code.as_image)(self, p);
    }

    fn paint_as_image(&self, p: &mut dyn Painter) {
        let m = p.current_transform();
        let area = m.pixels(&self.rect).intersect(&p.clip_bounds());
        let shown = !self.is_effect && !area.is_empty() && self.visible() > 0;
        let Some(back) = m.invert().filter(|_| shown) else {
            return;
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut pixels = Vec::new();
        self.pixels(&m, area, None, threads, &mut pixels);
        let (width, height) = (area.width() as u32, area.height() as u32);
        let Some(pixmap) = Pixmap::from_pixels(width, height, pixels) else {
            return;
        };
        p.save();
        p.clip_rrect(&self.rect.into());
        p.transform(&back);
        p.image(&Image::new(pixmap), area.into(), self.opacity);
        p.restore();
    }

    /// Computes the pixels of `area` with at most so many threads, premultiplied and without gaps. `m` goes from the coordinates of
    /// [`rect`](Self::rect) to pixels, and `behind` has the pixels of a part of the picture for an effect.
    pub(crate) fn pixels(
        &self,
        m: &Affine,
        area: IRect,
        behind: Option<(&[u32], IRect)>,
        threads: usize,
        out: &mut Vec<u32>,
    ) {
        out.clear();
        let width = area.width();
        let corner = Point::new(self.rect.left, self.rect.top);
        let to_picture = m.then_inner(&Affine::translate(corner.x, corner.y));
        let Some(to_view) = to_picture.invert() else {
            out.resize(width * area.height(), 0);
            return;
        };
        let mut behind = behind.map_or(Backdrop::NONE, |(pixels, bounds)| Backdrop {
            pixels,
            width: bounds.width(),
            height: bounds.height(),
            m: Affine::translate(-bounds.left as f32, -bounds.top as f32).then_inner(&to_picture),
            pictures: &[],
        });
        behind.pictures = self.pictures;
        let (most_x, most_y) = (self.rect.width(), self.rect.height());
        let place = |x: i32, y: i32| {
            let p = to_view.apply(Point::new(x as f32 + 0.5, y as f32 + 0.5));
            // Pixels at an edge can have their middle outside.
            Point::new(p.x.max(0.0).min(most_x), p.y.max(0.0).min(most_y))
        };
        out.resize(width * area.height(), 0);
        if width == 0 {
            return;
        }
        let reference = match self.reference {
            Reference::Shared(reference) => reference,
            Reference::Own(reference) => {
                for (y, row) in (area.top..).zip(out.chunks_mut(width)) {
                    for (x, out) in (area.left..).zip(row) {
                        *out = reference(place(x, y), &behind).premultiplied();
                    }
                }
                return;
            }
        };
        let threads = threads.min(out.len() / MIN_PIXELS).max(1);
        // More bands than threads, because some have more to do than others.
        let height = area.height().div_ceil(threads * 4).max(1);
        let bands = out
            .chunks_mut(height * width)
            .zip((area.top..).step_by(height));
        let work = |(band, top): (&mut [u32], i32)| {
            for (y, row) in (top..).zip(band.chunks_mut(width)) {
                for (x, out) in (area.left..).zip(row) {
                    *out = reference(place(x, y), &behind).premultiplied();
                }
            }
        };
        if threads == 1 {
            bands.for_each(work);
            return;
        }
        let bands = Mutex::new(bands);
        let work = || {
            loop {
                let next = bands.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some(band) = next else { return };
                work(band);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..threads {
                let thread = std::thread::Builder::new().name("mosaic paint".into());
                if thread.spawn_scoped(scope, work).is_err() {
                    break;
                }
            }
            work();
        });
    }
}
