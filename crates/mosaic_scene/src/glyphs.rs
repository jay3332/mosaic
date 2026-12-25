//! Pictures of letters and icons, kept from frame to frame.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use mosaic_paint::{
    Affine, Cap, Color, FillRule, GlyphMask, GlyphRasterizer, IRect, Image, Join, Painter, Path,
    Pixmap, Point as PxPoint, Rect as PxRect, Renderer, Stroke,
};
use mosaic_text::{Font, FontDb, FontId, GlyphFormat, OutlineSink};

use crate::emoji;

/// Letters larger than this, in device pixels, are painted as shapes.
const LARGEST_MASK: f32 = 200.0;

/// Memory for pictures of letters, in bytes, above which those not used lately are thrown away.
const MOST_MEMORY: usize = 3 << 20;

/// What a picture is of. Everything that decides how it looks.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    /// Number of the glyph, or of the icon.
    glyph: u32,
    /// Bits of the size in device pixels.
    size: u32,
    /// Color of the text, for pictures that have colors of their own; thickness of the lines of an icon.
    extra: u32,
    /// Number of the font, or [`ICON`].
    font: u16,
    /// Quarters of a pixel to the right, or [`SHAPE`]. Of an icon, 1 if it is filled by the rule `EvenOdd`.
    shift: u8,
}

const ICON: u16 = u16::MAX;
const SHAPE: u8 = u8::MAX;

/// Multiplies and rotates: keys are few and nobody attacks them.
#[derive(Default)]
pub(crate) struct QuickHasher(u64);

impl Hasher for QuickHasher {
    fn finish(&self) -> u64 {
        // The table uses the top bits and the bottom ones.
        self.0 ^ self.0 >> 32
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(u64::from(n));
    }
    fn write_u16(&mut self, n: u16) {
        self.write_u64(u64::from(n));
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(23) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

pub(crate) type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<QuickHasher>>;

/// A drawn letter or icon.
pub(crate) enum Drawn {
    /// How much of each pixel it covers.
    Mask(GlyphMask),
    /// With its own colors, and where that picture goes, relative to the origin.
    Picture(Image, IRect),
    /// Its outline in device pixels, relative to the origin.
    Shape(Path),
}

impl Drawn {
    /// The pixels it covers, relative to the origin.
    pub fn bounds(&self) -> IRect {
        match self {
            Self::Mask(mask) => mask.bounds(),
            Self::Picture(_, area) => *area,
            Self::Shape(path) if path.is_empty() => IRect::EMPTY,
            Self::Shape(path) => path.bounds().outer(),
        }
    }

    fn memory(&self) -> usize {
        match self {
            Self::Mask(mask) => mask.size(),
            Self::Picture(image, _) => 4 * image.width() as usize * image.height() as usize,
            // About 40 points.
            Self::Shape(_) => 400,
        }
    }
}

struct Entry {
    drawn: Drawn,
    /// The last frame that used it.
    used: u32,
}

/// Which letter to draw.
#[derive(Clone, Copy)]
pub(crate) struct Letter {
    pub font: FontId,
    pub glyph: u32,
    /// In device pixels.
    pub size: f32,
    /// Of the text, as `0xRRGGBBAA`.
    pub color: u32,
}

/// Pictures of letters and icons.
#[derive(Default)]
pub(crate) struct Glyphs {
    numbers: QuickMap<Key, u32>,
    entries: Vec<Entry>,
    memory: usize,
    frame: u32,
    tools: Tools,
}

#[derive(Default)]
struct Tools {
    raster: GlyphRasterizer,
    path: Path,
    /// Only made for icons and glyphs with colors.
    renderer: Option<Box<Renderer>>,
}

impl Glyphs {
    /// Starts a frame, and forgets what the last ones didn't use if there is too much.
    pub fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        if self.memory > MOST_MEMORY {
            self.shrink();
        }
    }

    fn shrink(&mut self) {
        let frame = self.frame;
        let recent = |entry: &Entry| frame.wrapping_sub(entry.used) <= 2;
        let mut moved = Vec::with_capacity(self.entries.len());
        let mut kept = 0;
        for entry in &self.entries {
            moved.push(recent(entry).then_some(kept));
            kept += u32::from(recent(entry));
        }
        self.numbers.retain(|_, n| match moved[*n as usize] {
            Some(new) => {
                *n = new;
                true
            }
            None => false,
        });
        self.entries.retain(recent);
        self.memory = self.entries.iter().map(|e| e.drawn.memory()).sum();
    }

    /// The number of the picture of a letter, `shift` quarters of a pixel to the right. With `turned`, or for a large
    /// one, it is a shape, for which `shift` doesn't matter.
    pub fn letter(&mut self, db: &FontDb, letter: Letter, shift: u8, turned: bool) -> u32 {
        let font = db.font(letter.font);
        let mut key = Key {
            glyph: letter.glyph,
            size: letter.size.to_bits(),
            extra: 0,
            font: letter.font.index() as u16,
            shift,
        };
        if turned || letter.size > LARGEST_MASK {
            key.shift = SHAPE;
        }
        // Looked up twice for glyphs with colors, which are few.
        if let Some(n) = self.known(&key) {
            return n;
        }
        if font.format(letter.glyph) != GlyphFormat::Outline {
            key.extra = letter.color;
            key.shift = 0;
            if let Some(n) = self.known(&key) {
                return n;
            }
            if let Some((image, area)) = emoji::draw(
                font,
                letter.glyph,
                letter.size,
                letter.color,
                self.tools.renderer.get_or_insert_default(),
            ) {
                return self.add(key, Drawn::Picture(image, area));
            }
            // Its outline is better than nothing.
        }
        let drawn = self.tools.letter(font, letter, key.shift);
        self.add(key, drawn)
    }

    /// The number of the picture of an icon with sides of `side` device pixels. `icon` tells icons apart, `lines` is
    /// the thickness of its lines in device pixels, or 0 to fill it by `rule`.
    pub fn icon(
        &mut self,
        icon: u32,
        path: &Path,
        scale: f32,
        side: u32,
        lines: f32,
        rule: FillRule,
    ) -> u32 {
        let key = Key {
            glyph: icon,
            size: side,
            extra: lines.to_bits(),
            font: ICON,
            shift: u8::from(rule == FillRule::EvenOdd),
        };
        if let Some(n) = self.known(&key) {
            return n;
        }
        let mask = self.tools.icon(path, scale, side, lines, rule);
        self.add(key, Drawn::Mask(mask))
    }

    fn known(&mut self, key: &Key) -> Option<u32> {
        let n = *self.numbers.get(key)?;
        self.entries[n as usize].used = self.frame;
        Some(n)
    }

    fn add(&mut self, key: Key, drawn: Drawn) -> u32 {
        self.memory += drawn.memory();
        self.entries.push(Entry {
            drawn,
            used: self.frame,
        });
        let n = self.entries.len() as u32 - 1;
        self.numbers.insert(key, n);
        n
    }

    /// A picture by its number, which is good until the next frame.
    pub fn get(&self, n: u32) -> &Drawn {
        &self.entries[n as usize].drawn
    }

    /// Forgets icons, whose numbers are about to be used for others.
    pub fn forget_icons(&mut self) {
        self.numbers.retain(|key, _| key.font != ICON);
    }
}

impl Tools {
    fn letter(&mut self, font: &Font, letter: Letter, shift: u8) -> Drawn {
        self.path.clear();
        font.outline(letter.glyph, letter.size, &mut Outline(&mut self.path));
        if shift == SHAPE {
            return Drawn::Shape(self.path.clone());
        }
        let shift = Affine::translate(f32::from(shift) * 0.25, 0.0);
        Drawn::Mask(self.raster.mask(&self.path, &shift, FillRule::NonZero))
    }

    fn icon(
        &mut self,
        path: &Path,
        scale: f32,
        side: u32,
        lines: f32,
        rule: FillRule,
    ) -> GlyphMask {
        let m = Affine::scale(scale, scale);
        if lines <= 0.0 {
            return self.raster.mask(path, &m, rule);
        }
        // Lines may reach a little beyond the canvas of the icon.
        let edge = 2;
        let all = side + 2 * edge;
        let mut pixmap = Pixmap::new(all, all);
        let renderer = self.renderer.get_or_insert_default();
        let bounds = pixmap.bounds();
        let mut canvas = renderer.paint(&mut pixmap, bounds);
        canvas.transform(&Affine::translate(edge as f32, edge as f32));
        paint_icon(&mut canvas, path, scale, lines, rule, Color::WHITE);
        drop(canvas);
        let alpha: Vec<u8> = pixmap.pixels().iter().map(|p| (p >> 24) as u8).collect();
        GlyphMask::new(-(edge as i32), -(edge as i32), all, all, &alpha).unwrap_or_default()
    }
}

/// Draws the lines of an icon, or fills it by `rule`, `scale` times as large as its canvas. `lines` is how thick they are after
/// that.
pub(crate) fn paint_icon(
    painter: &mut dyn Painter,
    path: &Path,
    scale: f32,
    lines: f32,
    rule: FillRule,
    color: Color,
) {
    painter.save();
    painter.transform(&Affine::scale(scale, scale));
    if lines > 0.0 {
        let stroke = Stroke {
            cap: Cap::Round,
            join: Join::Round,
            ..Stroke::new(lines / scale)
        };
        painter.stroke_path(path, &stroke, &color.into());
    } else {
        painter.fill_path(path, rule, &color.into());
    }
    painter.restore();
}

/// Makes a path of an outline.
pub(crate) struct Outline<'a>(pub &'a mut Path);

impl OutlineSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(PxPoint::new(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(PxPoint::new(x, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(PxPoint::new(cx, cy), PxPoint::new(x, y));
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.cubic_to(
            PxPoint::new(ax, ay),
            PxPoint::new(bx, by),
            PxPoint::new(x, y),
        );
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// A rectangle around whole pixels.
pub(crate) fn around(area: IRect) -> PxRect {
    crate::place::to_px(area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mosaic_text::TextStyle;

    #[test]
    fn pictures_are_kept_and_forgotten() {
        let mut db = FontDb::bundled();
        let font = db.find(&TextStyle::default());
        let glyph = db.font(font).glyph('g').unwrap();
        let letter = |size| Letter {
            font,
            glyph,
            size,
            color: 0xff,
        };
        let mut glyphs = Glyphs::default();
        glyphs.begin();
        let a = glyphs.letter(&db, letter(16.0), 0, false);
        assert_eq!(a, glyphs.letter(&db, letter(16.0), 0, false));
        assert_ne!(a, glyphs.letter(&db, letter(16.0), 1, false));
        let shape = glyphs.letter(&db, letter(16.0), 2, true);
        assert!(matches!(glyphs.get(shape), Drawn::Shape(_)));
        assert!(!glyphs.get(a).bounds().is_empty());
        let mut size = 100.0;
        while glyphs.memory <= MOST_MEMORY {
            glyphs.letter(&db, letter(size), 0, false);
            size += 0.01;
        }
        for _ in 0..4 {
            glyphs.begin();
            glyphs.letter(&db, letter(16.0), 0, false);
        }
        assert!(glyphs.memory < 10_000, "{}", glyphs.memory);
        let again = glyphs.letter(&db, letter(16.0), 0, false);
        assert!(matches!(glyphs.get(again), Drawn::Mask(m) if m.row(0).len() > 4));
    }
}
