//! Signs of Chinese and Japanese text that are as wide as an ideograph but fill only half of that, such as brackets.

use super::{Font, OutlineSink};
use read_fonts::{
    ReadError, TableProvider,
    tables::{
        gpos::{PositionSubtables, SinglePos, ValueRecord},
        layout::CoverageTable,
    },
    types::{GlyphId, Tag},
};

/// Where the ink of a full-width glyph is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Ink {
    Left,
    Middle,
    Right,
    /// It needs more than half of the width, or the glyph isn't as wide as an ideograph.
    #[default]
    Other,
}

/// How a glyph looks at half its width, in fractions of the em.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Half {
    /// How much less it advances.
    pub less: f32,
    /// How far it moves to the left.
    pub left: f32,
}

/// The least width of a full-width glyph, in em. Those of some Korean fonts are narrower than 1.
const FULL: f32 = 0.8;

/// How much of a glyph has to be empty on one side, of its width, to leave that out. The ink of 《 and 》 crosses the
/// middle a little in many fonts, and in others only when they are bold.
const EMPTY: f32 = 0.4;

/// What the feature `halt` of a font changes: glyph, placement and advance, in font units. Sorted.
pub(super) type Halt = Box<[(u32, i16, i16)]>;

/// Most glyphs that are read from it. Fonts have a few hundred, but a small damaged one can name the same list of all
/// glyphs millions of times.
const MOST: usize = 1 << 16;

/// Finds out how far a glyph reaches to both sides.
struct Reach {
    slant: f32,
    left: f32,
    right: f32,
}

impl Reach {
    fn add(&mut self, x: f32, y: f32) {
        // Slanted text is as wide as upright text.
        let x = x + self.slant * y;
        self.left = self.left.min(x);
        self.right = self.right.max(x);
    }
}

impl OutlineSink for Reach {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.add(cx, cy);
        self.add(x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.add(ax, ay);
        self.add(bx, by);
        self.add(x, y);
    }
    fn close(&mut self) {}
}

impl Font {
    /// Where the ink of a glyph is, and how it gets half as wide, if it can.
    ///
    /// A font with the feature `halt` knows best. The signs of any other lose the side that is empty, up to
    /// half of their width.
    pub(crate) fn half(&self, glyph: u32) -> (Ink, Option<Half>) {
        /// Curves are finer than whole px at this size, and a fraction of the em is easy to see in a debugger.
        const SIZE: f32 = 1000.0;
        let Some(model) = self.model() else {
            return (Ink::Other, None);
        };
        let upem = f32::from(model.units_per_em());
        let advance = model.glyph_metrics().h_advance(GlyphId::new(glyph)) / upem;
        let mut reach = Reach {
            slant: self.slant(),
            left: f32::MAX,
            right: f32::MIN,
        };
        let half_width = advance / 2.0;
        // What is empty on the left and on the right.
        let (mut before, mut after) = (0.0, 0.0);
        if advance >= FULL && self.outline(glyph, SIZE, &mut reach) {
            (before, after) = (reach.left / SIZE, advance - reach.right / SIZE);
        }
        let ink = match () {
            () if after >= half_width => Ink::Left,
            () if before >= half_width => Ink::Right,
            () if before.min(after) >= half_width / 2.0 => Ink::Middle,
            () => Ink::Other,
        };
        let halt = self.halt.get_or_init(|| self.find_halt());
        let half = if halt.is_empty() {
            let less = before.max(after).min(half_width);
            let left = if before > after { less } else { 0.0 };
            (ink != Ink::Middle && less >= EMPTY * advance).then_some(Half { less, left })
        } else {
            let found = halt.binary_search_by_key(&glyph, |h| h.0).ok();
            found.map(|n| Half {
                less: -f32::from(halt[n].2) / upem,
                left: -f32::from(halt[n].1) / upem,
            })
        };
        (ink, half.filter(|h| h.less > 0.0))
    }

    /// Reads the feature `halt`. It is the same for all scripts and languages: where those have signs of their own, the
    /// signs are other glyphs.
    fn find_halt(&self) -> Halt {
        let mut out = Vec::new();
        let gpos = self.model().and_then(|m| m.tables().gpos().ok());
        if let Some(gpos) = gpos
            && let (Ok(features), Ok(lookups)) = (gpos.feature_list(), gpos.lookup_list())
        {
            let records = features.feature_records().iter();
            let mut indices: Vec<u16> = records
                .filter(|r| r.feature_tag() == Tag::new(b"halt"))
                .filter_map(|r| r.feature(features.offset_data()).ok())
                .flat_map(|f| f.lookup_list_indices().iter().map(|i| i.get()))
                .take(MOST)
                .collect();
            indices.sort_unstable();
            indices.dedup();
            let mut looked_at = 0;
            for index in indices {
                let lookup = lookups.lookups().get(index.into());
                let Ok(PositionSubtables::Single(subtables)) = lookup.and_then(|l| l.subtables())
                else {
                    continue;
                };
                for subtable in subtables.iter() {
                    looked_at += 1;
                    if out.len().max(looked_at) >= MOST {
                        break;
                    }
                    if let Ok(subtable) = subtable {
                        add(&subtable, &mut out);
                    }
                }
            }
        }
        // The first one that knows a glyph decides.
        out.sort_by_key(|h| h.0);
        out.dedup_by_key(|h| h.0);
        out.into()
    }
}

/// The glyphs of a table, unless there are too many.
fn covered(table: Result<CoverageTable<'_>, ReadError>, most: usize) -> Vec<u32> {
    let glyphs = table.into_iter().flat_map(|c| c.iter());
    glyphs.map(|g| g.to_u32()).take(most).collect()
}

fn add(subtable: &SinglePos<'_>, out: &mut Vec<(u32, i16, i16)>) {
    let room = MOST.saturating_sub(out.len());
    let mut put = |glyph: u32, value: &ValueRecord| {
        let placement = value.x_placement().unwrap_or(0);
        out.push((glyph, placement, value.x_advance().unwrap_or(0)));
    };
    // The last two are the first two with larger numbers of glyphs.
    macro_rules! same {
        ($t:ident) => {{
            let value = $t.value_record();
            for glyph in covered($t.coverage(), room) {
                put(glyph, &value);
            }
        }};
    }
    macro_rules! each {
        ($t:ident) => {{
            let glyphs = covered($t.coverage(), room).into_iter();
            for (glyph, value) in glyphs.zip($t.value_records().iter().flatten()) {
                put(glyph, &value);
            }
        }};
    }
    match subtable {
        SinglePos::Format1(t) => same!(t),
        SinglePos::Format2(t) => each!(t),
        SinglePos::Format3(t) => same!(t),
        SinglePos::Format4(t) => each!(t),
    }
}
