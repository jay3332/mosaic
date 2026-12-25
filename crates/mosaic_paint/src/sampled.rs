//! Pictures that a function for pixels reads.

use std::fmt;

use crate::color::Color;
use crate::fingerprint::unique;
use crate::image::Image;

/// A picture with one number for each pixel, such as heights.
pub struct Numbers {
    id: u64,
    width: u32,
    values: Vec<f32>,
}

impl Numbers {
    /// Takes the numbers, row by row from the top. Nothing if these aren't whole rows.
    pub fn new(width: u32, values: Vec<f32>) -> Option<Self> {
        let is_whole =
            width > 0 && !values.is_empty() && values.len().is_multiple_of(width as usize);
        is_whole.then(|| Self {
            id: unique(),
            width,
            values,
        })
    }

    /// A number that no other picture in this program ever has, as [`Image::id`].
    pub fn id(&self) -> u64 {
        self.id
    }

    /// How many are in a row.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        (self.values.len() / self.width as usize) as u32
    }

    /// All of them.
    pub fn values(&self) -> &[f32] {
        &self.values
    }
}

impl fmt::Debug for Numbers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Numbers({} by {})", self.width, self.height())
    }
}

/// A picture for [`Computed::pictures`](crate::Computed::pictures).
///
/// Places are parts of its width and height. Outside of it, the outermost pixels go on. Shaders do the same with the same numbers.
#[derive(Clone, Copy, Debug, Default)]
pub enum Sampled<'a> {
    /// It isn't there yet, or it is broken: clear everywhere.
    #[default]
    Missing,
    /// One with colors.
    Colors(&'a Image),
    /// One with numbers.
    Numbers(&'a Numbers),
}

/// The two pixels in a direction around a place, and how much there is of the second.
pub(crate) fn around(place: f32, size: usize) -> (usize, usize, f32) {
    let last = (size - 1) as f32;
    // It is rounded a little, so that the middle of a pixel gives this pixel alone.
    let place = ((place - 0.5).max(0.0).min(last) * 256.0 + 0.5) as u32;
    let first = (place >> 8) as usize;
    (
        first,
        (first + 1).min(size - 1),
        (place & 255) as f32 / 256.0,
    )
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The color for premultiplied parts from 0 to 255.
pub(crate) fn straight([r, g, b, alpha]: [f32; 4]) -> Color {
    let whole = (alpha + 0.5) as u8;
    if whole == 0 {
        return Color::CLEAR;
    }
    let straight = |v: f32| ((v / alpha).min(1.0) * 255.0 + 0.5) as u8;
    Color::rgba(straight(r), straight(g), straight(b), whole)
}

/// Mixes what is in the four pixels around a place, or takes that of the pixel there.
fn read<const N: usize>(
    (x, y): (f32, f32),
    (width, height): (u32, u32),
    smooth: bool,
    pixel: impl Fn(usize) -> [f32; N],
) -> [f32; N] {
    let (width, height) = (width as usize, height as usize);
    let (x, y) = (x * width as f32, y * height as f32);
    if !smooth {
        let within = |place: f32, size: usize| (place.max(0.0) as usize).min(size - 1);
        return pixel(within(y, height) * width + within(x, width));
    }
    let (left, right, across) = around(x, width);
    let (top, bottom, down) = around(y, height);
    let row = |y: usize| {
        let (a, b) = (pixel(y * width + left), pixel(y * width + right));
        std::array::from_fn::<_, N, _>(|i| mix(a[i], b[i], across))
    };
    let (above, below) = (row(top), row(bottom));
    std::array::from_fn(|i| mix(above[i], below[i], down))
}

impl Sampled<'_> {
    /// Pixels per row, and rows. 0 if there is nothing.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Missing => (0, 0),
            Self::Colors(image) => (image.width(), image.height()),
            Self::Numbers(numbers) => (numbers.width(), numbers.height()),
        }
    }

    /// The color at a place: mixed from the four nearest pixels, or that of the pixel there. A number is a gray, from 0 for black to 1 for
    /// white.
    pub fn at(&self, x: f32, y: f32, smooth: bool) -> Color {
        let size = self.size();
        if size.0 == 0 || size.1 == 0 {
            return Color::CLEAR;
        }
        match self {
            Self::Missing => Color::CLEAR,
            Self::Colors(image) => {
                let pixels = image.pixmap().pixels();
                straight(read((x, y), size, smooth, |i| {
                    pixels[i].to_le_bytes().map(f32::from)
                }))
            }
            Self::Numbers(_) => {
                // NaN is black.
                let gray = (self.value(x, y, smooth).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                Color::rgb(gray, gray, gray)
            }
        }
    }

    /// The number at a place, in the same way. For a picture with colors this is how much red there is, from 0 to 1, which is how light a gray
    /// is.
    pub fn value(&self, x: f32, y: f32, smooth: bool) -> f32 {
        match self {
            Self::Numbers(numbers) => {
                let [value] = read((x, y), self.size(), smooth, |i| [numbers.values[i]]);
                value
            }
            _ => f32::from(self.at(x, y, smooth).r) / 255.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixmap::Pixmap;

    #[test]
    fn whole_rows() {
        assert!(Numbers::new(0, vec![1.0]).is_none());
        assert!(Numbers::new(2, vec![1.0; 3]).is_none());
        assert!(Numbers::new(2, Vec::new()).is_none());
        let numbers = Numbers::new(2, vec![1.0; 6]).unwrap();
        assert_eq!((numbers.width(), numbers.height()), (2, 3));
    }

    #[test]
    fn numbers_between_pixels() {
        let numbers = Numbers::new(2, vec![0.0, 1.0, 2.0, 7.0]).unwrap();
        let all = Sampled::Numbers(&numbers);
        for (x, y, smooth, cell) in [
            (0.25, 0.25, 0.0, 0.0),
            (0.75, 0.25, 1.0, 1.0),
            (0.5, 0.25, 0.5, 1.0),
            (0.5, 0.5, 2.5, 7.0),
            (-3.0, 0.75, 2.0, 2.0),
            (f32::INFINITY, 9.0, 7.0, 7.0),
            (f32::NAN, 0.0, 0.0, 0.0),
        ] {
            assert_eq!(all.value(x, y, true), smooth, "{x} {y}");
            assert_eq!(all.value(x, y, false), cell, "{x} {y}");
        }
        assert_eq!(all.at(0.5, 0.25, true), Color::rgb(128, 128, 128));
        assert_eq!(all.at(1.0, 1.0, true), Color::rgb(255, 255, 255));
        let strange = Numbers::new(1, vec![f32::NAN]).unwrap();
        assert_eq!(
            Sampled::Numbers(&strange).at(0.5, 0.5, true),
            Color::rgb(0, 0, 0)
        );
    }

    #[test]
    fn colors_between_pixels() {
        let colors = [255, 0, 0, 255, 0, 0, 255, 0];
        let image = Image::new(Pixmap::from_straight(2, 1, &colors).unwrap());
        let all = Sampled::Colors(&image);
        assert_eq!(all.at(0.0, 0.0, true), Color::rgb(255, 0, 0));
        // Nothing of the color of a clear pixel is seen.
        assert_eq!(all.at(0.5, 0.0, true), Color::rgba(255, 0, 0, 128));
        assert_eq!(all.at(0.5, 0.0, false), Color::CLEAR);
        assert_eq!(all.value(0.1, 0.0, false), 1.0);
        assert_eq!(Sampled::Missing.at(0.5, 0.5, true), Color::CLEAR);
        assert_eq!(Sampled::Missing.value(0.5, 0.5, true), 0.0);
    }
}
