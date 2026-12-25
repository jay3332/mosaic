//! Memory that is painted on.

use crate::color::Color;
use crate::geom::IRect;
use crate::kernels::swap_rb_px;
use crate::pixmap::Pixmap;

/// The order of the channels in the bytes of a pixel.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Order {
    /// R, G, B, A: `0xAABBGGRR`, like a [`Pixmap`].
    #[default]
    Rgba,
    /// B, G, R, A: `0xAARRGGBB`, like the windows of most systems.
    Bgra,
}

impl Order {
    /// The premultiplied pixel for a color.
    pub const fn pixel(self, color: Color) -> u32 {
        match self {
            Self::Rgba => color.premultiplied(),
            Self::Bgra => swap_rb_px(color.premultiplied()),
        }
    }
}

/// Pixels to paint on, wherever they are: a [`Pixmap`], or the memory that a window shows.
///
/// They are premultiplied. What is painted is the same in every order, channel by channel.
#[derive(Debug)]
pub struct Target<'a> {
    pub(crate) pixels: &'a mut [u32],
    pub(crate) bounds: IRect,
    pub(crate) stride: usize,
    pub(crate) order: Order,
}

impl<'a> Target<'a> {
    /// Rows of `width` pixels, with `stride` pixels from the start of one to the next.
    ///
    /// Returns nothing if there are too few pixels, or more than `i32::MAX`.
    pub fn new(
        pixels: &'a mut [u32],
        width: u32,
        height: u32,
        stride: usize,
        order: Order,
    ) -> Option<Self> {
        let needed = (height as usize).checked_mul(stride)?;
        let fits = needed <= i32::MAX as usize && width as usize <= stride;
        Some(Self {
            pixels: pixels.get_mut(..needed).filter(|_| fits)?,
            bounds: IRect::new(0, 0, width as i32, height as i32),
            stride,
            order,
        })
    }

    /// The whole area.
    pub fn bounds(&self) -> IRect {
        self.bounds
    }

    /// The same pixels, for a while.
    pub fn reborrow(&mut self) -> Target<'_> {
        Target {
            pixels: self.pixels,
            ..*self
        }
    }
}

impl<'a> From<&'a mut Pixmap> for Target<'a> {
    fn from(pixmap: &'a mut Pixmap) -> Self {
        let bounds = pixmap.bounds();
        Self {
            stride: bounds.width(),
            bounds,
            pixels: pixmap.pixels_mut(),
            order: Order::Rgba,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_that_fit() {
        let mut pixels = [0; 12];
        let mut fits = |width, height, stride| {
            Target::new(&mut pixels, width, height, stride, Order::Bgra).is_some()
        };
        assert!(fits(4, 3, 4) && fits(3, 3, 4) && fits(0, 0, 0) && fits(0, 9, 1));
        assert!(!fits(4, 4, 4) && !fits(5, 2, 4) && !fits(1, u32::MAX, usize::MAX));
    }

    #[test]
    fn colors_in_both_orders() {
        let color = Color::rgba(255, 128, 0, 128);
        assert_eq!(Order::Rgba.pixel(color).to_le_bytes(), [128, 64, 0, 128]);
        assert_eq!(Order::Bgra.pixel(color).to_le_bytes(), [0, 64, 128, 128]);
    }
}
