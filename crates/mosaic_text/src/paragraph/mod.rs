//! Paragraphs: styled text broken into lines.

mod block;
mod edit;
mod lines;
mod runs;
mod signs;
#[cfg(test)]
mod tests;

pub use edit::{Affinity, Cursor};
pub use lines::Line;
pub use runs::{GlyphRun, Glyphs, PlacedGlyph};

pub(crate) use block::{Block, Char, Scratch};

use crate::{
    few::Few,
    font::{FontDb, FontId},
    geometry::Size,
    shape::Glyph,
    style::{Direction, Overflow, ParagraphStyle, Span, TextStyle, Wrap},
};
use block::{Part, Shaped};
use lines::Fragment;

/// Widths are compared with some room for rounding, so that text fits in the width it said it needs, also after a
/// round trip through layout.
const TOLERANCE: f32 = 1.0 / 64.0;

/// A style with everything about its font that layout asks for.
#[derive(Clone, Debug)]
pub(crate) struct Look {
    /// Its color is always 0, because colors don't change the layout.
    pub text: TextStyle,
    pub font: FontId,
    /// The font and what follows from it have been looked up.
    ready: bool,
    /// Part of the line above and below the baseline.
    above: f32,
    below: f32,
}

impl Look {
    const fn new(text: TextStyle) -> Self {
        Self {
            text,
            font: FontId(0),
            ready: false,
            above: 0.0,
            below: 0.0,
        }
    }
}

/// Where a span ends, and what it is painted with.
#[derive(Clone, Copy, PartialEq, Debug)]
struct SpanEnd {
    end: u32,
    color: u16,
}

/// Text broken into lines, with the position of every glyph.
///
/// Making one only stores the text. The first question about its size shapes it, which is the expensive part; other
/// widths after that only break lines again. [`update`](Self::update) keeps the work for hard lines that didn't
/// change, so typing into a long text stays fast.
///
/// ```
/// use mosaic_text::{FontDb, Paragraph, ParagraphStyle, Span, TextStyle};
///
/// let mut db = FontDb::bundled();
/// let style = TextStyle::default();
/// let span = Span { text: "Hello, world", style };
/// let mut text = Paragraph::new(&[span], ParagraphStyle::default());
/// let one_line = text.layout(&mut db, f32::INFINITY);
/// assert_eq!(text.lines().len(), 1);
/// let two_lines = text.layout(&mut db, one_line.width - 1.0);
/// assert_eq!(two_lines.height, 2.0 * one_line.height);
/// ```
#[derive(Debug)]
pub struct Paragraph {
    style: ParagraphStyle,
    /// Styles in use. The first is that of the paragraph.
    looks: Few<Look>,
    spans: Few<SpanEnd>,
    blocks: Few<Block>,
    /// All looks are ready.
    ready: bool,
    /// Fonts were looked up in this generation of the database.
    generation: Option<u32>,
    natural: Option<f32>,
    least: Option<f32>,
    tab: f32,

    // The last layout.
    /// Width that lines were broken at. None before the first layout.
    broken_at: Option<f32>,
    /// Width that lines are aligned in.
    aligned_in: f32,
    /// No line had to be broken or cut.
    whole: bool,
    truncated: bool,
    size: Size,
    lines: Few<Line>,
    fragments: Few<Fragment>,
    /// Glyphs that only exist because of where lines were broken.
    extra: Vec<Glyph>,
}

impl Default for Paragraph {
    fn default() -> Self {
        let style = ParagraphStyle::default();
        Self {
            style,
            looks: Few::One(Look::new(style.text)),
            spans: Few::None,
            blocks: Few::One(Block::default()),
            ready: false,
            generation: None,
            natural: None,
            least: None,
            tab: 0.0,
            broken_at: None,
            aligned_in: 0.0,
            whole: false,
            truncated: false,
            size: Size::default(),
            lines: Few::None,
            fragments: Few::None,
            extra: Vec::new(),
        }
    }
}

impl Paragraph {
    /// Creates a paragraph from pieces of text.
    pub fn new(spans: &[Span<'_>], style: ParagraphStyle) -> Self {
        let mut out = Self::default();
        out.update(spans, style);
        out
    }

    /// Creates a paragraph in one style.
    pub fn plain(text: &str, style: TextStyle) -> Self {
        Self::new(
            &[Span { text, style }],
            ParagraphStyle {
                text: style,
                ..ParagraphStyle::default()
            },
        )
    }

    /// Replaces text and styles, and keeps what is known about hard lines that stay the same. There are no lines until
    /// the next [`layout`](Self::layout), and so no places for carets.
    pub fn update(&mut self, spans: &[Span<'_>], mut style: ParagraphStyle) {
        let usual = style.text;
        style.text = TextStyle {
            color: 0,
            ..style.text.cleaned()
        };
        // Only wrapped text needs to know where it may break, and the direction decides the order of everything.
        if self.looks.first().is_none_or(|l| l.text != style.text)
            || self.style.direction != style.direction
            || wraps(&self.style) != wraps(&style)
            // Don't let styles of the past pile up.
            || self.looks.len() > 64
        {
            self.blocks.iter_mut().for_each(|b| b.shaped = None);
            self.looks.clear();
            self.look(style.text);
        }
        self.style = style;

        if self.blocks.iter().any(|b| b.shaped.is_some()) {
            let old = std::mem::take(&mut self.blocks);
            self.split(spans, usual);
            self.reuse(old);
        } else {
            // The memory of a block without anything in it can be used again.
            self.blocks.truncate(1);
            if let Some(block) = self.blocks.first_mut() {
                (block.newline, block.parts) = (0, Few::None);
                block.chars.clear();
            }
            self.split(spans, usual);
        }
        self.forget_lines();
    }

    /// Forgets the last layout and all widths. The lines point into the text, so they can't outlive a change of it.
    fn forget_lines(&mut self) {
        self.natural = None;
        self.least = None;
        self.broken_at = None;
        self.lines.clear();
        self.undo(0, 0);
        self.size = Size::default();
        self.truncated = false;
    }

    /// Number of a style, adding it if it is new.
    fn look(&mut self, style: TextStyle) -> u16 {
        let text = TextStyle { color: 0, ..style };
        let known = self.looks.iter().position(|l| l.text == text);
        let at = known.unwrap_or(self.looks.len());
        // More styles than a paragraph can have; what is left looks like the paragraph.
        let Ok(number) = u16::try_from(at) else {
            return 0;
        };
        if known.is_none() {
            self.ready = false;
            self.looks.push(Look::new(text));
        }
        number
    }

    /// Splits the text at line breaks. There may be one block already if it is empty. `usual` is the style of the
    /// first look.
    fn split(&mut self, spans: &[Span<'_>], usual: TextStyle) {
        self.spans.clear();
        if self.blocks.is_empty() {
            self.blocks.push(Block::default());
        }
        let mut at = 0u32;
        // The last line break was a carriage return. A line feed right after it belongs to it, also in another span.
        let mut returned = false;
        for span in spans {
            let color = span.style.color;
            let style = if span.style == (TextStyle { color, ..usual }) {
                0
            } else {
                self.look(span.style.cleaned())
            };
            let text = span.text;
            let last = self.blocks.len() - 1;
            let mut block = &mut self.blocks[last];
            if block.chars.capacity() == 0 {
                block.chars = Vec::with_capacity(text.len());
            } else {
                block.chars.reserve(text.len());
            }
            // Without a short way out, because the compiler looks at many bytes at once then.
            let simple = |ok, b: u8| ok & b.is_ascii() & !matches!(b, 0x0A..=0x0D);
            let rest = if text.bytes().fold(true, simple) {
                let chars = text.bytes().map(|b| Char::new(char::from(b)));
                block.chars.extend(chars);
                at += text.len() as u32;
                ""
            } else {
                text
            };
            for c in rest.chars() {
                at += 1;
                if !Char::new(c).is_newline() {
                    // Positions are 32 bits. Text of four billion characters doesn't fit in memory either.
                    block.chars.push(Char::new(c));
                    continue;
                }
                if c == '\n' && returned && block.chars.is_empty() {
                    returned = false;
                    block.start = at;
                    let last = self.blocks.len() - 1;
                    let before = &mut self.blocks[last - 1];
                    before.newline = 2;
                    // The taller one decides how tall the line is.
                    let line = |style: u16| self.looks[usize::from(style)].text.line;
                    if line(style) > line(before.newline_style) {
                        before.newline_style = style;
                    }
                    block = &mut self.blocks[last];
                    continue;
                }
                returned = c == '\r';
                (block.newline, block.newline_style) = (1, style);
                push_part(block, style, span.style.kept);
                self.blocks.push(Block {
                    start: at,
                    ..Block::default()
                });
                let last = self.blocks.len() - 1;
                block = &mut self.blocks[last];
            }
            push_part(block, style, span.style.kept);
            self.spans.push(SpanEnd { end: at, color });
        }
        // A line break at the end of the text only starts a line when a caret has to go there.
        let last = self.blocks.len() - 1;
        if last > 0 && self.blocks[last].chars.is_empty() && !self.style.editable {
            self.blocks.truncate(last);
        }
    }

    /// Takes over the glyphs of blocks at the start and at the end that are the same as before.
    fn reuse(&mut self, mut old: Few<Block>) {
        fn take(new: &mut Block, old: &mut Block) -> bool {
            let same = new.same(old);
            if same {
                new.chars = std::mem::take(&mut old.chars);
                new.shaped = old.shaped.take();
            }
            same
        }
        let mut before = 0;
        while before < self.blocks.len().min(old.len())
            && take(&mut self.blocks[before], &mut old[before])
        {
            before += 1;
        }
        for (new, old) in self.blocks[before..]
            .iter_mut()
            .rev()
            .zip(old[before..].iter_mut().rev())
        {
            if !take(new, old) {
                break;
            }
        }
    }

    /// Looks fonts up, and forgets glyphs if other fonts may be used for them now.
    #[inline]
    fn prepare(&mut self, db: &mut FontDb) {
        if !self.ready || self.generation != Some(db.generation()) {
            self.look_up(db);
        }
    }

    /// Finds the fonts of the looks that aren't ready.
    #[inline(never)]
    fn look_up(&mut self, db: &mut FontDb) {
        self.ready = true;
        if self.generation != Some(db.generation()) {
            self.generation = Some(db.generation());
            self.looks.iter_mut().for_each(|l| l.ready = false);
            self.blocks.iter_mut().for_each(|b| b.shaped = None);
            self.forget_lines();
        }
        for (n, look) in self.looks.iter_mut().enumerate() {
            if look.ready {
                continue;
            }
            look.ready = true;
            look.font = db.find(&look.text);
            let font = db.font(look.font);
            let size = look.text.size;
            let metrics = font.metrics(size);
            // Half of what the font leaves of the line goes above it, and half below.
            let free = look.text.line - metrics.ascent - metrics.descent;
            look.above = metrics.ascent + free / 2.0;
            look.below = look.text.line - look.above;
            if let Some(cells) = db.as_cells() {
                look.above = cells.height * 0.75;
                look.below = cells.height * 0.25;
                self.tab = cells.width * 8.0;
                continue;
            }
            if n == 0 {
                // Found out when it is needed.
                self.tab = 0.0;
            }
        }
    }

    /// Blocks that can be visible.
    fn visible(&self) -> usize {
        match self.style.max_lines {
            0 => self.blocks.len(),
            n => self.blocks.len().min(n as usize),
        }
    }

    fn shape(&mut self, db: &mut FontDb, block: usize) {
        if self.blocks[block].shaped.is_none() {
            let tabs =
                self.blocks[block].shape(db, &self.looks, self.style.direction, wraps(&self.style));
            if tabs {
                self.need_tab(db);
            }
        }
    }

    /// Finds out how far tab stops are apart, if that isn't known.
    fn need_tab(&mut self, db: &FontDb) {
        if self.tab == 0.0 {
            let look = &self.looks[0];
            let (font, size) = (db.font(look.font), look.text.size);
            let space = font.glyph(' ');
            self.tab = 8.0 * space.map_or(size * 0.25, |g| font.advance(g, size));
        }
    }

    /// Width of the widest line if no line has to be broken, with the spaces at its end.
    pub fn natural_width(&mut self, db: &mut FontDb) -> f32 {
        self.prepare(db);
        if let Some(natural) = self.natural {
            return natural;
        }
        let visible = self.visible();
        let mut natural = 0f32;
        for n in 0..visible {
            self.shape(db, n);
            let mut width = self.unbroken_width(n);
            if n + 1 == visible
                && visible < self.blocks.len()
                && self.style.overflow == Overflow::Ellipsis
            {
                let block = &self.blocks[n];
                let style = block.parts.last().map_or(0, |p| p.style);
                width += self.mark_width(db, style, true);
            }
            natural = natural.max(width);
        }
        self.natural = Some(natural);
        natural
    }

    /// The width below which text no longer fits: that of its longest unbreakable word, or 0 if it can be cut.
    pub fn least_width(&mut self, db: &mut FontDb) -> f32 {
        self.prepare(db);
        if self.style.overflow != Overflow::Wrap {
            return 0.0;
        }
        if self.style.wrap == Wrap::Off {
            return self.natural_width(db);
        }
        if let Some(least) = self.least {
            return least;
        }
        let mut least = 0f32;
        for n in 0..self.visible() {
            self.shape(db, n);
            least = self.widest_segment(db, n, least);
        }
        // A word divided with a hyphen can be wider than the whole text, which then doesn't have to be broken.
        let natural = self.natural.unwrap_or_else(|| self.natural_width(db));
        let least = least.min(natural);
        self.least = Some(least);
        least
    }

    /// Lays the text out in a width, which may be infinite, and returns its size. Asking for the same width again
    /// costs nothing, and neither does asking for more when everything fits.
    pub fn layout(&mut self, db: &mut FontDb, width: f32) -> Size {
        let width = if width.is_nan() {
            f32::INFINITY
        } else {
            width.max(0.0)
        };
        self.prepare(db);
        let fits = self
            .broken_at
            .is_some_and(|at| at == width || self.whole && self.size.width <= width + TOLERANCE);
        if !fits {
            self.break_lines(db, width);
            self.broken_at = Some(width);
            self.align(width);
        } else if self.aligned_in != width {
            self.align(width);
        }
        self.size
    }

    /// Size of the last layout: the width of its widest line, and the height of all lines.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The lines of the last layout. Empty before the first one, and after the text or the fonts have changed.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// Something was cut off, by an ellipsis or by `max_lines`.
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// From the top to the first baseline.
    pub fn first_baseline(&self) -> f32 {
        self.lines.first().map_or(0.0, |l| l.baseline)
    }

    /// From the top to the last baseline.
    pub fn last_baseline(&self) -> f32 {
        self.lines.last().map_or(0.0, |l| l.baseline)
    }

    /// Number of characters (Unicode scalar values) in the text.
    pub fn len(&self) -> usize {
        self.blocks
            .last()
            .map_or(0, |b| (b.start + b.full_len()) as usize)
    }

    /// True without any text.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How the paragraph is laid out.
    pub fn style(&self) -> &ParagraphStyle {
        &self.style
    }

    /// The direction of the hard line at a position. An empty one has that of the layout.
    pub fn direction_at(&self, index: usize) -> Direction {
        let block = &self.blocks[self.block_at(index)];
        match &block.shaped {
            _ if block.chars.is_empty() && self.style.direction == Direction::Auto => {
                if self.style.rtl {
                    Direction::RightToLeft
                } else {
                    Direction::LeftToRight
                }
            }
            Some(s) if s.base == 1 => Direction::RightToLeft,
            _ => Direction::LeftToRight,
        }
    }

    /// Number of the hard line that has a position. Positions past the end are in the last one.
    fn block_at(&self, index: usize) -> usize {
        self.blocks
            .partition_point(|b| b.start as usize <= index)
            .saturating_sub(1)
    }

    fn shaped(&self, block: usize) -> &Shaped {
        static EMPTY: Shaped = Shaped {
            base: 0,
            mixed: false,
            whole: None,
            runs: Few::None,
            glyphs: Vec::new(),
            segments: Vec::new(),
            signs: Vec::new(),
        };
        self.blocks[block].shaped.as_ref().unwrap_or(&EMPTY)
    }
}

/// Gives a style to the characters that have none yet. A line can break between two parts that are `kept` together each
/// by itself.
fn push_part(block: &mut Block, style: u16, kept: bool) {
    let end = block.len();
    match block.parts.last_mut() {
        Some(last) if last.end == end => {}
        Some(last) if last.style == style && !kept => last.end = end,
        None if end == 0 => {}
        _ => block.parts.push(Part { end, style }),
    }
}

/// Lines are broken to fit.
fn wraps(style: &ParagraphStyle) -> bool {
    if style.wrap == Wrap::Off {
        return false;
    }
    match style.overflow {
        Overflow::Wrap => true,
        Overflow::Ellipsis => style.max_lines != 1,
        Overflow::Clip => false,
    }
}

/// Characters with their clusters marked, as shaping gets them.
#[cfg(all(test, feature = "bidi"))]
pub(crate) fn chars_for_tests(text: &str) -> Vec<Char> {
    let mut block = Block {
        chars: text.chars().map(Char::new).collect(),
        ..Block::default()
    };
    block.analyze(&mut Scratch::default(), true);
    block.chars
}
