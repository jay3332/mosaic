//! Breaking a paragraph into lines and putting glyphs in their places.

use super::{
    Paragraph, TOLERANCE,
    block::{Char, Clusters, Kind, Run, Segment, Shaped, glyphs_of},
    signs, wraps,
};
use crate::{
    bidi,
    font::{FontDb, FontId},
    geometry::Size,
    shape::Glyph,
    style::{Align, MOST_BALANCED, Overflow, Wrap},
    unicode::Script,
};
use std::ops::Range;

/// A line of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub(super) block: u32,
    /// In the block.
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) ink: u32,
    /// In the paragraph.
    pub(super) first: u32,
    pub(super) fragments: (u32, u32),
    /// It ends where the text has a line break, or where the text ends.
    pub(super) hard: bool,
    pub(super) rtl: bool,
    /// Extra space at every place where justified text can stretch.
    pub(super) stretch: f32,
    pub(super) x: f32,
    /// Without spaces at the end that hang past the edge.
    pub(super) width: f32,
    pub(super) top: f32,
    pub(super) baseline: f32,
    pub(super) height: f32,
}

impl Line {
    /// The characters it shows, with the spaces at its end but without a line break.
    pub fn range(&self) -> Range<usize> {
        let first = (self.first + self.start) as usize;
        first..first + (self.end - self.start) as usize
    }
    /// Left edge of the text.
    pub fn x(&self) -> f32 {
        self.x
    }
    /// Width of the text. Spaces at its end only count where the text has a line break or ends, and as far as there is
    /// room for them.
    pub fn width(&self) -> f32 {
        self.width
    }
    /// Top edge.
    pub fn top(&self) -> f32 {
        self.top
    }
    /// The baseline, from the top of the paragraph.
    pub fn baseline(&self) -> f32 {
        self.baseline
    }
    /// Height, with the space above and below the letters.
    pub fn height(&self) -> f32 {
        self.height
    }
    /// It ends where the text itself has a line break, or where the text ends.
    pub fn is_hard(&self) -> bool {
        self.hard
    }
    /// Reading starts from the right.
    pub fn is_rtl(&self) -> bool {
        self.rtl
    }
}

/// A piece of a line: part of a run.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fragment {
    /// Characters in the block.
    pub start: u32,
    pub end: u32,
    /// Glyphs of the block, or of the paragraph's extra ones.
    pub glyphs: (u32, u32),
    pub extra: bool,
    /// From the left of the line.
    pub x: f32,
    pub width: f32,
    pub style: u16,
    pub font: FontId,
    /// Order of its glyphs.
    pub rtl: bool,
    /// It has one glyph for each character, from left to right.
    pub simple: bool,
    /// Decides its place in the line.
    level: u8,
    pub kind: Kind,
}

impl Run {
    /// Some characters of it on a line. Their glyphs have to be in the order that the level asks for.
    fn fragment(&self, chars: Range<u32>, glyphs: (u32, u32), extra: bool, level: u8) -> Fragment {
        let rtl = level % 2 == 1;
        Fragment {
            start: chars.start,
            end: chars.end,
            glyphs,
            extra,
            x: 0.0,
            width: 0.0,
            style: self.style,
            font: self.font,
            rtl,
            simple: self.simple && !rtl,
            level,
            kind: self.kind,
        }
    }

    /// True if characters of it are read the other way on a level, as spaces at the end of a line can be.
    fn is_turned(&self, level: u8) -> bool {
        (self.level ^ level) & 1 == 1
    }
}

/// The part of a block that a line shows.
struct Cut {
    end: u32,
    ink: u32,
    width: f32,
}

/// How a paragraph is broken into lines.
#[derive(Clone, Copy)]
struct Rules {
    /// Most lines that are shown.
    limit: usize,
    wrap: bool,
    ellipsis: bool,
}

/// How large the lines are that a paragraph has so far.
#[derive(Clone, Copy, Default)]
struct Extent {
    top: f32,
    widest: f32,
}

/// What a paragraph had before one of its blocks was broken into lines.
struct Mark {
    lines: usize,
    fragments: usize,
    extra: usize,
    extent: Extent,
}

/// How far a block is broken into lines.
#[derive(Default)]
struct Progress {
    /// Number of the segment that the next line starts in.
    segment: usize,
    /// More than what is left of that segment can get wider or narrower, once somebody asked. A long word can have
    /// thousands of lines and as many styles, so they aren't gone through again for each.
    spare: Option<f32>,
}

/// What to show after the text of a line.
#[derive(Clone, Copy, PartialEq)]
enum Tail {
    None,
    Ellipsis,
    Hyphen,
    /// Nothing, and the last character is a sign that is half as wide.
    Half,
}

/// The line that a piece of text is placed on.
struct Place {
    line: Range<u32>,
    /// A sign that is half as wide because the line ends with it.
    half: Option<u32>,
}

/// Where the next tab stop is.
fn next_stop(tab: f32, at: f32) -> f32 {
    if tab <= 0.0 {
        return at;
    }
    let next = ((at / tab).floor() + 1.0) * tab;
    // As in CSS, a tab is at least half a character wide; stops are eight characters apart.
    if next - at < tab / 16.0 {
        next + tab
    } else {
        next
    }
}

impl Paragraph {
    /// Glyphs of a fragment.
    pub(super) fn glyphs(&self, block: u32, fragment: &Fragment) -> &[Glyph] {
        let from = if fragment.extra {
            &self.extra
        } else {
            &self.shaped(block as usize).glyphs
        };
        from.get(fragment.glyphs.0 as usize..fragment.glyphs.1 as usize)
            .unwrap_or(&[])
    }

    pub(super) fn clusters(&self, block: u32, fragment: &Fragment) -> Clusters<'_> {
        Clusters {
            glyphs: self.glyphs(block, fragment),
            rtl: fragment.rtl,
            simple: fragment.simple,
            end: fragment.end,
        }
    }

    /// Width of some characters, starting at a distance from the start of the line for the sake of tabs. Stops when
    /// it is clear that `limit` is passed. Returns the first character that wasn't measured, too.
    fn advance(&self, block: usize, range: Range<u32>, mut at: f32, limit: f32) -> (f32, u32) {
        let shaped = self.shaped(block);
        for run in &shaped.runs[shaped.run_at(range.start).min(shaped.runs.len())..] {
            if run.start >= range.end {
                break;
            }
            if run.kind == Kind::Tab {
                at = next_stop(self.tab, at);
                if at > limit {
                    return (at, run.start);
                }
                continue;
            }
            let glyphs = &shaped.glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize];
            let from = range.start.max(run.start);
            let glyphs = &glyphs[glyphs_of(glyphs, run.rtl(), from..range.end)];
            for cluster in (Clusters {
                glyphs,
                rtl: run.rtl(),
                simple: run.simple,
                end: run.end,
            }) {
                at += cluster.advance;
                if at > limit {
                    return (at, cluster.start);
                }
            }
        }
        (at, range.end)
    }

    /// Words that go on in the next line because they are too long for one, although nothing in them says that they may
    /// break there: the characters of the word, and the first one of those in the next line. A word in three lines is
    /// there twice.
    pub fn broken_words(&self) -> impl Iterator<Item = (Range<usize>, usize)> + '_ {
        // The last line of a text that is cut ends anywhere.
        let whole = self.lines.len() - usize::from(self.truncated && !self.lines.is_empty());
        let lines = &self.lines[..if wraps(&self.style) { whole } else { 0 }];
        lines.iter().filter_map(|line| {
            let block = line.block as usize;
            if line.end >= self.blocks[block].len() {
                return None;
            }
            let segments = &self.shaped(block).segments;
            let n = segments.partition_point(|s| s.end <= line.end);
            let start = n.checked_sub(1).map_or(0, |before| segments[before].end);
            let word = start..segments.get(n)?.ink;
            let first = line.first as usize;
            (word.start < line.end && line.end < word.end).then(|| {
                let word = first + word.start as usize..first + word.end as usize;
                (word, first + line.end as usize)
            })
        })
    }

    /// Width of a whole block on one line, with the spaces at its end.
    pub(super) fn unbroken_width(&self, block: usize) -> f32 {
        let shaped = self.shaped(block);
        if let Some(whole) = shaped.whole {
            return whole.natural + whole.space;
        }
        let mut at = 0.0;
        let mut start = 0;
        for s in &shaped.segments {
            at = if s.tabs {
                self.advance(block, start..s.end, at, f32::INFINITY).0
            } else {
                at + s.width + s.space
            };
            start = s.end;
        }
        at
    }

    /// Width of the widest segment, if it is wider than `least`.
    pub(super) fn widest_segment(&mut self, db: &mut FontDb, block: usize, mut least: f32) -> f32 {
        if let Some(whole) = self.shaped(block).whole
            && let Some(width) = whole.least
        {
            return least.max(width);
        }
        self.blocks[block].need_segments();
        let (mut n, mut start) = (0, 0);
        loop {
            let b = &self.blocks[block];
            let shaped = self.shaped(block);
            // Nearly all are like this.
            let easy = |s: &&Segment| {
                let next = b.chars.get(s.end as usize);
                !s.tabs
                    && next.is_none_or(|c| c.is_safe() && b.chars[s.end as usize - 1].is_space())
            };
            while !shaped.mixed
                && b.is_safe(start)
                && let Some(s) = shaped.segments.get(n).filter(easy)
            {
                least = least.max(s.width);
                start = s.end;
                n += 1;
            }
            let Some(&s) = shaped.segments.get(n) else {
                return least;
            };
            n += 1;
            let trailing = if shaped.mixed {
                bidi::trailing(&b.chars, start, s.end)
            } else {
                s.end
            };
            let safe = b.is_safe(start) && b.is_safe(s.end) && b.is_safe(trailing);
            let hyphen = self.tail(block, s.end) == Tail::Hyphen;
            if safe && !hyphen {
                let tabs = s
                    .tabs
                    .then(|| self.advance(block, start..s.ink, 0.0, f32::INFINITY).0);
                least = least.max(tabs.unwrap_or(s.width));
            } else if s.tabs
                || !self.starts_glyphs(block, start)
                || s.width + self.spare(block, start..s.end) > least
            {
                // On a line of its own it may be shaped differently, but most are too narrow for that to matter.
                let tail = if hyphen { Tail::Hyphen } else { Tail::None };
                let (fragments, extra) = (self.fragments.len(), self.extra.len());
                least = least.max(self.place(db, block, start, s.ink, s.end, tail));
                self.undo(fragments, extra);
            }
            start = s.end;
        }
    }

    /// More than some characters can get wider or narrower on a line of their own: an em for a letter that looks
    /// different or a hyphen, and one for signs at both ends that are half as wide next to others.
    fn spare(&self, block: usize, range: Range<u32>) -> f32 {
        let size = self.size_in(block, range);
        if self.shaped(block).signs.is_empty() {
            size
        } else {
            size * 2.0
        }
    }

    /// The largest text size in a range.
    fn size_in(&self, block: usize, range: Range<u32>) -> f32 {
        let parts = &self.blocks[block].parts;
        let first = parts.partition_point(|p| p.end <= range.start);
        let mut size = 0f32;
        for part in &parts[first..] {
            size = size.max(self.looks[part.style as usize].text.size);
            if part.end >= range.end {
                break;
            }
        }
        size
    }

    fn style_at(&self, block: usize, at: u32) -> u16 {
        let parts = &self.blocks[block].parts;
        let n = parts.partition_point(|p| p.end <= at);
        parts.get(n).or(parts.last()).map_or(0, |p| p.style)
    }

    /// A soft hyphen becomes visible when the line is broken after it.
    fn tail(&self, block: usize, end: u32) -> Tail {
        let chars = &self.blocks[block].chars;
        let soft =
            end > 0 && (end as usize) < chars.len() && chars[end as usize - 1].code() == 0xAD;
        if soft { Tail::Hyphen } else { Tail::None }
    }

    /// Breaks all lines.
    pub(super) fn break_lines(&mut self, db: &mut FontDb, max: f32) {
        self.lines.clear();
        self.undo(0, 0);
        self.whole = true;
        self.truncated = false;
        if self.blocks.first().is_some_and(|b| b.newline != 0) {
            // Selected line breaks are shown with it.
            self.need_tab(db);
        }
        let rules = Rules {
            limit: match self.style.max_lines {
                0 => usize::MAX,
                n => n as usize,
            },
            wrap: wraps(&self.style),
            ellipsis: self.style.overflow == Overflow::Ellipsis,
        };
        let mut extent = Extent::default();
        for block in 0..self.blocks.len() {
            self.shape(db, block);
            let mark = Mark {
                lines: self.lines.len(),
                fragments: self.fragments.len(),
                extra: self.extra.len(),
                extent,
            };
            let mut goes_on = self.break_block(db, block, max, rules, &mut extent);
            if self.style.wrap == Wrap::Balance
                && rules.wrap
                && (2..=MOST_BALANCED).contains(&(self.lines.len() - mark.lines))
                && !self.truncated
            {
                (goes_on, extent) = self.balance(db, block, max, rules, &mark);
            }
            if !goes_on {
                break;
            }
        }
        self.size = Size {
            width: extent.widest,
            height: extent.top,
        };
    }

    /// Breaks a hard line. Returns false if nothing after it is shown.
    fn break_block(
        &mut self,
        db: &mut FontDb,
        block: usize,
        max: f32,
        rules: Rules,
        extent: &mut Extent,
    ) -> bool {
        let Rules {
            limit,
            wrap,
            ellipsis,
        } = rules;
        let len = self.blocks[block].len();
        let mut from = 0;
        let mut progress = Progress::default();
        loop {
            let first_fragment = self.fragments.len();
            let last_line = self.lines.len() + 1 == limit;
            let more = block + 1 < self.blocks.len();
            let kept = if from > 0 || last_line && ellipsis && more {
                None
            } else {
                self.keep_whole(block, max)
            };
            let mut cut = if let Some(cut) = kept {
                cut
            } else if ellipsis && (last_line || !wrap) {
                let more = more && last_line;
                self.cut_last(db, block, from, &mut progress, wrap, max, more)
            } else if wrap {
                self.cut_line(db, block, from, &mut progress, max)
            } else {
                let ink = self.blocks[block].trim(from, len);
                let width = self.place(db, block, from, ink, len, Tail::None);
                Cut {
                    end: len,
                    ink,
                    width,
                }
            };
            if cut.end >= len && cut.ink < cut.end {
                self.show_spaces(block, first_fragment, &mut cut, max);
            }
            let line = self.finish_line(block, from, &cut, first_fragment, extent.top);
            extent.top += line.height;
            extent.widest = extent.widest.max(line.width);
            self.whole &= line.hard;
            self.lines.push(line);
            from = cut.end;
            if last_line || !wrap {
                self.truncated |= from < len || last_line && more;
                // More width wouldn't show more when the text goes on in another hard line.
                self.whole &= from >= len;
                return !last_line;
            }
            if from >= len {
                return true;
            }
        }
    }

    /// Breaks a block that has several lines since `mark` again, so that they are as equally long as possible: at the
    /// least whole number of px that gives as many lines and has room for the longest word.
    fn balance(
        &mut self,
        db: &mut FontDb,
        block: usize,
        max: f32,
        rules: Rules,
        mark: &Mark,
    ) -> (bool, Extent) {
        let made = self.lines.len();
        let widest = self.lines[mark.lines..]
            .iter()
            .fold(0f32, |w, l| w.max(l.width));
        let mut narrow = self.widest_segment(db, block, 0.0).ceil() as u32;
        let mut enough = widest.ceil() as u32;
        let mut again = |this: &mut Self, max: f32| {
            this.lines.truncate(mark.lines);
            this.undo(mark.fragments, mark.extra);
            this.truncated = false;
            let mut extent = mark.extent;
            let goes_on = this.break_block(db, block, max, rules, &mut extent);
            (goes_on, extent)
        };
        while narrow < enough {
            let middle = narrow + (enough - narrow) / 2;
            again(self, middle as f32);
            if self.lines.len() == made && !self.truncated {
                enough = middle;
            } else {
                narrow = middle + 1;
            }
        }
        again(self, max.min(enough as f32))
    }

    /// Lets the spaces at the end of a hard line count for its width, as far as there is room for them.
    fn show_spaces(&mut self, block: usize, first: usize, cut: &mut Cut, max: f32) {
        let fragments = &self.fragments[first..];
        let full: f32 = fragments.iter().map(|f| f.width).sum();
        let mut width = full;
        if full > max + TOLERANCE {
            width = max.max(cut.width);
            // With more room, more of them would count.
            self.whole = false;
        }
        if self.shaped(block).base == 1 {
            // They are on the left.
            for f in &mut self.fragments[first..] {
                f.x += width - cut.width;
            }
        }
        cut.width = width;
    }

    /// Finds the height and the baseline of a line whose fragments are in place.
    fn finish_line(&self, block: usize, start: u32, cut: &Cut, first: usize, top: f32) -> Line {
        let b = &self.blocks[block];
        let hard = cut.end >= b.len();
        let (mut above, mut below) = (self.looks[0].above, self.looks[0].below);
        let usual = self.looks[0].text.line;
        let mut count = |style: u16| {
            let look = &self.looks[style as usize];
            // Another font has its baseline elsewhere. That alone doesn't make lines uneven.
            if look.text.line > usual {
                above = above.max(look.above);
                below = below.max(look.below);
            }
        };
        for f in &self.fragments[first..] {
            count(f.style);
        }
        // A line break is on the line that it ends.
        if hard && b.newline != 0 {
            count(b.newline_style);
        }
        Line {
            block: block as u32,
            start,
            end: cut.end,
            ink: cut.ink,
            first: b.start,
            fragments: (first as u32, self.fragments.len() as u32),
            hard,
            rtl: self.shaped(block).base == 1,
            stretch: 0.0,
            x: 0.0,
            width: cut.width,
            top,
            baseline: top + above,
            height: above + below,
        }
    }

    /// Puts a block in place that fits on one line, if that is all there is to do. For most text it is.
    fn keep_whole(&mut self, block: usize, max: f32) -> Option<Cut> {
        let limit = max + TOLERANCE;
        let shaped = self.shaped(block);
        let whole = shaped.whole?;
        if whole.natural > limit || whole.width > limit {
            return None;
        }
        let run = shaped.runs.first()?;
        let fragment = run.fragment(run.start..run.end, run.glyphs, false, run.level);
        self.fragments.push(Fragment {
            width: whole.full,
            ..fragment
        });
        Some(Cut {
            end: fragment.end,
            ink: whole.ink,
            width: whole.width,
        })
    }

    /// Finds how much of a block fits on a line, and puts it in place. `progress` moves along.
    fn cut_line(
        &mut self,
        db: &mut FontDb,
        block: usize,
        from: u32,
        progress: &mut Progress,
        max: f32,
    ) -> Cut {
        let limit = max + TOLERANCE;
        let len = self.blocks[block].len();
        if from >= len {
            return Cut {
                end: len,
                ink: len,
                width: 0.0,
            };
        }
        self.blocks[block].need_segments();
        while self.shaped(block).segments[progress.segment].end <= from {
            *progress = Progress {
                segment: progress.segment + 1,
                spare: None,
            };
        }
        let first = progress.segment;

        // What is wider than this doesn't fit however its edges are shaped.
        let end = self.shaped(block).segments[first].end;
        let spare = progress
            .spare
            .unwrap_or_else(|| self.spare(block, from..end));
        progress.spare = Some(spare);
        let far = limit + spare;

        // Take what fits by the widths of the unbroken text.
        let mut at = 0.0;
        let mut start = from;
        let mut fits = None;
        let mut too_wide = 0.0;
        for (n, s) in self.shaped(block).segments.iter().enumerate().skip(first) {
            let width = if s.tabs || start == from && !self.starts_segment(block, n, from) {
                self.advance(block, start..s.ink, at, far).0
            } else {
                at + s.width
            };
            if width > limit {
                if self.fits_with_half(block, s.ink, 0..len, width, limit) {
                    fits = Some(n);
                    break;
                }
                too_wide = width;
                break;
            }
            if self.tail(block, s.end) != Tail::Hyphen
                || width + self.mark_width(db, self.style_at(block, s.end - 1), false) <= limit
            {
                fits = Some(n);
            }
            at = if s.tabs {
                self.advance(block, s.ink..s.end, width, f32::INFINITY).0
            } else {
                width + s.space
            };
            start = s.end;
        }

        // What is broken may be shaped differently, so check. That can also make the first segment fit.
        let close = too_wide < far || !self.starts_glyphs(block, end);
        let mut n = match fits {
            Some(n) => n,
            None if close => first,
            None => return self.cut_word(db, block, from, len, max, false),
        };
        loop {
            let s = self.shaped(block).segments[n];
            let (fragments, extra) = (self.fragments.len(), self.extra.len());
            let ink = s.ink.max(from);
            let tail = self.tail(block, s.end);
            let width = self.place_in(db, block, from, ink, s.end, tail, limit);
            if width <= limit {
                return Cut {
                    end: s.end,
                    ink,
                    width,
                };
            }
            self.undo(fragments, extra);
            if n == first {
                return self.cut_word(db, block, from, len, max, false);
            }
            n -= 1;
        }
    }

    fn starts_segment(&self, block: usize, n: usize, at: u32) -> bool {
        at == if n == 0 {
            0
        } else {
            self.shaped(block).segments[n - 1].end
        }
    }

    /// Fits as many characters as possible, breaking anywhere between them. Without an ellipsis that is at least one.
    fn cut_word(
        &mut self,
        db: &mut FontDb,
        block: usize,
        from: u32,
        to: u32,
        max: f32,
        ellipsis: bool,
    ) -> Cut {
        let limit = max + TOLERANCE;
        // The first cluster that doesn't fit.
        let (_, mut over) = self.advance(block, from..to, 0.0, limit);
        if ellipsis {
            let reserved = self.mark_width(db, self.style_at(block, over.max(from + 1) - 1), true);
            over = self.advance(block, from..to, 0.0, limit - reserved).1;
        }
        let b = &self.blocks[block];
        let least = if ellipsis { from } else { b.next_cut(from) };
        let mut shown = over;
        if over < to {
            // A part of it may fit, if it is a ligature.
            let next = b.next_cluster(over);
            let mut after = next;
            while after < to && !self.starts_glyphs(block, after) {
                after = b.next_cluster(after);
            }
            if after != next {
                shown = b.prev_cluster(after);
            } else if !ellipsis
                && signs::at_end(&self.shaped(block).signs, over, &(0..b.len())).is_some()
            {
                // It may fit with half its width.
                shown = next;
            }
        }
        if !ellipsis {
            shown = self.blocks[block].cut_before(shown);
        }
        loop {
            let end = shown.max(least);
            let tail = if ellipsis { Tail::Ellipsis } else { Tail::None };
            // Not "word …" but "word…". Otherwise, spaces after the last character hang.
            let b = &self.blocks[block];
            let ink = b.trim(from, end);
            let end = if ellipsis { ink } else { b.skip_spaces(end) };
            let (fragments, extra) = (self.fragments.len(), self.extra.len());
            let width = self.place_in(db, block, from, ink, end, tail, limit);
            if width <= limit || ink <= least {
                return Cut { end, ink, width };
            }
            self.undo(fragments, extra);
            let b = &self.blocks[block];
            shown = b.prev_cluster(shown);
            if !ellipsis {
                shown = b.cut_before(shown);
            }
        }
    }

    /// True if a glyph cluster starts at a character.
    fn starts_glyphs(&self, block: usize, at: u32) -> bool {
        let shaped = self.shaped(block);
        shaped.runs.get(shaped.run_at(at)).is_none_or(|run| {
            let glyphs = &shaped.glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize];
            let n = glyphs_of(glyphs, run.rtl(), at..at + 1);
            !n.is_empty()
        })
    }

    /// Cuts the last line that may be shown, with an ellipsis if anything comes after it.
    #[allow(clippy::too_many_arguments)]
    fn cut_last(
        &mut self,
        db: &mut FontDb,
        block: usize,
        from: u32,
        progress: &mut Progress,
        wrap: bool,
        max: f32,
        more: bool,
    ) -> Cut {
        let len = self.blocks[block].len();
        let (fragments, extra) = (self.fragments.len(), self.extra.len());
        let cut = if wrap {
            self.cut_line(db, block, from, progress, max)
        } else {
            let ink = self.blocks[block].trim(from, len);
            // Don't lay out a book to show its first words.
            let limit = max + TOLERANCE;
            let (width, over) = self.advance(block, from..ink, 0.0, limit);
            let is_last = over + 1 >= ink;
            if width > limit && !(is_last && self.fits_with_half(block, ink, 0..len, width, limit))
            {
                return self.cut_word(db, block, from, ink, max, true);
            }
            let width = self.place_in(db, block, from, ink, len, Tail::None, limit);
            Cut {
                end: len,
                ink,
                width,
            }
        };
        if cut.end >= len && !more {
            return cut;
        }
        self.undo(fragments, extra);
        self.cut_word(db, block, from, cut.ink, max, true)
    }

    /// Removes fragments that were placed to find out if they fit.
    pub(super) fn undo(&mut self, fragments: usize, extra: usize) {
        self.fragments.truncate(fragments);
        self.extra.truncate(extra);
    }

    /// True if a text that ends before `ink` is narrow enough once its last sign is half as wide. The width is that of
    /// the characters on a line with those of `line`.
    fn fits_with_half(
        &self,
        block: usize,
        ink: u32,
        line: Range<u32>,
        width: f32,
        limit: f32,
    ) -> bool {
        ink > 0
            && signs::at_end(&self.shaped(block).signs, ink - 1, &line)
                .is_some_and(|less| width - less <= limit)
    }

    /// Like [`place`](Self::place), but with half of the last sign if that makes the line fit and it otherwise doesn't.
    #[allow(clippy::too_many_arguments)]
    fn place_in(
        &mut self,
        db: &mut FontDb,
        block: usize,
        from: u32,
        ink: u32,
        to: u32,
        tail: Tail,
        limit: f32,
    ) -> f32 {
        let (fragments, extra) = (self.fragments.len(), self.extra.len());
        let width = self.place(db, block, from, ink, to, tail);
        if width <= limit
            || tail != Tail::None
            || !self.fits_with_half(block, ink, from..to, width, limit)
        {
            return width;
        }
        self.undo(fragments, extra);
        // With more room the sign is as wide as it was.
        self.whole = false;
        self.place(db, block, from, ink, to, Tail::Half)
    }

    /// Adds fragments for a line with the characters from `from` to `to`, of which those from `ink` hang past its
    /// end, in the order they are seen. Returns the width without what hangs.
    fn place(
        &mut self,
        db: &mut FontDb,
        block: usize,
        from: u32,
        ink: u32,
        to: u32,
        tail: Tail,
    ) -> f32 {
        let first = self.fragments.len();
        let Shaped { base, mixed, .. } = *self.shaped(block);
        let trailing = if mixed {
            bidi::trailing(&self.blocks[block].chars, from, to)
        } else {
            to
        };

        let mut n = self.shaped(block).run_at(from);
        while let Some(run) = self
            .shaped(block)
            .runs
            .get(n)
            .copied()
            .filter(|r| r.start < to)
        {
            let (start, end) = (run.start.max(from), run.end.min(to));
            let split = if run.level == base {
                end
            } else {
                trailing.clamp(start, end)
            };
            let on = Place {
                line: from..to,
                half: (tail == Tail::Half).then(|| ink.max(1) - 1),
            };
            self.piece(db, block, &run, start..split, &on, run.level);
            self.piece(db, block, &run, split..end, &on, base);
            n += 1;
        }
        if matches!(tail, Tail::Ellipsis | Tail::Hyphen) {
            self.mark(
                db,
                block,
                if ink > from { ink - 1 } else { from },
                ink,
                tail,
                base,
            );
        }

        // Widths, in reading order because of tabs.
        let mut at = 0.0;
        let mut width = 0.0;
        for n in first..self.fragments.len() {
            let f = &self.fragments[n];
            let start = at;
            if f.kind == Kind::Tab {
                let wide = next_stop(self.tab, at) - at;
                at += wide;
                if f.end <= ink {
                    width = at;
                }
                self.fragments[n].width = wide;
            } else {
                let ink = if f.kind == Kind::Mark { u32::MAX } else { ink };
                let (end, before) = self.clusters(block as u32, f).sum(at, ink);
                at = end;
                width = before.unwrap_or(width);
                self.fragments[n].width = at - start;
            }
        }
        bidi::reorder(&mut self.fragments[first..], |f| f.level);
        // From right to left, spaces at the end hang out on the left.
        let mut x = if base == 1 { width - at } else { 0.0 };
        for f in &mut self.fragments[first..] {
            f.x = x;
            x += f.width;
        }
        width
    }

    /// Adds part of a run, shaping its edges again if they look different on their own.
    fn piece(
        &mut self,
        db: &mut FontDb,
        block: usize,
        run: &Run,
        range: Range<u32>,
        on: &Place,
        level: u8,
    ) {
        let Range { start, end } = range;
        if start >= end {
            return;
        }
        let b = &self.blocks[block];
        // Where a run starts or ends within the line, what is on the other side is still there.
        let inside = |at: u32| at != on.line.start && at != on.line.end;
        let safe = |at: u32| (at == run.start || at == run.end) && inside(at) || b.is_safe(at);
        let mut from = start;
        while from < end && !safe(from) {
            from += 1;
        }
        // A sign at the end that is half as wide is no longer what it was in the text.
        let mut to = on.half.filter(|h| (start..end).contains(h)).unwrap_or(end);
        while to > from && !safe(to) {
            to -= 1;
        }
        if from >= to {
            self.reshape(db, block, run, start..end, on, level);
            return;
        }
        self.reshape(db, block, run, start..from, on, level);
        let glyphs = &self.shaped(block).glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize];
        let glyphs = if from == run.start && to == run.end {
            0..glyphs.len()
        } else {
            glyphs_of(glyphs, run.rtl(), from..to)
        };
        let mut glyphs = (
            run.glyphs.0 + glyphs.start as u32,
            run.glyphs.0 + glyphs.end as u32,
        );
        let turned = run.is_turned(level);
        if turned && let Some(shaped) = &self.blocks[block].shaped {
            let first = self.extra.len() as u32;
            let kept = &shaped.glyphs[glyphs.0 as usize..glyphs.1 as usize];
            self.extra.extend(kept.iter().rev());
            glyphs = (first, self.extra.len() as u32);
        }
        self.fragments
            .push(run.fragment(from..to, glyphs, turned, level));
        self.reshape(db, block, run, to..end, on, level);
    }

    fn reshape(
        &mut self,
        db: &mut FontDb,
        block: usize,
        run: &Run,
        range: Range<u32>,
        on: &Place,
        level: u8,
    ) {
        if range.is_empty() {
            return;
        }
        let first = self.extra.len() as u32;
        let style = &self.looks[run.style as usize].text;
        let simple = db.shape(
            &self.blocks[block],
            run,
            style,
            range.clone(),
            &mut self.extra,
        );
        if let Some(shaped) = &self.blocks[block].shaped {
            let glyphs = &mut self.extra[first as usize..];
            signs::narrow(&shaped.signs, glyphs, run.rtl(), &range, &on.line, on.half);
        }
        let turned = run.is_turned(level);
        if turned {
            self.extra[first as usize..].reverse();
        }
        let glyphs = (first, self.extra.len() as u32);
        self.fragments.push(Fragment {
            simple: simple && !turned,
            ..run.fragment(range, glyphs, true, level)
        });
    }

    /// Adds an ellipsis or a hyphen that looks like the character at `like`.
    fn mark(&mut self, db: &mut FontDb, block: usize, like: u32, at: u32, tail: Tail, level: u8) {
        let style = self.style_at(block, like);
        let first = self.extra.len() as u32;
        shape_mark(
            db,
            &self.looks[style as usize],
            tail == Tail::Ellipsis,
            &mut self.extra,
        );
        for glyph in &mut self.extra[first as usize..] {
            glyph.cluster = at;
        }
        self.fragments.push(Fragment {
            start: at,
            end: at,
            glyphs: (first, self.extra.len() as u32),
            extra: true,
            x: 0.0,
            width: 0.0,
            style,
            font: self.looks[style as usize].font,
            rtl: false,
            simple: false,
            level,
            kind: Kind::Mark,
        });
    }

    pub(super) fn mark_width(&self, db: &mut FontDb, style: u16, ellipsis: bool) -> f32 {
        let mut glyphs = Vec::new();
        shape_mark(db, &self.looks[style as usize], ellipsis, &mut glyphs);
        glyphs.iter().map(|g| g.advance).sum()
    }

    /// Moves lines to where the alignment wants them.
    pub(super) fn align(&mut self, width: f32) {
        self.aligned_in = width;
        let room = if width.is_finite() {
            width
        } else {
            self.size.width
        };
        for n in 0..self.lines.len() {
            let line = &self.lines[n];
            // Aligning again only happens when all lines are hard, and those aren't justified.
            if self.style.align == Align::Justify
                && !line.hard
                && line.width < room
                && line.stretch == 0.0
            {
                let mut line = *line;
                let free = room - line.width;
                self.stretch(&mut line, free);
                self.lines[n] = line;
            }
            let line = &mut self.lines[n];
            let free = room - line.width;
            let start = if self.style.rtl { free } else { 0.0 };
            line.x = match self.style.align {
                // Text that is too wide shows where reading starts.
                _ if free <= 0.0 && line.rtl => free,
                _ if free <= 0.0 => 0.0,
                Align::Center => free / 2.0,
                Align::End => free - start,
                Align::Start | Align::Justify => start,
            };
        }
    }

    /// Number of places where a line can stretch.
    fn places(&self, line: &Line) -> usize {
        let fragments = &self.fragments[line.fragments.0 as usize..line.fragments.1 as usize];
        fragments.iter().map(|f| self.places_in(line, f)).sum()
    }

    fn places_in(&self, line: &Line, f: &Fragment) -> usize {
        let chars = &self.blocks[line.block as usize].chars;
        self.clusters(line.block, f)
            .filter(|c| f.kind == Kind::Text && stretches(chars, c.start, line.ink))
            .count()
    }

    fn stretch(&mut self, line: &mut Line, free: f32) {
        let places = self.places(line);
        if places == 0 {
            return;
        }
        line.stretch = free / places as f32;
        line.width += free;
        let mut moved = 0.0;
        for n in line.fragments.0..line.fragments.1 {
            let wider = line.stretch * self.places_in(line, &self.fragments[n as usize]) as f32;
            let f = &mut self.fragments[n as usize];
            f.x += moved;
            f.width += wider;
            moved += wider;
        }
    }
}

/// True if justified text gets wider after the cluster at a character. Not at the end of the line.
pub(super) fn stretches(chars: &[Char], at: u32, ink: u32) -> bool {
    let at = at as usize;
    let Some(next) = (at + 1..ink as usize).find(|i| chars[*i].starts_cluster()) else {
        return false;
    };
    let c = chars[at];
    // Between an ideograph and a space, only the space counts.
    c.stretches() && (matches!(c.code(), 0x20 | 0xA0) || !chars[next].is_space())
}

/// Shapes an ellipsis or a hyphen.
fn shape_mark(db: &mut FontDb, look: &super::Look, ellipsis: bool, out: &mut Vec<Glyph>) {
    let has = |c| db.font(look.font).has(c);
    let text: &[char] = match ellipsis {
        true if has('…') => &['…'],
        true => &['.', '.', '.'],
        false if has('\u{2010}') => &['\u{2010}'],
        false => &['-'],
    };
    let mut chars = [Char::new('.'); 3];
    for (to, from) in chars.iter_mut().zip(text) {
        *to = Char::new(*from);
    }
    let chars = &chars[..text.len()];
    let script = Script::COMMON;
    db.shape_chars(
        chars,
        look.font,
        &look.text,
        script,
        false,
        0..text.len() as u32,
        out,
    );
}
