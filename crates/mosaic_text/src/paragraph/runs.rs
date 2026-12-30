//! Reading a layout: which glyphs go where.

use super::{
    Paragraph,
    block::{Block, Char, Clusters, Kind},
    lines::{Fragment, Line, stretches},
};
use crate::{font::FontId, shape::Glyph};

/// Glyphs of one font, size, color and direction, next to each other on a line.
#[derive(Clone, Copy, Debug)]
pub struct GlyphRun<'a> {
    /// The font, for [`FontDb::font`](crate::FontDb::font).
    pub font: FontId,
    /// Size in px.
    pub size: f32,
    /// The color number of the span.
    pub color: u16,
    /// Number of the span in the list the paragraph was made from.
    pub span: usize,
    /// Left edge, from the left of the paragraph.
    pub x: f32,
    /// The baseline, from the top of the paragraph. Text that is raised has one above that of its line.
    pub y: f32,
    /// Width, including the spaces between words and those at its end.
    pub width: f32,
    /// Left edge and width without spaces that hang past the end of the line. Lines go under this part.
    pub ink: (f32, f32),
    /// Read from the right.
    pub rtl: bool,
    glyphs: &'a [Glyph],
    chars: &'a [Char],
    /// Where the spaces at the end of the line start.
    trim: u32,
    stretch: f32,
}

/// A glyph and where its origin goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    /// Number of the glyph in the font.
    pub id: u32,
    /// From the left of the paragraph.
    pub x: f32,
    /// From the top of the paragraph.
    pub y: f32,
}

impl<'a> GlyphRun<'a> {
    /// The glyphs to draw, from left to right.
    pub fn glyphs(&self) -> Glyphs<'a> {
        Glyphs {
            glyphs: self.glyphs,
            chars: self.chars,
            trim: self.trim,
            stretch: self.stretch,
            rtl: self.rtl,
            x: self.x,
            y: self.y,
            before: u32::MAX,
        }
    }

    /// Whether there are only spaces in it, so that nobody sees its color.
    pub fn is_blank(&self) -> bool {
        let is_space = |glyph: &Glyph| {
            let char = self.chars.get(glyph.cluster as usize);
            char.is_some_and(|char| char.get().is_whitespace())
        };
        self.glyphs.iter().all(is_space)
    }
}

/// Glyphs of a run, from left to right. See [`GlyphRun::glyphs`].
#[derive(Clone, Debug)]
pub struct Glyphs<'a> {
    glyphs: &'a [Glyph],
    chars: &'a [Char],
    trim: u32,
    stretch: f32,
    rtl: bool,
    x: f32,
    y: f32,
    /// Cluster of the glyph before this one.
    before: u32,
}

impl Iterator for Glyphs<'_> {
    type Item = PlacedGlyph;

    fn next(&mut self) -> Option<PlacedGlyph> {
        loop {
            let (g, rest) = self.glyphs.split_first()?;
            self.glyphs = rest;
            // Extra space comes after a cluster in reading order.
            let mut after = 0.0;
            if self.stretch != 0.0 {
                let edge = if self.rtl {
                    g.cluster != self.before
                } else {
                    rest.first().is_none_or(|next| next.cluster != g.cluster)
                };
                if edge && stretches(self.chars, g.cluster, self.trim) {
                    if self.rtl {
                        self.x += self.stretch;
                    } else {
                        after = self.stretch;
                    }
                }
                self.before = g.cluster;
            }
            let at = PlacedGlyph {
                id: g.id(),
                x: self.x + g.dx,
                y: self.y + g.dy,
            };
            self.x += g.advance + after;
            if !g.is_hidden() {
                return Some(at);
            }
        }
    }
}

impl Paragraph {
    /// Where the letters of each span are on a line, from left to right: the number of the span, the left edge and the width without spaces that hang
    /// past the end, and the baseline. A span can be there more than once, where a line is read in both directions.
    pub fn stretches(&self, line: usize) -> impl Iterator<Item = (usize, f32, f32, f32)> {
        let mut runs = self.runs(line).peekable();
        std::iter::from_fn(move || {
            let first = runs.next()?;
            let (x, mut width) = first.ink;
            // Letters that another font has, such as smileys, are a run of their own.
            let goes_on = |run: &GlyphRun<'_>, end: f32| {
                run.span == first.span && (run.ink.0 - end).abs() < 0.01
            };
            while let Some(run) = runs.next_if(|run| goes_on(run, x + width)) {
                width = run.ink.0 + run.ink.1 - x;
            }
            Some((first.span, x, width, first.y))
        })
    }

    /// What to paint for a line, from left to right.
    pub fn runs(&self, line: usize) -> impl Iterator<Item = GlyphRun<'_>> {
        let line = self.lines.get(line).copied();
        let fragments = line.map_or(0..0, |l| l.fragments.0 as usize..l.fragments.1 as usize);
        self.fragments[fragments].iter().flat_map(move |f| {
            // There is a line, or there would be no fragments.
            line.into_iter().flat_map(move |line| self.colored(line, f))
        })
    }

    /// Splits a fragment where the span changes.
    fn colored(&self, line: Line, f: &Fragment) -> impl Iterator<Item = GlyphRun<'_>> {
        let mut glyphs = self.glyphs(line.block, f);
        let f = *f;
        let block: &Block = &self.blocks[line.block as usize];
        let justified = line.stretch != 0.0 && f.kind == Kind::Text;
        let mut x = line.x + f.x;
        std::iter::from_fn(move || {
            let first = glyphs.first()?;
            // An ellipsis goes with the text before it.
            let at = if f.kind == Kind::Mark {
                first.cluster.max(line.start + 1) - 1
            } else {
                first.cluster
            };
            let at = block.start + at;
            let span = self.spans.partition_point(|s| s.end <= at);
            let end = self
                .spans
                .get(span)
                .map_or(u32::MAX, |s| s.end - block.start);
            let start = if span == 0 {
                0
            } else {
                self.spans[span - 1].end.saturating_sub(block.start)
            };
            let len = if f.kind == Kind::Mark {
                glyphs.len()
            } else {
                glyphs
                    .iter()
                    .take_while(|g| (start..end).contains(&g.cluster))
                    .count()
            };
            let (now, rest) = glyphs.split_at(len);
            glyphs = rest;
            let style = &self.looks[f.style as usize].text;
            let mut run = GlyphRun {
                font: f.font,
                size: style.size,
                color: self.spans.get(span).map_or(0, |s| s.color),
                span: span.min(self.spans.len().saturating_sub(1)),
                x,
                y: line.baseline - style.raise,
                width: 0.0,
                ink: (x, 0.0),
                rtl: f.rtl,
                glyphs: now,
                chars: &block.chars,
                trim: line.ink,
                stretch: if justified { line.stretch } else { 0.0 },
            };
            let mut ink = 0.0;
            if f.kind == Kind::Tab {
                run.width = f.width;
                ink = if f.start < line.ink { f.width } else { 0.0 };
            } else {
                let clusters = Clusters {
                    glyphs: now,
                    rtl: f.rtl,
                    simple: f.simple,
                    end: f.end,
                };
                let end = if f.kind == Kind::Mark {
                    u32::MAX
                } else {
                    line.ink
                };
                if justified {
                    for c in clusters {
                        let mut advance = c.advance;
                        if stretches(&block.chars, c.start, line.ink) {
                            advance += line.stretch;
                        }
                        run.width += advance;
                        if c.start < end {
                            ink += advance;
                        }
                    }
                } else {
                    let (width, before) = clusters.sum(0.0, end);
                    run.width = width;
                    ink = before.unwrap_or(0.0);
                }
            }
            run.ink = (if f.rtl { x + run.width - ink } else { x }, ink);
            x += run.width;
            Some(run)
        })
    }
}
