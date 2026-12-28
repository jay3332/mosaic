//! Positions in files, as people and as editors count them.
//!
//! Inside of the compiler a position is a number of bytes. People get lines and columns from 1, in characters. Editors
//! that speak the language server protocol count both from 0, and columns in the 16-bit units of JavaScript.

use mosaic_base::source::SourceFile;
use mosaic_base::{FileId, LineCol, Span};

/// A position as editors count: both numbers start at 0, and `character` counts UTF-16 units.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct EditorPosition {
    /// Line, from 0.
    pub line: u32,
    /// UTF-16 units before it in the line.
    pub character: u32,
}

/// The mark that some programs put at the start of a text. Nobody sees it, so nobody counts it.
pub const MARK: char = '\u{feff}';

/// Line and column of a byte, for people.
pub fn line_col(file: &SourceFile, offset: u32) -> LineCol {
    let mut at = file.line_col(offset);
    if at.line == 1 && at.col > 1 && file.text.starts_with(MARK) {
        at.col -= 1;
    }
    at
}

/// The byte at a line and column, for a place that a person has written, such as `app.mos:12:9`. A column after the end of
/// its line is its end. `None` if there is no such line.
pub fn offset_of(file: &SourceFile, at: LineCol) -> Option<u32> {
    let (start, text) = line(file, (at.line as usize).checked_sub(1)?)?;
    let column = (at.col as usize).checked_sub(1)?;
    let inside = text.char_indices().nth(column).map_or(text.len(), |c| c.0);
    Some(start + inside as u32)
}

/// Line and column of a byte, for editors.
pub fn to_editor(file: &SourceFile, offset: u32) -> EditorPosition {
    let offset = offset.min(file.text.len() as u32);
    let number = file.line_index(offset);
    let start = line(file, number).map_or(offset, |(start, _)| start);
    let mut end = offset.max(start) as usize;
    while !file.text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &file.text[start as usize..end];
    EditorPosition {
        line: number as u32,
        character: before.chars().map(|c| c.len_utf16() as u32).sum(),
    }
}

/// The byte at the position of an editor. What lies after the end of a line is its end, as the protocol asks for, and what
/// lies after the last line is the end of the file.
pub fn from_editor(file: &SourceFile, at: EditorPosition) -> u32 {
    let Some((start, text)) = line(file, at.line as usize) else {
        return file.text.len() as u32;
    };
    let mut left = at.character;
    let mut end = start;
    for c in text.chars() {
        let units = c.len_utf16() as u32;
        if left < units {
            break;
        }
        left -= units;
        end += c.len_utf8() as u32;
    }
    end
}

/// The start of a span and its end, for editors.
pub fn range(file: &SourceFile, span: Span) -> (EditorPosition, EditorPosition) {
    (to_editor(file, span.start), to_editor(file, span.end))
}

/// The span between two positions of an editor.
pub fn span(file: &SourceFile, id: FileId, from: EditorPosition, to: EditorPosition) -> Span {
    let (a, b) = (from_editor(file, from), from_editor(file, to));
    Span::new(id, a.min(b), a.max(b))
}

/// Where a line counted from 0 starts, without the mark of the file, and its text without the line break.
fn line(file: &SourceFile, number: usize) -> Option<(u32, &str)> {
    if number >= file.line_count() {
        return None;
    }
    let text = file.line_text(number);
    let start = file.line_start(number);
    Some(match text.strip_prefix(MARK).filter(|_| number == 0) {
        Some(rest) => (start + MARK.len_utf8() as u32, rest),
        None => (start, text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: u32, character: u32) -> EditorPosition {
        EditorPosition { line, character }
    }

    #[test]
    fn both_ways() {
        let file = SourceFile::new("a.mos", "ab\r\nd😀é f\n");
        for (offset, line, col, character) in [
            (0, 1, 1, 0),
            (2, 1, 3, 2),
            (4, 2, 1, 0),
            (5, 2, 2, 1),
            (9, 2, 3, 3),
            (11, 2, 4, 4),
        ] {
            assert_eq!(line_col(&file, offset), LineCol { line, col });
            assert_eq!(offset_of(&file, LineCol { line, col }), Some(offset));
            assert_eq!(to_editor(&file, offset), at(line - 1, character));
            assert_eq!(from_editor(&file, at(line - 1, character)), offset);
        }
    }

    #[test]
    fn positions_that_are_not_there() {
        let file = SourceFile::new("a.mos", "ab\r\nd😀é f");
        assert_eq!(from_editor(&file, at(0, 99)), 2);
        assert_eq!(from_editor(&file, at(9, 0)), file.text.len() as u32);
        // In the middle of a character.
        assert_eq!(from_editor(&file, at(1, 2)), 5);
        assert_eq!(to_editor(&file, 7), at(1, 1));
        assert_eq!(to_editor(&file, 999), at(1, 6));
        assert_eq!(offset_of(&file, LineCol { line: 1, col: 50 }), Some(2));
        assert_eq!(offset_of(&file, LineCol { line: 7, col: 1 }), None);
        assert_eq!(offset_of(&file, LineCol { line: 0, col: 0 }), None);
    }

    #[test]
    fn the_mark_at_the_start_is_not_counted() {
        let file = SourceFile::new("a.mos", "\u{feff}abc\nd");
        assert_eq!(line_col(&file, 0), LineCol { line: 1, col: 1 });
        assert_eq!(line_col(&file, 3), LineCol { line: 1, col: 1 });
        assert_eq!(line_col(&file, 4), LineCol { line: 1, col: 2 });
        assert_eq!(line_col(&file, 7), LineCol { line: 2, col: 1 });
        assert_eq!(to_editor(&file, 0), at(0, 0));
        assert_eq!(to_editor(&file, 4), at(0, 1));
        assert_eq!(from_editor(&file, at(0, 0)), 3);
        assert_eq!(from_editor(&file, at(0, 1)), 4);
    }
}
