//! Moving a caret through a paragraph.

use std::ops::Range;

use mosaic_text::{Cursor, Direction, Paragraph};

/// What is selected, in characters. Without a selection both ends are the same, and the caret is there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Selection {
    /// The end that stays where it is while the other one moves.
    pub anchor: usize,
    /// The end with the caret.
    pub caret: Cursor,
    /// Where the caret started from when it went up or down, in px of the paragraph. It returns there after short lines.
    pub column: Option<f32>,
}

impl Selection {
    /// A caret.
    pub const fn at(caret: Cursor) -> Self {
        Self {
            anchor: caret.index,
            caret,
            column: None,
        }
    }

    pub const fn new(anchor: usize, caret: usize) -> Self {
        Self {
            anchor,
            caret: Cursor::new(caret),
            column: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret.index
    }

    pub fn range(&self) -> Range<usize> {
        let caret = self.caret.index;
        self.anchor.min(caret)..self.anchor.max(caret)
    }
}

/// Ways to move. Left and right are those of the screen, before and after those of reading.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    Left,
    Right,
    Before,
    After,
    WordLeft,
    WordRight,
    WordBefore,
    WordAfter,
    LineLeft,
    LineRight,
    LineStart,
    LineEnd,
    ParagraphStart,
    ParagraphEnd,
    Up,
    Down,
    PageUp,
    PageDown,
    Start,
    End,
}

/// What moving depends on besides the text.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Ways {
    /// A word ends where the next one starts.
    pub to_next_word: bool,
    /// Where words are is a secret.
    pub secret: bool,
    /// Lines to go with a page key.
    pub page: usize,
}

/// Where a caret goes, and what the column is after that. The lines of the paragraph have to be up to date.
pub(crate) fn go(
    text: &Paragraph,
    from: &Selection,
    how: Move,
    ways: Ways,
) -> (Cursor, Option<f32>) {
    let caret = from.caret;
    let at = caret.index;
    // Only that of the line counts. Inside of it, words can go the other way.
    let rtl = || text.direction_at(at) == Direction::RightToLeft;
    let word = |forward: bool| match (forward, ways.secret) {
        (true, true) => text.len(),
        (false, true) => 0,
        (true, false) if ways.to_next_word => text.next_word_start(at),
        (true, false) => text.next_word_end(at),
        (false, false) => text.previous_word_start(at),
    };
    let sideways = match how {
        Move::Left => beside(text, caret, -1.0),
        Move::Right => beside(text, caret, 1.0),
        Move::Before => text.previous(at).into(),
        Move::After => text.next(at).into(),
        Move::WordLeft => word(rtl()).into(),
        Move::WordRight => word(!rtl()).into(),
        Move::WordBefore => word(false).into(),
        Move::WordAfter => word(true).into(),
        Move::LineLeft if rtl() => text.line_end(caret),
        Move::LineRight if !rtl() => text.line_end(caret),
        Move::LineLeft | Move::LineRight | Move::LineStart => text.line_start(caret),
        Move::LineEnd => text.line_end(caret),
        Move::ParagraphStart => {
            let start = text.hard_line_at(at).start;
            // From there, the one before.
            let further = at > 0 && start == at;
            let start = if further {
                text.hard_line_at(at - 1).start
            } else {
                start
            };
            start.into()
        }
        Move::ParagraphEnd => {
            let end = text.hard_line_at(at).end;
            let end = if end <= at {
                text.hard_line_at(text.next(at)).end
            } else {
                end
            };
            end.into()
        }
        Move::Start => Cursor::new(0),
        Move::End => Cursor::new(text.len()),
        Move::Up => return vertically(text, from, -1),
        Move::Down => return vertically(text, from, 1),
        Move::PageUp => return vertically(text, from, -(ways.page.max(1) as isize)),
        Move::PageDown => return vertically(text, from, ways.page.max(1) as isize),
    };
    (sideways, None)
}

/// One character to the left or right, as seen.
fn beside(text: &Paragraph, from: Cursor, towards: f32) -> Cursor {
    let to = if towards < 0.0 {
        text.left(from)
    } else {
        text.right(from)
    };
    // Beyond the last line there is only the end of the text. With both directions in that line, it can be far away on
    // the other side.
    let back = (text.caret(to).x - text.caret(from).x) * towards < -0.01;
    if back && text.line_of(to) == text.line_of(from) {
        from
    } else {
        to
    }
}

fn vertically(text: &Paragraph, from: &Selection, lines: isize) -> (Cursor, Option<f32>) {
    let x = from.column.unwrap_or_else(|| text.caret(from.caret).x);
    let line = text.line_of(from.caret) as isize;
    let last = text.lines().len() as isize - 1;
    let to = match lines.clamp(-line, (last - line).max(0)) {
        0 => None,
        lines => text.vertical(from.caret, lines, x),
    };
    // From the first line up and from the last one down it goes to the end of the text.
    let end = if lines < 0 { 0 } else { text.len() };
    (to.unwrap_or(Cursor::new(end)), Some(x))
}
