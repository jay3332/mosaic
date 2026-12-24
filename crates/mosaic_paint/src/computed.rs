//! Pictures that a function computes.

use std::sync::{Mutex, PoisonError};

use crate::color::Color;
use crate::geom::{Affine, IRect, Point, Rect};

/// Fewer pixels than this aren't worth another thread.
const MIN_PIXELS: usize = 4096;

/// A rectangle with a color for every pixel from a function: a `draw` with `pixel`, or an `effect`.
#[derive(Clone, Copy)]
pub struct Computed<'a> {
    /// The view that is painted.
    pub rect: Rect,
    /// The function for graphics cards. Without it, or if a card refuses it, the processor computes the pixels.
    pub shader: Option<PixelShader<'a>>,
    /// What the shader reads besides the position: 32-bit words in the order that it wants them.
    pub values: &'a [f32],
    /// The function itself, for the middle of a pixel as a position in the view. If it stops, this gives the color for that.
    pub reference: &'a (dyn Fn(Point, &Backdrop) -> Color + Sync),
    /// Whether it is an effect. Its colors take the place of what is behind it, and it sees that in its [`Backdrop`], as
    /// [`backdrop_blur`](crate::Painter::backdrop_blur) does.
    pub is_effect: bool,
}

/// The texts of a shader, as `mosaic_shader::Pixel` makes them.
#[derive(Clone, Copy, Debug)]
pub struct PixelShader<'a> {
    /// A number that no shader with other texts has.
    pub key: u64,
    /// For vertices, and for pixels.
    pub glsl: [&'a str; 2],
    /// With `vertex_main` and `fragment_main`.
    pub metal: &'a str,
}

/// What was painted behind an effect before it.
#[derive(Clone, Copy)]
pub struct Backdrop<'a> {
    /// Premultiplied, without gaps.
    pixels: &'a [u32],
    /// The size in pixels. 0 if there is nothing.
    width: usize,
    height: usize,
    /// From the view to these pixels.
    m: Affine,
}

impl Backdrop<'_> {
    /// Nothing.
    pub const NONE: Self = Self {
        pixels: &[],
        width: 0,
        height: 0,
        m: Affine::IDENTITY,
    };

    /// The color at a position in the view, mixed from the four nearest pixels. The outermost pixels go on beyond the edges.
    ///
    /// Shaders do the same with the same numbers.
    pub fn at(&self, p: Point) -> Color {
        if self.width == 0 || self.height == 0 {
            return Color::CLEAR;
        }
        let p = self.m.apply(p);
        // The place is rounded a little, so that the middle of a pixel gives this pixel alone.
        let near = |v: f32, size: usize| {
            let last = (size - 1) as f32;
            let v = ((v - 0.5).max(0.0).min(last) * 256.0 + 0.5) as u32;
            let first = (v >> 8) as usize;
            (first, (first + 1).min(size - 1), (v & 255) as f32 / 256.0)
        };
        let (left, right, across) = near(p.x, self.width);
        let (top, bottom, down) = near(p.y, self.height);
        let pixel = |x: usize, y: usize| {
            let pixel = self.pixels.get(y * self.width + x).copied();
            pixel.unwrap_or(0).to_le_bytes().map(f32::from)
        };
        let (a, b) = (pixel(left, top), pixel(right, top));
        let (c, d) = (pixel(left, bottom), pixel(right, bottom));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let [r, g, b, alpha] =
            [0, 1, 2, 3].map(|i| mix(mix(a[i], b[i], across), mix(c[i], d[i], across), down));
        let whole = (alpha + 0.5) as u8;
        if whole == 0 {
            return Color::CLEAR;
        }
        let straight = |v: f32| ((v / alpha).min(1.0) * 255.0 + 0.5) as u8;
        Color::rgba(straight(r), straight(g), straight(b), whole)
    }
}

impl Computed<'_> {
    /// Computes the pixels of `area` with at most so many threads, premultiplied and without gaps. `m` goes from the coordinates of
    /// [`rect`](Self::rect) to pixels, and `behind` has the pixels of a part of the picture for an effect.
    pub fn pixels(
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
        let behind = behind.map_or(Backdrop::NONE, |(pixels, bounds)| Backdrop {
            pixels,
            width: bounds.width(),
            height: bounds.height(),
            m: Affine::translate(-bounds.left as f32, -bounds.top as f32).then_inner(&to_picture),
        });
        let (most_x, most_y) = (self.rect.width(), self.rect.height());
        let row = |y: i32, out: &mut [u32]| {
            for (x, out) in (area.left..).zip(out) {
                let p = to_view.apply(Point::new(x as f32 + 0.5, y as f32 + 0.5));
                // Pixels at an edge can have their middle outside.
                let p = Point::new(p.x.max(0.0).min(most_x), p.y.max(0.0).min(most_y));
                *out = (self.reference)(p, &behind).premultiplied();
            }
        };
        out.resize(width * area.height(), 0);
        if width == 0 {
            return;
        }
        let threads = threads.min(out.len() / MIN_PIXELS).max(1);
        // More bands than threads, because some have more to do than others.
        let height = area.height().div_ceil(threads * 4).max(1);
        let bands = out
            .chunks_mut(height * width)
            .zip((area.top..).step_by(height));
        let work = |(band, top): (&mut [u32], i32)| {
            for (y, out) in (top..).zip(band.chunks_mut(width)) {
                row(y, out);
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
