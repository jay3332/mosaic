//! What text can look like.

use crate::font::Family;

/// How a piece of text looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TextStyle {
    /// Family, from [`FontDb::family`](crate::FontDb::family).
    pub family: Family,
    /// Size in px.
    pub size: f32,
    /// Height of a line in px. Text sits in its middle, as in CSS.
    pub line: f32,
    /// 100 is thin, 400 normal, 700 bold.
    pub weight: u16,
    /// Slanted.
    pub italic: bool,
    /// Extra space after each character in px. Negative brings them closer.
    pub tracking: f32,
    /// Extra space at each space between words in px, on top of that. Never less than none.
    pub words: f32,
    /// Digits that are all equally wide, for numbers in columns and numbers that change.
    pub tabular: bool,
    /// Letters and signs that the font draws as one, or differently next to each other. What a script can't do without,
    /// such as the joined letters of Arabic, stays.
    pub ligatures: bool,
    /// Lines aren't broken inside of it, only before and after.
    pub kept: bool,
    /// How far it stands above its line in px, or below it if negative. The line stays as high as it is.
    pub raise: f32,
    /// Number of the color to paint it with. Layout only hands it back.
    pub color: u16,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: Family::SYSTEM,
            size: 16.0,
            line: 24.0,
            weight: 400,
            italic: false,
            tracking: 0.0,
            words: 0.0,
            tabular: false,
            ligatures: true,
            kept: false,
            raise: 0.0,
            color: 0,
        }
    }
}

impl TextStyle {
    /// Replaces sizes that make no sense, so that layout never sees NaN, infinity or a negative size.
    pub(crate) fn cleaned(mut self) -> Self {
        let clean = |v: f32, low: f32, high: f32| {
            if v.is_nan() { 0.0 } else { v.clamp(low, high) }
        };
        self.size = clean(self.size, 0.0, 10_000.0);
        self.line = clean(self.line, 0.0, 100_000.0);
        self.tracking = clean(self.tracking, -10_000.0, 10_000.0);
        self.words = clean(self.words, 0.0, 10_000.0);
        self.raise = clean(self.raise, -10_000.0, 10_000.0);
        self
    }
}

/// A piece of text in one style.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span<'a> {
    /// The text.
    pub text: &'a str,
    /// How it looks.
    pub style: TextStyle,
}

/// Which side lines keep to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    /// Where the layout starts, whatever the direction of the text is: see [`ParagraphStyle::rtl`].
    #[default]
    Start,
    /// The middle.
    Center,
    /// Where the layout ends.
    End,
    /// Both sides, except for the last line of each paragraph.
    Justify,
}

/// What happens to text that doesn't fit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Overflow {
    /// Continue on the next line.
    #[default]
    Wrap,
    /// End with "…" if lines are left out. With one line, that line isn't broken.
    Ellipsis,
    /// Continue past the edge, where a view may cut it off. Only line breaks in the text make new lines.
    Clip,
}

/// Where lines are broken.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Wrap {
    /// Each line takes as much as fits.
    #[default]
    Auto,
    /// As many lines as with `Auto`, but as equally long as they can be. For titles: text of more than
    /// [`MOST_BALANCED`] lines is broken as usual.
    Balance,
    /// Only where the text itself has a line break.
    Off,
}

/// The most lines that [`Wrap::Balance`] makes equally long.
pub const MOST_BALANCED: usize = 6;

/// Which side reading starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Direction {
    /// Decided by the first letter of each hard line. From the left if it has none, as numbers and signs are written
    /// in all languages.
    #[default]
    Auto,
    /// From the left.
    LeftToRight,
    /// From the right.
    RightToLeft,
}

/// How a paragraph is laid out.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ParagraphStyle {
    /// The style of the paragraph itself. Every line is at least as high as its `line`, and it is that of an empty
    /// text.
    pub text: TextStyle,
    /// Which side lines keep to.
    pub align: Align,
    /// What happens to text that doesn't fit.
    pub overflow: Overflow,
    /// Most lines to show. 0 is no limit.
    pub max_lines: u32,
    /// Where lines are broken.
    pub wrap: Wrap,
    /// Which side reading starts from.
    pub direction: Direction,
    /// The layout around it runs from right to left. That decides about the sides that lines keep to, and not about the
    /// order of letters.
    pub rtl: bool,
    /// Keep an empty line after a line break at the end of the text, where a caret can go. For text fields.
    pub editable: bool,
}
