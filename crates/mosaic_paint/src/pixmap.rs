//! Pictures in memory.

use crate::geom::IRect;

/// Pixels in rows without gaps, premultiplied, with the bytes of each in the order R, G, B, A.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Pixmap {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl Pixmap {
    /// Transparent pixels.
    ///
    /// # Panics
    /// If the picture has more than `i32::MAX` pixels.
    pub fn new(width: u32, height: u32) -> Self {
        let n = u64::from(width) * u64::from(height);
        assert!(n <= i32::MAX as u64, "picture too large");
        Self {
            width,
            height,
            pixels: vec![0; n as usize],
        }
    }

    /// Takes existing pixels, `0xAABBGGRR` and premultiplied. Returns nothing if their number doesn't match the size.
    pub fn from_pixels(width: u32, height: u32, pixels: Vec<u32>) -> Option<Self> {
        let n = u64::from(width) * u64::from(height);
        (n <= i32::MAX as u64 && n as usize == pixels.len()).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    /// Gives the memory back.
    pub fn into_pixels(self) -> Vec<u32> {
        self.pixels
    }

    /// Converts R, G, B, A bytes that are not premultiplied, as image files have them.
    pub fn from_straight(width: u32, height: u32, bytes: &[u8]) -> Option<Self> {
        let (pixels, rest) = bytes.as_chunks::<4>();
        if !rest.is_empty() {
            return None;
        }
        let pixels = pixels
            .iter()
            .map(|&[r, g, b, a]| crate::Color::rgba(r, g, b, a).premultiplied())
            .collect();
        Self::from_pixels(width, height, pixels)
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The whole area.
    pub fn bounds(&self) -> IRect {
        IRect::new(0, 0, self.width as i32, self.height as i32)
    }

    /// All pixels, row by row, as `0xAABBGGRR`.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// All pixels, for changing.
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// The bytes of all pixels: R, G, B, A and so on.
    pub fn bytes(&self) -> &[u8] {
        let p = self.pixels.as_ptr().cast::<u8>();
        // SAFETY: every `u32` is four initialized bytes, and bytes need no alignment.
        unsafe { std::slice::from_raw_parts(p, self.pixels.len() * 4) }
    }

    /// One pixel, or a transparent one outside.
    pub fn get(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        self.pixels[y as usize * self.width as usize + x as usize]
    }

    /// Makes every pixel transparent and changes the size, keeping the memory if it is large enough.
    pub fn reset(&mut self, width: u32, height: u32) {
        let mut pixels = std::mem::take(&mut self.pixels);
        pixels.clear();
        let n = u64::from(width) * u64::from(height);
        assert!(n <= i32::MAX as u64, "picture too large");
        pixels.resize(n as usize, 0);
        *self = Self {
            width,
            height,
            pixels,
        };
    }
}

impl std::fmt::Debug for Pixmap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pixmap")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_rgba() {
        let mut p = Pixmap::new(2, 1);
        p.pixels_mut()[0] = crate::Color::rgb(1, 2, 3).premultiplied();
        assert_eq!(p.bytes(), [1, 2, 3, 255, 0, 0, 0, 0]);
        assert_eq!(p.get(0, 0), 0xff03_0201);
        assert_eq!(p.get(-1, 0), 0);
        assert_eq!(p.get(0, 1), 0);
        assert_eq!(
            Pixmap::from_straight(2, 1, &[1, 2, 3, 255, 9, 9, 9, 0]),
            Some(p)
        );
        assert!(Pixmap::from_pixels(2, 2, vec![0; 3]).is_none());
    }
}
