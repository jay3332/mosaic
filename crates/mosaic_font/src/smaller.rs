//! Fonts with only some of their letters.

use std::hash::{DefaultHasher, Hasher as _};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

use harfrust::unicode::{Decomposed, combining_class, compose, decompose};
use mosaic_text::{BitmapPixels, FontData, FontDb, GlyphFormat, OutlineSink, TextStyle};
use read_fonts::collections::IntSet;
use read_fonts::tables::bitmap::IndexSubtable;
use read_fonts::types::{GlyphId, NameId, Tag};
use read_fonts::{FontRef, TableProvider as _};
use skera::{Plan, SubsetFlags, subset_font};
use skrifa::MetadataProvider as _;

use crate::Letters;
use crate::sfnt::Tables;

/// What stays in a font.
#[derive(Clone, Copy, Debug)]
pub struct Keep<'a> {
    /// The letters that can be shown. `None` keeps all of them, if that isn't known.
    pub letters: Option<&'a Letters>,
    /// Instructions for fitting the outlines to pixels. Windows follows them in browsers, and Mosaic itself never does.
    pub hints: bool,
}

/// Features that nothing in Mosaic can turn on, and that are off by themselves. All others stay, also those that are new.
const NEVER_ON: [&[u8; 4]; 58] = [
    b"aalt", b"afrc", b"c2pc", b"c2sc", b"case", b"cpct", b"cpsp", b"cswh", b"dlig", b"expt",
    b"falt", b"fwid", b"hist", b"hkna", b"hlig", b"hngl", b"hojo", b"hwid", b"ital", b"jalt",
    b"jp04", b"jp78", b"jp83", b"jp90", b"lfbd", b"lnum", b"mgrk", b"nalt", b"nlck", b"onum",
    b"opbd", b"ordn", b"ornm", b"palt", b"pcap", b"pkna", b"pnum", b"pwid", b"qwid", b"rtbd",
    b"ruby", b"salt", b"sinf", b"smcp", b"smpl", b"subs", b"sups", b"swsh", b"titl", b"tnam",
    b"trad", b"twid", b"unic", b"vert", b"vkna", b"vrt2", b"zero", b"vpal",
];

/// Tables that only say how the font was made, or that only other systems for text read.
const USELESS: [&[u8; 4]; 13] = [
    b"DSIG", b"FFTM", b"GDL ", b"JSTF", b"LTSH", b"MERG", b"PCLT", b"TTFA", b"VDMX", b"hdmx",
    b"meta", b"prop", b"xref",
];

/// The names that have a use: the family, the style, and who made it and what may be done with it.
const NAMES: [u16; 10] = [0, 1, 2, 4, 6, 13, 14, 16, 17, 25];

/// Makes a font smaller, so that text with these letters looks the same as with the whole one, with every weight, ligature and form that it had.
/// `font` is a file as systems have it, with one font, such as [`FontFile::plain`](crate::FontFile::plain) gives it.
///
/// `None` if that can't be done: then the whole font is right.
pub fn smaller(font: &[u8], keep: Keep<'_>) -> Option<Vec<u8>> {
    let known = Letters::of_font(font)?;
    let wanted = match keep.letters {
        Some(letters) => with_relatives(letters, &known, font),
        None => known,
    };
    let whole = FontRef::from_index(font, 0).ok()?;
    if !is_sound(&whole, &wanted) {
        return None;
    }
    let others = as_they_are(&whole)?;
    // What is damaged in ways that nobody has thought of stays whole, at least where a tool can catch that.
    let cut = || cut(&whole, &wanted, keep.hints, !others.is_empty());
    let mut made = catch_unwind(AssertUnwindSafe(cut)).ok().flatten()?;
    if !others.is_empty() {
        let (from, mut tables) = (Tables::read(font, 0)?, Tables::read(&made, 0)?);
        for tag in others {
            tables.set(tag, from.get(tag)?.to_vec());
        }
        made = tables.write();
    }
    (made.len() < font.len() && has_same(font, &made, &wanted)).then_some(made)
}

fn cut(font: &FontRef<'_>, letters: &Letters, hints: bool, same_numbers: bool) -> Option<Vec<u8>> {
    let mut flags = SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE;
    if !hints {
        flags |= SubsetFlags::SUBSET_FLAGS_NO_HINTING;
    }
    if same_numbers {
        flags |= SubsetFlags::SUBSET_FLAGS_RETAIN_GIDS;
    }
    let tags = |all: &[&[u8; 4]]| all.iter().map(|tag| Tag::new(tag)).collect::<IntSet<Tag>>();
    let mut features = tags(&NEVER_ON);
    for (first, last) in [(b"ss", 20), (b"cv", 99)] {
        for number in 1..=last {
            features.insert(Tag::new(&[
                first[0],
                first[1],
                b'0' + number / 10,
                b'0' + number % 10,
            ]));
        }
    }
    features.invert();
    let plan = Plan::new(
        &IntSet::<GlyphId>::empty(),
        &letters.0,
        font,
        flags,
        &tags(&USELESS),
        &IntSet::all(),
        &features,
        &NAMES.into_iter().map(NameId::new).collect(),
        &IntSet::all(),
    );
    subset_font(font, &plan).ok()
}

/// Whether a font has what cutting it relies on. A font that is damaged there would end the whole tool.
fn is_sound(font: &FontRef<'_>, letters: &Letters) -> bool {
    let Ok(maxp) = font.maxp() else {
        return false;
    };
    let count = u32::from(maxp.num_glyphs());
    let map = font.charmap();
    let is_there = |glyph: GlyphId| glyph.to_u32() < count;
    // In a damaged font, the list of all letters and looking for one of them give different glyphs. Mirrored letters are looked for too, and
    // are all among the first.
    let asked = (0..=0xFFFF).chain(letters.0.iter().filter(|c| *c > 0xFFFF));
    count > 0
        && map.mappings().all(|(_, glyph)| is_there(glyph))
        && asked.filter_map(|c| map.map(c)).all(is_there)
        && has_sound_pictures(font)
}

/// Whether a font has no pictures, or a list of them that can be cut. Of the kinds of lists, two are known there, and the letters in others
/// would be lost.
fn has_sound_pictures(font: &FontRef<'_>) -> bool {
    let has = |tag: &[u8; 4]| font.data_for_tag(Tag::new(tag)).is_some();
    if !has(b"CBLC") && !has(b"CBDT") {
        return true;
    }
    let (Ok(cblc), Ok(_)) = (font.cblc(), font.cbdt()) else {
        return false;
    };
    let data = cblc.offset_data();
    let sizes = data.as_bytes().get(cblc.bitmap_sizes_byte_range());
    sizes.is_some()
        && cblc.bitmap_sizes().iter().all(|size| {
            let Ok(list) = size.index_subtable_list(data) else {
                return false;
            };
            list.index_subtable_records().iter().all(|record| {
                let count = match record.index_subtable(list.offset_data()) {
                    Ok(IndexSubtable::Format1(places)) => places.sbit_offsets().len(),
                    Ok(IndexSubtable::Format3(places)) => places.sbit_offsets().len(),
                    _ => return false,
                };
                let first = usize::from(record.first_glyph_index().to_u16());
                let last = usize::from(record.last_glyph_index().to_u16());
                // There is one place more than glyphs, for the end of the last.
                first <= last && count >= last - first + 2
            })
        })
}

/// Tables with numbers of glyphs that are not cut, and that a font needs. They stay as they are, and so do all numbers.
/// `None` if letters are changed in ways that nobody follows here, so that some could be missing.
fn as_they_are(font: &FontRef<'_>) -> Option<Vec<&'static [u8; 4]>> {
    let has = |tag: &[u8; 4]| font.data_for_tag(Tag::new(tag)).is_some();
    let has_all_in_gpos = kerns_every_script(font).unwrap_or(false);
    let is_of_apple = [b"morx", b"mort", b"kerx", b"trak"].into_iter().any(has);
    if is_of_apple && !(has(b"GSUB") && has_all_in_gpos) || has(b"trak") {
        return None;
    }
    let mut all = Vec::new();
    if has(b"kern") && !has_all_in_gpos {
        all.push(b"kern");
    }
    if has(b"SVG ") && !has(b"COLR") {
        all.push(b"SVG ");
    }
    Some(all)
}

/// Whether the distances between letters are in `GPOS` for every script and language. Then nothing reads the older table `kern`.
fn kerns_every_script(font: &FontRef<'_>) -> Option<bool> {
    let gpos = font.gpos().ok()?;
    let (scripts, features) = (gpos.script_list().ok()?, gpos.feature_list().ok()?);
    let kern = Tag::new(b"kern");
    let mut is_for_others = false;
    for record in scripts.script_records() {
        is_for_others |= record.script_tag() == Tag::new(b"DFLT");
        let script = record.script(scripts.offset_data()).ok()?;
        let languages = script.lang_sys_records().iter();
        let languages = languages.map(|record| record.lang_sys(script.offset_data()));
        for language in script.default_lang_sys().into_iter().chain(languages) {
            let mut indices = language.ok()?.feature_indices().iter();
            let has_kern = indices.any(|index| {
                let feature = features.feature_records().get(usize::from(index.get()));
                feature.is_some_and(|feature| feature.feature_tag() == kern)
            });
            if !has_kern {
                return Some(false);
            }
        }
    }
    Some(is_for_others)
}

/// Whether two fonts have the same names, and the same glyphs for some letters. A letter that is missing would only be seen by whoever uses the program.
fn has_same(old: &[u8], new: &[u8], letters: &Letters) -> bool {
    let looks_of = |data: &[u8]| {
        let mut db = FontDb::new();
        let family = db.register(FontData::from(data.to_vec())).ok()?;
        let mut all = Vec::new();
        for weight in [400, 700] {
            let id = db.find(&TextStyle {
                family,
                weight,
                ..TextStyle::default()
            });
            all.extend(letters.iter().map(|c| looks(db.font(id), c)));
        }
        Some((db.family_name(family).to_owned(), all))
    };
    let looks = looks_of(old);
    looks.is_some() && looks == looks_of(new)
}

/// The width of a letter, and its outlines or its picture as a number.
fn looks(font: &mosaic_text::Font, c: char) -> Option<(u32, u64)> {
    let glyph = font.glyph(c)?;
    let mut lines = Lines(DefaultHasher::new());
    let format = font.format(glyph);
    lines.0.write_u8(format as u8);
    font.outline(glyph, 100.0, &mut lines);
    if format == GlyphFormat::Bitmap
        && let Some(picture) = font.bitmap(glyph, 100.0)
    {
        let (BitmapPixels::Png(data) | BitmapPixels::Bgra { data, .. } | BitmapPixels::Emjc(data)) =
            picture.pixels;
        lines.0.write(data);
    }
    Some((font.advance(glyph, 100.0).to_bits(), lines.0.finish()))
}

struct Lines(DefaultHasher);

impl Lines {
    fn put(&mut self, places: &[f32]) {
        places
            .iter()
            .for_each(|place| self.0.write_u32(place.to_bits()));
        self.0.write_usize(places.len());
    }
}

impl OutlineSink for Lines {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put(&[x, y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put(&[x, y, 0.0]);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.put(&[cx, cy, x, y]);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.put(&[ax, ay, bx, by, x, y]);
    }
    fn close(&mut self) {
        self.put(&[]);
    }
}

/// The parts of Korean syllables.
const JAMO: Range<u32> = 0x1100..0x1200;

/// Letters that are asked for when others are missing, or measured.
const ALWAYS: [char; 14] = [
    ' ', '\u{A0}', '-', '\u{2010}', '\u{2011}', '…', '.', ',', '0', 'x', 'H', 'o', '\u{FFFD}',
    '\u{25CC}',
];

/// Signs that turn a letter into a half of one. Shaping asks for them in every text of these scripts, which have 128 characters each.
const VIRAMAS: [u32; 10] = [
    0x94D, 0x9CD, 0xA4D, 0xACD, 0xB4D, 0xBCD, 0xC4D, 0xCCD, 0xD4D, 0xDCA,
];

/// The first and the last of some letters.
type Reach = (u32, u32);

/// Scripts whose letters are looked for in other places too: the first and the last letter, and where else.
const ELSEWHERE: [(u32, u32, &[Reach]); 6] = [
    // Hebrew letters with points. The first letter says whether the font is one for Hebrew.
    (0x591, 0x5F4, &[(0x5D0, 0x5D0), (0xFB1D, 0xFB4F)]),
    // What old fonts for Thai and Lao have in the private area.
    (0xE00, 0xEFF, &[(0xF700, 0xF71D), (0xF880, 0xF8A0)]),
    // The first part of some vowels.
    (0xDDA, 0xDDE, &[(0xDD9, 0xDD9)]),
    (0x17BE, 0x17C5, &[(0x17C1, 0x17C1)]),
    // Digits of a fraction are made smaller by rules, and the line between them can be another sign.
    (0x2044, 0x2044, &[(0x2F, 0x2F), (0x2215, 0x2215)]),
    // Spaces that a font doesn't have are as wide as something else.
    (0x2000, 0x200A, &[(0x30, 0x39)]),
];

/// The letters that a font needs to show others: accents that it puts onto them, and letters that it has for both together.
fn with_relatives(letters: &Letters, known: &Letters, font: &[u8]) -> Letters {
    let mut all = letters.clone();
    all.extend(ALWAYS);
    for (first, last, others) in ELSEWHERE {
        if all.0.intersects_range(first..=last) {
            for (first, last) in others {
                all.0.insert_range(*first..=*last);
            }
        }
    }
    for virama in VIRAMAS {
        let block = virama & !0x7F;
        if all.0.intersects_range(block..=block + 0x7F) {
            all.0.insert(virama);
        }
    }
    if all.0.intersects_range(0x600..=0x8FF) && !has_rules_for_arabic(font) {
        // Then letters are joined with characters that stand for their forms.
        all.0.insert_range(0xFB50..=0xFDFF);
        all.0.insert_range(0xFE70..=0xFEFC);
        // Three of several letters together, which have no character of their own.
        all.0.extend([0xF201, 0xF211, 0xF2EE]);
    }
    // A letter with an accent is one glyph. Only another accent on it makes a font look at its parts, and it has to if it doesn't have the letter.
    let has_marks = all
        .0
        .iter()
        .any(|c| combining_class(c) != 0 || JAMO.contains(&c));
    let is_whole = |c: u32| !has_marks && known.0.contains(c) && !(0x590..0x1E00).contains(&c);
    // The parts of each, and the parts of the parts.
    let mut open: Vec<u32> = all.0.iter().collect();
    while let Some(c) = open.pop() {
        if is_whole(c) {
            continue;
        }
        let (first, second) = match decompose(c) {
            Some(Decomposed::Singleton(one)) => (one, one),
            Some(Decomposed::Pair(first, second)) => (first, second),
            None => continue,
        };
        for part in [first, second] {
            if all.0.insert(part) {
                open.push(part);
            }
        }
    }
    // What the font has for two of them, and for three.
    for _ in 0..3 {
        let is_made = |c: &u32| match decompose(*c) {
            Some(Decomposed::Pair(first, second)) => {
                all.0.contains(first)
                    && all.0.contains(second)
                    && compose(first, second) == Some(*c)
            }
            Some(Decomposed::Singleton(one)) => all.0.contains(one),
            None => false,
        };
        let new = known.0.iter().filter(|c| !all.0.contains(*c));
        let new: Vec<u32> = new.filter(is_made).collect();
        if new.is_empty() {
            break;
        }
        all.0.extend(new);
    }
    // Those that it doesn't have are of no use.
    all.0.intersect(&known.0);
    all
}

fn has_rules_for_arabic(font: &[u8]) -> bool {
    let has = || {
        let rules = FontRef::from_index(font, 0).ok()?.gsub().ok()?;
        let scripts = rules.script_list().ok()?;
        let mut scripts = scripts.script_records().iter();
        Some(scripts.any(|script| script.script_tag() == Tag::new(b"arab")))
    };
    has().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use mosaic_text::assets::INTER;
    use mosaic_text::{Generic, Paragraph, ParagraphStyle, Span};

    use super::*;

    const EMOJI: &[u8] = include_bytes!("../../mosaic_text/tests/fonts/emoji-cbdt.ttf");

    /// Where the last glyph of a line ends.
    fn width(font: &[u8], text: &str) -> f32 {
        let mut db = FontDb::new();
        let family = db.register(FontData::from(font.to_vec())).unwrap();
        let name = db.family_name(family).to_owned();
        for generic in Generic::ALL {
            db.set_generic(generic, &name);
        }
        let style = TextStyle {
            family,
            size: 100.0,
            ..TextStyle::default()
        };
        let mut text = Paragraph::new(
            &[Span { text, style }],
            ParagraphStyle {
                text: style,
                ..ParagraphStyle::default()
            },
        );
        text.layout(&mut db, 1e6);
        let run = text.runs(0).last().unwrap();
        let glyph = run.glyphs().last().unwrap();
        glyph.x + db.font(run.font).advance(glyph.id, 100.0)
    }

    /// A font from before `GPOS`, in which "AV" is closer together.
    fn old_font() -> Vec<u8> {
        let mut font = Tables::read(INTER, 0).unwrap();
        let whole = FontRef::new(INTER).unwrap();
        let glyph = |c| (whole.charmap().map(c).unwrap().to_u32() as u16).to_be_bytes();
        let mut kern = vec![0, 0, 0, 1, 0, 0, 0, 20, 0, 1, 0, 1, 0, 6, 0, 0, 0, 0];
        kern.extend(glyph('A'));
        kern.extend(glyph('V'));
        kern.extend((-600_i16).to_be_bytes());
        font.list.retain(|(tag, _)| tag != b"GPOS");
        font.set(b"kern", kern);
        font.write()
    }

    fn keep(letters: &Letters) -> Keep<'_> {
        Keep {
            letters: Some(letters),
            hints: false,
        }
    }

    #[test]
    fn distances_of_old_fonts() {
        let font = old_font();
        let closer = width(&font, "AV");
        assert!(closer < width(&font, "A") + width(&font, "V") - 10.0);
        let small = smaller(&font, keep(&"AVE".chars().collect())).unwrap();
        assert!(small.len() < font.len() / 3, "{}", small.len());
        assert_eq!(width(&small, "AV"), closer);
        // The same table in a font that has it in `GPOS` too, for all scripts, is of no use.
        let mut font = Tables::read(INTER, 0).unwrap();
        font.set(b"kern", vec![0, 0, 0, 0]);
        let font = font.write();
        let small = smaller(&font, keep(&"AVE".chars().collect())).unwrap();
        assert!(Tables::read(&small, 0).unwrap().get(b"kern").is_none());
    }

    #[test]
    fn arabic_from_before_rules() {
        // Each form is a character, and has a width that tells which it is.
        let forms = [
            (0x644, 'i'),
            (0x647, 'o'),
            (0xF201, '@'),
            (0xFEDE, 'l'),
            (0xFEDF, 'W'),
            (0xFEE0, 'm'),
            (0xFEEA, 'M'),
        ];
        let whole = FontRef::new(INTER).unwrap();
        let glyph = |c| whole.charmap().map(c).unwrap().to_u32();
        let mut map: Vec<(u32, u32)> = (' '..='~').map(|c| (c.into(), glyph(c))).collect();
        map.extend(forms.map(|(c, like)| (c, glyph(like))));
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
        let len = map.len() as u32;
        let groups = map.iter().flat_map(|(c, glyph)| [*c, *c, *glyph]);
        for number in [16 + 12 * len, 0, len].into_iter().chain(groups) {
            cmap.extend(number.to_be_bytes());
        }
        let mut font = Tables::read(INTER, 0).unwrap();
        font.list
            .retain(|(tag, _)| tag != b"GSUB" && tag != b"GPOS");
        font.set(b"cmap", cmap);
        let font = font.write();
        for (text, like) in [("للل", "Wml"), ("لله", "@")] {
            let small = smaller(&font, keep(&text.chars().collect())).unwrap();
            let wanted = width(&font, like);
            assert_eq!(width(&font, text), wanted, "{text}");
            assert_eq!(width(&small, text), wanted, "{text}");
        }
    }

    #[test]
    fn shaping_that_only_others_know() {
        for tag in [b"morx", b"kerx", b"trak"] {
            let mut font = Tables::read(INTER, 0).unwrap();
            font.list.retain(|(tag, _)| tag != b"GSUB");
            font.set(tag, vec![0; 16]);
            assert!(smaller(&font.write(), keep(&"AVE".chars().collect())).is_none());
        }
    }

    #[test]
    fn pictures_in_other_lists() {
        let letters = Letters::of_font(EMOJI).unwrap();
        let letters: Letters = letters.iter().take(2).collect();
        assert!(smaller(EMOJI, keep(&letters)).is_some());
        // The same places, but of a kind with one size for all.
        let mut font = Tables::read(EMOJI, 0).unwrap();
        let mut list = font.get(b"CBLC").unwrap().to_vec();
        let long = |at: usize| u32::from_be_bytes(list[at..at + 4].try_into().unwrap()) as usize;
        let at = long(8);
        let start = at + long(at + 4);
        assert_eq!(list[start..start + 2], [0, 1]);
        list[start + 1] = 2;
        font.set(b"CBLC", list);
        assert!(smaller(&font.write(), keep(&letters)).is_none());
    }
}
