//! Carets, selections and moving around in a text.
//!
//! Positions are between characters: 0 is before the first one. They count Unicode scalar values, like `text` in
//! Mosaic.

use super::{
    Paragraph,
    block::{Block, Kind},
    lines::{Fragment, Line, stretches},
};
use crate::{
    geometry::Rect,
    style::Direction,
    unicode::{Graphemes, WordBreaker, WordKind},
};
use std::ops::Range;

/// Which character a position belongs to. It matters where lines are wrapped and where the direction changes: there,
/// the end of one character and the start of the next are in different places.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Affinity {
    /// To the character after it.
    #[default]
    Downstream,
    /// To the character before it.
    Upstream,
}

/// A place for a caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Cursor {
    /// Number of characters before it.
    pub index: usize,
    /// Which of its neighbors it is at.
    pub affinity: Affinity,
}

impl Cursor {
    /// At the character after a position.
    pub const fn new(index: usize) -> Self {
        Self {
            index,
            affinity: Affinity::Downstream,
        }
    }
    /// At the character before a position.
    pub const fn after(index: usize) -> Self {
        Self {
            index,
            affinity: Affinity::Upstream,
        }
    }
}

impl From<usize> for Cursor {
    fn from(index: usize) -> Self {
        Self::new(index)
    }
}

/// One character as a person sees it, on a line.
#[derive(Clone, Copy)]
pub(super) struct Cell {
    /// In the block.
    pub start: u32,
    pub end: u32,
    /// Where reading it starts, and where it ends.
    pub lead: f32,
    pub trail: f32,
}

impl Paragraph {
    /// Visits the characters of a fragment in reading order.
    pub(super) fn cells(&self, line: &Line, f: &Fragment, mut visit: impl FnMut(Cell)) {
        if f.kind == Kind::Mark {
            return;
        }
        let block = &self.blocks[line.block as usize];
        let sign = if f.rtl { -1.0 } else { 1.0 };
        let mut x = line.x + if f.rtl { f.x + f.width } else { f.x };
        for c in self.clusters(line.block, f) {
            let mut advance = if f.kind == Kind::Tab {
                f.width
            } else {
                c.advance
            };
            if line.stretch != 0.0
                && f.kind == Kind::Text
                && stretches(&block.chars, c.start, line.ink)
            {
                advance += line.stretch;
            }
            // A ligature is divided evenly between its characters.
            let chars = &block.chars[c.start as usize..c.end as usize];
            let count = chars.iter().filter(|c| c.starts_cluster()).count().max(1);
            let width = sign * advance / count as f32;
            let first = x;
            let mut start = c.start;
            for n in 1..=count {
                let end = if n == count {
                    c.end
                } else {
                    block.next_cluster(start)
                };
                let trail = first + width * n as f32;
                visit(Cell {
                    start,
                    end,
                    lead: x,
                    trail,
                });
                x = trail;
                start = end;
            }
        }
    }

    fn fragments_of(&self, line: &Line) -> &[Fragment] {
        &self.fragments[line.fragments.0 as usize..line.fragments.1 as usize]
    }

    pub(super) fn visit_line(&self, line: &Line, mut visit: impl FnMut(Cell)) {
        for f in self.fragments_of(line) {
            self.cells(line, f, &mut visit);
        }
    }

    /// Number of the line a caret is on.
    pub fn line_of(&self, cursor: Cursor) -> usize {
        let at = cursor.index;
        let n = self
            .lines
            .partition_point(|l| l.range().start <= at)
            .saturating_sub(1);
        let wrapped = n > 0 && self.lines[n].range().start == at && !self.lines[n - 1].hard;
        if wrapped && cursor.affinity == Affinity::Upstream {
            n - 1
        } else {
            n
        }
    }

    /// Where a caret is on a line. At spaces that hang, this is outside of the text.
    pub(super) fn caret_x(&self, line: &Line, cursor: Cursor) -> f32 {
        let at = cursor.index.min(line.range().end).max(line.range().start) as u32 - line.first;
        let (mut lead, mut trail) = (None, None);
        self.visit_line(line, |c| {
            // Inside of a character, the caret stays before it.
            if c.start == at || c.start < at && at < c.end {
                lead = lead.or(Some(c.lead));
            }
            if c.end == at {
                trail = Some(c.trail);
            }
        });
        let x = match cursor.affinity {
            Affinity::Downstream => lead.or(trail),
            Affinity::Upstream => trail.or(lead),
        };
        // An empty line.
        x.unwrap_or(if line.rtl {
            line.x + line.width
        } else {
            line.x
        })
    }

    /// Spaces at the end of a wrapped line can hang far out; the caret stays at the edge.
    fn keep_inside(&self, x: f32) -> f32 {
        if super::wraps(&self.style) && self.aligned_in.is_finite() {
            x.clamp(0.0, self.aligned_in)
        } else {
            x
        }
    }

    /// Where to draw a caret: a rectangle without a width, as high as the line.
    pub fn caret(&self, cursor: Cursor) -> Rect {
        let Some(line) = self.lines.get(self.line_of(cursor)) else {
            return Rect::default();
        };
        Rect {
            x: self.keep_inside(self.caret_x(line, cursor)),
            y: line.top,
            width: 0.0,
            height: line.height,
        }
    }

    /// The position closest to a point.
    pub fn hit(&self, x: f32, y: f32) -> Cursor {
        let n = self.lines.partition_point(|l| l.top + l.height <= y);
        match self.lines.get(n).or(self.lines.last()) {
            Some(line) => self.hit_line(line, x),
            None => Cursor::default(),
        }
    }

    fn hit_line(&self, line: &Line, x: f32) -> Cursor {
        let mut best: Option<(f32, Cell)> = None;
        self.visit_line(line, |c| {
            let (left, right) = (c.lead.min(c.trail), c.lead.max(c.trail));
            let distance = if x < left {
                left - x
            } else if x >= right {
                x - right
            } else {
                -1.0
            };
            // Of invisible characters at the same place, the one that comes last in reading is further out.
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, c));
            }
        });
        let first = line.first as usize;
        let Some((_, c)) = best else {
            return Cursor::new(line.range().start);
        };
        if (x - c.lead).abs() <= (x - c.trail).abs() {
            Cursor::new(first + c.start as usize)
        } else {
            Cursor::after(first + c.end as usize)
        }
    }

    /// The character under a point, if there is one. For links and tooltips in a text.
    pub fn char_at(&self, x: f32, y: f32) -> Option<usize> {
        let line = self
            .lines
            .iter()
            .find(|l| l.top <= y && y < l.top + l.height)?;
        let mut found = None;
        self.visit_line(line, |c| {
            if c.lead.min(c.trail) <= x && x < c.lead.max(c.trail) && c.start < line.ink {
                found = Some((line.first + c.start) as usize);
            }
        });
        found
    }

    /// Rectangles behind selected text, one or more per line, as high as the lines.
    pub fn selection(&self, range: Range<usize>) -> Vec<Rect> {
        let mut out: Vec<Rect> = Vec::new();
        for (n, line) in self.lines.iter().enumerate() {
            let shown = line.range();
            if shown.start >= range.end {
                break;
            }
            // Up to and with what comes after the line.
            let next = self
                .lines
                .get(n + 1)
                .map_or(self.len(), |l| l.range().start);
            if next.max(shown.end) < range.start {
                continue;
            }
            let rect = |a: f32, b: f32| Rect {
                x: a,
                y: line.top,
                width: b - a,
                height: line.height,
            };
            let mut add = |a: f32, b: f32| {
                let (a, b) = (self.keep_inside(a), self.keep_inside(b));
                match out.last_mut() {
                    Some(last) if last.y == line.top && (last.right() - a).abs() < 0.01 => {
                        last.width = b - last.x;
                    }
                    _ if b > a => out.push(rect(a, b)),
                    _ => {}
                }
            };
            for f in self.fragments_of(line) {
                if f.kind == Kind::Mark {
                    if range.end > shown.end && range.start <= shown.end {
                        add(line.x + f.x, line.x + f.x + f.width);
                    }
                    continue;
                }
                let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
                self.cells(line, f, |c| {
                    let start = (line.first + c.start) as usize;
                    if start < range.end && range.start < (line.first + c.end) as usize {
                        left = left.min(c.lead).min(c.trail);
                        right = right.max(c.lead).max(c.trail);
                    }
                });
                if left < right {
                    add(left, right);
                }
            }
            // A selected line break is shown as a narrow strip, so that empty lines can be seen to be selected.
            if line.hard
                && next > shown.end
                && (range.start..range.end).contains(&shown.end)
                && !self.truncated_at(n)
            {
                let end = self.keep_inside(self.caret_x(line, Cursor::after(shown.end)));
                let strip = self.tab / 8.0;
                let (a, b) = if line.rtl {
                    (end - strip, end)
                } else {
                    (end, end + strip)
                };
                match out.last_mut().filter(|r| r.y == line.top) {
                    Some(last) if (last.right() - a).abs() < 0.01 => last.width += strip,
                    // Text of size 0 has no strip.
                    _ if b > a => out.push(rect(a, b)),
                    _ => {}
                }
            }
        }
        out
    }

    fn truncated_at(&self, line: usize) -> bool {
        self.truncated && line + 1 == self.lines.len()
    }

    // Moving through the text.

    /// Where the characters of a block start as a person sees them. Shaping finds out the same, but hard lines that
    /// aren't shown may never have been shaped.
    fn starts(block: &Block) -> impl Iterator<Item = u32> {
        let mut graphemes = Graphemes::new();
        let starts = (0..).zip(&block.chars);
        starts.filter_map(move |(at, c)| graphemes.starts_cluster(c.props()).then_some(at))
    }

    /// The next position a caret can be at: after one character as a person sees it.
    pub fn next(&self, index: usize) -> usize {
        let block = &self.blocks[self.block_at(index)];
        let at = index as u32 - block.start.min(index as u32);
        if at >= block.len() {
            // Over the line break.
            return (block.start + block.full_len())
                .max(index as u32)
                .min(self.len() as u32) as usize;
        }
        let next = if block.shaped.is_some() {
            block.next_cluster(at)
        } else {
            let mut starts = Self::starts(block);
            starts.find(|start| *start > at).unwrap_or(block.len())
        };
        (block.start + next) as usize
    }

    /// The previous position a caret can be at.
    pub fn previous(&self, index: usize) -> usize {
        let index = index.min(self.len());
        let n = self.block_at(index);
        let block = &self.blocks[n];
        let at = index as u32 - block.start;
        if at == 0 {
            // Before the line break of the hard line before.
            return if n == 0 {
                0
            } else {
                (self.blocks[n - 1].start + self.blocks[n - 1].len()) as usize
            };
        }
        if at > block.len() {
            return (block.start + block.len()) as usize;
        }
        let previous = if block.shaped.is_some() {
            block.prev_cluster(at)
        } else {
            let starts = Self::starts(block);
            starts.take_while(|start| *start < at).last().unwrap_or(0)
        };
        (block.start + previous) as usize
    }

    /// Words of a block: where each starts, and what it is.
    fn words(&self, block: usize) -> Vec<(u32, WordKind)> {
        let mut out = Vec::new();
        let chars = self.blocks[block].chars.iter().map(|c| c.props());
        WordBreaker::new().run(chars, |at, kind| out.push((at as u32, kind)));
        out
    }

    /// The word, or the row of spaces, or the punctuation at a caret. For a double click.
    pub fn word_at(&self, cursor: Cursor) -> Range<usize> {
        let n = self.block_at(cursor.index);
        let block = &self.blocks[n];
        let first = block.start as usize;
        let at = cursor.index.min(self.len()) as u32 - block.start;
        if at > block.len() || block.len() == 0 {
            return cursor.index.min(self.len())..cursor.index.min(self.len());
        }
        let back = cursor.affinity == Affinity::Upstream || at == block.len();
        let at = if back { at.saturating_sub(1) } else { at };
        let words = self.words(n);
        let next = words.partition_point(|w| w.0 <= at);
        let start = words[..next].last().map_or(0, |w| w.0);
        let end = words.get(next).map_or(block.len(), |w| w.0);
        first + start as usize..first + end as usize
    }

    /// The end of the next word, as moving by word goes on most systems.
    pub fn next_word_end(&self, index: usize) -> usize {
        let mut at = index;
        for n in self.block_at(index)..self.blocks.len() {
            let block = &self.blocks[n];
            let words = self.words(n);
            for (i, (_, kind)) in words.iter().enumerate() {
                let end = (block.start + words.get(i + 1).map_or(block.len(), |w| w.0)) as usize;
                if *kind == WordKind::Word && end > at {
                    return end;
                }
            }
            at = at.max((block.start + block.len()) as usize);
        }
        self.len()
    }

    /// The start of the word before a position.
    pub fn previous_word_start(&self, index: usize) -> usize {
        for n in (0..=self.block_at(index)).rev() {
            let block = &self.blocks[n];
            let words = self.words(n);
            for (start, kind) in words.iter().rev() {
                let start = (block.start + start) as usize;
                if *kind == WordKind::Word && start < index {
                    return start;
                }
            }
        }
        0
    }

    /// The start of the next word or punctuation, or the end of the line, as moving by word goes on Windows.
    pub fn next_word_start(&self, index: usize) -> usize {
        let n = self.block_at(index);
        let block = &self.blocks[n];
        let end = (block.start + block.len()) as usize;
        if index >= end {
            return self.next(index);
        }
        self.words(n)
            .into_iter()
            .filter(|(_, kind)| *kind != WordKind::Space)
            .map(|(start, _)| (block.start + start) as usize)
            .find(|start| *start > index)
            .unwrap_or(end)
    }

    /// Start of the line a caret is on.
    pub fn line_start(&self, cursor: Cursor) -> Cursor {
        let line = self.lines.get(self.line_of(cursor)).map(Line::range);
        Cursor::new(
            line.unwrap_or_else(|| self.hard_line_at(cursor.index))
                .start,
        )
    }

    /// End of the line a caret is on.
    pub fn line_end(&self, cursor: Cursor) -> Cursor {
        match self.lines.get(self.line_of(cursor)).map(Line::range) {
            // Upstream would be the line before one without characters, such as one with only an ellipsis.
            Some(range) if !range.is_empty() => Cursor::after(range.end),
            Some(range) => Cursor::new(range.end),
            None => Cursor::new(self.hard_line_at(cursor.index).end),
        }
    }

    /// The range of the hard line at a position, without its line break. For a triple click.
    pub fn hard_line_at(&self, index: usize) -> Range<usize> {
        let block = &self.blocks[self.block_at(index)];
        block.start as usize..(block.start + block.len()) as usize
    }

    /// Moves a caret up (negative) or down by some lines. `x` is where it started from; keep it while moving on, so
    /// that short lines in between don't shift it. None when there is no such line.
    pub fn vertical(&self, cursor: Cursor, lines: isize, x: f32) -> Option<Cursor> {
        let line = self.line_of(cursor).checked_add_signed(lines)?;
        Some(self.hit_line(self.lines.get(line)?, x))
    }

    /// The caret after moving one character to the left, as seen.
    pub fn left(&self, cursor: Cursor) -> Cursor {
        self.sideways(cursor, false)
    }

    /// The caret after moving one character to the right, as seen.
    pub fn right(&self, cursor: Cursor) -> Cursor {
        self.sideways(cursor, true)
    }

    /// Goes over the next character on the screen. At the end of a line, it goes on with the one after it or before it.
    fn sideways(&self, cursor: Cursor, right: bool) -> Cursor {
        let n = self.line_of(cursor);
        let Some(line) = self.lines.get(n) else {
            // What is to the right isn't known before the text is laid out. Mostly it is what comes next.
            let index = cursor.index.min(self.len());
            return Cursor::new(if right {
                self.next(index)
            } else {
                self.previous(index)
            });
        };
        let from = self.caret_x(line, cursor);
        // The nearest place, and how far away the last one on the line is.
        let (mut best, mut last) = (None::<(f32, Cursor)>, 0f32);
        self.visit_sides(line, right, |x, at| {
            let far = if right { x - from } else { from - x };
            last = last.max(far);
            if far > 0.001 && best.is_none_or(|(b, _)| far < b - 0.001) {
                best = Some((far, at));
            }
        });

        // A line without characters is read like the text before it, so that the caret comes past it.
        let mut around = self.lines[..=n].iter().rev().chain(&self.lines[n + 1..]);
        let rtl = around.find(|l| l.start < l.end).map_or_else(
            || self.direction_at(cursor.index) == Direction::RightToLeft,
            |l| l.rtl,
        );
        let forward = right != rtl;
        let beyond = if forward { n + 1 } else { n.wrapping_sub(1) };
        let edge = self
            .lines
            .get(beyond)
            .map(|l| self.edge(l, l.rtl == forward));
        match (best, edge) {
            // The end of a wrapped line is the start of the next one, unless both directions are in them.
            (Some((far, at)), Some(edge))
                if forward && !line.hard && far > last - 0.001 && edge.index == at.index =>
            {
                edge
            }
            (Some((_, at)), _) => self.settle(line, at),
            (None, Some(edge)) if edge.index == cursor.index => self.sideways(edge, right),
            (None, Some(edge)) => edge,
            (None, None) if forward => Cursor::new(self.next(cursor.index.max(line.range().end))),
            (None, None) => Cursor::new(self.previous(cursor.index.min(line.range().start))),
        }
    }

    /// Visits the right or the left sides of the characters on a line. Where directions meet, two positions are at the
    /// same place, and this gives that of the character on this side.
    fn visit_sides(&self, line: &Line, right: bool, mut visit: impl FnMut(f32, Cursor)) {
        let first = line.first as usize;
        self.visit_line(line, |c| {
            let ends = if right {
                c.trail > c.lead
            } else {
                c.trail < c.lead
            };
            if ends {
                visit(c.trail, Cursor::after(first + c.end as usize));
            } else {
                visit(c.lead, Cursor::new(first + c.start as usize));
            }
        });
    }

    /// The last place to the right or to the left on a line.
    fn edge(&self, line: &Line, right: bool) -> Cursor {
        let mut best = (f32::NEG_INFINITY, Cursor::new(line.range().start));
        self.visit_sides(line, right, |x, at| {
            let x = if right { x } else { -x };
            if x > best.0 + 0.001 {
                best = (x, at);
            }
        });
        self.settle(line, best.1)
    }

    /// Prefers the character after a position if the caret is in the same place either way.
    fn settle(&self, line: &Line, cursor: Cursor) -> Cursor {
        let down = Cursor::new(cursor.index);
        let same = self.line_of(down) == self.line_of(cursor)
            && (self.caret_x(line, down) - self.caret_x(line, cursor)).abs() < 0.001;
        if same { down } else { cursor }
    }
}
