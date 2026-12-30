//! Fonts: finding them, their metrics, and the shapes of their glyphs.

mod cascade;
mod color;
mod db;
mod emjc;
mod half;
mod hvgl;
mod info;
mod outline;
mod painted;
mod system;
mod tracking;

use cascade::Signs;
pub use color::{
    BitmapPixels, ColorSink, ColorStop, Composite, Extend, Fill, GlyphBitmap, Transform,
};
pub use db::{Family, FontDb, FontError, Loader, faces};
pub(crate) use half::{Half, Ink};
use hvgl::Hvgl;
pub use info::{FaceInfo, FontFace};
pub use outline::OutlineSink;
use painted::Painted;
pub use painted::{PaintedSign, SignPainter};
use tracking::Tracking;

use crate::{paragraph::Char, shape::Glyph, style::TextStyle};

use read_fonts::{
    TableProvider,
    model::{self, Blob, metrics::LineBox},
    types::{F48Dot16, GlyphId, Tag},
};
use std::sync::{Arc, OnceLock};

/// The bytes of a font file.
#[derive(Clone)]
pub struct FontData(pub(crate) Blob);

impl std::fmt::Debug for FontData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FontData({} bytes)", self.0.as_ref().len())
    }
}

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

/// Turns the widths of the glyphs of a font into those at some size.
#[derive(Clone, Copy)]
pub(crate) struct Spacing {
    size: f32,
    /// What every glyph with a width gets more, as a fraction of the em: the font's own tracking, and what thicker
    /// strokes need.
    extra: f32,
    /// They are pictures of Apple's, which are drawn larger and are a whole number of px wide.
    whole: bool,
}

impl Spacing {
    pub fn of(font: &Font, size: f32) -> Self {
        let bold = if font.emboldened { EMBOLDEN } else { 0.0 };
        Self {
            size: font.picture(size).map_or(size, |p| p.size),
            extra: font.tracking(size) + bold,
            whole: font.has_pictures,
        }
    }

    /// What every glyph with a width gets more, in px. None if it isn't as simple as that.
    #[cfg_attr(not(feature = "shaping"), allow(dead_code))]
    pub fn extra(&self) -> Option<f32> {
        (!self.whole).then_some(self.extra * self.size)
    }

    /// The advance in px of a glyph that is so many em wide.
    pub fn advance(&self, em: f32) -> f32 {
        if em == 0.0 {
            return 0.0;
        }
        let advance = (em + self.extra) * self.size;
        if self.whole { advance.round() } else { advance }
    }
}

/// How large Core Text draws a color emoji among text of some size.
#[derive(Clone, Copy)]
struct Picture {
    size: f32,
    /// How far it is moved to the right and down.
    right: f32,
    down: f32,
}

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
    /// Shapes in a format that `model` doesn't know.
    hvgl: Option<Hvgl>,
    tracking: Option<Tracking>,
    /// It is the font of Apple's with color emoji.
    has_pictures: bool,
    /// It has accents without saying where they go. See [`Font::places_marks`].
    #[cfg_attr(not(feature = "shaping"), allow(dead_code))]
    places_marks: bool,
    /// Characters that it has, but that are taken from another font.
    signs: Signs,
    /// See [`Font::half`]. Few fonts are asked for it.
    halt: OnceLock<half::Halt>,
    /// It stands for the font of a terminal: every character is its own glyph.
    is_terminal: bool,
    /// It stands for signs that something else paints.
    painted: Option<Box<Painted>>,
}

/// True if the font has rules for where marks go.
fn knows_marks(font: &model::Font) -> bool {
    let tables = font.tables();
    let gpos = tables.gpos().and_then(|t| t.feature_list());
    tables.kerx().is_ok()
        || gpos.is_ok_and(|list| {
            let mut records = list.feature_records().iter();
            records.any(|r| {
                [b"mark", b"abvm", b"blwm"]
                    .map(Tag::new)
                    .contains(&r.feature_tag())
            })
        })
}

fn axis(tag: &[u8; 4]) -> Tag {
    Tag::new(tag)
}

/// How to set up a face; see [`FontDb`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Setup {
    pub weight: u16,
    /// The weights are those that the font has names for: 600 is the one called Semibold, whatever its number is.
    pub named: bool,
    /// Optical size in half px.
    pub optical: u16,
    /// Use the slant axis.
    pub slant_axis: bool,
    pub slanted: bool,
    pub emboldened: bool,
    /// Characters to take from another font.
    pub signs: Signs,
}

/// Names of the weights 100 to 900.
const WEIGHTS: [&[&str]; 9] = [
    &["Ultralight"],
    &["Thin"],
    &["Light"],
    &["Regular"],
    &["Medium"],
    &["Semibold"],
    &["Bold"],
    &["Heavy", "ExtraBold"],
    &["Black"],
];

/// Where a font has a weight, going by the names of its instances. All axes but the optical size are set.
fn named(font: &model::Font, weight: u16) -> Vec<(Tag, f32)> {
    let mut found: [Option<Vec<(Tag, f32)>>; 9] = Default::default();
    for instance in font.named_instances().iter() {
        let name = font.names().get(instance.subfamily_name());
        let Some(name) = name.and_then(|n| n.english_or_first()) else {
            continue;
        };
        let name: String = name.name().chars().collect();
        // Other widths and grades have more words, but "RegularText" is the regular one of a font for text.
        let is = |weight: &&str| {
            name.strip_prefix(weight)
                .is_some_and(|rest| rest == " Italic" || !rest.contains(' '))
        };
        if let Some(n) = WEIGHTS.iter().position(|names| names.iter().any(is))
            && found[n].is_none()
        {
            let values = (instance.variations()).map(|v| (v.tag, v.value));
            found[n] = Some(values.filter(|v| v.0 != axis(b"opsz")).collect());
        }
    }
    // A weight that is missing is the next one further away from the regular one.
    let nearest = |n: usize| {
        let (lighter, heavier) = (0..=n, n..9);
        let has = |n: &usize| found[*n].is_some();
        let n = if n < 3 {
            lighter
                .rev()
                .find(has)
                .or_else(|| heavier.clone().find(has))
        } else {
            heavier
                .clone()
                .find(has)
                .or_else(|| lighter.rev().find(has))
        };
        n.and_then(|n| found[n].as_ref())
    };
    let at = f32::from(weight.clamp(100, 900)) / 100.0 - 1.0;
    let (low, high) = (nearest(at.floor() as usize), nearest(at.ceil() as usize));
    let (Some(low), Some(high)) = (low, high) else {
        return Vec::new();
    };
    let mix = |(a, b): (&(Tag, f32), &(Tag, f32))| (a.0, a.1 + (b.1 - a.1) * at.fract());
    low.iter().zip(high).map(mix).collect()
}

impl Font {
    pub(crate) fn new(base: &model::Font, setup: Setup) -> Self {
        let axes = base.axes();
        let mut settings: Vec<(Tag, f32)> = if setup.named {
            named(base, setup.weight)
        } else {
            Vec::new()
        };
        for a in axes.iter() {
            let value = match a.tag() {
                t if t == axis(b"wght") && !setup.named => f32::from(setup.weight),
                t if t == axis(b"opsz") && setup.optical > 0 => f32::from(setup.optical) / 2.0,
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
            if charmap.map_unicode(c).is_some_and(|g| g != GlyphId::NOTDEF)
                && !setup.signs.have(c as u8 as char)
            {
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
            hvgl: None,
            tracking: Tracking::of(&model),
            has_pictures: model.tables().sbix().is_ok() && model.tables().trak().is_ok(),
            places_marks: setup.named && !knows_marks(&model),
            signs: setup.signs,
            halt: OnceLock::new(),
            is_terminal: false,
            painted: None,
            model: Some(model),
        }
    }

    /// Uses the shapes in a part of the file.
    pub(crate) fn set_hvgl(&mut self, data: FontData, table: std::ops::Range<usize>) {
        let coords = self.model.iter().flat_map(|m| m.normalized_coords());
        self.hvgl = Some(Hvgl {
            data,
            table,
            coords: coords.map(|c| c.to_f32()).collect(),
        });
    }

    /// Stands for the font of a terminal.
    pub(crate) fn terminal() -> Self {
        Self {
            ascii: u128::MAX,
            is_terminal: true,
            ..Self::none()
        }
    }

    /// Stands for signs that something else paints.
    pub(crate) fn painted(painter: SignPainter) -> Self {
        Self {
            painted: Some(Box::new(Painted::new(painter))),
            ..Self::none()
        }
    }

    /// Turns characters into glyphs, if they are painted by something else.
    pub(crate) fn shape_painted(
        &mut self,
        chars: &[Char],
        range: std::ops::Range<usize>,
        style: &TextStyle,
        rtl: bool,
        out: &mut Vec<Glyph>,
    ) {
        if let Some(painted) = &mut self.painted {
            painted.shape(chars, range, style, rtl, out);
        }
    }

    /// The picture of a glyph that something else paints, for text of a size in px. The color is for a sign that has none of its own.
    pub fn paint_sign(&self, glyph: u32, size: f32, color: u32) -> Option<PaintedSign> {
        self.painted.as_ref()?.paint(glyph, size, color)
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
            hvgl: None,
            tracking: None,
            has_pictures: false,
            places_marks: false,
            signs: Signs::Plain,
            halt: OnceLock::new(),
            is_terminal: false,
            painted: None,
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

    /// True when the character is to be shown with it, because it has a glyph and there is no better font for the
    /// language of the user.
    pub fn has(&self, c: char) -> bool {
        if c.is_ascii() {
            self.ascii & 1 << c as u32 != 0
        } else {
            self.glyph(c).is_some() && !self.signs.have(c)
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
                let units = m.glyph_metrics().h_advance(GlyphId::new(glyph));
                let em = units / f32::from(m.units_per_em());
                Spacing::of(self, size).advance(em)
            }
            None => {
                let painted = self.painted.as_ref();
                size * painted.and_then(|p| p.width(glyph)).unwrap_or(0.6)
            }
        }
    }

    /// What the font wants for its letters to be further apart, as a fraction of the em.
    fn tracking(&self, size: f32) -> f32 {
        self.tracking.as_ref().map_or(0.0, |t| t.at(size))
    }

    fn picture(&self, size: f32) -> Option<Picture> {
        // From being a quarter larger in small text to no difference at 24 px.
        let larger = (24.0 - size.max(16.0)).max(0.0) / 8.0;
        // All hang below the baseline, and small ones a little more.
        let (all, small) = if cfg!(target_os = "ios") {
            (0.15, 0.0875)
        } else {
            (0.125, 0.09375)
        };
        self.has_pictures.then(|| {
            let drawn = size + size.min(16.0) * larger / 4.0;
            Picture {
                size: drawn,
                right: self.tracking(size) * drawn * 0.4,
                down: drawn * all + size.min(16.0) * larger * small,
            }
        })
    }

    /// True for a picture that is drawn onto the one before it, such as the second person of a couple.
    #[cfg(feature = "shaping")]
    pub(crate) fn is_overlay(&self, glyph: GlyphId) -> bool {
        const MARK: u32 = 3;
        let model = self.model().filter(|_| self.has_pictures);
        model.is_some_and(|m| {
            let classes = m
                .tables()
                .gdef()
                .ok()
                .and_then(|gdef| gdef.glyph_class_def());
            classes.is_some_and(|c| c.is_ok_and(|c| c.get(glyph.to_u32() as u16) == MARK))
        })
    }

    /// The shaper adds tracking too, though not where Core Text does. This is the size for which it adds least, and how
    /// much that is in px for text of another size.
    #[cfg(feature = "shaping")]
    pub(crate) fn shaper_tracking(&self, size: f32) -> (f32, f32) {
        let tracking = self.tracking.as_ref().filter(|t| t.shared);
        tracking.map_or((size, 0.0), |tracking| {
            let (at, least) = tracking.least();
            (at, least * size)
        })
    }

    /// True for fonts of Apple's that have accents, but leave it to Core Text to find a place for them.
    #[cfg(feature = "shaping")]
    pub(crate) const fn places_marks(&self) -> bool {
        self.places_marks
    }

    /// What a glyph is made of.
    pub fn format(&self, glyph: u32) -> GlyphFormat {
        let id = GlyphId::new(glyph);
        match self.model() {
            Some(m) if self.has_color && m.color_glyphs().get(id).is_some() => GlyphFormat::Color,
            Some(m)
                if self.has_bitmaps
                    && (m
                        .bitmap_strikes_with(color::BITMAPS)
                        .select_bitmap(id, None)
                        .is_some()
                        || self.has_pictures && color::apple_picture(m, id, 0.0).is_some()) =>
            {
                GlyphFormat::Bitmap
            }
            None if self.painted.is_some() => GlyphFormat::Bitmap,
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
