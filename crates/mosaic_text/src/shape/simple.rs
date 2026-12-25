//! Shaping for scripts whose letters stand next to each other: Latin, Greek, Cyrillic, Chinese, Japanese, Korean.
//!
//! Characters become glyphs one by one. Then come the few rules those scripts can't do without: kerning, accents on
//! letters, and digits of equal width. Everything goes from left to right.

use super::{Glyph, Request, track};
use crate::{
    font::FontId,
    hash::Map,
    unicode::{Props, Script},
};
use read_fonts::{
    TableProvider,
    model::{Font, NormalizedCoord},
    tables::{
        gpos::{
            AnchorTable, DeviceOrVariationIndex, Gpos, MarkBasePos, MarkMarkPos, PairPos,
            PositionSubtables,
        },
        gsub::{Gsub, SingleSubst, SubstitutionSubtables},
        kern::SubtableKind,
        layout::{FeatureList, ScriptList, ScriptTags},
        variations::ItemVariationStore,
    },
    types::{GlyphId, Tag},
};

/// Which lookups of a font apply to a script.
#[derive(Default, Debug)]
struct Rules {
    kern: Vec<u16>,
    mark: Vec<u16>,
    tabular: Vec<u16>,
    /// It only has the older `kern` table.
    old_kern: bool,
}

/// Keeps what is expensive to find.
#[derive(Default)]
pub(crate) struct Shaper {
    rules: Map<(FontId, Script), Rules>,
}

/// Most lookups of a feature, and most parts that they have together. Fonts have a few dozen. All of them are asked for
/// each pair of letters, and a small damaged font could have millions.
const MANY: usize = 1024;

/// Lookups of some features for a script, in the order they are applied.
fn lookups(
    scripts: &ScriptList<'_>,
    features: &FeatureList<'_>,
    script: Script,
    wanted: &[&[u8; 4]],
) -> Vec<u16> {
    let tags = ScriptTags::from_unicode(Tag::new(&script.tag()));
    let language = scripts
        .select(&tags)
        .and_then(|s| scripts.get(s.index).ok())
        .and_then(|s| s.element.default_lang_sys())
        .and_then(Result::ok);
    let mut out = Vec::new();
    for index in language.iter().flat_map(|l| l.feature_indices()) {
        let Some(record) = features.feature_records().get(usize::from(index.get())) else {
            continue;
        };
        if wanted.iter().any(|w| record.feature_tag() == Tag::new(w))
            && let Ok(feature) = record.feature(features.offset_data())
        {
            let room = MANY.saturating_sub(out.len());
            let indices = feature.lookup_list_indices().iter();
            out.extend(indices.map(|i| i.get()).take(room));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Leaves out the last lookups if all of them together have too many parts.
fn shorten(lookups: &mut Vec<u16>, parts: impl Fn(usize) -> Option<usize>) {
    let mut sum = 0;
    lookups.retain(|index| {
        sum += parts(usize::from(*index)).unwrap_or(1);
        sum <= MANY
    });
}

impl Rules {
    fn find(font: &Font, script: Script) -> Self {
        let tables = font.tables();
        let mut out = Self::default();
        if let Ok(gpos) = tables.gpos()
            && let (Ok(scripts), Ok(features)) = (gpos.script_list(), gpos.feature_list())
        {
            out.kern = lookups(&scripts, &features, script, &[b"kern"]);
            out.mark = lookups(&scripts, &features, script, &[b"mark", b"mkmk"]);
            let list = gpos.lookup_list().map(|l| l.lookups());
            let parts = |n: usize| match list.as_ref().ok()?.get(n).ok()?.subtables().ok()? {
                PositionSubtables::Pair(all) => Some(all.len()),
                PositionSubtables::MarkToBase(all) => Some(all.len()),
                PositionSubtables::MarkToMark(all) => Some(all.len()),
                _ => Some(0),
            };
            shorten(&mut out.kern, parts);
            shorten(&mut out.mark, parts);
        }
        if let Ok(gsub) = tables.gsub()
            && let (Ok(scripts), Ok(features)) = (gsub.script_list(), gsub.feature_list())
        {
            out.tabular = lookups(&scripts, &features, script, &[b"tnum"]);
            let list = gsub.lookup_list().map(|l| l.lookups());
            shorten(&mut out.tabular, |n| {
                match list.as_ref().ok()?.get(n).ok()?.subtables().ok()? {
                    SubstitutionSubtables::Single(all) => Some(all.len()),
                    _ => Some(0),
                }
            });
        }
        out.old_kern = out.kern.is_empty() && tables.kern().is_ok();
        out
    }
}

/// Reads positions, which in a variable font depend on its settings.
struct Values<'a> {
    store: Option<ItemVariationStore<'a>>,
    coords: &'a [NormalizedCoord],
}

impl Values<'_> {
    fn get<'b, E>(&self, value: i16, device: Option<Result<DeviceOrVariationIndex<'b>, E>>) -> f32 {
        let mut out = f32::from(value);
        if let Some(Ok(DeviceOrVariationIndex::VariationIndex(index))) = device
            && let Some(store) = &self.store
        {
            out += store
                .compute_delta(index.into(), self.coords)
                .map_or(0.0, |d| d.to_f64() as f32);
        }
        out
    }

    fn anchor(&self, a: &AnchorTable<'_>) -> (f32, f32) {
        (
            self.get(a.x_coordinate(), a.x_device()),
            self.get(a.y_coordinate(), a.y_device()),
        )
    }

    /// How much closer the second glyph moves to the first by one lookup.
    fn pair(&self, subtables: &PositionSubtables<'_>, a: GlyphId, b: GlyphId) -> Option<f32> {
        let PositionSubtables::Pair(subtables) = subtables else {
            return None;
        };
        for subtable in subtables.iter().flatten() {
            // The first subtable that knows the pair decides.
            let value = match &subtable {
                PairPos::Format1(t) => t.coverage().ok().and_then(|c| c.get(a)).and_then(|index| {
                    let records = t.pair_sets().get(index as usize).ok()?.pair_value_records();
                    // Sorted by the second glyph.
                    let (mut low, mut high) = (0, records.len());
                    while low < high {
                        let mid = (low + high) / 2;
                        let record = records.get(mid).ok()?;
                        match GlyphId::from(record.second_glyph()).cmp(&b) {
                            std::cmp::Ordering::Less => low = mid + 1,
                            std::cmp::Ordering::Greater => high = mid,
                            std::cmp::Ordering::Equal => {
                                return Some(*record.value_record1());
                            }
                        }
                    }
                    None
                }),
                PairPos::Format2(t) => t.coverage().ok().and_then(|c| c.get(a)).and_then(|_| {
                    let first = t.class_def1().ok()?.get(a);
                    let second = t.class_def2().ok()?.get(b);
                    let row = t.class1_records().get(first as usize).ok()?;
                    let record = row.class2_records().get(second as usize).ok()?;
                    Some(*record.value_record1())
                }),
                _ => None,
            };
            if let Some(value) = value {
                return Some(self.get(value.x_advance().unwrap_or(0), value.x_advance_device()));
            }
        }
        None
    }

    /// Where a mark goes, from the origin of the glyph it sits on.
    fn attach(
        &self,
        subtables: &PositionSubtables<'_>,
        on: GlyphId,
        mark: GlyphId,
        on_mark: bool,
    ) -> Option<(f32, f32)> {
        match subtables {
            PositionSubtables::MarkToBase(subtables) if !on_mark => {
                subtables.iter().flatten().find_map(|t| {
                    let MarkBasePos::Format1(t) = t else {
                        return None;
                    };
                    let m = t.mark_coverage().ok()?.get(mark)?;
                    let b = t.base_coverage().ok()?.get(on)?;
                    let marks = t.mark_array().ok()?;
                    let record = marks.mark_records().get(m as usize)?;
                    let bases = t.base_array().ok()?;
                    let to = bases
                        .base_records()
                        .get(b as usize)
                        .ok()?
                        .base_anchors(bases.offset_data())
                        .get(usize::from(record.mark_class()))?
                        .ok()?;
                    let from = record.mark_anchor(marks.offset_data()).ok()?;
                    Some(self.between(&from, &to))
                })
            }
            PositionSubtables::MarkToMark(subtables) if on_mark => {
                subtables.iter().flatten().find_map(|t| {
                    let MarkMarkPos::Format1(t) = t else {
                        return None;
                    };
                    let m = t.mark1_coverage().ok()?.get(mark)?;
                    let b = t.mark2_coverage().ok()?.get(on)?;
                    let marks = t.mark1_array().ok()?;
                    let record = marks.mark_records().get(m as usize)?;
                    let bases = t.mark2_array().ok()?;
                    let to = bases
                        .mark2_records()
                        .get(b as usize)
                        .ok()?
                        .mark2_anchors(bases.offset_data())
                        .get(usize::from(record.mark_class()))?
                        .ok()?;
                    let from = record.mark_anchor(marks.offset_data()).ok()?;
                    Some(self.between(&from, &to))
                })
            }
            _ => None,
        }
    }

    fn between(&self, from: &AnchorTable<'_>, to: &AnchorTable<'_>) -> (f32, f32) {
        let ((fx, fy), (tx, ty)) = (self.anchor(from), self.anchor(to));
        (tx - fx, ty - fy)
    }
}

fn substitute(gsub: &Gsub<'_>, lookups: &[u16], mut glyph: GlyphId) -> GlyphId {
    let Ok(list) = gsub.lookup_list() else {
        return glyph;
    };
    for index in lookups {
        let Ok(SubstitutionSubtables::Single(subtables)) = list
            .lookups()
            .get(usize::from(*index))
            .and_then(|l| l.subtables())
        else {
            continue;
        };
        let found = subtables.iter().flatten().find_map(|t| match &t {
            SingleSubst::Format1(t) => {
                t.coverage().ok()?.get(glyph)?;
                let id = (glyph.to_u32() as u16).wrapping_add_signed(t.delta_glyph_id());
                Some(GlyphId::new(id.into()))
            }
            SingleSubst::Format2(t) => {
                let index = t.coverage().ok()?.get(glyph)?;
                t.substitute_glyph_ids()
                    .get(index as usize)
                    .map(|g| g.get().into())
            }
            _ => None,
        });
        glyph = found.unwrap_or(glyph);
    }
    glyph
}

impl Shaper {
    /// Adds the glyphs of a run to `out`, from left to right. Returns true if it is known that there is one for each
    /// character, in the same order.
    pub fn shape(&mut self, request: &Request<'_>, out: &mut Vec<Glyph>) -> bool {
        let Request {
            chars, font, style, ..
        } = *request;
        let first = out.len();
        let Some(model) = font.model() else {
            out.extend(
                request
                    .range
                    .clone()
                    .map(|i| Glyph::new(0, i as u32, style.size * 0.6)),
            );
            finish(&mut out[first..], request);
            return false;
        };
        let rules = self
            .rules
            .entry((request.id, request.script))
            .or_insert_with(|| Rules::find(model, request.script));

        let scale = style.size / f32::from(model.units_per_em());
        let tables = model.tables();
        let gsub = if style.tabular {
            tables.gsub().ok()
        } else {
            None
        };
        let gpos = if rules.kern.is_empty() && rules.mark.is_empty() {
            None
        } else {
            tables.gpos().ok()
        };
        let values = Values {
            store: tables
                .gdef()
                .ok()
                .and_then(|g| g.item_var_store())
                .and_then(Result::ok),
            coords: model.normalized_coords(),
        };
        let charmap = model.charmap();

        let mut cluster = request.range.start as u32;
        // The last letter, to kern with the next one and to put marks on.
        let mut letter: Option<(usize, GlyphId)> = None;
        // The last mark on it, where more marks go.
        let mut last_mark: Option<(GlyphId, (f32, f32))> = None;
        // Distance from the origin of the letter to the current place.
        let mut from_letter = 0.0;
        for i in request.range.clone() {
            let c = chars[i];
            if c.starts_cluster() {
                cluster = i as u32;
            }
            let props = if c.is_ascii() {
                None
            } else {
                Some(Props::of(c.get()))
            };
            let next = chars
                .get(i + 1)
                .filter(|_| i + 1 < request.range.end)
                .map_or(0, |c| c.code());
            let variant = matches!(next, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF);
            let glyph = if variant {
                charmap.map_unicode_variant(c.code(), next)
            } else {
                None
            }
            .or_else(|| charmap.map_unicode(c.code()))
            .unwrap_or(GlyphId::NOTDEF);
            if props.is_some_and(|p| p.is_ignorable()) {
                out.push(Glyph::hidden(cluster));
                continue;
            }
            let glyph = match &gsub {
                Some(gsub) => substitute(gsub, &rules.tabular, glyph),
                None => glyph,
            };

            // An accent goes on the letter before it.
            if props.is_some_and(|p| p.is_mark())
                && let Some((_, base)) = letter
                && let Some(at) = gpos.as_ref().and_then(|gpos| {
                    let on_mark = last_mark.and_then(|(mark, place)| {
                        let (x, y) = attach(gpos, &rules.mark, &values, mark, glyph, true)?;
                        Some((place.0 + x, place.1 + y))
                    });
                    on_mark.or_else(|| attach(gpos, &rules.mark, &values, base, glyph, false))
                })
            {
                let mut placed = Glyph::new(glyph.to_u32(), cluster, 0.0);
                placed.dx = at.0 * scale - from_letter;
                placed.dy = -at.1 * scale;
                last_mark = Some((glyph, at));
                out.push(placed);
                continue;
            }

            let mut placed = Glyph::new(
                glyph.to_u32(),
                cluster,
                font.advance(glyph.to_u32(), style.size),
            );
            if let Some((before, a)) = letter {
                let kern = kerning(gpos.as_ref(), rules, model, &values, a, glyph) * scale;
                if kern != 0.0 {
                    out[before].advance += kern;
                    let start = out[before].cluster;
                    for between in &mut out[before + 1..] {
                        if between.cluster != start {
                            between.set_unsafe();
                        }
                        // Marks were placed from the end of the letter.
                        if !between.is_hidden() {
                            between.dx -= kern;
                        }
                    }
                    placed.set_unsafe();
                }
            }
            letter = Some((out.len(), glyph));
            last_mark = None;
            from_letter = placed.advance;
            out.push(placed);
        }
        // All glyphs of a character say the same.
        for i in first + 1..out.len() {
            if out[i].cluster == out[i - 1].cluster && out[i - 1].is_unsafe() {
                out[i].set_unsafe();
            }
        }
        finish(&mut out[first..], request);
        false
    }
}

/// Puts glyphs in the order they are seen, and adds the extra space.
fn finish(glyphs: &mut [Glyph], request: &Request<'_>) {
    if request.rtl {
        // Marks then come before their letter, so they are no longer placed from its end.
        let mut width = 0.0;
        for glyph in &mut *glyphs {
            if glyph.advance != 0.0 {
                width = glyph.advance;
            } else if !glyph.is_hidden() {
                glyph.dx += width;
            }
        }
        glyphs.reverse();
    }
    track(glyphs, request.tracking(), request.rtl);
}

fn attach(
    gpos: &Gpos<'_>,
    lookups: &[u16],
    values: &Values<'_>,
    on: GlyphId,
    mark: GlyphId,
    on_mark: bool,
) -> Option<(f32, f32)> {
    let list = gpos.lookup_list().ok()?;
    lookups.iter().find_map(|index| {
        let subtables = list
            .lookups()
            .get(usize::from(*index))
            .ok()?
            .subtables()
            .ok()?;
        values.attach(&subtables, on, mark, on_mark)
    })
}

/// Change of the distance between two glyphs, in font units.
fn kerning(
    gpos: Option<&Gpos<'_>>,
    rules: &Rules,
    font: &Font,
    values: &Values<'_>,
    a: GlyphId,
    b: GlyphId,
) -> f32 {
    if rules.old_kern {
        let Ok(kern) = font.tables().kern() else {
            return 0.0;
        };
        let mut sum = 0;
        for subtable in kern.subtables().flatten().take(MANY) {
            if !subtable.is_horizontal() || subtable.is_cross_stream() || subtable.is_variable() {
                continue;
            }
            sum += match subtable.kind() {
                Ok(SubtableKind::Format0(t)) => t.kerning(a, b),
                Ok(SubtableKind::Format2(t)) => t.kerning(a, b),
                Ok(SubtableKind::Format3(t)) => t.kerning(a, b),
                _ => None,
            }
            .unwrap_or(0);
        }
        return sum as f32;
    }
    let Some(list) = gpos.and_then(|g| g.lookup_list().ok()) else {
        return 0.0;
    };
    let lookup = |index: &u16| {
        list.lookups()
            .get(usize::from(*index))
            .and_then(|l| l.subtables())
            .ok()
    };
    rules
        .kern
        .iter()
        .filter_map(lookup)
        .filter_map(|t| values.pair(&t, a, b))
        .sum()
}
