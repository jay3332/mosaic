//! Strings that a person recognizes, for examples.
//!
//! The solver only says how wide a string has to be for something to go wrong. This finds one that is about that wide and that could be what a
//! program shows there: a long name for `person.name`, an address for `link`. How wide it is in a font is what [`Measure`] says. An example
//! with such strings is run like any other before it is shown.

use mosaic_solver::Rational;

/// Says how wide texts are.
pub trait Measure: std::fmt::Debug {
    /// The width of a string without line breaks, in px.
    fn width(&self, text: &str, font: &UsedFont) -> f64;
}

/// What decides how wide a text is.
#[derive(Clone, PartialEq, Debug)]
pub struct UsedFont {
    /// Its name, or `system`.
    pub family: String,
    /// In px.
    pub size: f64,
    /// 400 is regular.
    pub weight: f64,
    /// Extra space after each character, in px.
    pub tracking: f64,
    /// `italic`
    pub is_italic: bool,
    /// All digits are equally wide.
    pub is_tabular: bool,
    /// Letters and signs can be drawn as one.
    pub has_ligatures: bool,
}

impl UsedFont {
    /// Reads the name that fonts have in [`crate::replay::Example::widths`]. `None` for a text in several fonts.
    pub fn read(name: &str) -> Option<Self> {
        let mut parts: Vec<&str> = name.rsplitn(7, ' ').collect();
        let family = parts.pop()?.to_owned();
        let [ligatures, tabular, italic, tracking, weight, size] = parts[..] else {
            return None;
        };
        let number = |text: &str| Some(text.parse::<Rational>().ok()?.to_f64());
        Some(Self {
            family,
            size: number(size)?,
            weight: number(weight)?,
            tracking: number(tracking)?,
            is_italic: number(italic)? != 0.0,
            is_tabular: number(tabular)? != 0.0,
            has_ligatures: number(ligatures)? != 0.0,
        })
    }
}

/// The widths of a usual sans-serif font. Good enough to choose a string where no font is at hand.
#[derive(Clone, Copy, Default, Debug)]
pub struct UsualFont;

/// Widths of the characters from space to `~`, in thousandths of the size.
const USUAL: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

impl Measure for UsualFont {
    fn width(&self, text: &str, font: &UsedFont) -> f64 {
        let one = |c: char| {
            let index = (c as usize).wrapping_sub(' ' as usize);
            // Letters with marks are as wide as others, and signs of Chinese, Japanese and Korean fill a square.
            let usual = if (c as u32) < 0x1100 { 556 } else { 1000 };
            let width = USUAL.get(index).copied().unwrap_or(usual);
            f64::from(width) / 1000.0
        };
        let bold = 1.0 + (font.weight - 400.0).max(0.0) / 300.0 * 0.06;
        let letters: f64 = text.chars().map(one).sum();
        letters * font.size * bold + font.tracking * text.chars().count() as f64
    }
}

/// How wide a text is without wrapping, and its widest word. In px, rounded up to quarters.
pub fn widths_of(text: &str, font: &UsedFont, measure: &dyn Measure) -> (Rational, Rational) {
    let widest = |parts: &mut dyn Iterator<Item = &str>| {
        let widths = parts.map(|part| measure.width(part, font));
        let most = widths.fold(0.0, f64::max);
        Rational::new((most * 4.0).ceil() as i64, 4)
    };
    let natural = widest(&mut text.lines());
    let least = widest(&mut text.split_whitespace());
    let least = least.min(natural.clone());
    (natural, least)
}

const NAMES: &[&str] = &[
    "Li",
    "Ana",
    "Jonas",
    "Ana Lopez",
    "Wolfgang",
    "Priya Raghunathan",
    "Konstantinopoulos",
    "Maximiliane Oberhauser",
    "Papadimitropoulos",
    "Wolfeschlegelsteinhausen",
    "Maria Fernanda Gonzalez de la Cruz",
    "Wolfeschlegelsteinhausenbergerdorff",
    "Maximiliane Oberhauser-Brandstetter von Hohenlohe",
];

const MAILS: &[&str] = &[
    "a@b.co",
    "ana@example.com",
    "ana.lopez@example.com",
    "maximiliane.oberhauser@example.com",
    "maximiliane.oberhauser@customers.example.com",
    "maximiliane.oberhauser-brandstetter@customers.example.com",
];

const LINKS: &[&str] = &[
    "example.com",
    "https://example.com",
    "https://example.com/prices",
    "https://example.com/reports/2026",
    "https://example.com/reports/2026/quarterly-summary",
    "https://example.com/reports/2026/quarterly-summary-final.pdf",
];

const FILES: &[&str] = &[
    "a.txt",
    "notes.md",
    "report-2026.pdf",
    "quarterly-report-2026.pdf",
    "quarterly-report-2026-final-version.pdf",
    "quarterly-report-2026-final-version-with-comments.pdf",
];

const WORDS: &[&str] = &[
    "OK",
    "Open",
    "Settings",
    "Notifications",
    "Internationalization",
    "Geschwindigkeitsbegrenzung",
    "Rechtsschutzversicherungsgesellschaften",
];

/// Words of a longer text.
const SENTENCE: &str = "meeting moves to Thursday because the room is taken and most of us are away on \
     Wednesday so please check whether the new time works for you and tell the others";

/// How often a string is made longer.
const MOST_PARTS: usize = 400;

/// Strings for something with this name that are at least so wide, the best one first. `is_word` for one that can't wrap.
pub fn strings_for(
    path: &str,
    width: f64,
    is_word: bool,
    font: &UsedFont,
    measure: &dyn Measure,
) -> Vec<String> {
    let name = path.rsplit('.').next().unwrap_or(path);
    let name = name.split('[').next().unwrap_or(name).to_lowercase();
    let is = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let list = if is(&["mail"]) {
        MAILS
    } else if is(&["url", "link", "href", "address", "website"]) {
        LINKS
    } else if is(&["file", "path"]) {
        FILES
    } else if is(&["name", "person", "author", "user", "owner", "who", "from"]) {
        NAMES
    } else {
        WORDS
    };
    let known = list.iter().copied();
    let known = known.filter(|text| !is_word || !text.contains(' '));
    let mut known = wide_enough(known.map(String::from).collect(), width, font, measure);
    // Longer than any of them: an address, or more words of a sentence.
    let (mut text, between, parts): (String, char, Vec<&str>) = if is_word {
        let parts = [
            "reports",
            "2026",
            "quarterly",
            "summary",
            "final",
            "version",
        ];
        ("https://example.com".into(), '/', parts.into())
    } else {
        ("The".into(), ' ', SENTENCE.split_whitespace().collect())
    };
    let mut made = vec![text.clone()];
    for part in parts.iter().cycle().take(MOST_PARTS) {
        text.push(between);
        text.push_str(part);
        made.push(text.clone());
        if measure.width(&text, font) > width * 1.25 + 64.0 {
            break;
        }
    }
    let mut made = wide_enough(made, width, font, measure);
    let is_close =
        |all: &[(f64, String)]| all.first().is_some_and(|(w, _)| *w <= width * 1.5 + 64.0);
    // One word is a strange title where several can be.
    let is_closer = |a: &[(f64, String)], b: &[(f64, String)]| match (a.first(), b.first()) {
        (Some(a), Some(b)) => a.0 < b.0,
        _ => false,
    };
    let wants_more_words = !is_word && list == WORDS && is_closer(&made, &known);
    if !is_close(&known) || wants_more_words {
        std::mem::swap(&mut known, &mut made);
    }
    let all = known.into_iter().chain(made);
    all.map(|(_, text)| text).collect()
}

/// Those that are at least so wide, the least wide one first.
fn wide_enough(
    all: Vec<String>,
    width: f64,
    font: &UsedFont,
    measure: &dyn Measure,
) -> Vec<(f64, String)> {
    let all = all
        .into_iter()
        .map(|text| (measure.width(&text, font), text));
    let mut wide: Vec<_> = all.filter(|(wide, _)| *wide >= width).collect();
    wide.sort_by(|a, b| a.0.total_cmp(&b.0));
    wide
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> UsedFont {
        UsedFont::read("system 16 400 0 0 0 1").expect("a font")
    }

    #[test]
    fn names_of_fonts() {
        let font = UsedFont::read("Source Sans 3 14 600 1/2 1 0 1").expect("a font");
        assert_eq!(font.family, "Source Sans 3");
        assert_eq!((font.size, font.weight, font.tracking), (14.0, 600.0, 0.5));
        assert!(font.is_italic && !font.is_tabular && font.has_ligatures);
        assert_eq!(UsedFont::read("several fonts 1"), None);
    }

    #[test]
    fn the_shortest_string_that_is_wide_enough() {
        for (path, is_word, width) in [
            ("person.name", false, 200.0),
            ("items[2].email", true, 150.0),
            ("title", true, 300.0),
            ("title", false, 1000.0),
            ("message", true, 3000.0),
        ] {
            let all = strings_for(path, width, is_word, &font(), &UsualFont);
            let wide = UsualFont.width(&all[0], &font());
            assert!(wide >= width && wide < width * 1.5 + 64.0, "{path}: {wide}");
            assert!(!is_word || !all[0].contains(' '));
        }
        let mail = &strings_for("email", 150.0, true, &font(), &UsualFont)[0];
        assert!(mail.contains('@'));
    }

    #[test]
    fn the_widest_word_and_line() {
        let (natural, least) = widths_of("one three\ntwo", &font(), &UsualFont);
        assert!(least < natural);
        assert_eq!(widths_of("", &font(), &UsualFont), Default::default());
    }
}
