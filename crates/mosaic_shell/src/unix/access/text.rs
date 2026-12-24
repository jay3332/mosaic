//! Positions in the text of an element. AT-SPI counts characters from its start.

use accesskit::Rect;
use accesskit_consumer::{NodeRef, TextPosition as Position, TextRange as Range};

pub(super) fn position<'a>(node: &'a NodeRef<'a>, offset: i32) -> Option<Position<'a>> {
    node.text_position_from_global_usv_index(usize::try_from(offset).ok()?)
}

/// From one offset to another, where -1 is the end.
pub(super) fn range<'a>(node: &'a NodeRef<'a>, start: i32, end: i32) -> Option<Range<'a>> {
    let mut range = position(node, start)?.to_degenerate_range();
    range.set_end(if end == -1 {
        node.document_end()
    } else {
        position(node, end)?
    });
    Some(range)
}

/// The offsets of a range.
pub(super) fn offsets(range: &Range<'_>) -> (i32, i32) {
    let offset = |p: Position<'_>| p.to_global_usv_index() as i32;
    (offset(range.start()), offset(range.end()))
}

/// How much text around a position.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Character,
    Word,
    Line,
    Paragraph,
}

impl Unit {
    /// From the number in `GetStringAtOffset`.
    pub(super) fn from_granularity(number: u32) -> Self {
        match number {
            0 => Self::Character,
            1 => Self::Word,
            3 => Self::Line,
            // Nobody has told where sentences end.
            _ => Self::Paragraph,
        }
    }

    /// From the number in the older `GetTextAtOffset`.
    pub(super) fn from_boundary(number: u32) -> Self {
        match number {
            0 => Self::Character,
            1 | 2 => Self::Word,
            5 | 6 => Self::Line,
            _ => Self::Paragraph,
        }
    }
}

/// The unit that a position is in.
pub(super) fn around<'a>(at: Position<'a>, unit: Unit) -> Range<'a> {
    let (start, end) = match unit {
        Unit::Character if at.is_document_end() => (at, at),
        Unit::Character => (at, at.forward_to_character_end()),
        Unit::Word => {
            let start = if at.is_word_start() || at.is_document_start() {
                at
            } else {
                at.backward_to_word_start()
            };
            (start, start.forward_to_word_end())
        }
        Unit::Line => {
            let start = if at.is_line_start() {
                at
            } else {
                at.backward_to_line_start()
            };
            (start, start.forward_to_line_end())
        }
        Unit::Paragraph => {
            let start = if at.is_paragraph_start() {
                at
            } else {
                at.backward_to_paragraph_start()
            };
            (start, start.forward_to_paragraph_end())
        }
    };
    let mut range = start.to_degenerate_range();
    range.set_end(end);
    range
}

/// The unit before or after the one at a position, if there is one.
pub(super) fn neighbor<'a>(at: Position<'a>, unit: Unit, after: bool) -> Option<Range<'a>> {
    let here = around(at, unit);
    if after {
        let next = here.end();
        (!next.is_document_end()).then(|| around(next, unit))
    } else {
        let start = here.start();
        (!start.is_document_start()).then(|| around(start.backward_to_character_start(), unit))
    }
}

/// Everything that a range covers, relative to the window.
pub(super) fn bounds(range: &Range<'_>) -> Option<Rect> {
    range.bounding_boxes().into_iter().reduce(|a, b| a.union(b))
}
