//! Fonts: finding them, their metrics, and the shapes of their glyphs.

mod color;
mod db;
mod info;
mod outline;
mod system;

pub use color::{
    BitmapPixels, ColorSink, ColorStop, Composite, Extend, Fill, GlyphBitmap, Transform,
};
pub use db::{Family, FontDb, FontError, Loader};
pub use outline::OutlineSink;

use read_fonts::{
    model::{self, Blob, metrics::LineBox},
    types::{F48Dot16, GlyphId, Tag},
};
use std::sync::Arc;

/// The bytes of a font file.
#[derive(Clone)]
pub struct FontData(pub(crate) Blob);

impl FontData {
    /// Data that is part of the program.
    pub const fn from_static(data: &'static [u8]) -> Self {
        Self(Blob::Static(data))
    }
    /// Data owned by anything that keeps it in place, such as a memory-mapped file.
    pub fn from_shared(data: Arc<dyn AsRef<[u8]> + Send + Sync>) -> Self {
        Self(Blob::Shared(data))
    }
}

impl From<Vec<u8>> for FontData {
    fn from(data: Vec<u8>) -> Self {
        Self(data.into())
    }
}
impl From<&'static [u8]> for FontData {
    fn from(data: &'static [u8]) -> Self {
        Self::from_static(data)
    }
}

/// Family names that every platform has something for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Generic {
    /// `system`: the font of the user interface.
    System,
    /// `system_mono`: every character is equally wide.
    Mono,
    /// `system_serif`: with serifs, for reading.
    Serif,
    /// `system_rounded`: with round corners.
    Rounded,
}

impl Generic {
    /// Every generic family.
    pub const ALL: [Self; 4] = [Self::System, Self::Mono, Self::Serif, Self::Rounded];

    /// The name used in Mosaic source.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Mono => "system_mono",
            Self::Serif => "system_serif",
            Self::Rounded => "system_rounded",
        }
    }
    /// Finds a generic family by its name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.name() == name)
    }
}

/// A font in a [`FontDb`]: a face at a weight, optical size and slant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct FontId(pub(crate) u16);

impl FontId {
    /// Position in the database, for caches keyed by font.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Vertical measurements at some size, in px. Distances above the baseline are positive, except `descent`, which is
/// the positive distance below it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct FontMetrics {
    /// Reach above the baseline.
    pub ascent: f32,
    /// Reach below the baseline.
    pub descent: f32,
    /// Extra space between lines that the font asks for. Mosaic doesn't use it: a style says how high a line is.
    pub line_gap: f32,
    /// Height of a lower-case x.
    pub x_height: f32,
    /// Height of a capital letter.
    pub cap_height: f32,
}

/// Where to draw the lines of underlined and struck-through text, in px below the baseline.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Decoration {
    /// Top of the underline.
    pub underline: f32,
    /// Thickness of the underline.
    pub underline_thickness: f32,
    /// Top of the line through the text. Negative: it is above the baseline.
    pub strikethrough: f32,
    /// Thickness of the line through the text.
    pub strikethrough_thickness: f32,
}

/// What a glyph is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlyphFormat {
    /// A shape to fill with the text color. See [`Font::outline`].
    Outline,
    /// Shapes with their own colors. See [`Font::paint_color`].
    Color,
    /// A picture. See [`Font::bitmap`].
    Bitmap,
}

/// Slant given to fonts without an italic: 14 degrees, as browsers do.
const SLANT: f32 = 0.249_328;
/// Share of the em added to strokes to make a font without a bold look bold.
const EMBOLDEN: f32 = 1.0 / 28.0;

/// A font ready for use.
pub struct Font {
    /// None for the font that stands in when the machine has no fonts at all. See [`Font::model`].
    model: Option<model::Font>,
    /// Everything below is a fraction of the em.
    metrics: FontMetrics,
    decoration: Decoration,
    slanted: bool,
    emboldened: bool,
    /// Which ASCII characters it has.
    ascii: u128,
    has_color: bool,
    has_bitmaps: bool,
    /// It stands for the font of a terminal: every character is its own glyph.
    is_terminal: bool,
}

fn axis(tag: &[u8; 4]) -> Tag {
    Tag::new(tag)
}

/// How to set up a face; see [`FontDb`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Setup {
    pub weight: u16,
    /// Optical size in half px.
    pub optical: u16,
    /// Use the slant axis.
    pub slant_axis: bool,
    pub slanted: bool,
    pub emboldened: bool,
}

impl Font {
    pub(crate) fn new(base: &model::Font, setup: Setup) -> Self {
        let axes = base.axes();
        let mut settings: Vec<(Tag, f32)> = Vec::new();
        for a in axes.iter() {
            let value = match a.tag() {
                t if t == axis(b"wght") => f32::from(setup.weight),
                t if t == axis(b"opsz") => f32::from(setup.optical) / 2.0,
                t if t == axis(b"ital") => f32::from(u8::from(setup.slant_axis)),
                // The slant axis counts degrees against the clock.
                t if t == axis(b"slnt") && setup.slant_axis => a.min_value(),
                _ => continue,
            };
            settings.push((a.tag(), value));
        }
        let model = if settings.is_empty() {
            base.clone()
        } else {
            base.instance_builder().variations(settings).build()
        };

        let em = |v: F48Dot16| (v.to_f64() / f64::from(model.units_per_em())) as f32;
        let m = model.metrics();
        let line = m.h_line().unwrap_or(LineBox {
            ascender: F48Dot16::from_f64(f64::from(m.units_per_em) * 0.8),
            descender: F48Dot16::from_f64(f64::from(m.units_per_em) * -0.2),
            line_gap: F48Dot16::ZERO,
        });
        let (ascent, descent) = (em(line.ascender), -em(line.descender));
        let positive = |v: Option<F48Dot16>, or: f32| v.map(em).filter(|v| *v > 0.0).unwrap_or(or);
        let metrics = FontMetrics {
            ascent,
            descent,
            line_gap: em(line.line_gap).max(0.0),
            x_height: positive(m.x_height, 0.5),
            cap_height: positive(m.cap_height, 0.7),
        };
        let style = model.style_metrics();
        let underline = style.underline.unwrap_or_default();
        let strike = style.strike_through.unwrap_or_default();
        let thickness = positive(Some(underline.thickness), 0.05);
        let decoration = Decoration {
            underline: if underline.position == F48Dot16::ZERO {
                0.1
            } else {
                -em(underline.position)
            },
            underline_thickness: thickness,
            strikethrough: if strike.position <= F48Dot16::ZERO {
                -metrics.x_height * 0.5 - thickness * 0.5
            } else {
                -em(strike.position)
            },
            strikethrough_thickness: positive(Some(strike.thickness), thickness),
        };

        let charmap = model.charmap();
        let mut ascii = 0;
        for c in 0..128u32 {
            if charmap.map_unicode(c).is_some_and(|g| g != GlyphId::NOTDEF) {
                ascii |= 1 << c;
            }
        }
        let has_color = !model.color_glyphs().is_empty();
        let has_bitmaps = !model.bitmap_strikes_with(color::BITMAPS).is_empty();
        Self {
            metrics,
            decoration,
            slanted: setup.slanted,
            emboldened: setup.emboldened,
            ascii,
            has_color,
            has_bitmaps,
            is_terminal: false,
            model: Some(model),
        }
    }

    /// Stands for the font of a terminal.
    pub(crate) fn terminal() -> Self {
        Self {
            ascii: u128::MAX,
            is_terminal: true,
            ..Self::none()
        }
    }

    /// Stands in when there is no font: every glyph is an empty box.
    pub(crate) fn none() -> Self {
        Self {
            model: None,
            metrics: FontMetrics {
                ascent: 0.95,
                descent: 0.25,
                line_gap: 0.0,
                x_height: 0.5,
                cap_height: 0.7,
            },
            decoration: Decoration {
                underline: 0.1,
                underline_thickness: 0.05,
                strikethrough: -0.28,
                strikethrough_thickness: 0.05,
            },
            slanted: false,
            emboldened: false,
            ascii: 0,
            has_color: false,
            has_bitmaps: false,
            is_terminal: false,
        }
    }

    /// Vertical measurements at a size.
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let m = self.metrics;
        FontMetrics {
            ascent: m.ascent * size,
            descent: m.descent * size,
            line_gap: m.line_gap * size,
            x_height: m.x_height * size,
            cap_height: m.cap_height * size,
        }
    }

    /// Lines under and through text at a size.
    pub fn decoration(&self, size: f32) -> Decoration {
        let d = self.decoration;
        Decoration {
            underline: d.underline * size,
            underline_thickness: d.underline_thickness * size,
            strikethrough: d.strikethrough * size,
            strikethrough_thickness: d.strikethrough_thickness * size,
        }
    }

    /// The font file. Without `fonts` there never is one, and with it goes everything that reads them.
    #[inline]
    pub(crate) fn model(&self) -> Option<&model::Font> {
        if cfg!(any(feature = "fonts", test)) {
            self.model.as_ref()
        } else {
            None
        }
    }

    /// The glyph for a character, before any shaping.
    pub fn glyph(&self, c: char) -> Option<u32> {
        if self.is_terminal {
            // Not every terminal has the hyphen that isn't the ASCII one.
            return (c != '\u{2010}').then_some(c as u32);
        }
        let glyph = self.model()?.charmap().map_unicode(c)?;
        (glyph != GlyphId::NOTDEF).then_some(glyph.to_u32())
    }

    /// True when it has a glyph for the character.
    pub fn has(&self, c: char) -> bool {
        if c.is_ascii() {
            self.ascii & 1 << c as u32 != 0
        } else {
            self.glyph(c).is_some()
        }
    }

    /// It has glyphs for all printable ASCII characters.
    pub(crate) const fn has_ascii(&self) -> bool {
        const ALL: u128 = u128::MAX >> 33;
        self.ascii >> 32 & ALL == ALL
    }

    /// Width of a glyph at a size, before kerning.
    pub fn advance(&self, glyph: u32, size: f32) -> f32 {
        match self.model() {
            Some(m) => {
                m.glyph_metrics().h_advance(GlyphId::new(glyph)) * size
                    / f32::from(m.units_per_em())
                    + self.extra_advance(size)
            }
            None => size * 0.6,
        }
    }

    /// What making strokes thicker adds to every advance.
    pub(crate) fn extra_advance(&self, size: f32) -> f32 {
        if self.emboldened {
            size * EMBOLDEN
        } else {
            0.0
        }
    }

    /// What a glyph is made of.
    pub fn format(&self, glyph: u32) -> GlyphFormat {
        let id = GlyphId::new(glyph);
        match self.model() {
            Some(m) if self.has_color && m.color_glyphs().get(id).is_some() => GlyphFormat::Color,
            Some(m)
                if self.has_bitmaps
                    && m.bitmap_strikes_with(color::BITMAPS)
                        .select_bitmap(id, None)
                        .is_some() =>
            {
                GlyphFormat::Bitmap
            }
            _ => GlyphFormat::Outline,
        }
    }
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font")
            .field("metrics", &self.metrics)
            .finish_non_exhaustive()
    }
}
