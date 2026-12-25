//! Sets of characters.

use std::ops::RangeInclusive;

use read_fonts::collections::IntSet;
use read_fonts::{FontRef, TableProvider as _};

/// Characters that a program can show, or that a font has.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Letters(pub(crate) IntSet<u32>);

impl Letters {
    /// None yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Those that a font has. `None` if it is damaged. `font` is one of [`FontFile::plain`](crate::FontFile::plain).
    pub fn of_font(font: &[u8]) -> Option<Self> {
        let font = FontRef::from_index(font, 0).ok()?;
        let glyphs = font.maxp().ok()?.num_glyphs();
        let mut all = IntSet::empty();
        for (c, glyph) in read_fonts::Charmap::new(&font).mappings() {
            if (1..u32::from(glyphs)).contains(&glyph.to_u32()) && char::from_u32(c).is_some() {
                all.insert(c);
            }
        }
        Some(Self(all))
    }

    /// Adds one.
    pub fn add(&mut self, c: char) {
        self.0.insert(c.into());
    }

    /// Adds all of a range.
    pub fn add_all(&mut self, range: RangeInclusive<char>) {
        self.0
            .insert_range(u32::from(*range.start())..=u32::from(*range.end()));
    }

    /// Adds those of another set.
    pub fn add_set(&mut self, other: &Self) {
        self.0.union(&other.0);
    }

    /// Takes out those that another set doesn't have.
    pub fn keep_only(&mut self, other: &Self) {
        self.0.intersect(&other.0);
    }

    /// Whether it has one.
    pub fn has(&self, c: char) -> bool {
        self.0.contains(c.into())
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.0.len() as usize
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// All of them, in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = char> {
        self.0.iter().filter_map(char::from_u32)
    }

    /// All of them as ranges, as `unicode-range` in CSS has them.
    pub fn ranges(&self) -> impl Iterator<Item = RangeInclusive<u32>> {
        self.0.iter_ranges()
    }
}

/// The letters of a text.
impl Extend<char> for Letters {
    fn extend<T: IntoIterator<Item = char>>(&mut self, letters: T) {
        self.0.extend(letters.into_iter().map(u32::from));
    }
}

impl FromIterator<char> for Letters {
    fn from_iter<T: IntoIterator<Item = char>>(letters: T) -> Self {
        Self(letters.into_iter().map(u32::from).collect())
    }
}
