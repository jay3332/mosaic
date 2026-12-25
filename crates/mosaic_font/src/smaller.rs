//! Fonts with only some of their letters.

use std::hash::{DefaultHasher, Hasher as _};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

use harfrust::unicode::{Decomposed, combining_class, compose, decompose};
use mosaic_text::{FontData, FontDb, OutlineSink, TextStyle};
use read_fonts::collections::IntSet;
use read_fonts::model::Font;
use read_fonts::types::{GlyphId, NameId, Tag};
use read_fonts::{FontRef, TableProvider as _};
use skera::{Plan, SubsetFlags, subset_font};

use crate::Letters;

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
    if !is_sound(font)? {
        return None;
    }
    let known = Letters::of_font(font)?;
    let wanted = match keep.letters {
        Some(letters) => with_relatives(letters, &known, font),
        None => known,
    };
    // It isn't made for fonts that are damaged in ways that nobody has thought of. Then the whole one is still there.
    let made = catch_unwind(AssertUnwindSafe(|| cut(font, &wanted, keep.hints)));
    let made = made.ok().flatten()?;
    (made.len() < font.len() && has_same(font, &made, &wanted)).then_some(made)
}

fn cut(data: &[u8], letters: &Letters, hints: bool) -> Option<Vec<u8>> {
    let font = FontRef::from_index(data, 0).ok()?;
    let mut flags = SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE;
    if !hints {
        flags |= SubsetFlags::SUBSET_FLAGS_NO_HINTING;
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
        &font,
        flags,
        &tags(&USELESS),
        &IntSet::all(),
        &features,
        &NAMES.into_iter().map(NameId::new).collect(),
        &IntSet::all(),
    );
    subset_font(&font, &plan).ok()
}

/// Whether a font has the numbers of glyphs that it needs, and no others. What makes it smaller relies on that.
fn is_sound(data: &[u8]) -> Option<bool> {
    FontRef::from_index(data, 0).ok()?.maxp().ok()?;
    let font = Font::new(data.to_vec(), 0)?;
    let count = font.num_glyphs();
    let map = font.charmap();
    let mut glyphs = map.unicodes().map(|(_, glyph)| glyph);
    Some(count > 0 && glyphs.all(|glyph| glyph.to_u32() < count))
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

/// The width of a letter, and its outlines as a number.
fn looks(font: &mosaic_text::Font, c: char) -> Option<(u32, u64)> {
    let glyph = font.glyph(c)?;
    let mut lines = Lines(DefaultHasher::new());
    font.outline(glyph, 100.0, &mut lines);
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

/// Scripts whose letters are looked for in other places too: the first and the last letter, and where else.
const ELSEWHERE: [(u32, u32, &[(u32, u32)]); 6] = [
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
