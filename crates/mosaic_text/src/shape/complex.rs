//! Shaping with every rule a font has: ligatures, contextual forms, marks, reordering.

use super::{Glyph, Request, track};
use crate::{font::FontId, hash::Map, unicode::Script};
use harfrust::{
    Buffer, ClusterLevel, Direction, Feature, GlyphId, Language, ShapeOptions, ShapePlan,
    ShaperFont, Tag, shape,
};
use std::str::FromStr;

const TABULAR: u8 = 1;
const NO_LIGATURES: u8 = 2;
const RTL: u8 = 4;

/// Keeps what is expensive to make.
#[derive(Default)]
pub(crate) struct Shaper {
    buffer: Buffer,
    /// Which lookups of a font apply to a script, direction and set of features.
    plans: Map<(FontId, Script, u8), ShapePlan>,
    locale: Box<str>,
    language: Option<Language>,
    codes: Vec<u32>,
}

/// Stands for characters that aren't drawn. No font has as many glyphs.
const INVISIBLE: u32 = 0xFF_FFFF;

impl Shaper {
    /// Adds the glyphs of a run to `out`, from left to right.
    pub fn shape(&mut self, request: &Request<'_>, out: &mut Vec<Glyph>) {
        let Request {
            chars,
            font,
            script,
            rtl,
            style,
            ..
        } = *request;
        let range = request.range.clone();
        let size = style.size;
        let first = out.len();
        let Some(model) = &font.model else {
            for i in range {
                out.push(Glyph::new(0, i as u32, size * 0.6));
            }
            if rtl {
                out[first..].reverse();
            }
            return track(&mut out[first..], request.tracking(), rtl);
        };
        if *self.locale != *request.locale {
            self.locale = request.locale.into();
            self.language = Language::from_str(request.locale).ok();
            self.plans.clear();
        }

        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let iso = harfrust::Script::from_iso15924_tag(Tag::new(&script.tag()));
        let buffer = &mut self.buffer;
        buffer.clear();
        // Otherwise, a font without a space loses them, and their place in the text goes to a neighbor.
        buffer.set_invisible_glyph(Some(GlyphId::new(INVISIBLE)));
        // We say ourselves which characters belong together. Lines may break where HarfBuzz would join them.
        buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
        buffer.set_direction(direction);
        buffer.set_script(iso);
        buffer.set_language(self.language.clone());
        // Letters at the edges take the form they would have within the text around them.
        if range.start > 0 {
            self.codes.clear();
            self.codes.extend(
                chars[range.start.saturating_sub(5)..range.start]
                    .iter()
                    .map(|c| c.code()),
            );
            buffer.set_pre_context_codepoints(&self.codes);
        }
        if range.end < chars.len() {
            self.codes.clear();
            self.codes.extend(
                chars[range.end..chars.len().min(range.end + 5)]
                    .iter()
                    .map(|c| c.code()),
            );
            buffer.set_post_context_codepoints(&self.codes);
        }
        // Glyphs then always belong to whole characters as a person sees them.
        let mut cluster = range.start;
        for i in range.clone() {
            if chars[i].starts_cluster() {
                cluster = i;
            }
            buffer.push(chars[i].code(), cluster as u32);
        }

        let tracking = request.tracking();
        let mut features = [Feature::new(Tag::new(b"tnum"), 1, ..); 3];
        let mut count = 0;
        let mut set = 0;
        if style.tabular {
            count = 1;
            set = TABULAR;
        }
        // Letters that are spaced out can't be joined, as in CSS.
        if tracking != 0.0 {
            features[count] = Feature::new(Tag::new(b"liga"), 0, ..);
            features[count + 1] = Feature::new(Tag::new(b"clig"), 0, ..);
            count += 2;
            set |= NO_LIGATURES;
        }
        let features = &features[..count];
        if rtl {
            set |= RTL;
        }
        let plan = self
            .plans
            .entry((request.id, script, set))
            .or_insert_with(|| {
                ShapePlan::new(model, direction, iso, self.language.as_ref(), features)
            });

        // Fractions of a px, as many as a large size leaves room for.
        let unit = if size <= 2000.0 { 65536.0 } else { 4096.0 };
        let shaper = ShaperFont::new(model).with_scale((size * unit) as i32);
        let options = ShapeOptions::new()
            .plan(Some(plan))
            .features(features)
            .point_size(Some(size));
        if shape(&shaper, buffer, options).is_err() {
            // Only happens when a plan doesn't fit, which would be our mistake. Text is still there.
            debug_assert!(false, "shaping failed");
            out.extend(range.map(|i| Glyph::hidden(i as u32)));
            return;
        }

        let extra = font.extra_advance(size);
        let px = 1.0 / unit;
        out.reserve(buffer.len());
        for (info, position) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            let mut advance = position.x_advance as f32 * px;
            if advance != 0.0 {
                advance += extra;
            }
            let mut glyph = Glyph::new(info.glyph_id, info.cluster, advance);
            glyph.dx = position.x_offset as f32 * px;
            glyph.dy = position.y_offset as f32 * -px;
            if info.glyph_id == INVISIBLE {
                glyph.hide();
            }
            if info.unsafe_to_break() {
                glyph.set_unsafe();
            }
            out.push(glyph);
        }
        track(&mut out[first..], tracking, rtl);
    }
}
