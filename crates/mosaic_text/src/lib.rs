//! Fonts and paragraphs for the native runtime.
//!
//! A [`FontDb`] finds fonts: those an app registers, those of the machine, or the ones that come with Mosaic. A
//! [`Paragraph`] turns styled text into lines of glyphs, answers how wide and high it is, and knows where carets and
//! selections go. A [`Font`] draws a glyph as a path, as colored shapes or as a picture.
//!
//! Lengths are in px, y goes down, and positions in a text count Unicode scalar values.
//!
//! # Features
//!
//! `shaping` (on by default) follows every rule of a font: ligatures, contextual forms, right-to-left and Indic
//! scripts. Without it an app is about 550 kB smaller and lays all text out from left to right, with kerning and
//! accents, which is right for Latin, Greek, Cyrillic, Chinese, Japanese and Korean.
//!
//! `fonts`, which is part of `shaping`, reads font files. `bidi`, also a part of it, is only about the order of text
//! that is read from the right. A program for terminals needs nothing else than that: there, [`FontDb::cells`] takes the
//! place of fonts.

pub mod assets;
mod bidi;
mod few;
mod font;
mod geometry;
mod hash;
mod paragraph;
mod shape;
mod style;
#[cfg(test)]
mod testing;
pub mod unicode;

pub use font::{
    BitmapPixels, ColorSink, ColorStop, Composite, Decoration, Extend, FaceInfo, Family, Fill,
    Font, FontData, FontDb, FontError, FontFace, FontId, FontMetrics, Generic, GlyphBitmap,
    GlyphFormat, Loader, OutlineSink, PaintedSign, SignPainter, Transform, faces,
};
pub use geometry::{Rect, Size};
pub use paragraph::{Affinity, Cursor, GlyphRun, Glyphs, Line, Paragraph, PlacedGlyph};
pub use shape::{Cells, count_cells};
pub use style::{Align, Direction, MOST_BALANCED, Overflow, ParagraphStyle, Span, TextStyle, Wrap};

/// Splits a horizontal glyph position in device pixels into a whole pixel and a quarter: 0, 1, 2 or 3. A cache of
/// drawn glyphs keeps up to four pictures per glyph, and spacing is right to an eighth of a pixel.
///
/// ```
/// assert_eq!(mosaic_text::subpixel(10.3), (10, 1));
/// assert_eq!(mosaic_text::subpixel(10.9), (11, 0));
/// assert_eq!(mosaic_text::subpixel(-0.25), (-1, 3));
/// ```
pub fn subpixel(x: f32) -> (i32, u8) {
    let quarters = (x * 4.0).round() as i32;
    (quarters.div_euclid(4), quarters.rem_euclid(4) as u8)
}
