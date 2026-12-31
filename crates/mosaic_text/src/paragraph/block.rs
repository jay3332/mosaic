//! One hard line of a paragraph: characters, then runs of one font and direction, then glyphs.
//!
//! Everything in here is counted from the start of the block, so a block stays valid when text before it changes.

use super::{
    Look,
    signs::{Sign, is_wide},
};
use crate::{
    bidi,
    few::Few,
    font::{FontDb, FontId, GlyphFormat},
    shape::{Glyph, Request, part_words, shape_cells, track},
    style::{Direction, TextStyle},
    unicode::{Break, Graphemes, LineBreaker, Props, Script},
};
use std::ops::Range;

/// A character and what layout found out about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Char(u32);

impl Char {
    const CODE: u32 = (1 << 21) - 1;
    const CLUSTER: u32 = 1 << 21;
    const BREAK: u32 = 1 << 22;
    const SPACE: u32 = 1 << 23;
    const JOINED: u32 = 1 << 24;
    const IDEOGRAPH: u32 = 1 << 25;
    const KEPT: u32 = 1 << 26;

    pub const fn new(c: char) -> Self {
        Self(c as u32)
    }
    pub const fn code(self) -> u32 {
        self.0 & Self::CODE
    }
    pub fn get(self) -> char {
        char::from_u32(self.code()).unwrap_or('\u{FFFD}')
    }
    pub fn props(self) -> Props {
        Props::of(self.get())
    }
    pub const fn is_ascii(self) -> bool {
        self.code() < 128
    }
    /// Starts what a person sees as one character.
    pub const fn starts_cluster(self) -> bool {
        self.0 & Self::CLUSTER != 0
    }
    /// A line may start here.
    pub const fn may_start_line(self) -> bool {
        self.0 & Self::BREAK != 0
    }
    /// No line may start here, even where a word is too long.
    pub const fn is_kept(self) -> bool {
        self.0 & Self::KEPT != 0
    }
    /// Hangs past the end of a line.
    pub const fn is_space(self) -> bool {
        self.0 & Self::SPACE != 0
    }
    /// What shaping sees of it: the character, and whether a cluster starts with it.
    #[cfg(feature = "shaping")]
    pub const fn shaped(self) -> u32 {
        self.0 & (Self::CODE | Self::CLUSTER)
    }
    /// The character if a cluster starts with it, otherwise more than any character.
    #[cfg(feature = "shaping")]
    pub const fn first_code(self) -> u32 {
        self.shaped() ^ Self::CLUSTER
    }
    /// U+0020 without marks on it.
    #[cfg(feature = "shaping")]
    pub const fn is_blank(self) -> bool {
        const BLANK: u32 = 0x20 | Char::CLUSTER | Char::SPACE;
        self.0 & (Self::CODE | Self::CLUSTER | Self::SPACE) == BLANK
    }
    /// Cutting the text before it doesn't change any glyph.
    pub const fn is_safe(self) -> bool {
        self.0 & Self::JOINED == 0
    }
    /// Justified text gets wider after it.
    pub const fn stretches(self) -> bool {
        matches!(self.code(), 0x20 | 0xA0) || self.0 & Self::IDEOGRAPH != 0
    }
    /// Ends a hard line.
    pub const fn is_newline(self) -> bool {
        matches!(self.code(), 0x0A..=0x0D | 0x85 | 0x2028 | 0x2029)
    }
    /// Cutting the text before it changes a glyph.
    pub fn join(&mut self) {
        self.set(Self::JOINED);
    }
    fn set(&mut self, flag: u32) {
        self.0 |= flag;
    }
}

/// Characters up to `end` have a style.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Part {
    pub end: u32,
    pub style: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Text,
    /// Reaches to the next tab stop, so its width depends on where it is.
    Tab,
    /// Control characters, which aren't shown.
    Hidden,
    /// Not in the text: an ellipsis, or the hyphen of a word divided at a soft hyphen.
    Mark,
}

/// Characters shaped together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub start: u32,
    pub end: u32,
    /// Part of the block's glyphs.
    pub glyphs: (u32, u32),
    pub style: u16,
    pub font: FontId,
    pub script: Script,
    pub level: u8,
    pub kind: Kind,
    /// It has one glyph for each character, from left to right.
    pub simple: bool,
}

impl Run {
    pub const fn rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// Text between two places where a line may break.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Segment {
    pub end: u32,
    /// Where the spaces at its end start.
    pub ink: u32,
    pub width: f32,
    /// Width of the spaces at its end.
    pub space: f32,
    /// Contains tabs, so the widths have to be found out in place.
    pub tabs: bool,
}

/// Measures of a block that is a single run from the left with a glyph for each character, all on one line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Whole {
    /// Adding up the segments, without the spaces at the end.
    pub natural: f32,
    /// Width of the spaces at the end.
    pub space: f32,
    /// Width of the widest segment, unless one is shaped differently on a line of its own.
    pub least: Option<f32>,
    /// Adding up the glyphs, with the spaces at the end and without.
    pub full: f32,
    pub width: f32,
    /// Where the spaces at the end start.
    pub ink: u32,
}

#[derive(Default, Debug)]
pub(crate) struct Shaped {
    /// Level of the paragraph: 1 when it is read from the right.
    pub base: u8,
    /// Some characters have another level.
    pub mixed: bool,
    /// If this is known, segments are only made when a line has to be broken.
    pub whole: Option<Whole>,
    pub runs: Few<Run>,
    pub glyphs: Vec<Glyph>,
    pub segments: Vec<Segment>,
    /// Signs that get narrower next to each other, and those that make them. Empty for most text.
    pub signs: Vec<Sign>,
}

#[derive(Default, Debug)]
pub(crate) struct Block {
    /// Number of its first character in the paragraph.
    pub start: u32,
    /// Without the line break.
    pub chars: Vec<Char>,
    /// Characters of the line break after it.
    pub newline: u8,
    /// Style of the line break.
    pub newline_style: u16,
    pub parts: Few<Part>,
    pub shaped: Option<Shaped>,
}

/// Memory that is reused from block to block.
#[derive(Default)]
pub(crate) struct Scratch {
    props: Vec<Props>,
    levels: Vec<u8>,
    breaker: LineBreaker,
    /// The text has signs that can get narrower.
    signs: bool,
}

/// Glyphs that belong to the same characters.
pub(crate) struct Cluster {
    pub start: u32,
    pub end: u32,
    pub advance: f32,
    pub is_unsafe: bool,
}

/// Goes through the clusters of a run in reading order.
pub(crate) struct Clusters<'a> {
    pub glyphs: &'a [Glyph],
    pub rtl: bool,
    /// There is one glyph for each character, from left to right.
    pub simple: bool,
    /// Where the last cluster ends.
    pub end: u32,
}

impl<'a> Clusters<'a> {
    /// Adds the advances up one by one. Returns the sum, and what it was after the last cluster that starts before a
    /// character.
    pub fn sum(mut self, mut at: f32, ink: u32) -> (f32, Option<f32>) {
        let mut before = None;
        if self.simple
            && let Some(first) = self.glyphs.first()
        {
            // As below, but much faster.
            let count = ink.saturating_sub(first.cluster) as usize;
            let (inside, after) = self.glyphs.split_at(count.min(self.glyphs.len()));
            if !inside.is_empty() {
                at = inside.iter().fold(at, |at, g| at + g.advance);
                before = Some(at);
            }
            return (after.iter().fold(at, |at, g| at + g.advance), before);
        }
        for cluster in &mut self {
            at += cluster.advance;
            if cluster.start < ink {
                before = Some(at);
            }
        }
        (at, before)
    }

    fn split(&self) -> Option<(&'a Glyph, &'a [Glyph])> {
        if self.rtl {
            self.glyphs.split_last()
        } else {
            self.glyphs.split_first()
        }
    }
}

impl Iterator for Clusters<'_> {
    type Item = Cluster;

    #[inline]
    fn next(&mut self) -> Option<Cluster> {
        let (first, rest) = self.split()?;
        self.glyphs = rest;
        let mut out = Cluster {
            start: first.cluster,
            end: self.end,
            advance: 0.0 + first.advance,
            is_unsafe: first.is_unsafe(),
        };
        while let Some((glyph, rest)) = self.split() {
            if glyph.cluster != out.start {
                out.end = glyph.cluster;
                break;
            }
            out.advance += glyph.advance;
            self.glyphs = rest;
        }
        Some(out)
    }
}

/// The glyphs of a run, or of part of one, that belong to some of its characters.
pub(crate) fn glyphs_of(glyphs: &[Glyph], rtl: bool, chars: Range<u32>) -> Range<usize> {
    if rtl {
        glyphs.partition_point(|g| g.cluster >= chars.end)
            ..glyphs.partition_point(|g| g.cluster >= chars.start)
    } else {
        glyphs.partition_point(|g| g.cluster < chars.start)
            ..glyphs.partition_point(|g| g.cluster < chars.end)
    }
}

impl Shaped {
    pub fn clusters(&self, run: &Run) -> Clusters<'_> {
        Clusters {
            glyphs: &self.glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize],
            rtl: run.rtl(),
            simple: run.simple,
            end: run.end,
        }
    }

    /// Number of the run that has a character.
    pub fn run_at(&self, at: u32) -> usize {
        self.runs.partition_point(|r| r.end <= at)
    }
}

impl Block {
    pub fn len(&self) -> u32 {
        self.chars.len() as u32
    }

    /// Characters, including those of the line break.
    pub fn full_len(&self) -> u32 {
        self.len() + u32::from(self.newline)
    }

    /// Same text in the same styles.
    pub fn same(&self, other: &Self) -> bool {
        self.newline == other.newline
            && self.chars.len() == other.chars.len()
            && self.parts == other.parts
            && self
                .chars
                .iter()
                .zip(&other.chars)
                .all(|(a, b)| a.code() == b.code())
    }

    /// A line can start or end at a character without shaping again.
    pub fn is_safe(&self, at: u32) -> bool {
        self.chars.get(at as usize).is_none_or(|c| c.is_safe())
    }

    /// Start of the next character as a person sees it.
    pub fn next_cluster(&self, at: u32) -> u32 {
        let rest = self.chars.get(at as usize + 1..).unwrap_or(&[]);
        match rest.iter().position(|c| c.starts_cluster()) {
            Some(n) => at + 1 + n as u32,
            None => self.len(),
        }
    }

    /// Start of the character before a place, as a person sees it.
    pub fn prev_cluster(&self, at: u32) -> u32 {
        self.chars[..at as usize]
            .iter()
            .rposition(|c| c.starts_cluster())
            .unwrap_or(0) as u32
    }

    /// Start of the next character that a line can start with if a word is too long.
    pub fn next_cut(&self, mut at: u32) -> u32 {
        loop {
            at = self.next_cluster(at);
            if self.chars.get(at as usize).is_none_or(|c| !c.is_kept()) {
                return at;
            }
        }
    }

    /// The last such place up to one.
    pub fn cut_before(&self, mut at: u32) -> u32 {
        while at > 0 && self.chars.get(at as usize).is_some_and(|c| c.is_kept()) {
            at = self.prev_cluster(at);
        }
        at
    }

    /// Where the spaces that end at a place start.
    pub fn trim(&self, from: u32, to: u32) -> u32 {
        let mut ink = to;
        while ink > from
            && self.chars[ink as usize - 1].is_space()
            && self
                .chars
                .get(ink as usize)
                .is_none_or(|c| c.starts_cluster())
        {
            ink -= 1;
        }
        ink
    }

    /// Where the spaces that start at a place end.
    pub fn skip_spaces(&self, at: u32) -> u32 {
        let spaces = self.chars[at as usize..]
            .iter()
            .take_while(|c| c.is_space())
            .count();
        at + spaces as u32
    }

    /// Finds everything out that doesn't depend on the width. Returns true if there are tabs.
    pub fn shape(
        &mut self,
        db: &mut FontDb,
        looks: &[Look],
        direction: Direction,
        wrap: bool,
    ) -> bool {
        let mut shaped = Shaped {
            glyphs: Vec::with_capacity(self.chars.len()),
            ..Shaped::default()
        };
        // A line can start after every space, but nowhere else.
        let mut words = false;
        let mut signs = false;
        // Text that is kept together is rare, and goes the slow way.
        let kept = wrap && looks.iter().any(|l| l.text.kept);
        if !self.analyze_ascii(db, looks, direction, wrap, &mut words, &mut shaped) {
            let mut scratch = std::mem::take(&mut db.scratch);
            self.analyze(&mut scratch, wrap);
            shaped.base = bidi::levels(&self.chars, direction, &mut scratch.levels);
            shaped.mixed = scratch.levels.iter().any(|l| *l != shaped.base);
            self.itemize(db, looks, &scratch, &mut shaped);
            signs = scratch.signs;
            db.scratch = scratch;
        }
        if kept {
            self.keep(looks, &mut words);
        }

        let (mut simple, mut tabs) = (true, false);
        for run in &mut *shaped.runs {
            let first = shaped.glyphs.len();
            if run.kind == Kind::Text {
                let style = &looks[run.style as usize].text;
                let range = run.start..run.end;
                run.simple = db.shape(self, run, style, range, &mut shaped.glyphs);
            } else {
                shaped
                    .glyphs
                    .extend((run.start..run.end).map(Glyph::hidden));
                if run.rtl() {
                    shaped.glyphs[first..].reverse();
                }
            }
            run.glyphs = (first as u32, shaped.glyphs.len() as u32);
            simple &= run.simple;
            tabs |= run.kind == Kind::Tab;
        }
        if signs {
            self.find_signs(db, looks, &mut shaped);
        }
        if simple {
            let single = matches!((&*shaped.runs, shaped.base, shaped.mixed), ([_], 0, false));
            let whole = self.segment_simple(words, &mut shaped, !single);
            shaped.whole = single.then_some(whole);
        } else {
            if words {
                for n in 1..self.chars.len() {
                    if self.chars[n - 1].is_space() && !self.chars[n].is_space() {
                        self.chars[n].set(Char::BREAK);
                    }
                }
            }
            self.segment(&mut shaped);
        }
        self.join_signs(&shaped.signs);
        self.shaped = Some(shaped);
        tabs
    }

    /// Does the work of [`analyze`](Self::analyze), [`bidi::levels`] and [`itemize`](Self::itemize) for most text at
    /// once: printable ASCII characters, read from the left, that the fonts of all styles have. Returns false if this
    /// text is something else.
    fn analyze_ascii(
        &mut self,
        db: &mut FontDb,
        looks: &[Look],
        direction: Direction,
        wrap: bool,
        words: &mut bool,
        out: &mut Shaped,
    ) -> bool {
        // The compiler makes this look at several characters at once.
        let (mut letters, mut signs, mut others) = (false, false, false);
        for c in &mut self.chars {
            let code = c.code();
            let blank = code == 0x20;
            let letter = (code | 0x20).wrapping_sub(0x61) < 26;
            let digit = code.wrapping_sub(0x30) < 10;
            letters |= letter;
            signs |= !(blank | letter | digit);
            others |= code.wrapping_sub(0x20) >= 0x5F;
            *c = Char(code | Char::CLUSTER | if blank { Char::SPACE } else { 0 });
        }
        if others {
            return false;
        }
        let from_left = match direction {
            Direction::Auto | Direction::LeftToRight => true,
            Direction::RightToLeft => false,
        };
        // Few fonts lack any of them. San Francisco leaves some signs to others in a few languages.
        let known = |part: &Part| {
            let font = db.font(looks[part.style as usize].font);
            font.has_ascii() || self.chars.iter().all(|c| font.has(c.get()))
        };
        if !from_left || !self.parts.iter().all(known) {
            return false;
        }
        if wrap && signs {
            // Signs have rules of their own.
            let scratch = &mut db.scratch;
            scratch.props.clear();
            scratch.props.extend(self.chars.iter().map(|c| c.props()));
            self.find_breaks(scratch, wrap);
        }
        *words = wrap && !signs;
        let script = if letters {
            Script::latin()
        } else {
            Script::COMMON
        };
        let mut start = 0;
        for part in &*self.parts {
            out.runs.push(Run {
                start,
                end: part.end,
                glyphs: (0, 0),
                style: part.style,
                font: looks[part.style as usize].font,
                script,
                level: 0,
                kind: Kind::Text,
                simple: false,
            });
            start = part.end;
        }
        true
    }

    /// Marks clusters, spaces and possible line breaks.
    pub fn analyze(&mut self, scratch: &mut Scratch, wrap: bool) {
        scratch.props.clear();
        scratch.props.extend(self.chars.iter().map(|c| c.props()));
        let mut graphemes = Graphemes::new();
        scratch.signs = false;
        for (c, props) in self.chars.iter_mut().zip(&scratch.props) {
            *c = Char(c.code());
            if graphemes.starts_cluster(*props) {
                c.set(Char::CLUSTER);
            }
            if props.is_ideographic() {
                c.set(Char::IDEOGRAPH);
            }
            scratch.signs |= is_wide(*c);
            // Spaces of any width, except those that keep words together.
            if matches!(
                c.code(),
                0x20 | 0x09 | 0x1680 | 0x2000..=0x2006 | 0x2008..=0x200A | 0x205F | 0x3000
            ) {
                c.set(Char::SPACE);
            }
        }
        // A space with a mark on it is a visible character.
        for i in 1..self.chars.len() {
            if !self.chars[i].starts_cluster() {
                self.chars[i - 1].0 &= !Char::SPACE;
            }
        }
        self.find_breaks(scratch, wrap);
    }

    /// Marks where a line may start.
    fn find_breaks(&mut self, scratch: &mut Scratch, wrap: bool) {
        for c in &mut self.chars {
            c.0 &= !Char::BREAK;
        }
        if !wrap {
            return;
        }
        let chars = &mut self.chars;
        scratch
            .breaker
            .run(scratch.props.iter().copied(), |at, _: Break| {
                if chars[at].starts_cluster() {
                    chars[at].set(Char::BREAK);
                }
            });
    }

    /// Takes the places away where a line may start inside of parts that are kept together. With `words`, they are only
    /// known to be after spaces, and are marked here.
    fn keep(&mut self, looks: &[Look], words: &mut bool) {
        if std::mem::take(words) {
            for n in 1..self.chars.len() {
                if self.chars[n - 1].is_space() && !self.chars[n].is_space() {
                    self.chars[n].set(Char::BREAK);
                }
            }
        }
        let mut start = 0;
        for part in &*self.parts {
            let end = part.end as usize;
            if looks[part.style as usize].text.kept {
                for c in self.chars.iter_mut().take(end).skip(start + 1) {
                    c.0 = c.0 & !Char::BREAK | Char::KEPT;
                }
            }
            start = end;
        }
    }

    /// Splits the text wherever font, style, script or direction change.
    fn itemize(&self, db: &mut FontDb, looks: &[Look], scratch: &Scratch, out: &mut Shaped) {
        let props = &scratch.props;
        let mut script = props
            .iter()
            .map(|p| shaping_script(p.script()))
            .find(|s| s.is_real())
            .unwrap_or(Script::COMMON);
        let mut part = 0;
        let mut at = 0;
        // Fonts that stood in since the last character from the font of the text, in the order of their first use.
        let mut used: Vec<FontId> = Vec::new();
        while at < self.chars.len() {
            let end = self.next_cluster(at as u32) as usize;
            while part + 1 < self.parts.len() && self.parts[part].end as usize <= at {
                part += 1;
            }
            let style = self.parts[part].style;
            let look = &looks[style as usize];
            let c = self.chars[at];
            let kind = match c.code() {
                9 => Kind::Tab,
                0..=0x1F | 0x7F..=0x9F => Kind::Hidden,
                _ => Kind::Text,
            };
            for p in &props[at..end] {
                let s = shaping_script(p.script());
                if s.is_real() {
                    script = s;
                    break;
                }
            }
            let level = scratch.levels.get(at).copied().unwrap_or(out.base);
            let last = out.runs.last_mut();
            let before = last.as_ref().filter(|r| r.style == style).map(|r| r.font);
            if before.is_none_or(|f| f == look.font) {
                used.clear();
            }
            let simple = db.as_cells().is_some()
                || end == at + 1 && c.is_ascii() && db.font(look.font).has(c.get());
            let font = if kind != Kind::Text || simple {
                look.font
            } else {
                let cluster = (&self.chars[at..end], &props[at..end]);
                choose_font(db, look, cluster, before, &used)
            };
            if font != look.font && !used.contains(&font) {
                used.push(font);
            }
            match last {
                Some(run)
                    if run.style == style
                        && run.font == font
                        && run.script == script
                        && run.level == level
                        && run.kind == kind
                        && kind != Kind::Tab =>
                {
                    run.end = end as u32;
                }
                _ => out.runs.push(Run {
                    simple: false,
                    start: at as u32,
                    end: end as u32,
                    glyphs: (0, 0),
                    style,
                    font,
                    script,
                    level,
                    kind,
                }),
            }
            at = end;
        }
    }

    /// Does the work of [`segment`](Self::segment) for text that has one glyph for each character in the same order.
    /// With `words`, a line can start after every space. The segments are only made with `keep`.
    fn segment_simple(&mut self, words: bool, shaped: &mut Shaped, keep: bool) -> Whole {
        debug_assert_eq!(shaped.glyphs.len(), self.chars.len());
        let mut segment = Segment::default();
        let (mut least, mut full, mut line, mut joined) = (0f32, 0.0, 0.0, false);
        // Of the segments before this one, and of this one so far.
        let (mut before, mut width) = (0.0, 0.0);
        let mut blank = false;
        for (at, (c, glyph)) in (0..).zip(self.chars.iter_mut().zip(&shaped.glyphs)) {
            if glyph.is_unsafe() {
                c.set(Char::JOINED);
            }
            if blank || c.0 & (Char::SPACE | Char::BREAK) != 0 {
                if words && blank && !c.is_space() {
                    c.set(Char::BREAK);
                }
                if c.may_start_line() && at > 0 {
                    if !blank {
                        (segment.ink, segment.width) = (at, width);
                    }
                    segment.end = at;
                    before = before + segment.width + segment.space;
                    least = least.max(segment.width);
                    joined |= !c.is_safe();
                    if keep {
                        shaped.segments.push(segment);
                    }
                    (segment, width, blank) = (Segment::default(), 0.0, false);
                    (segment.ink, line) = (at, full);
                }
                if !c.is_space() {
                    (blank, segment.space) = (false, 0.0);
                } else {
                    if !blank {
                        (segment.ink, segment.width, blank) = (at, width, true);
                        line = full;
                    }
                    segment.space += glyph.advance;
                }
            }
            width += glyph.advance;
            full += glyph.advance;
        }
        let end = self.len();
        if !blank {
            (segment.ink, segment.width, line) = (end, width, full);
        }
        segment.end = end;
        if keep && end > 0 {
            shaped.segments.push(segment);
        }
        Whole {
            natural: before + segment.width,
            space: segment.space,
            least: (!joined).then_some(least.max(segment.width)),
            full,
            width: line,
            ink: segment.ink,
        }
    }

    /// Makes the segments, if that wasn't necessary before.
    pub fn need_segments(&mut self) {
        if self.shaped.as_ref().is_some_and(|s| s.segments.is_empty())
            && let Some(mut shaped) = self.shaped.take()
        {
            self.segment_simple(false, &mut shaped, true);
            self.shaped = Some(shaped);
        }
    }

    /// Measures the text between possible line breaks, and marks where glyphs don't depend on what is before.
    fn segment(&mut self, shaped: &mut Shaped) {
        let mut segments: Vec<Segment> = Vec::new();
        let mut from = 0;
        while from < self.len() {
            let rest = &self.chars[from as usize + 1..];
            let end = match rest.iter().position(|c| c.may_start_line()) {
                Some(n) => from + 1 + n as u32,
                None => self.len(),
            };
            let ink = self.trim(from, end);
            match segments.last_mut() {
                // Spaces hang after what comes before them, even if a line could start with one of them.
                Some(last) if ink == from => last.end = end,
                _ => segments.push(Segment {
                    end,
                    ink,
                    width: 0.0,
                    space: 0.0,
                    tabs: false,
                }),
            }
            from = end;
        }
        let mut n = 0;
        for run in &*shaped.runs {
            for cluster in shaped.clusters(run) {
                while segments[n].end <= cluster.start {
                    n += 1;
                }
                let segment = &mut segments[n];
                let joined = cluster.start + u32::from(!cluster.is_unsafe)..cluster.end;
                for c in &mut self.chars[joined.start as usize..joined.end as usize] {
                    c.set(Char::JOINED);
                }
                if run.kind == Kind::Tab {
                    segment.tabs = true;
                } else if cluster.start < segment.ink {
                    segment.width += cluster.advance;
                } else {
                    segment.space += cluster.advance;
                }
            }
            // A run always starts where text can be cut.
            self.chars[run.start as usize].0 &= !Char::JOINED;
        }
        shaped.segments = segments;
    }
}

/// Chinese characters and kana are shaped together: fonts treat them alike, and Japanese alternates between them.
fn shaping_script(script: Script) -> Script {
    match &script.tag() {
        b"Hira" | b"Kana" | b"Bopo" | b"Hrkt" => Script::from_tag(*b"Hani").unwrap_or(script),
        _ => script,
    }
}

/// Finds a font that can show a cluster. `before` is the font of the text before it, and `used` are those that already
/// stand in for the font of this text there.
fn choose_font(
    db: &mut FontDb,
    look: &Look,
    (cluster, props): (&[Char], &[Props]),
    before: Option<FontId>,
    used: &[FontId],
) -> FontId {
    let primary = look.font;
    let first = cluster[0].get();
    if props.iter().all(|p| p.is_ignorable()) {
        return before.unwrap_or(primary);
    }
    let contains = |c: char| cluster.iter().any(|x| x.get() == c);
    let as_text = contains('\u{FE0E}');
    let as_emoji = props[0].is_emoji()
        || contains('\u{FE0F}') && (props[0].is_pictograph() || contains('\u{20E3}'))
        || props[0].is_pictograph()
            && cluster
                .iter()
                .any(|c| matches!(c.code(), 0x1F3FB..=0x1F3FF));
    if as_emoji && !as_text {
        let font = db.font(primary);
        if font
            .glyph(first)
            .is_some_and(|g| font.format(g) != GlyphFormat::Outline)
        {
            return primary;
        }
        if let Some(font) = db.fallback(&look.text, first, true) {
            return font;
        }
    }
    let shown = || {
        cluster
            .iter()
            .zip(props)
            .filter(|(_, p)| !p.is_ignorable())
            // Shown as a space.
            .map(|(c, _)| if c.get() == '\u{A0}' { ' ' } else { c.get() })
    };
    let Some(missing) = shown().find(|c| !db.font(primary).has(*c)) else {
        return primary;
    };
    let goes_on = |font: &&FontId| shown().all(|c| db.goes_on(**font, c));
    if let Some(font) = used.iter().find(goes_on) {
        return *font;
    }
    match db.fallback(&look.text, missing, false) {
        // A letter whose accent is in another font stays together if possible.
        Some(font) if db.font(font).has(first) || !db.font(primary).has(first) => font,
        _ => primary,
    }
}

impl FontDb {
    /// Shapes some characters of a run. Afterwards every character belongs to a glyph. Returns true if there is one
    /// for each, from left to right.
    pub(crate) fn shape(
        &mut self,
        block: &Block,
        run: &Run,
        style: &TextStyle,
        range: Range<u32>,
        out: &mut Vec<Glyph>,
    ) -> bool {
        self.shape_chars(
            &block.chars,
            run.font,
            style,
            run.script,
            run.rtl(),
            range,
            out,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shape_chars(
        &mut self,
        chars: &[Char],
        font: FontId,
        style: &TextStyle,
        script: Script,
        rtl: bool,
        range: Range<u32>,
        out: &mut Vec<Glyph>,
    ) -> bool {
        let first = out.len();
        if let Some(font) = self.painted(font) {
            let range = range.start as usize..range.end as usize;
            font.shape_painted(chars, range, style, rtl, out);
            track(&mut out[first..], style.tracking, rtl);
            part_words(&mut out[first..], chars, style.words, rtl);
            return false;
        }
        let cells = self.as_cells().copied();
        let (shaper, font_ref, locale) = self.shaping(font);
        let request = Request {
            chars,
            range: range.start as usize..range.end as usize,
            font: font_ref,
            id: font,
            style,
            script,
            rtl,
            locale,
        };
        if let Some(cells) = cells {
            shape_cells(&cells, &request, out);
            return false;
        }
        let is_simple = shaper.shape(&request, out);
        part_words(&mut out[first..], chars, style.words, rtl);
        if is_simple {
            return true;
        }
        // A font may delete glyphs.
        let start = if rtl {
            out[first..].last()
        } else {
            out.get(first)
        };
        if start.is_none_or(|g| g.cluster != range.start) {
            let at = if rtl { out.len() } else { first };
            out.insert(at, Glyph::hidden(range.start));
        }
        false
    }
}
