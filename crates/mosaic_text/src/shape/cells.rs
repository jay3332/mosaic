//! Characters in a terminal, which has one font of its own: a program only decides which characters go into which
//! cells.
//!
//! The number of a glyph is the code of its character. A cluster of several characters is several glyphs at the same
//! place, in the order in which the terminal wants them.

use super::{Glyph, Request};
use crate::{
    paragraph::Char,
    unicode::{Graphemes, Props, gcb},
};

/// How a terminal shows text. See [`FontDb::cells`](crate::FontDb::cells).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cells {
    /// Width of a cell in px.
    pub width: f32,
    /// Height of a cell in px, which is also the height of every line.
    pub height: f32,
    /// The terminal treats everything that a person sees as one character as one. Otherwise it adds up the widths of
    /// the characters in it, and only those that can't go wrong are used: the first of a sequence of emoji, and `❤`
    /// instead of `❤️`.
    pub joins: bool,
}

/// How many cells a character takes on its own, as terminals count.
fn width_of(c: Char, props: Props) -> u32 {
    let code = c.code();
    if props.is_mark() || props.is_ignorable() {
        return 0;
    }
    // The table doesn't tell halfwidth forms from wide ones.
    let half = matches!(code, 0x20A9 | 0xFF61..=0xFFDC | 0xFFE8..=0xFFEE);
    1 + u32::from(props.is_east_asian() && !half)
}

/// The letters that flags are made of.
const FLAGS: std::ops::RangeInclusive<u32> = 0x1F1E6..=0x1F1FF;
const JOINER: u32 = 0x200D;
const AS_EMOJI: u32 = 0xFE0F;
const SKIN: std::ops::RangeInclusive<u32> = 0x1F3FB..=0x1F3FF;

/// How many cells a cluster takes, and how many of its characters to send.
fn measure(cells: &Cells, cluster: &[Char]) -> (u32, usize) {
    let first = cluster[0];
    if cluster.len() == 1 {
        return (width_of(first, first.props()), 1);
    }
    let mut width = 0;
    let base = first.props();
    let is_keycap = first.is_ascii() && matches!(first.code() as u8, b'0'..=b'9' | b'#' | b'*');
    let picture = base.is_pictograph() || base.is_emoji() || is_keycap;
    let regional = base.grapheme() == gcb::REGIONAL_INDICATOR;
    for (n, c) in cluster.iter().enumerate() {
        let code = c.code();
        // The first one is always sent, whatever it is.
        let ends = code == JOINER && picture || code == AS_EMOJI || SKIN.contains(&code);
        if !cells.joins && n > 0 && ends {
            return (width.clamp(1, 2), n);
        }
        if cells.joins && picture && (code == JOINER || code == AS_EMOJI) {
            // Whatever follows, it is one picture.
            return (2, cluster.len());
        }
        let props = c.props();
        // Vowels and final consonants go into the syllable that a first one has started.
        let inside = n > 0
            && (matches!(props.grapheme(), gcb::V | gcb::T) || SKIN.contains(&code) && picture);
        if !inside {
            width += width_of(*c, props);
        }
    }
    let width = if regional { 2 } else { width.min(2) };
    // An accent without a letter still needs a place.
    (width, cluster.len())
}

/// How many cells a text takes in a terminal that treats everything that a person sees as one character as one. Line breaks and other control
/// characters take none.
pub fn count_cells(text: &str) -> usize {
    let cells = Cells {
        width: 1.0,
        height: 1.0,
        joins: true,
    };
    let mut rules = Graphemes::new();
    let mut cluster = Vec::new();
    let mut count = 0;
    let mut finish = |cluster: &mut Vec<Char>| {
        if cluster.first().is_some_and(|c| !c.get().is_control()) {
            count += measure(&cells, cluster).0 as usize;
        }
        cluster.clear();
    };
    for c in text.chars() {
        if rules.starts_cluster(Props::of(c)) {
            finish(&mut cluster);
        }
        cluster.push(Char::new(c));
    }
    finish(&mut cluster);
    count
}

/// Turns the characters of a request into glyphs, one place per cluster.
pub(crate) fn shape(cells: &Cells, request: &Request<'_>, out: &mut Vec<Glyph>) {
    let from = out.len();
    let end = request.range.end;
    let mut at = request.range.start;
    while at < end {
        let mut to = at + 1;
        while to < end && !request.chars[to].starts_cluster() {
            to += 1;
        }
        let cluster = &request.chars[at..to];
        if !cells.joins && FLAGS.contains(&cluster[0].code()) {
            // The letters of the country, as terminals don't agree on how wide flags are.
            let letters = cluster.iter().map(|c| c.code());
            out.extend(letters.filter(|c| FLAGS.contains(c)).map(|c| {
                let letter = c - FLAGS.start() + u32::from(b'A');
                Glyph::new(letter, at as u32, cells.width)
            }));
            at = to;
            continue;
        }
        let (width, count) = if cluster.len() == 1 && cluster[0].is_ascii() {
            (1, 1)
        } else {
            measure(cells, cluster)
        };
        if width == 0 {
            out.push(Glyph::hidden(at as u32));
            at = to;
            continue;
        }
        let first = out.len();
        for c in &cluster[..count] {
            out.push(Glyph::new(c.code(), at as u32, 0.0));
        }
        if request.rtl {
            let (shown, joined) = form(request.chars, at);
            out[first] = Glyph::new(shown, at as u32, 0.0);
            if joined {
                out[first].set_unsafe();
            }
        }
        // Zero for all but the last keeps them at one place.
        if let Some(last) = out.last_mut() {
            last.advance = width as f32 * cells.width;
        }
        at = to;
    }
    if request.rtl {
        // Clusters go from right to left, but the characters of each stay in order.
        let glyphs = &mut out[from..];
        glyphs.reverse();
        glyphs
            .chunk_by_mut(|a, b| a.cluster == b.cluster)
            .for_each(<[Glyph]>::reverse);
    }
}

/// Arabic letters, the first of their forms (alone, at the end, at the start, in the middle), and whether they connect
/// to the letter after them. Those that don't only have the first two forms.
#[rustfmt::skip]
static FORMS: [(u16, u16, bool); 49] = [
    (0x622, 0xFE81, false), (0x623, 0xFE83, false), (0x624, 0xFE85, false), (0x625, 0xFE87, false),
    (0x626, 0xFE89, true), (0x627, 0xFE8D, false), (0x628, 0xFE8F, true), (0x629, 0xFE93, false),
    (0x62A, 0xFE95, true), (0x62B, 0xFE99, true), (0x62C, 0xFE9D, true), (0x62D, 0xFEA1, true),
    (0x62E, 0xFEA5, true), (0x62F, 0xFEA9, false), (0x630, 0xFEAB, false), (0x631, 0xFEAD, false),
    (0x632, 0xFEAF, false), (0x633, 0xFEB1, true), (0x634, 0xFEB5, true), (0x635, 0xFEB9, true),
    (0x636, 0xFEBD, true), (0x637, 0xFEC1, true), (0x638, 0xFEC5, true), (0x639, 0xFEC9, true),
    (0x63A, 0xFECD, true), (0x641, 0xFED1, true), (0x642, 0xFED5, true), (0x643, 0xFED9, true),
    (0x644, 0xFEDD, true), (0x645, 0xFEE1, true), (0x646, 0xFEE5, true), (0x647, 0xFEE9, true),
    (0x648, 0xFEED, false), (0x649, 0xFEEF, false), (0x64A, 0xFEF1, true),
    (0x679, 0xFB66, true), (0x67E, 0xFB56, true), (0x686, 0xFB7A, true), (0x688, 0xFB88, false),
    (0x691, 0xFB8C, false), (0x698, 0xFB8A, false), (0x6A9, 0xFB8E, true), (0x6AF, 0xFB92, true),
    (0x6BA, 0xFB9E, false), (0x6BE, 0xFBAA, true), (0x6C1, 0xFBA6, true), (0x6CC, 0xFBFC, true),
    (0x6D2, 0xFBAE, false), (0x6D3, 0xFBB0, false),
];

/// Tatweel, which only makes a connection longer.
const STRETCH: u32 = 0x640;

fn forms(code: u32) -> Option<(u32, bool)> {
    let code = u16::try_from(code).ok()?;
    let at = FORMS.binary_search_by_key(&code, |f| f.0).ok()?;
    Some((u32::from(FORMS[at].1), FORMS[at].2))
}

/// The nearest character before or after one that isn't a mark on it.
fn neighbor(chars: &[Char], at: usize, step: isize) -> Option<u32> {
    let mut at = at.checked_add_signed(step)?;
    while let Some(c) = chars.get(at) {
        if !c.props().is_mark() {
            return Some(c.code());
        }
        at = at.checked_add_signed(step)?;
    }
    None
}

/// What stands for a character in text that is read from the right: programs have to connect Arabic letters
/// themselves, and turn brackets around. Also whether its form depends on what is before it.
fn form(chars: &[Char], at: usize) -> (u32, bool) {
    let code = chars[at].code();
    if let Some((first, connects)) = forms(code) {
        let before = neighbor(chars, at, -1)
            .is_some_and(|c| c == STRETCH || forms(c).is_some_and(|(_, connects)| connects));
        let after =
            connects && neighbor(chars, at, 1).is_some_and(|c| c == STRETCH || forms(c).is_some());
        let form = u32::from(before) + 2 * u32::from(after);
        return (first + form, before);
    }
    (mirrored(code), false)
}

/// The bracket or sign that looks like this one from the other side.
fn mirrored(code: u32) -> u32 {
    /// Each is the mirror of the one next to it.
    const PAIRS: [[char; 2]; 13] = [
        ['(', ')'],
        ['[', ']'],
        ['{', '}'],
        ['<', '>'],
        ['«', '»'],
        ['‹', '›'],
        ['≤', '≥'],
        ['⟨', '⟩'],
        ['⟦', '⟧'],
        ['「', '」'],
        ['『', '』'],
        ['〈', '〉'],
        ['《', '》'],
    ];
    PAIRS
        .iter()
        .find_map(|[a, b]| match code {
            _ if code == *a as u32 => Some(*b as u32),
            _ if code == *b as u32 => Some(*a as u32),
            _ => None,
        })
        .unwrap_or(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontDb, Paragraph, TextStyle};

    const CELLS: Cells = Cells {
        width: 8.0,
        height: 16.0,
        joins: true,
    };

    /// What goes into which cell, from left to right, for text on one line.
    fn cells(text: &str, cells: Cells) -> Vec<(u32, String)> {
        let mut db = FontDb::cells(cells);
        let mut paragraph = Paragraph::plain(text, TextStyle::default());
        paragraph.layout(&mut db, f32::INFINITY);
        let mut out: Vec<(u32, String)> = Vec::new();
        for run in paragraph.runs(0) {
            for glyph in run.glyphs() {
                let at = (glyph.x / cells.width) as u32;
                let c = char::from_u32(glyph.id).unwrap();
                match out.last_mut() {
                    Some((last, text)) if *last == at => text.push(c),
                    _ => out.push((at, c.into())),
                }
            }
        }
        out
    }

    fn width(text: &str, joins: bool) -> f32 {
        let mut db = FontDb::cells(Cells { joins, ..CELLS });
        Paragraph::plain(text, TextStyle::default()).natural_width(&mut db) / 8.0
    }

    #[test]
    fn widths() {
        for (text, joined, alone) in [
            ("abc", 3.0, 3.0),
            ("e\u{301}x", 2.0, 2.0),
            ("漢字", 4.0, 4.0),
            ("ｶﾅ￦", 4.0, 4.0),
            ("한국", 4.0, 4.0),
            ("\u{1112}\u{1161}\u{11AB}", 2.0, 2.0),
            ("กำ", 2.0, 2.0),
            ("क्षि", 2.0, 2.0),
            ("😀", 2.0, 2.0),
            ("❤", 1.0, 1.0),
            ("❤\u{FE0F}", 2.0, 1.0),
            ("👩\u{200D}🚀", 2.0, 2.0),
            ("👍\u{1F3FD}", 2.0, 2.0),
            ("🇩🇪", 2.0, 2.0),
            ("zero\u{200B}width", 9.0, 9.0),
            ("1\u{FE0F}\u{20E3}", 2.0, 1.0),
            ("…–—", 3.0, 3.0),
        ] {
            assert_eq!(width(text, true), joined, "{text}");
            assert_eq!(width(text, false), alone, "{text}");
        }
    }

    #[test]
    fn characters_stay_together() {
        let all = |text: &str, joins| {
            let cells = cells(text, Cells { joins, ..CELLS });
            cells
                .into_iter()
                .map(|(at, text)| format!("{at}{text}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(all("e\u{301}漢x", true), ["0e\u{301}", "1漢", "3x"]);
        assert_eq!(all("a👩\u{200D}🚀b", true), ["0a", "1👩\u{200D}🚀", "3b"]);
        assert_eq!(all("a👩\u{200D}🚀b", false), ["0a", "1👩", "3b"]);
        assert_eq!(all("❤\u{FE0F}!", false), ["0❤", "1!"]);
        assert_eq!(all("a🇩🇪b", true), ["0a", "1🇩🇪", "3b"]);
        assert_eq!(all("a🇩🇪b", false), ["0a", "1D", "2E", "3b"]);
    }

    /// What changes the character before it can also stand alone, at the start or after a sign that isn't shown.
    #[test]
    fn clusters_without_a_first_character() {
        for joins in [true, false] {
            for text in [
                "\u{FE0F}\u{301}א",
                "\u{1F3FB}\u{FE0F}א",
                "\u{200D}\u{FE0F}א",
                "a\u{202E}\u{1F3FB}\u{301}ب",
            ] {
                assert!(!cells(text, Cells { joins, ..CELLS }).is_empty(), "{text}");
            }
            assert_eq!(width("\u{1F3FB}\u{301}א", joins), 3.0);
            assert_eq!(width("\u{FE0F}\u{301}א", joins), 1.0);
        }
    }

    /// A text can't tell the terminal to do anything.
    #[test]
    fn no_commands_get_through() {
        let all: String = (0..0xA0u32).filter_map(char::from_u32).collect();
        for joins in [true, false] {
            for text in [&*all, "\u{1B}[2J", "a\u{9B}31mא\u{7}"] {
                let shown = cells(text, Cells { joins, ..CELLS });
                let bad = |c: char| c.is_control();
                assert!(
                    !shown.iter().any(|(_, text)| text.contains(bad)),
                    "{shown:?}"
                );
            }
        }
    }

    #[test]
    fn lines_are_as_high_as_cells() {
        let mut db = FontDb::cells(CELLS);
        let style = TextStyle {
            size: 28.0,
            line: 36.0,
            tracking: -1.0,
            ..TextStyle::default()
        };
        let mut paragraph = Paragraph::plain("one two\tthree", style);
        let size = paragraph.layout(&mut db, 64.0);
        assert_eq!((size.width, size.height), (56.0, 32.0));
        assert_eq!(paragraph.lines()[1].baseline(), 28.0);
        // A tab goes to the next multiple of eight.
        let mut paragraph = Paragraph::plain("ab\tc", style);
        assert_eq!(paragraph.natural_width(&mut db), 72.0);
    }

    #[cfg(feature = "bidi")]
    #[test]
    fn text_from_the_right_is_sent_from_the_left() {
        let text = |text: &str| -> String { cells(text, CELLS).into_iter().map(|c| c.1).collect() };
        assert_eq!(text("a שלום (1)"), "a (1) םולש");
        assert_eq!(text("שלום (א)"), "(א) םולש");
        // Letters connect: at the start, in the middle, at the end and alone.
        assert_eq!(text("سلام"), "\u{FEE1}\u{FE8E}\u{FEE0}\u{FEB3}");
        // The mark goes with its letter.
        assert_eq!(text("بَا"), "\u{FE8E}\u{FE91}\u{64E}");
    }

    #[test]
    fn the_table_of_forms_is_sorted() {
        assert!(FORMS.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn texts_in_cells() {
        for (text, cells) in [
            ("", 0),
            ("abc", 3),
            ("a\r\nb\t", 2),
            ("漢字", 4),
            ("ｶﾞ", 2),
            ("Ａ", 2),
            ("한국", 4),
            ("\u{1112}\u{1161}\u{11ab}", 2),
            ("é", 1),
            ("e\u{301}", 1),
            ("\u{301}", 0),
            ("สวัสดี", 4),
            ("न\u{93f}", 1),
            ("✅❌", 4),
            ("❤", 1),
            ("❤\u{fe0f}", 2),
            ("1\u{fe0f}\u{20e3}", 2),
            ("👨\u{200d}👩\u{200d}👧", 2),
            ("👍🏽", 2),
            ("🇩🇪🇫", 3),
            ("\u{200b}", 0),
        ] {
            assert_eq!(count_cells(text), cells, "{text:?}");
        }
    }
}
