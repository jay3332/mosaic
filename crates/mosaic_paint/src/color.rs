//! Colors.

use crate::kernels::scale_px;

/// An sRGB color with alpha, not premultiplied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Opacity.
    pub a: u8,
}

impl Color {
    /// Nothing.
    pub const CLEAR: Self = Self::rgba(0, 0, 0, 0);
    /// Black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// White.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// An opaque color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    /// A color with opacity.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// From `0xRRGGBBAA`, the order in which colors are written.
    pub const fn hex(v: u32) -> Self {
        let [r, g, b, a] = v.to_be_bytes();
        Self::rgba(r, g, b, a)
    }

    /// The pixel for this color: premultiplied `0xAABBGGRR`.
    pub const fn premultiplied(self) -> u32 {
        // Alpha itself is multiplied by 255 / 255.
        let opaque = u32::from_le_bytes([self.r, self.g, self.b, 255]);
        scale_px(opaque, self.a as u32)
    }

    /// The color of a premultiplied pixel. Exact for opaque ones, otherwise as close as 8 bits allow.
    pub fn from_premultiplied(p: u32) -> Self {
        let [r, g, b, a] = p.to_le_bytes();
        if a == 0 {
            return Self::CLEAR;
        }
        let alpha = u32::from(a);
        let straight = |c: u8| ((u32::from(c) * 255 + alpha / 2) / alpha).min(255) as u8;
        Self::rgba(straight(r), straight(g), straight(b), a)
    }

    /// The same color with its opacity multiplied by `0.0..=1.0`.
    pub fn faded(self, opacity: f32) -> Self {
        let a = f32::from(self.a) * opacity.clamp(0.0, 1.0) + 0.5;
        Self { a: a as u8, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        assert_eq!(Color::hex(0x1122_3380), Color::rgba(0x11, 0x22, 0x33, 0x80));
        assert_eq!(Color::rgb(1, 2, 3).premultiplied(), 0xff03_0201);
        assert_eq!(Color::rgba(255, 128, 0, 128).premultiplied(), 0x8000_4080);
        assert_eq!(Color::rgba(200, 10, 20, 0).premultiplied(), 0);
        for a in 0..=255 {
            for c in 0..=255 {
                let color = Color::rgba(c, 255 - c, c / 2, a);
                let p = color.premultiplied();
                // Going back and forth doesn't lose anything more.
                assert_eq!(Color::from_premultiplied(p).premultiplied(), p, "{color:?}");
            }
        }
        assert_eq!(Color::WHITE.faded(0.5).a, 128);
        assert_eq!(Color::WHITE.faded(7.0).a, 255);
    }
}
