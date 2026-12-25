//! What a renderer can do.

use crate::color::Color;
use crate::computed::Computed;
use crate::geom::{Affine, IRect, RRect, Rect};
use crate::glyph::PlacedGlyph;
use crate::image::Image;
use crate::paint::{Border, ImagePaint, Layer, Paint, Shadow, Side, Stroke};
use crate::path::{FillRule, Path};
use crate::sides;

/// Paints shapes one over the other.
///
/// Positions go through the current transform, except those of glyphs. Shapes are antialiased; edges that are at whole
/// pixels after the transform are sharp, and shapes that share such an edge neither overlap nor leave a gap. Callers
/// that want that for all boxes round them with [`Affine::snap`] first.
///
/// Arguments that make no sense, such as empty rectangles or numbers that are not finite, paint nothing or something
/// arbitrary, but never fail.
pub trait Painter {
    /// Remembers the transform and the clip.
    fn save(&mut self);

    /// Goes back to the transform and clip of the last `save` that was not undone yet.
    ///
    /// Within a layer this only undoes what was saved within it.
    fn restore(&mut self);

    /// Applies a transform before the current one: `m` is relative to the coordinates in use.
    fn transform(&mut self, m: &Affine);

    /// The transform from current coordinates to pixels of the picture.
    fn current_transform(&self) -> Affine;

    /// The pixels that can be painted. What is outside may be skipped.
    fn clip_bounds(&self) -> IRect;

    /// Limits painting to the inside of a shape, and to the current clip.
    fn clip_rrect(&mut self, shape: &RRect);

    /// Limits painting to the inside of a path, and to the current clip.
    fn clip_path(&mut self, path: &Path, rule: FillRule);

    /// Fills a rounded rectangle.
    fn fill_rrect(&mut self, shape: &RRect, paint: &Paint);

    /// Draws a border along the inside of a rounded rectangle.
    ///
    /// Under an opaque border, fill only [`RRect::inset`] by half of the border's width: otherwise a little of the
    /// background shows at rounded corners.
    fn border(&mut self, shape: &RRect, border: &Border, paint: &Paint);

    /// Draws a border whose sides, from the top one clockwise, may look different from each other. Where two of them meet, the corner is divided
    /// along the line from the outer to the inner corner.
    fn border_sides(&mut self, shape: &RRect, sides: &[Side; 4]) {
        sides::paint(self, shape, sides);
    }

    /// Draws the shadow of a rounded rectangle, but not under it.
    fn shadow(&mut self, shape: &RRect, shadow: &Shadow);

    /// Fills a path.
    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint);

    /// Draws a line along a path.
    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint);

    /// Paints through the masks of letters. Their positions are pixels of the picture: the current transform doesn't
    /// apply, because masks are made for one size.
    fn glyphs(&mut self, glyphs: &[PlacedGlyph], paint: &Paint);

    /// Blurs what has been painted inside a shape so far, in the current layer. `sigma` is the standard deviation, like
    /// the length in CSS `blur()`. Pixels outside the shape's bounding box or the clip don't influence the result, so
    /// a renderer that repaints only a part of the picture has to include the whole shape.
    fn backdrop_blur(&mut self, shape: &RRect, sigma: f32);

    /// Paints a rectangle with colors that a function computes. For an effect, the same is true as for the shape of
    /// [`backdrop_blur`](Self::backdrop_blur). To fade one, put it into a layer; an effect only sees what is in the same layer.
    fn computed(&mut self, computed: &Computed);

    /// Starts a group of things that will be treated as one picture, and saves the state.
    fn push_layer(&mut self, layer: &Layer);

    /// Ends the last group, paints it, and restores the state.
    fn pop_layer(&mut self);

    /// Fills a rectangle with a color.
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.fill_rrect(&rect.into(), &color.into());
    }

    /// Paints a picture stretched to a rectangle.
    fn image(&mut self, image: &Image, rect: Rect, opacity: f32) {
        let paint = ImagePaint {
            image,
            rect,
            opacity,
        };
        self.fill_rrect(&rect.into(), &paint.into());
    }
}
