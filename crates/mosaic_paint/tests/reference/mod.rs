//! A slow renderer that is right: exact areas in `f64`, written without looking at how the fast one works.
//!
//! What a shape is follows from its definition: a rounded rectangle is what its four corners leave of a rectangle, a line
//! is everything its pen touches, and a blurred shape is an integral.

pub mod area;
pub mod blurred;
pub mod shapes;
pub mod stroke;

use mosaic_paint::Affine;

/// A position.
pub type P = [f64; 2];

/// The corners of a closed outline.
pub type Outline = Vec<P>;

/// Transforms outlines.
pub fn transform(m: &Affine, outlines: &[Outline]) -> Vec<Outline> {
    let [a, b, c, d, e, f] = [m.a, m.b, m.c, m.d, m.e, m.f].map(f64::from);
    let place = |[x, y]: &P| [a * x + c * y + e, b * x + d * y + f];
    outlines
        .iter()
        .map(|o| o.iter().map(place).collect())
        .collect()
}
