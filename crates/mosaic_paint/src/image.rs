//! Pictures to paint with.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::fingerprint::unique;
use crate::geom::IRect;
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
    live: Option<u64>,
    half: OnceLock<Box<Image>>,
    parts: Mutex<Parts>,
}

/// Parts of a picture that were cut out of it.
#[derive(Debug, Default)]
struct Parts {
    /// By left, top, right and bottom, in this order.
    all: Vec<([i32; 4], Arc<Image>)>,
    /// How many pixels they have together.
    pixels: usize,
}

impl Image {
    /// Takes the pixels.
    pub fn new(pixmap: Pixmap) -> Self {
        let opaque = pixmap.pixels().iter().all(|p| p >> 24 == 255);
        Self {
            id: unique(),
            pixmap,
            opaque,
            live: None,
            half: OnceLock::new(),
            parts: Mutex::default(),
        }
    }

    /// One of many that come after each other in the same place, such as those of a video, and that have this number together. Every pixel must be opaque.
    pub fn live(number: u64, pixmap: Pixmap) -> Self {
        Self {
            id: unique(),
            pixmap,
            opaque: true,
            live: Some(number),
            half: OnceLock::new(),
            parts: Mutex::default(),
        }
    }

    /// The number of [`Self::live`]. A renderer can put the copy of the next one where it has that of the one before.
    pub fn live_number(&self) -> Option<u64> {
        self.live
    }

    /// Gives the pixels back.
    pub fn into_pixmap(self) -> Pixmap {
        self.pixmap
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
                    live: image.live,
                    half: OnceLock::new(),
                    parts: Mutex::default(),
                })
            });
            scale *= 2.0;
        }
        image
    }

    /// A part as a picture of its own, into which nothing around it is ever mixed. It stays with this one, so that renderers recognize it.
    /// Nothing if there are no pixels in `area`.
    pub fn part(&self, area: &IRect) -> Option<Arc<Self>> {
        let all = self.pixmap.bounds();
        let area = area.intersect(&all);
        if area.is_empty() {
            return None;
        }
        let key = [area.left, area.top, area.right, area.bottom];
        // Whoever stopped while holding it has left it whole.
        let mut parts = self.parts.lock().unwrap_or_else(PoisonError::into_inner);
        let at = match parts.all.binary_search_by_key(&key, |part| part.0) {
            Ok(at) => return Some(parts.all[at].1.clone()),
            Err(at) => at,
        };
        let (left, width) = (area.left as usize, area.width());
        let rows = self.pixmap.pixels().chunks_exact(all.width());
        let rows = rows.skip(area.top as usize).take(area.height());
        let mut pixels = Vec::with_capacity(width * area.height());
        rows.for_each(|row| pixels.extend_from_slice(&row[left..left + width]));
        let size = pixels.len();
        let pixmap = Pixmap::from_pixels(width as u32, area.height() as u32, pixels)?;
        let part = Arc::new(Self::new(pixmap));
        // All tiles of a sheet fit in, but not every place of a window that moves over it.
        if parts.pixels + size > 4 * self.pixmap.pixels().len() + (1 << 16) {
            *parts = Parts::default();
            parts.all.push((key, part.clone()));
        } else {
            parts.all.insert(at, (key, part.clone()));
        }
        parts.pixels += size;
        Some(part)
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
    fn parts_are_cut_out_once() {
        let pixels = Pixmap::from_pixels(5, 3, (0..15).map(|n| 0xff00_0000 | n).collect());
        let image = Image::new(pixels.unwrap());
        let part = image.part(&IRect::new(3, 1, 9, 9)).unwrap();
        assert_eq!((part.width(), part.height()), (2, 2));
        let colors: Vec<u32> = part.pixmap().pixels().iter().map(|p| p & 255).collect();
        assert_eq!(colors, [8, 9, 13, 14]);
        // The same pixels, however they were asked for.
        assert_eq!(image.part(&IRect::new(3, 1, 2, 2)).unwrap().id(), part.id());
        assert_ne!(image.part(&IRect::new(3, 1, 2, 1)).unwrap().id(), part.id());
        assert!(image.part(&IRect::new(5, 0, 2, 2)).is_none());
        assert!(image.part(&IRect::new(1, 1, 0, 2)).is_none());
    }

    #[test]
    fn parts_do_not_pile_up() {
        let image = Image::new(Pixmap::new(300, 300));
        for left in 0..100 {
            image.part(&IRect::new(left, 0, 200, 300)).unwrap();
        }
        let parts = image.parts.lock().unwrap();
        let sum: usize = parts.all.iter().map(|p| p.1.pixmap().pixels().len()).sum();
        assert_eq!(parts.pixels, sum);
        assert!(sum <= 4 * 300 * 300 + (1 << 16));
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
