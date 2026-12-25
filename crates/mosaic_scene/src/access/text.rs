//! The letters of text that has a caret or can be selected, and where they are.

use std::ops::Range;
use std::rc::Rc;

use mosaic_text::unicode::{Graphemes, Props, WordBreaker, WordKind};
use mosaic_text::{Cursor, Line, Paragraph};

use super::meaning::paragraph;
use super::{AccessRun, AccessText};
use crate::edit::InputNode;
use crate::node::Content;
use crate::{Point, Rect, Scene, Str};

/// Letters of one run at most. Assistive technology counts them with one byte.
const MOST_LETTERS: usize = 240;

/// How many lines before and after the caret say where their letters are.
const NEAR: usize = 24;

/// Lines with more characters than this never do.
const LONG: usize = 1000;

/// How many characters people see in a text.
fn clusters(text: &str) -> usize {
    let mut graphemes = Graphemes::new();
    let is_first = |c: &char| graphemes.starts_cluster(Props::of(*c));
    text.chars().filter(is_first).count()
}

/// The text of a field as people see it, without the placeholder.
pub(crate) fn shown_text(field: &InputNode) -> Str {
    let text = field.text();
    if field.secure {
        "•".repeat(clusters(text)).into()
    } else {
        text.clone()
    }
}

/// Whether a character ends a line.
fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{B}' | '\u{C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// What is selected in a node, in characters of [`shown_text`].
fn selection(scene: &Scene, ix: u32) -> Option<(u32, u32)> {
    let (anchor, caret) = scene.selection(scene.nodes.id(ix))?;
    match &scene.nodes[ix].content {
        Content::Input(field) if field.secure => {
            let text = field.text();
            let shown = |at: usize| {
                let end = text.char_indices().nth(at).map_or(text.len(), |(at, _)| at);
                clusters(&text[..end]) as u32
            };
            Some((shown(anchor), shown(caret)))
        }
        Content::Input(_) => Some((anchor as u32, caret as u32)),
        // Only a selection says anything here: there is no caret.
        _ => (anchor != caret).then_some((anchor as u32, caret as u32)),
    }
}

/// Splits the text of a node into runs. Nothing if it isn't laid out.
pub(super) fn runs(scene: &Scene, ix: u32) -> Option<Rc<[AccessRun]>> {
    let node = &scene.nodes[ix];
    let [_, right, _, left] = scene.geometry().insets(&node.layout);
    let (block, text) = match &node.content {
        Content::Input(field) => (&field.block, shown_text(field)),
        Content::Text(text) => (&text.block, paragraph(scene, node)),
        _ => return None,
    };
    let width = (node.rect().width - left - right).max(0.0);
    block.settle(&mut scene.fonts.borrow_mut(), width);
    let paragraph = block.paragraph.borrow();
    if text.is_empty() {
        // The caret needs a place. What the paragraph has is the placeholder.
        let line = paragraph.lines().first();
        let (x, height) = line.map_or((0.0, 0.0), |line| {
            let end = if line.is_rtl() { line.width() } else { 0.0 };
            (line.x() + end, line.height())
        });
        let run = AccessRun {
            range: 0..0,
            line: 0,
            text: text.clone(),
            rect: Rect::new(x, 0.0, 0.0, height),
            rtl: line.is_some_and(Line::is_rtl),
            letters: Rc::default(),
            places: Rc::default(),
            words: Rc::default(),
        };
        return Some(Rc::new([run]));
    }
    if paragraph.len() != text.char_count() || paragraph.lines().is_empty() {
        return None;
    }
    let caret = selection(scene, ix).map_or(0, |(_, caret)| caret as usize);
    let caret = paragraph.line_of(Cursor::new(caret));
    let mut made = Runs {
        paragraph: &paragraph,
        chars: text.chars().collect(),
        words: words(&text),
        out: Vec::new(),
    };
    let lines = paragraph.lines();
    for (n, line) in lines.iter().enumerate() {
        // The line break, or what doesn't fit, goes with the line before it.
        let end = lines
            .get(n + 1)
            .map_or(made.chars.len(), |l| l.range().start);
        let exact = n.abs_diff(caret) <= NEAR && line.range().len() <= LONG;
        made.line(n, line, end, exact);
    }
    Some(made.out.into())
}

/// The characters that words start with.
fn words(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    WordBreaker::new().run(text.chars().map(Props::of), |at, kind| {
        if kind != WordKind::Space {
            starts.push(at);
        }
    });
    starts
}

struct Runs<'a> {
    paragraph: &'a Paragraph,
    chars: Vec<char>,
    words: Vec<usize>,
    out: Vec<AccessRun>,
}

/// What people see as one character.
#[derive(Clone)]
struct Letter {
    chars: Range<usize>,
    /// Where reading it starts and ends, from the left.
    place: Option<(f32, f32)>,
}

impl Letter {
    fn rtl(&self, or: bool) -> bool {
        match self.place {
            Some((lead, trail)) if lead != trail => trail < lead,
            _ => or,
        }
    }
}

impl Runs<'_> {
    /// Adds the runs of a line. It has the characters up to `end`.
    fn line(&mut self, number: usize, line: &Line, end: usize, exact: bool) {
        let range = line.range();
        let mut letters: Vec<Letter> = Vec::with_capacity(range.len());
        let mut graphemes = Graphemes::new();
        for (at, &c) in self.chars.iter().enumerate().take(end).skip(range.start) {
            let starts = graphemes.starts_cluster(Props::of(c));
            match letters.last_mut() {
                Some(last) if !starts => last.chars.end = at + 1,
                _ => letters.push(Letter {
                    chars: at..at + 1,
                    place: None,
                }),
            }
        }
        if exact {
            for letter in &mut letters {
                if letter.chars.start < range.end {
                    let lead = self.paragraph.caret(Cursor::new(letter.chars.start)).x;
                    let trail = self.paragraph.caret(Cursor::after(letter.chars.end)).x;
                    letter.place = Some((lead, trail));
                }
            }
        }
        if letters.is_empty() {
            return self.run(number, line, range.start, &[], line.is_rtl());
        }
        let mut from = 0;
        while from < letters.len() {
            let rtl = letters[from].rtl(line.is_rtl());
            let mut to = from + 1;
            while to < letters.len()
                && to - from < MOST_LETTERS
                && letters[to].rtl(rtl) == rtl
                && joins(&letters[to - 1], &letters[to])
            {
                to += 1;
            }
            self.run(
                number,
                line,
                letters[from].chars.start,
                &letters[from..to],
                rtl,
            );
            from = to;
        }
    }

    fn run(&mut self, number: usize, line: &Line, start: usize, letters: &[Letter], rtl: bool) {
        let end = letters.last().map_or(start, |last| last.chars.end);
        let mut text = String::with_capacity(end - start);
        let mut lengths = Vec::with_capacity(letters.len());
        for letter in letters {
            let before = text.len();
            for at in letter.chars.clone() {
                let c = self.chars[at];
                if !is_break(c) {
                    text.push(c);
                } else if at < line.range().end {
                    // A field with one line shows a space.
                    text.push(' ');
                } else if at + 1 == letter.chars.end {
                    // Every line break is the same for assistive technology, also one of two characters.
                    text.push('\n');
                }
            }
            lengths.push((text.len() - before).min(255) as u8);
        }
        let placed = letters.iter().filter_map(|letter| letter.place);
        let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
        for (lead, trail) in placed.clone() {
            left = left.min(lead.min(trail));
            right = right.max(lead.max(trail));
        }
        let is_exact = left <= right;
        if !is_exact {
            left = line.x();
            right = left + line.width();
        }
        let edge = if rtl { right } else { left };
        let places = letters.iter().map(|letter| {
            // A line break has no width.
            let end = right + left - edge;
            let (lead, trail) = letter.place.unwrap_or((end, end));
            ((lead - edge).abs(), (trail - lead).abs())
        });
        let first = self.words.partition_point(|&at| at < start);
        let words = self.words[first..]
            .iter()
            .take_while(|&&at| at < end)
            .filter_map(|at| letters.binary_search_by_key(at, |l| l.chars.start).ok())
            .map(|at| at as u8);
        self.out.push(AccessRun {
            range: start as u32..end as u32,
            line: number as u32,
            text: text.into(),
            rect: Rect::new(left, line.top(), right - left, line.height()),
            rtl,
            letters: lengths.into(),
            places: if is_exact {
                places.collect()
            } else {
                Rc::default()
            },
            words: words.collect(),
        });
    }
}

/// Whether a letter starts where the one before it ends. It doesn't where the direction changes.
fn joins(before: &Letter, after: &Letter) -> bool {
    match (before.place, after.place) {
        (Some((_, end)), Some((start, _))) => (end - start).abs() < 0.5,
        _ => true,
    }
}

/// The text of a node whose top left corner is at a point of the window.
pub(super) fn text(scene: &Scene, ix: u32, runs: &Rc<[AccessRun]>, corner: Point) -> AccessText {
    let node = &scene.nodes[ix];
    let [top, right, bottom, left] = scene.geometry().insets(&node.layout);
    let offset = match &node.content {
        Content::Input(field) => {
            let rect = node.rect();
            field.offset(
                (rect.width - left - right).max(0.0),
                (rect.height - top - bottom).max(0.0),
            )
        }
        _ => Point::default(),
    };
    AccessText {
        runs: runs.clone(),
        at: Point::new(corner.x + left - offset.x, corner.y + top - offset.y),
        selection: selection(scene, ix),
    }
}
