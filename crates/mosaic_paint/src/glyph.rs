//! Letters and other small shapes as masks.

use crate::fingerprint::unique;
use crate::geom::{Affine, IRect};
use crate::path::{FillRule, Path};
use crate::raster::{Cover, Raster, Run, Sink};
use crate::wide::Map;

/// The largest side of a mask.
const MAX_SIDE: usize = 4096;

/// How much of each pixel a small shape covers.
///
/// Letters are painted many times in the same few sizes, so it pays to compute this once.
#[derive(Clone, Eq, Debug, Default)]
pub struct GlyphMask {
    id: u64,
    /// Position of the first pixel relative to the origin of the shape, for example a letter's place on the baseline.
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    /// Bytes per row: the width rounded up to a multiple of 8. What is added is zero, so that whole vectors can be
    /// painted without looking at the width.
    stride: usize,
    data: Vec<u8>,
}

impl GlyphMask {
    /// Copies a mask with one byte per pixel and `width` bytes per row, as font libraries produce them. `left` and `top`
    /// say where its first pixel is, relative to the origin; most glyphs have a negative `top`.
    ///
    /// Returns nothing if the number of bytes doesn't match or a side has more than 4096 pixels.
    pub fn new(left: i32, top: i32, width: u32, height: u32, alpha: &[u8]) -> Option<Self> {
        let mut mask = Self::empty(IRect {
            left,
            top,
            right: left.checked_add_unsigned(width)?,
            bottom: top.checked_add_unsigned(height)?,
        })?;
        if alpha.len() != width as usize * height as usize {
            return None;
        }
        if width > 0 {
            let rows = alpha.chunks_exact(width as usize);
            for (to, from) in mask.data.chunks_exact_mut(mask.stride).zip(rows) {
                to[..from.len()].copy_from_slice(from);
            }
        }
        Some(mask)
    }

    fn empty(area: IRect) -> Option<Self> {
        let (width, height) = (area.width(), area.height());
        let stride = width.next_multiple_of(8);
        (width <= MAX_SIDE && height <= MAX_SIDE).then(|| Self {
            id: unique(),
            left: area.left,
            top: area.top,
            width: width as u32,
            height: height as u32,
            stride,
            data: vec![0; stride * height],
        })
    }

    /// A number that only copies of this mask have, or 0 for one that never had any pixels. Renderers use it to
    /// recognize masks they have a copy of.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The mask's place relative to the origin.
    pub fn bounds(&self) -> IRect {
        IRect::new(self.left, self.top, self.width as i32, self.height as i32)
    }

    /// The bytes of a row.
    pub fn row(&self, y: u32) -> &[u8] {
        let at = y as usize * self.stride;
        self.data
            .get(at..at + self.width as usize)
            .unwrap_or_default()
    }

    /// Bytes from one row to the next, a multiple of 8.
    pub(crate) fn stride(&self) -> usize {
        self.stride
    }

    /// All bytes, including those added to each row.
    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    /// Memory used, in bytes.
    pub fn size(&self) -> usize {
        size_of::<Self>() + self.data.len()
    }
}

/// Masks are equal if their pixels are.
impl PartialEq for GlyphMask {
    fn eq(&self, o: &Self) -> bool {
        self.bounds() == o.bounds() && self.data == o.data
    }
}

/// A mask at a place in the picture.
#[derive(Clone, Copy, Debug)]
pub struct PlacedGlyph<'a> {
    /// The mask.
    pub mask: &'a GlyphMask,
    /// Where its origin goes, in pixels of the picture.
    pub x: i32,
    /// Where its origin goes, in pixels of the picture.
    pub y: i32,
}

impl PlacedGlyph<'_> {
    /// The pixels of the picture that the mask is for.
    pub fn bounds(&self) -> IRect {
        let b = self.mask.bounds();
        IRect {
            left: b.left.saturating_add(self.x),
            top: b.top.saturating_add(self.y),
            right: b.right.saturating_add(self.x),
            bottom: b.bottom.saturating_add(self.y),
        }
    }
}

/// Computes masks from outlines. Reuse one for many glyphs, since it keeps its memory.
#[derive(Default)]
pub struct GlyphRasterizer {
    raster: Raster,
}

impl GlyphRasterizer {
    /// Makes one.
    pub fn new() -> Self {
        Self::default()
    }

    /// The mask of a filled path after `m`, which scales font units to pixels and turns the y axis if needed, and may
    /// move the glyph by a part of a pixel.
    ///
    /// Shapes larger than 4096 pixels on a side give an empty mask; paint those as paths.
    pub fn mask(&mut self, path: &Path, m: &Affine, rule: FillRule) -> GlyphMask {
        // The control points may be farther out than the shape itself, so the result is cut to size afterwards.
        let area = m.pixels(&path.bounds());
        let Some(mut mask) = GlyphMask::empty(area) else {
            return GlyphMask::default();
        };
        self.raster.begin(area, m);
        path.flatten(&Map::new(m), &mut self.raster);
        let mut used = Fill {
            mask: &mut mask,
            used: IRect::EMPTY,
        };
        self.raster.finish(rule, &mut used);
        let used = used.used;
        mask.crop(used);
        mask
    }
}

impl GlyphMask {
    fn crop(&mut self, area: IRect) {
        if area == self.bounds() {
            return;
        }
        let Some(mut small) = Self::empty(area) else {
            return;
        };
        for y in area.top..area.bottom {
            let from = self.row((y - self.top) as u32);
            let from = &from[(area.left - self.left) as usize..][..area.width()];
            let at = (y - area.top) as usize * small.stride;
            small.data[at..at + from.len()].copy_from_slice(from);
        }
        *self = small;
    }
}

struct Fill<'a> {
    mask: &'a mut GlyphMask,
    used: IRect,
}

impl Sink for Fill<'_> {
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
        for run in runs {
            self.used = self.used.union(&IRect {
                left: run.x0,
                top: y0,
                right: run.x1,
                bottom: y1,
            });
            let n = (run.x1 - run.x0) as usize;
            for y in y0..y1 {
                let at = (y - self.mask.top) as usize * self.mask.stride
                    + (run.x0 - self.mask.left) as usize;
                let to = &mut self.mask.data[at..at + n];
                match run.cover {
                    Cover::Even(v) => to.fill(v),
                    Cover::Bytes(_) => to.copy_from_slice(run.bytes(bytes).unwrap_or_default()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Point, Rect};

    #[test]
    fn copies_rows() {
        let alpha: Vec<u8> = (0..27).collect();
        let mask = GlyphMask::new(-1, -3, 9, 3, &alpha).unwrap();
        assert_eq!(mask.stride(), 16);
        assert_eq!(mask.row(2), &alpha[18..]);
        assert_eq!(mask.bounds(), IRect::new(-1, -3, 9, 3));
        assert_eq!(&mask.data()[9..16], [0; 7]);
        assert!(GlyphMask::new(0, 0, 9, 3, &alpha[1..]).is_none());
        assert!(GlyphMask::new(0, 0, 5000, 0, &[]).is_none());
        assert!(GlyphMask::new(i32::MAX, 0, 9, 3, &alpha).is_none());
        assert!(GlyphMask::new(0, 0, 0, 0, &[]).is_some());
    }

    #[test]
    fn masks_are_tight() {
        let mut path = Path::new();
        path.rect(Rect::new(100.0, 0.0, 300.0, 500.0));
        // A control point far away from the curve.
        path.move_to(Point::new(100.0, 0.0));
        path.quad_to(Point::new(250.0, -400.0), Point::new(400.0, 0.0));
        path.close();
        // Font units with y upward, 10 pixels for 1000 units, half a pixel to the right.
        let m = Affine::new(0.01, 0.0, 0.0, -0.01, 0.5, 0.0);
        let mask = GlyphRasterizer::new().mask(&path, &m, FillRule::NonZero);
        assert_eq!(mask.bounds(), IRect::new(1, -5, 4, 7));
        assert_eq!(mask.row(0), [128, 255, 255, 128]);
        let empty = GlyphRasterizer::new().mask(&Path::new(), &m, FillRule::NonZero);
        assert!(empty.bounds().is_empty());
    }
}
