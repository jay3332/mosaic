//! Character properties and text segmentation.
//!
//! One packed table covers everything the crate asks about a character, so grapheme clusters (UAX 29), words
//! (UAX 29), line breaks (UAX 14), scripts and bidirectional classes together cost about 22 kB. The rules are
//! tested against every case of the Unicode test files; see `tests/conformance.rs`.

mod grapheme;
mod line;
#[rustfmt::skip]
mod tables;
mod word;

pub use grapheme::Graphemes;
pub use line::{Break, LineBreaker};
pub use tables::UNICODE_VERSION;
pub use word::{WordBreaker, WordKind};

use tables::{INDEX, INDEXED, PAGE_BITS, RECORD_BITS, RECORD_SCRIPTS, RECORDS, RUNS, SCRIPT_TAGS};
pub(crate) use tables::{bc, gcb, lb, wb};

/// The properties of one character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Props {
    bits: u32,
    script: u8,
}

const EXT_PICT: u32 = 1 << 22;
const WIDE: u32 = 1 << 23;
const INITIAL_QUOTE: u32 = 1 << 24;
const FINAL_QUOTE: u32 = 1 << 25;
const RESERVED_PICT: u32 = 1 << 26;
const EMOJI: u32 = 1 << 27;
const IGNORABLE: u32 = 1 << 28;
const MARK: u32 = 1 << 29;
const OPENING: u32 = 1 << 30;
const CLOSING: u32 = 1 << 31;

impl Props {
    /// Looks a character up.
    #[inline]
    pub fn of(c: char) -> Self {
        let c = c as u32;
        let record = if c < 128 { ASCII[c as usize] } else { find(c) } as usize;
        let mut bits = RECORDS[record];
        // Hangul syllables with and without a final consonant alternate; the table only knows the former.
        if (0xAC00..=0xD7A3).contains(&c) && (c - 0xAC00).is_multiple_of(28) {
            bits = bits & !0x3FF | u32::from(lb::H2) | u32::from(gcb::LV) << 6;
        }
        Self {
            bits,
            script: RECORD_SCRIPTS[record],
        }
    }

    pub(crate) const fn line(self) -> u8 {
        (self.bits & 63) as u8
    }
    pub(crate) const fn grapheme(self) -> u8 {
        (self.bits >> 6 & 15) as u8
    }
    pub(crate) const fn conjunct(self) -> u8 {
        (self.bits >> 10 & 3) as u8
    }
    pub(crate) const fn word(self) -> u8 {
        (self.bits >> 12 & 31) as u8
    }
    #[cfg_attr(not(feature = "bidi"), allow(dead_code))]
    pub(crate) const fn bidi(self) -> u8 {
        (self.bits >> 17 & 31) as u8
    }
    const fn has(self, flag: u32) -> bool {
        self.bits & flag != 0
    }

    /// The script it belongs to.
    pub const fn script(self) -> Script {
        Script(self.script)
    }
    /// East Asian Width is wide, fullwidth or halfwidth.
    pub const fn is_east_asian(self) -> bool {
        self.has(WIDE)
    }
    /// Shown as a color emoji unless a variation selector says otherwise.
    pub const fn is_emoji(self) -> bool {
        self.has(EMOJI)
    }
    /// Can be a pictograph, alone or in a joined sequence.
    pub const fn is_pictograph(self) -> bool {
        self.has(EXT_PICT)
    }
    /// Invisible when a font has no glyph for it, such as joiners and variation selectors.
    pub const fn is_ignorable(self) -> bool {
        self.has(IGNORABLE)
    }
    /// A combining mark.
    pub const fn is_mark(self) -> bool {
        self.has(MARK)
    }
    /// A bracket that opens, or a quotation mark of that shape.
    pub const fn is_opening(self) -> bool {
        self.has(OPENING)
    }
    /// A bracket that closes, or a quotation mark of that shape.
    pub const fn is_closing(self) -> bool {
        self.has(CLOSING)
    }
    /// A space that hangs at the end of a line instead of taking part in its width.
    pub const fn is_space(self) -> bool {
        self.line() == lb::SP
    }
    /// Han, kana and similar, written without spaces.
    pub const fn is_ideographic(self) -> bool {
        matches!(self.line(), lb::ID | lb::H2 | lb::H3 | lb::NS) && self.has(WIDE)
    }
}

/// Number of the record of a character.
const fn find(c: u32) -> u16 {
    // The run is at or after the first bound and at or before the second.
    let (mut lo, mut hi) = if c < INDEXED {
        let page = (c >> PAGE_BITS) as usize;
        (INDEX[page] as usize, INDEX[page + 1] as usize)
    } else {
        (INDEX[INDEX.len() - 1] as usize, RUNS.len() - 1)
    };
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if RUNS[mid] >> RECORD_BITS <= c {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    (RUNS[lo] & ((1 << RECORD_BITS) - 1)) as u16
}

static ASCII: [u16; 128] = {
    let mut out = [0; 128];
    let mut c = 0;
    while c < 128 {
        out[c] = find(c as u32);
        c += 1;
    }
    out
};

/// A script, as in the Unicode `Script` property.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Script(u8);

impl Script {
    /// Not assigned to a script.
    pub const UNKNOWN: Self = Self(0);
    /// Used with many scripts, such as punctuation.
    pub const COMMON: Self = Self(1);
    /// Takes the script of what it is attached to, such as accents.
    pub const INHERITED: Self = Self(2);

    /// `Latn`
    pub(crate) fn latin() -> Self {
        Props::of('a').script()
    }
    /// The ISO 15924 code, such as `Latn`.
    pub fn tag(self) -> [u8; 4] {
        SCRIPT_TAGS[self.0 as usize]
    }
    /// Finds a script by its ISO 15924 code.
    pub fn from_tag(tag: [u8; 4]) -> Option<Self> {
        SCRIPT_TAGS
            .iter()
            .position(|t| *t == tag)
            .map(|i| Self(i as u8))
    }
    /// A small number that stands for it.
    #[cfg(feature = "shaping")]
    pub(crate) const fn index(self) -> u8 {
        self.0
    }
    /// True for a script of its own, not shared, inherited or unknown.
    pub const fn is_real(self) -> bool {
        self.0 > 2
    }
    /// Letters connect, so extra space between them would tear words apart.
    pub fn is_cursive(self) -> bool {
        matches!(
            &self.tag(),
            b"Arab"
                | b"Syrc"
                | b"Mong"
                | b"Nkoo"
                | b"Mand"
                | b"Mani"
                | b"Phag"
                | b"Phlp"
                | b"Rohg"
                | b"Sogd"
                | b"Adlm"
                | b"Chrs"
                | b"Ougr"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_properties() {
        assert_eq!(&Props::of('a').script().tag(), b"Latn");
        assert_eq!(&Props::of('ж').script().tag(), b"Cyrl");
        assert_eq!(&Props::of('ب').script().tag(), b"Arab");
        assert_eq!(&Props::of('漢').script().tag(), b"Hani");
        assert_eq!(Props::of(' ').script(), Script::COMMON);
        assert_eq!(Props::of('\u{301}').script(), Script::INHERITED);
        assert!(Props::of('😀').is_emoji() && !Props::of('☺').is_emoji());
        assert!(Props::of('☺').is_pictograph());
        assert!(Props::of('\u{200D}').is_ignorable());
        assert!(Props::of('\u{301}').is_mark());
        assert_eq!(Props::of('가').line(), lb::H2);
        assert_eq!(Props::of('각').line(), lb::H3);
        assert_eq!(Props::of('가').grapheme(), gcb::LV);
        assert_eq!(Props::of('힣').grapheme(), gcb::LVT);
        assert_eq!(Props::of('\u{10FFFF}').line(), lb::AL);
        assert_eq!(Props::of('\u{5D0}').bidi(), bc::R);
        assert!(Script::from_tag(*b"Arab").is_some_and(Script::is_cursive));
    }

    #[test]
    fn the_index_agrees_with_a_plain_scan() {
        let mut run = 0;
        for c in 0..=0x10FFFF {
            while run + 1 < RUNS.len() && RUNS[run + 1] >> RECORD_BITS <= c {
                run += 1;
            }
            assert_eq!(
                u32::from(find(c)),
                RUNS[run] & ((1 << RECORD_BITS) - 1),
                "{c:x}"
            );
        }
    }
}
