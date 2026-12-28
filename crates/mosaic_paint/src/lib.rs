//! The software renderer of Mosaic, and the interface it shares with other renderers.
//!
//! A [`Renderer`] keeps memory from frame to frame. [`Renderer::paint`] gives a [`Canvas`] for a [`Pixmap`] or a part of
//! it, and that implements [`Painter`]:
//!
//! ```
//! use mosaic_paint::{Color, IRect, Painter, Pixmap, RRect, Rect, Renderer};
//!
//! let mut pixmap = Pixmap::new(100, 50);
//! let mut renderer = Renderer::new();
//! let area = pixmap.bounds();
//! let mut canvas = renderer.paint(&mut pixmap, area);
//! canvas.fill_rect(Rect::new(0.0, 0.0, 100.0, 50.0), Color::WHITE);
//! let button = RRect::uniform(Rect::new(10.0, 10.0, 80.0, 30.0), 6.0);
//! canvas.fill_rrect(&button, &Color::rgb(43, 192, 222).into());
//! drop(canvas);
//! assert_eq!(pixmap.get(50, 25), Color::rgb(43, 192, 222).premultiplied());
//! ```
//!
//! [`Target`] is for painting on other memory, such as that of a window, also with blue as the first byte.
//!
//! The same calls give the same bytes on every platform: with any set of [`kernels`], for the whole picture or part by
//! part, and with any number of threads. To keep it that way, nothing here uses functions of the platform's math
//! library or fused multiplication.

mod blur;
mod border;
mod canvas;
mod color;
mod compose;
mod computed;
mod coverage;
mod fingerprint;
mod geom;
mod glyph;
mod image;
pub mod kernels;
mod mask;
mod math;
mod paint;
mod painter;
mod parallel;
mod path;
mod pixmap;
#[cfg(feature = "png")]
pub mod png;
mod raster;
mod sampled;
mod shadow;
mod sides;
mod stroke;
mod svg;
mod target;
#[cfg(test)]
mod test_util;
mod wide;

pub use canvas::{Canvas, Renderer};
pub use color::Color;
pub use computed::{Backdrop, Computed, PixelShader, Reference};
pub use coverage::{BlurredBox, Coverage, Part, Span};
pub use fingerprint::Fingerprint;
pub use geom::{Affine, IRect, Point, RRect, Rect};
pub use glyph::{GlyphMask, GlyphRasterizer, PlacedGlyph};
pub use image::Image;
pub use kernels::Blend;
pub use paint::{
    BESIDE, Border, Cap, Gradient, GradientShape, ImagePaint, Join, Layer, LineStyle, Paint,
    Shadow, Side, Stop, Stroke, stretched,
};
pub use painter::Painter;
pub use parallel::ParallelRenderer;
pub use path::{FillRule, Path};
pub use pixmap::Pixmap;
pub use sampled::{Numbers, Sampled};
pub use target::{Order, Target};
