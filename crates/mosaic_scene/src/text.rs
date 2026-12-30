//! Text: paragraphs of nodes, and painting them.

use std::cell::{Cell, RefCell, RefMut};

use mosaic_abi::{NodeKind, Overflow, PropId, TextAlign, TextDirection, TextWrap};
use mosaic_layout::{Lines, Widths};
use mosaic_paint::{Affine, Color, FillRule, IRect, Painter, PlacedGlyph};
use mosaic_text::{Align, Direction, FontDb, GlyphRun, Paragraph, ParagraphStyle, Span, TextStyle};

use crate::cells::{self, CellStyles};
use crate::glyphs::{Drawn, Glyphs, Letter};
use crate::look::{Inherited, case, finite, whole, yes};
use crate::node::{Content, Flags, dirty};
use crate::place::{Place, overlap, round, thickness, to_px};
use crate::sheet::Group;
use crate::{Scene, Str, Value, access, edit};

/// What a `Text` node has.
pub(crate) struct TextNode {
    pub text: Str,
    /// 0 is any number.
    pub max_lines: u32,
    pub overflow: Overflow,
    pub wrap: TextWrap,
    /// Nothing if its letters decide.
    pub direction: Option<TextDirection>,
    pub underline: bool,
    pub strikethrough: bool,
    /// The part that is selected, in characters. Empty most of the time.
    pub selected: (u32, u32),
    pub block: Block,
}

/// What a `Span` has. The `Text` around it lays it out and paints it.
#[derive(Default, PartialEq)]
pub(crate) struct SpanNode {
    pub text: Str,
    /// Stays on one line.
    pub kept: bool,
    /// How far it stands above the others, in px.
    pub raise: f32,
    pub underline: bool,
    pub strikethrough: bool,
}

impl Default for TextNode {
    fn default() -> Self {
        Self {
            text: Str::default(),
            max_lines: 0,
            overflow: Overflow::Wrap,
            wrap: TextWrap::Auto,
            direction: None,
            underline: false,
            strikethrough: false,
            selected: (0, 0),
            block: Block::default(),
        }
    }
}

/// A paragraph as layout and painting use it. Color number `n` of its spans is that of the span itself.
pub(crate) struct Block {
    pub paragraph: RefCell<Paragraph>,
    /// The width it was last laid out in, NaN before that.
    width: Cell<f32>,
    /// How far letters are painted beyond their lines at most. The rest is cut off.
    pub margin: f32,
}

impl Default for Block {
    fn default() -> Self {
        Self {
            paragraph: RefCell::default(),
            width: Cell::new(f32::NAN),
            margin: 0.0,
        }
    }
}

impl Block {
    pub fn update(&mut self, spans: &[Span<'_>], style: ParagraphStyle) {
        self.paragraph.get_mut().update(spans, style);
        self.width.set(f32::NAN);
        let margin = |style: &TextStyle| {
            // A terminal writes letters of any size.
            let size = if style.size.is_nan() {
                0.0
            } else {
                style.size.clamp(0.0, 10_000.0)
            };
            // Without end, it counts as nothing.
            let line = if style.line.is_finite() {
                style.line
            } else {
                0.0
            };
            size * 0.5 + (size * 1.3 - line).max(0.0) * 0.5
        };
        self.margin = spans
            .iter()
            .fold(margin(&style.text), |m, span| m.max(margin(&span.style)))
            + 1.0;
    }

    pub fn widths(&self, db: &mut FontDb) -> Widths {
        let mut paragraph = self.paragraph.borrow_mut();
        Widths {
            natural: paragraph.natural_width(db),
            least: paragraph.least_width(db),
        }
    }

    /// Lays it out in a width, and returns the height of its lines.
    pub fn lines(&self, db: &mut FontDb, width: f32) -> Lines {
        let mut paragraph = self.paragraph.borrow_mut();
        let size = paragraph.layout(db, width);
        self.width.set(width);
        Lines {
            height: size.height,
            baseline: Some(paragraph.first_baseline()),
        }
    }

    /// The height of one line of text that has one style.
    pub fn line_height(&self, db: &FontDb) -> f32 {
        db.as_cells().map_or_else(
            || self.paragraph.borrow().style().text.line,
            |cells| cells.height,
        )
    }

    /// Makes sure that lines are those for `width`. Costs nothing after [`lines`](Self::lines) with nearly the same.
    pub fn settle(&self, db: &mut FontDb, width: f32) {
        // Layout adds and subtracts padding, so widths differ a little.
        let same = (self.width.get() - width).abs() <= mosaic_layout::SLACK;
        if !same || self.paragraph.borrow().lines().is_empty() {
            self.lines(db, width);
        }
    }

    /// The rectangle that contains everything it paints: left, top, right and bottom, relative to where its lines
    /// start.
    pub fn extent(&self) -> [f32; 4] {
        let paragraph = self.paragraph.borrow();
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for line in paragraph.lines() {
            left = left.min(line.x());
            right = right.max(line.x() + line.width());
        }
        let m = self.margin;
        [left - m, -m, right + m, paragraph.size().height + m]
    }
}

impl Scene {
    /// The fonts. Call [`fonts_changed`](Self::fonts_changed) after adding some, or putting others in their place.
    pub fn fonts(&mut self) -> RefMut<'_, FontDb> {
        self.fonts.borrow_mut()
    }

    /// Finds out again which fonts everything has, and lays out all text again.
    pub fn fonts_changed(&mut self) {
        // In other fonts than before, their numbers mean something else.
        self.glyphs = Glyphs::default();
        self.sheets.fonts_changed();
        let mut what = dirty::INHERITED;
        let grid = cells::grid(&self.fonts.borrow());
        if std::mem::replace(&mut self.grid, grid) != grid {
            // Every length is rounded in another way.
            what |= dirty::LAYOUT;
            self.cells = CellStyles::default();
            self.window_changed = true;
            self.layers_stale = true;
            access::moved(self);
            self.damage.all();
            self.recount();
        }
        for ix in self.nodes.alive().collect::<Vec<_>>() {
            self.dirty(ix, what);
            match &mut self.nodes[ix].content {
                Content::Text(text) => text.block = Block::default(),
                Content::Input(input) => input.block = Block::default(),
                _ => {}
            }
        }
        self.texts_changed();
    }

    /// Lays out all text again.
    pub(crate) fn texts_changed(&mut self) {
        let nodes: Vec<u32> = self.nodes.alive().collect();
        for ix in nodes {
            match self.nodes[ix].kind {
                NodeKind::Text | NodeKind::TextInput => self.stale_text(ix),
                // Nobody draws one again that goes away.
                NodeKind::Canvas if !self.nodes[ix].has(Flags::LEAVING) => {
                    if let Content::Canvas(drawing) = &mut self.nodes[ix].content {
                        drawing.outdate();
                    }
                    self.mark_redraw(ix);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn update_text(&mut self, ix: u32) {
        let mut text = Str::default();
        let (mut overflow, mut max_lines) = (Overflow::Wrap, None);
        let (mut wrap, mut text_direction) = (TextWrap::Auto, None);
        let (mut underline, mut strikethrough) = (false, false);
        self.each_value(ix, Group::Content, |prop, value| match prop {
            PropId::Text => text = string(value),
            PropId::Overflow => overflow = case(value, Overflow::from_u8, Overflow::Wrap),
            PropId::MaxLines => {
                max_lines = (*value != Value::Unset).then(|| whole(value).max(0) as u32);
            }
            PropId::Wrap => wrap = case(value, TextWrap::from_u8, TextWrap::Auto),
            PropId::TextDirection => text_direction = direction(value),
            PropId::Underline => underline = yes(value),
            PropId::Strikethrough => strikethrough = yes(value),
            _ => {}
        });
        let max_lines = max_lines.unwrap_or(u32::from(overflow == Overflow::Ellipsis));
        let node = &mut self.nodes[ix];
        let is_new = !matches!(node.content, Content::Text(_));
        if is_new {
            node.content = Content::Text(Box::default());
        }
        let Content::Text(old) = &mut node.content else {
            return;
        };
        let lines = (old.underline, old.strikethrough) != (underline, strikethrough);
        let reshape =
            is_new || old.text != text || (old.overflow, old.max_lines) != (overflow, max_lines);
        let reshape = reshape || (old.wrap, old.direction) != (wrap, text_direction);
        (old.underline, old.strikethrough) = (underline, strikethrough);
        old.text = text;
        old.overflow = overflow;
        old.max_lines = max_lines;
        (old.wrap, old.direction) = (wrap, text_direction);
        if reshape {
            self.stale_text(ix);
        } else if lines {
            self.mark_paint(ix, Flags::REPAINT);
        }
    }

    pub(crate) fn update_span(&mut self, ix: u32) {
        let mut new = SpanNode::default();
        self.each_value(ix, Group::Content, |prop, value| match prop {
            PropId::Text => new.text = string(value),
            PropId::Wrap => {
                new.kept = case(value, TextWrap::from_u8, TextWrap::Auto) == TextWrap::Off
            }
            PropId::Raise => new.raise = finite(value),
            PropId::Underline => new.underline = yes(value),
            PropId::Strikethrough => new.strikethrough = yes(value),
            _ => {}
        });
        let node = &mut self.nodes[ix];
        let reshape = match &node.content {
            Content::Span(old) if **old == new => return,
            Content::Span(old) => {
                old.text != new.text || (old.kept, old.raise) != (new.kept, new.raise)
            }
            _ => true,
        };
        node.content = Content::Span(Box::new(new));
        if reshape {
            access::changed(self, ix);
            self.stale_text(ix);
        } else if let Some(parent) = self.nodes.parent(ix) {
            self.mark_paint(parent, Flags::REPAINT);
        }
    }

    /// Makes the paragraphs again whose text or font changed.
    pub(crate) fn update_paragraphs(&mut self) {
        let mut stale = std::mem::take(&mut self.stale_texts);
        for ix in stale.drain(..) {
            self.refresh_text(ix);
        }
        self.stale_texts = stale;
    }

    /// Makes the paragraph of a node again if its text or font changed.
    pub(crate) fn refresh_text(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        if !node.has(Flags::STALE_TEXT.and(Flags::ATTACHED)) {
            return;
        }
        node.clear(Flags::STALE_TEXT);
        match node.kind {
            NodeKind::Text => self.update_paragraph(ix),
            NodeKind::TextInput => edit::update_paragraph(self, ix),
            _ => return,
        }
        self.mark_layout(ix, false);
        self.mark_paint(ix, Flags::REPAINT);
        access::changed(self, ix);
    }

    fn update_paragraph(&mut self, ix: u32) {
        // Taken out so that its spans can be read at the same time.
        let mut content = std::mem::take(&mut self.nodes[ix].content);
        if let Content::Text(text) = &mut content {
            let node = &self.nodes[ix];
            let own = Shape {
                overflow: text.overflow,
                max_lines: text.max_lines,
                wrap: text.wrap,
                direction: text.direction,
            };
            let style = paragraph_style(&node.inherited, own, node.is_rtl());
            let span = |child: &u32| {
                let child = &self.nodes[*child];
                match &child.content {
                    Content::Span(span) => Some(Span {
                        text: &span.text,
                        style: TextStyle {
                            kept: span.kept,
                            raise: span.raise,
                            ..child.inherited.text
                        },
                    }),
                    _ => None,
                }
            };
            let children = node.children.for_layout();
            if children
                .iter()
                .any(|c| self.nodes[*c].kind == NodeKind::Span)
            {
                let spans: Vec<Span<'_>> = children.iter().filter_map(span).collect();
                text.block.update(&spans, style);
            } else {
                let own = Span {
                    text: &text.text,
                    style: style.text,
                };
                text.block.update(&[own], style);
            }
        }
        self.nodes[ix].content = content;
    }
}

/// The text of a value.
pub(crate) fn string(value: &Value) -> Str {
    match value {
        Value::Str(s) => s.clone(),
        _ => Str::default(),
    }
}

/// The value of `text_direction`. Nothing if the letters decide.
pub(crate) fn direction(value: &Value) -> Option<TextDirection> {
    match value {
        Value::Enum(case) => TextDirection::from_u8(*case),
        _ => None,
    }
}

/// What a node itself says about its lines.
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub overflow: Overflow,
    pub max_lines: u32,
    pub wrap: TextWrap,
    pub direction: Option<TextDirection>,
}

/// How a paragraph is laid out, from what its node says and inherits, where the layout runs from right to left or not.
pub(crate) fn paragraph_style(inherited: &Inherited, own: Shape, rtl: bool) -> ParagraphStyle {
    ParagraphStyle {
        text: inherited.text,
        align: match inherited.align {
            TextAlign::Start => Align::Start,
            TextAlign::Center => Align::Center,
            TextAlign::End => Align::End,
            TextAlign::Justify => Align::Justify,
        },
        overflow: match own.overflow {
            Overflow::Wrap => mosaic_text::Overflow::Wrap,
            Overflow::Ellipsis => mosaic_text::Overflow::Ellipsis,
            Overflow::Clip => mosaic_text::Overflow::Clip,
        },
        max_lines: own.max_lines,
        wrap: match own.wrap {
            TextWrap::Auto => mosaic_text::Wrap::Auto,
            TextWrap::Balance => mosaic_text::Wrap::Balance,
            TextWrap::Off => mosaic_text::Wrap::Off,
        },
        direction: match own.direction {
            None => Direction::Auto,
            Some(TextDirection::LeftToRight) => Direction::LeftToRight,
            Some(TextDirection::RightToLeft) => Direction::RightToLeft,
        },
        rtl,
        editable: false,
    }
}

/// How a run of letters is painted.
#[derive(Clone, Copy)]
pub(crate) struct Ink {
    /// `0xRRGGBBAA`
    pub color: u32,
    pub underline: bool,
    pub strikethrough: bool,
}

/// Paints text.
pub(crate) struct TextPainter<'a> {
    pub painter: &'a mut dyn Painter,
    pub db: &'a FontDb,
    pub glyphs: &'a mut Glyphs,
    /// Device pixels per px.
    pub scale: f32,
    /// Something is turned or scaled, so letters are painted as shapes.
    pub turned: bool,
    /// Times every color's opacity.
    pub opacity: f32,
}

/// How many letters are given to the painter at once.
const BATCH: usize = 48;

impl TextPainter<'_> {
    /// Paints a paragraph whose lines start at `at`, and whose letters go at most `margin` px beyond their lines.
    /// Nothing is painted outside `limits`.
    pub fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        at: Place,
        limits: IRect,
        margin: f32,
        ink: impl Fn(&GlyphRun<'_>) -> Ink,
    ) {
        let lines = paragraph.lines();
        let mut visible = 0..lines.len();
        if !self.turned && lines.len() > 4 {
            let clip = self.painter.clip_bounds();
            let y = |v: f32| v * self.scale + at.rest_y + at.y as f32;
            // Letters are painted at whole pixels.
            let reach = margin + 1.0 / self.scale;
            let above = |l: &mosaic_text::Line| y(l.top() + l.height() + reach) < clip.top as f32;
            let not_below = |l: &mosaic_text::Line| y(l.top() - reach) <= clip.bottom as f32;
            visible = lines.partition_point(above)..lines.partition_point(not_below);
        }
        for line in visible {
            for run in paragraph.runs(line) {
                let ink = ink(&run);
                if ink.color & 0xff != 0 {
                    self.run(&run, at, limits, ink);
                }
            }
        }
    }

    fn run(&mut self, run: &GlyphRun<'_>, at: Place, limits: IRect, ink: Ink) {
        let color = Color::hex(ink.color).faded(self.opacity);
        let lines = self.db.font(run.font).decoration(run.size);
        if ink.underline {
            let y = run.y + lines.underline;
            self.rule(run, at, limits, y, lines.underline_thickness, color);
        }
        self.letters(run, at, limits, ink.color, color);
        if ink.strikethrough {
            let y = run.y + lines.strikethrough;
            self.rule(run, at, limits, y, lines.strikethrough_thickness, color);
        }
    }

    /// A line under or through the text.
    fn rule(
        &mut self,
        run: &GlyphRun<'_>,
        at: Place,
        limits: IRect,
        y: f32,
        height: f32,
        color: Color,
    ) {
        let s = self.scale;
        let (x, width) = run.ink;
        if width <= 0.0 {
            return;
        }
        let mut line = at.edges(x * s, y * s, (x + width) * s, y * s);
        line.bottom = line.top + thickness(height * s) as i32;
        self.painter
            .fill_rect(to_px(line.intersect(&limits)), color);
    }

    fn letters(
        &mut self,
        run: &GlyphRun<'_>,
        at: Place,
        limits: IRect,
        text_color: u32,
        color: Color,
    ) {
        let s = self.scale;
        let mut letter = Letter {
            font: run.font,
            glyph: 0,
            size: run.size * s,
            color: text_color,
        };
        let mut batch = [(0u32, 0i32, 0i32); BATCH];
        let mut count = 0;
        for glyph in run.glyphs() {
            letter.glyph = glyph.id;
            let (x, y) = (at.rest_x + glyph.x * s, at.rest_y + glyph.y * s);
            let (left, shift) = mosaic_text::subpixel(x);
            let number = self.glyphs.letter(self.db, letter, shift, self.turned);
            if let Drawn::Shape(path) = self.glyphs.get(number) {
                let (x, y) = (at.x as f32 + x, at.y as f32 + y);
                let bounds = path.bounds().translate(mosaic_paint::Point::new(x, y));
                self.painter.save();
                if !limits.contains(&bounds.outer()) {
                    self.painter.clip_rrect(&to_px(limits).into());
                }
                self.painter.transform(&Affine::translate(x, y));
                self.painter
                    .fill_path(path, FillRule::NonZero, &color.into());
                self.painter.restore();
                continue;
            }
            batch[count] = (
                number,
                at.x.saturating_add(left),
                at.y.saturating_add(round(y)),
            );
            count += 1;
            if count == BATCH {
                self.batch(&batch, limits, color);
                count = 0;
            }
        }
        self.batch(&batch[..count], limits, color);
    }

    fn batch(&mut self, letters: &[(u32, i32, i32)], limits: IRect, color: Color) {
        let mut masks = [None; BATCH];
        let mut count = 0;
        let mut inside = true;
        let clip = self.painter.clip_bounds();
        for &(number, x, y) in letters {
            let drawn = self.glyphs.get(number);
            let bounds = crate::place::shifted(&drawn.bounds(), x, y);
            if bounds.is_empty() || (!self.turned && !overlap(&bounds, &clip)) {
                continue;
            }
            match drawn {
                Drawn::Mask(mask) => {
                    inside &= limits.contains(&bounds);
                    masks[count] = Some(PlacedGlyph { mask, x, y });
                    count += 1;
                }
                Drawn::Picture(image, _) => {
                    let opacity = f32::from(color.a) / 255.0;
                    self.painter.save();
                    if !limits.contains(&bounds) {
                        self.painter.clip_rrect(&to_px(limits).into());
                    }
                    self.painter.image(image, to_px(bounds), opacity);
                    self.painter.restore();
                }
                Drawn::Shape(_) => {}
            }
        }
        let Some(first) = masks[0] else { return };
        let placed: [PlacedGlyph<'_>; BATCH] = std::array::from_fn(|n| masks[n].unwrap_or(first));
        if inside {
            self.painter.glyphs(&placed[..count], &color.into());
        } else {
            // Some fonts have letters that reach far beyond their line. What a frame repaints doesn't include that.
            self.painter.save();
            self.painter.clip_rrect(&to_px(limits).into());
            self.painter.glyphs(&placed[..count], &color.into());
            self.painter.restore();
        }
    }
}
