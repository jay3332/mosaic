//! Places in texts as JavaScript counts them.
//!
//! The answers of the tools have lines and columns in characters, and edits in bytes. A string in JavaScript is made of
//! UTF-16 units, so everything here gets two more fields, `from` and `to`, that fit `text.slice(from, to)`.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceFile, SourceMap, Span};

/// The number of UTF-16 units before a byte.
pub fn units(text: &str, byte: u32) -> u32 {
    let mut end = text.len().min(byte as usize);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text.as_bytes()[..end];
    // Counted by first bytes, as this runs over the whole text for each place: two units for four bytes, one for the rest.
    let count = |byte: &u8| usize::from(*byte < 0x80 || *byte >= 0xc0) + usize::from(*byte >= 0xf0);
    before.iter().map(count).sum::<usize>() as u32
}

/// The byte after so many UTF-16 units. In the middle of a character it is the start of that one.
pub fn byte(text: &str, units: u32) -> u32 {
    let mut left = units;
    for (at, c) in text.char_indices() {
        let size = c.len_utf16() as u32;
        if left < size {
            return at as u32;
        }
        left -= size;
    }
    text.len() as u32
}

/// Adds `from` and `to` to an object that is about a place.
pub fn add(json: &mut Json, file: &SourceFile, span: Span) {
    if let Json::Obj(fields) = json {
        fields.push(("from".into(), units(&file.text, span.start).into()));
        fields.push(("to".into(), units(&file.text, span.end).into()));
    }
}

/// Adds them to a list of problems in the form of `docs/design/tools.md`: to the problems, related places and edits.
pub fn add_to_problems(json: &mut Json, sources: &SourceMap, problems: &[&Diagnostic]) {
    let add = |json: &mut Json, span: Span| add(json, sources.file(span.file), span);
    for (json, problem) in items(json).zip(problems) {
        add(json, problem.span);
        if let Some(related) = field(json, "related") {
            for (json, label) in items(related).zip(&problem.labels) {
                add(json, label.span);
            }
        }
        let Some(fixes) = field(json, "fixes") else {
            continue;
        };
        for (json, fix) in items(fixes).zip(&problem.fixes) {
            let edits = field(json, "edits").into_iter().flat_map(items);
            for (json, edit) in edits.zip(&fix.edits) {
                add(json, edit.span);
            }
        }
    }
}

/// A field that can be changed.
pub fn field<'a>(json: &'a mut Json, name: &str) -> Option<&'a mut Json> {
    match json {
        Json::Obj(fields) => fields.iter_mut().find(|(key, _)| key == name),
        _ => None,
    }
    .map(|(_, value)| value)
}

/// The items of an array, which can be changed.
pub fn items(json: &mut Json) -> std::slice::IterMut<'_, Json> {
    match json {
        Json::Arr(items) => items.iter_mut(),
        _ => Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways() {
        let text = "a é 😀 b\n…";
        for (byte_at, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let wanted = text[..byte_at].encode_utf16().count() as u32;
            assert_eq!(units(text, byte_at as u32), wanted);
            assert_eq!(byte(text, wanted), byte_at as u32);
        }
        // In the middle of a character, and after the end.
        let face = text.find('😀').unwrap() as u32;
        assert_eq!(units(text, face + 2), 4);
        assert_eq!(byte(text, 5), face);
        assert_eq!(units(text, 99), 10);
        assert_eq!(byte(text, 99), text.len() as u32);
    }
}
