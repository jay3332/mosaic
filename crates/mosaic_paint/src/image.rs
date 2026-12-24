//! Pictures to paint with.

use std::sync::OnceLock;

use crate::fingerprint::unique;
use crate::kernels::Kernels;
use crate::pixmap::Pixmap;

/// A picture prepared for being painted at any size.
///
/// Smaller versions are made when first needed and kept.
#[derive(Debug)]
pub struct Image {
    id: u64,
    pixmap: Pixmap,
    opaque: bool,
    half: OnceLock<Box<Image>>,
}

impl Image {
    /// Takes the pixels.
    pub fn new(pixmap: Pixmap) -> Self {
        let opaque = pixmap.pixels().iter().all(|p| p >> 24 == 255);
        Self {
            id: unique(),
            pixmap,
            opaque,
            half: OnceLock::new(),
        }
    }

    /// A number that no other picture in this program ever has. Renderers use it to recognize pictures they have a copy
    /// of.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// The pixels.
    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// Whether every pixel is opaque.
    pub fn is_opaque(&self) -> bool {
        self.opaque
    }

    /// The version to use when a pixel of this one is `scale` pixels large in the result: the smallest that still has
    /// at least as many pixels as the result.
    pub fn for_scale(&self, mut scale: f64) -> &Self {
        let mut image = self;
        // A little tolerance so that exactly half the size uses the exact averages.
        while scale <= 0.500_01 && (image.width() > 1 || image.height() > 1) {
            image = image.half.get_or_init(|| {
                Box::new(Self {
                    id: unique(),
                    pixmap: halve(&image.pixmap),
                    opaque: image.opaque,
                    half: OnceLock::new(),
                })
            });
            scale *= 2.0;
        }
        image
    }
}

/// Half the size. Every new pixel is the average of the area it covers, also when the size was odd.
fn halve(from: &Pixmap) -> Pixmap {
    let (w, h) = (from.width() as usize, from.height() as usize);
    let (new_w, new_h) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Pixmap::new(new_w as u32, new_h as u32);
    let pixels = from.pixels();
    if w % 2 == 0 && h % 2 == 0 {
        let k = Kernels::best();
        let rows = out.pixels_mut().chunks_exact_mut(new_w);
        for (to, pair) in rows.zip(pixels.chunks_exact(2 * w)) {
            let (top, bottom) = pair.split_at(w);
            k.halve(to, top, bottom);
        }
        return out;
    }
    // In units of 1 / new_w of a pixel, old pixel j covers new_w units from j * new_w, and new pixel i covers w units
    // from i * w. The same vertically.
    let parts = |i: usize, old: usize, new: usize| {
        let (from, to) = (i * old, (i + 1) * old);
        (from / new..to.div_ceil(new)).map(move |j| {
            let overlap = to.min((j + 1) * new) - from.max(j * new);
            (j, overlap as u64)
        })
    };
    let total = (w * h) as u64;
    for (y, row) in out.pixels_mut().chunks_exact_mut(new_w).enumerate() {
        for (x, to) in row.iter_mut().enumerate() {
            let mut sum = [total / 2; 4];
            for (j, down) in parts(y, h, new_h) {
                for (i, across) in parts(x, w, new_w) {
                    let p = pixels[j * w + i].to_le_bytes();
                    for (sum, p) in sum.iter_mut().zip(p) {
                        *sum += u64::from(p) * down * across;
                    }
                }
            }
            *to = u32::from_le_bytes(sum.map(|v| (v / total) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    #[test]
    fn halving_keeps_the_average() {
        let mut random = Random::new(1);
        for (w, h) in [(8, 8), (7, 5), (1, 9), (6, 1), (3, 2), (1, 1), (33, 20)] {
            let pixels: Vec<u32> = (0..w * h).map(|_| random.premultiplied()).collect();
            let average = |p: &[u32], shift: u32| {
                let sum: f64 = p.iter().map(|p| f64::from((p >> shift) & 255)).sum();
                sum / p.len() as f64
            };
            let small = halve(&Pixmap::from_pixels(w, h, pixels.clone()).unwrap());
            assert_eq!(small.width(), (w / 2).max(1));
            assert_eq!(small.height(), (h / 2).max(1));
            for shift in [0, 8, 16, 24] {
                let off = average(&pixels, shift) - average(small.pixels(), shift);
                assert!(off.abs() < 0.51, "{w} {h} {off}");
            }
        }
    }

    #[test]
    fn levels() {
        let image = Image::new(Pixmap::new(100, 64));
        assert!(!image.is_opaque());
        assert_eq!(image.for_scale(2.0).width(), 100);
        assert_eq!(image.for_scale(0.51).width(), 100);
        assert_eq!(image.for_scale(0.5).width(), 50);
        assert_eq!(image.for_scale(0.24).width(), 25);
        assert_eq!(image.for_scale(0.0).width(), 1);
    }
}
