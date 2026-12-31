//! From characters to glyphs.

mod cells;
#[cfg(feature = "shaping")]
mod complex;
#[cfg(feature = "shaping")]
mod letters;
#[cfg(feature = "shaping")]
mod marks;
#[cfg(feature = "shaping")]
mod pairs;
#[cfg(any(not(feature = "shaping"), test))]
mod simple;
#[cfg(feature = "shaping")]
mod words;

pub(crate) use cells::shape as shape_cells;
pub use cells::{Cells, count_cells};
#[cfg(feature = "shaping")]
pub(crate) use complex::Shaper;
#[cfg(not(feature = "shaping"))]
pub(crate) use simple::Shaper;

use crate::{
    font::{Font, FontId},
    paragraph::Char,
    style::TextStyle,
    unicode::Script,
};
use std::ops::Range;

/// A glyph of a shaped run. Runs keep their glyphs in the order they are seen, from left to right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    /// Glyph id and flags.
    bits: u32,
    /// First character it belongs to, counted from the start of the block. Several glyphs may share one, and one glyph
    /// may stand for several characters.
    pub cluster: u32,
    pub advance: f32,
    pub dx: f32,
    /// Going down.
    pub dy: f32,
}

impl Glyph {
    const UNSAFE: u32 = 1 << 31;
    const HIDDEN: u32 = 1 << 30;

    pub fn new(id: u32, cluster: u32, advance: f32) -> Self {
        Self {
            bits: id & 0xFF_FFFF,
            cluster,
            advance,
            dx: 0.0,
            dy: 0.0,
        }
    }
    /// Takes part in measuring but isn't drawn.
    pub fn hidden(cluster: u32) -> Self {
        Self {
            bits: Self::HIDDEN,
            cluster,
            advance: 0.0,
            dx: 0.0,
            dy: 0.0,
        }
    }
    #[cfg(feature = "shaping")]
    pub fn hide(&mut self) {
        self.bits = self.bits & Self::UNSAFE | Self::HIDDEN;
    }
    pub fn set_unsafe(&mut self) {
        self.bits |= Self::UNSAFE;
    }
    pub const fn id(&self) -> u32 {
        self.bits & 0xFF_FFFF
    }
    /// A line can't start with this cluster without shaping again, because its shape depends on what is before it.
    pub const fn is_unsafe(&self) -> bool {
        self.bits & Self::UNSAFE != 0
    }
    pub const fn is_hidden(&self) -> bool {
        self.bits & Self::HIDDEN != 0
    }
}

/// Text to shape: one font, one direction, one script.
pub(crate) struct Request<'a> {
    /// The whole block. What is around the range decides how letters at its edges connect.
    pub chars: &'a [Char],
    pub range: Range<usize>,
    pub font: &'a Font,
    pub id: FontId,
    pub style: &'a TextStyle,
    pub script: Script,
    pub rtl: bool,
    #[cfg_attr(not(feature = "shaping"), allow(dead_code))]
    pub locale: &'a str,
}

impl Request<'_> {
    /// Extra space after each cluster. Connected scripts don't get any: it would tear words apart.
    #[inline]
    fn tracking(&self) -> f32 {
        if self.style.tracking != 0.0 && !self.script.is_cursive() {
            self.style.tracking
        } else {
            0.0
        }
    }
}

/// Adds the extra space after each cluster to glyphs in visual order. Clusters without width don't get any, and none
/// gets narrower than nothing.
pub(crate) fn track(glyphs: &mut [Glyph], tracking: f32, rtl: bool) {
    if tracking == 0.0 {
        return;
    }
    let mut start = 0;
    while start < glyphs.len() {
        let cluster = glyphs[start].cluster;
        let len = glyphs[start..]
            .iter()
            .take_while(|g| g.cluster == cluster)
            .count();
        let group = &mut glyphs[start..start + len];
        start += len;
        let width: f32 = group.iter().map(|g| g.advance).sum();
        if width <= 0.0 {
            continue;
        }
        let tracking = tracking.max(-width);
        // The space goes where reading goes: to the left of right-to-left characters.
        if rtl {
            // What this one gets wider moves the others of the cluster along.
            group[0].dx += tracking;
            group[0].advance += tracking;
        } else {
            group[len - 1].advance += tracking;
        }
    }
}

/// Adds the extra space between words to glyphs in visual order, as `word-spacing` does in CSS: not at tabs and other signs without ink.
pub(crate) fn part_words(glyphs: &mut [Glyph], chars: &[Char], words: f32, rtl: bool) {
    if words == 0.0 {
        return;
    }
    for glyph in glyphs {
        let is_space = matches!(chars[glyph.cluster as usize].code(), 0x20 | 0xA0);
        if is_space && glyph.advance > 0.0 {
            glyph.advance += words;
            glyph.dx += if rtl { words } else { 0.0 };
        }
    }
}

#[cfg(all(test, feature = "shaping"))]
mod tests {
    //! The two shapers have to agree wherever the simple one is meant to be used.

    use super::*;
    use crate::{
        font::{Family, FontDb},
        testing::Random,
        unicode::{Graphemes, Props},
    };

    fn both(db: &mut FontDb, text: &str, style: &TextStyle) -> (Vec<Glyph>, Vec<Glyph>) {
        let chars = crate::paragraph::chars_for_tests(text);
        let id = db.find(style);
        let script = Script::from_tag(*b"Latn").unwrap();
        let (shaper, font, locale) = db.shaping(id);
        let request = Request {
            chars: &chars,
            range: 0..chars.len(),
            font,
            id,
            style,
            script,
            rtl: false,
            locale,
        };
        let (mut a, mut b) = (Vec::new(), Vec::new());
        shaper.shape(&request, &mut a);
        simple::Shaper::default().shape(&request, &mut b);
        (a, b)
    }

    fn assert_same(text: &str, style: &TextStyle, (a, b): &(Vec<Glyph>, Vec<Glyph>)) {
        assert_eq!(a.len(), b.len(), "{text:?}");
        for (n, (a, b)) in a.iter().zip(b).enumerate() {
            let near = |x: f32, y: f32| (x - y).abs() < 0.02;
            assert_eq!(a.cluster, b.cluster, "{text:?} glyph {n}");
            assert!(
                (b.is_hidden() || a.id() == b.id())
                    && near(a.advance, b.advance)
                    && near(a.dx, b.dx)
                    && near(a.dy, b.dy),
                "{text:?} {style:?} glyph {n}: {a:?} {b:?}"
            );
        }
    }

    #[test]
    fn marks_stay_on_letters_that_are_spaced_out() {
        for rtl in [false, true] {
            // The marks of a letter come before it in text from right to left.
            let mut glyphs = vec![Glyph::new(1, 0, 0.0), Glyph::new(2, 0, 10.0)];
            glyphs[0].dx = 4.0;
            if !rtl {
                glyphs.reverse();
                glyphs[1].dx = -6.0;
            }
            glyphs.push(Glyph::new(3, 1, 8.0));
            let places = |glyphs: &[Glyph]| {
                let mut pen = 0.0;
                let mut at = Vec::new();
                for g in glyphs {
                    at.push(pen + g.dx);
                    pen += g.advance;
                }
                (at, pen)
            };
            let (before, width) = places(&glyphs);
            track(&mut glyphs, 1.5, rtl);
            let (after, wider) = places(&glyphs);
            assert_eq!(after[1] - after[0], before[1] - before[0], "{rtl}");
            assert_eq!(after[2] - after[1], before[2] - before[1] + 1.5, "{rtl}");
            assert_eq!(wider, width + 3.0);
        }
    }

    #[test]
    fn simple_shaping_is_right_for_simple_scripts() {
        let mut db = FontDb::bundled();
        let mut styles = Vec::new();
        for family in [Family::SYSTEM, Family::MONO] {
            for (weight, size, italic) in
                [(400, 16.0, false), (650, 28.0, true), (120, 11.5, false)]
            {
                styles.push(TextStyle {
                    family,
                    weight,
                    size,
                    italic,
                    ..TextStyle::default()
                });
            }
        }
        styles.push(TextStyle {
            tabular: true,
            ..styles[0]
        });
        styles.push(TextStyle {
            tracking: 1.5,
            ..styles[0]
        });
        for style in &styles {
            for text in [
                "AVAST! To Yolanda, WAVE LT 7.4 \"Tä\" fi ffl",
                "Größe Žluťoučký kůň Işık",
                "Ο γρήγορος Ταύρος",
                "Съешь ещё этих мягких французских булок. Гутта",
                // Accents that no single character has.
                "x\u{301}q\u{327} Vж\u{301}",
                "0123456789 1111 1,234.50",
                "soft\u{AD}hyphen zero\u{200B}width",
            ] {
                assert_same(text, style, &both(&mut db, text, style));
            }
        }
        // JetBrains Mono replaces accents on capitals and on other accents, which is more than the simple shaper knows.
        let stacked = "w\u{304}\u{30C}x AT\u{301}V";
        assert_same(stacked, &styles[0], &both(&mut db, stacked, &styles[0]));
    }

    #[test]
    fn simple_shaping_of_random_letters() {
        let mut db = FontDb::bundled();
        let mut random = Random::new(3);
        // Without characters that Inter changes in context, such as x between digits and the parts of arrows.
        let letters: Vec<char> = ('A'..='Z')
            .chain('a'..='z')
            .chain('À'..='ž')
            .chain('Α'..='Ρ')
            .chain('α'..='ω')
            .chain('А'..='я')
            .chain(" .,;'\"".chars())
            .filter(|c| !"xX×÷".contains(*c))
            .collect();
        for _ in 0..400 {
            let text: String = (0..random.below(20))
                .map(|_| random.pick(&letters))
                .collect();
            let style = TextStyle {
                weight: 100 + random.below(800) as u16,
                size: 10.0 + random.below(30) as f32,
                ..TextStyle::default()
            };
            assert_same(&text, &style, &both(&mut db, &text, &style));
        }
    }

    #[test]
    fn clusters_never_go_backwards() {
        let mut db = FontDb::bundled();
        let mut random = Random::new(11);
        for _ in 0..500 {
            let text: String = (0..random.below(12))
                .filter_map(|_| {
                    let blocks = [
                        (0x20, 0x230),
                        (0x300, 0x70),
                        (0x600, 0x100),
                        (0x900, 0x80),
                        (0x2000, 0x70),
                    ];
                    let (start, len) = random.pick(&blocks);
                    char::from_u32(start + random.below(len) as u32)
                })
                .collect();
            let mut graphemes = Graphemes::new();
            let starts: Vec<bool> = text
                .chars()
                .map(|c| graphemes.starts_cluster(Props::of(c)))
                .collect();
            let (a, b) = both(&mut db, &text, &TextStyle::default());
            for glyphs in [a, b] {
                assert!(
                    glyphs.windows(2).all(|w| w[0].cluster <= w[1].cluster),
                    "{text:?}"
                );
                assert!(
                    glyphs.iter().all(|g| starts[g.cluster as usize]),
                    "{text:?}"
                );
            }
        }
    }
}
