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
    /// Digits that are all equally wide, for numbers in columns and numbers that change.
    pub tabular: bool,
    /// Letters and signs that the font draws as one, or differently next to each other. What a script can't do without,
    /// such as the joined letters of Arabic, stays.
    pub ligatures: bool,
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
            tabular: false,
            ligatures: true,
            color: 0,
        }
    }
}

impl TextStyle {
    /// Replaces sizes that make no sense, so that layout never sees NaN, infinity or a negative size.
    pub(crate) fn cleaned(mut self) -> Self {
        let clean = |v: f32, low: f32, high: f32| {
            if v.is_finite() {
                v.clamp(low, high)
            } else {
                0.0
            }
        };
        self.size = clean(self.size, 0.0, 10_000.0);
        self.line = clean(self.line, 0.0, 100_000.0);
        self.tracking = clean(self.tracking, -10_000.0, 10_000.0);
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
    /// Where reading starts: left, or right for text that is read from the right.
    #[default]
    Start,
    /// The middle.
    Center,
    /// Where reading ends.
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
    /// End with "…". At most one line unless `max_lines` says otherwise.
    Ellipsis,
    /// Continue past the edge, where a view may cut it off. Only line breaks in the text make new lines.
    Clip,
}

/// Which side reading starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Direction {
    /// Decided by the first letter of each paragraph. From the left if it has none.
    #[default]
    Auto,
    /// Decided by the first letter of each paragraph. From the right if it has none.
    AutoElseRight,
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
    /// Most lines to show. 0 is no limit, except that it means one line for [`Overflow::Ellipsis`].
    pub max_lines: u32,
    /// Which side reading starts from.
    pub direction: Direction,
    /// Keep an empty line after a line break at the end of the text, where a caret can go. For text fields.
    pub editable: bool,
}
