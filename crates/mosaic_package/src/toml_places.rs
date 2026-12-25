//! Where keys and values stand in a TOML file, in order to change something in it and leave the rest as somebody wrote it.

use std::ops::Range;

use mosaic_base::Span;

use crate::toml::Entry;

/// How a table is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// `[a]`
    Header,
    /// `{ b = 1 }`
    Inline,
    /// By what is in it: `a.b = 1` or `[a.b]`.
    Implied,
    /// It isn't a table.
    Value,
}

/// How an entry is written.
pub fn form(text: &str, entry: &Entry) -> Form {
    if entry.value.as_table().is_none() {
        return Form::Value;
    }
    match text.as_bytes().get(entry.value.span.start as usize) {
        Some(b'[') => Form::Header,
        Some(b'{') => Form::Inline,
        _ => Form::Implied,
    }
}

/// The places from the first character of a key to the last one of its value that an entry consists of, and the
/// headers. For a key with dots, only its last part counts.
pub fn statements(text: &str, entry: &Entry, into: &mut Vec<Range<usize>>) {
    let form = form(text, entry);
    match form {
        Form::Value | Form::Inline => {
            into.push(range(entry.span).start..range(entry.value.span).end);
        }
        Form::Header => into.push(range(entry.value.span)),
        Form::Implied => {}
    }
    if let (Form::Header | Form::Implied, Some(table)) = (form, entry.value.as_table()) {
        for entry in &table.entries {
            statements(text, entry, into);
        }
    }
}

/// The whole lines from the first to the last statement of an entry.
pub fn lines(text: &str, entry: &Entry) -> Option<Range<usize>> {
    let mut places = Vec::new();
    statements(text, entry, &mut places);
    let start = places.iter().map(|part| part.start).min()?;
    let end = places.iter().map(|part| part.end).max()?;
    Some(line_start(text, start)..line_end(text, end))
}

/// Where a section was taken out, one empty line stays between its neighbours, and none at the end.
pub fn close_gap(text: &mut String, at: usize) {
    let is_after_gap = {
        let before = &text[..at];
        let line = before.strip_suffix('\n').unwrap_or(before);
        before.is_empty() || line.is_empty() || line.ends_with('\n') || line.ends_with("\n\r")
    };
    if is_after_gap {
        let rest = text[at..].trim_start_matches(['\r', '\n']).len();
        let end = text.len() - rest;
        text.replace_range(at..end, "");
    }
    if text[at..].is_empty() {
        let line_break = if text.ends_with("\r\n") { "\r\n" } else { "\n" };
        let len = text.trim_end_matches(['\r', '\n']).len();
        text.truncate(len);
        if !text.is_empty() {
            text.push_str(line_break);
        }
    }
}

/// Where the line of a place begins.
pub fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |end| end + 1)
}

/// After the line break of the line of a place.
pub fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |len| at + len + 1)
}

/// The text with something else at a place.
pub fn replaced(text: &str, range: Range<usize>, by: &str) -> String {
    [&text[..range.start], by, &text[range.end..]].concat()
}

/// The place of a span in the text.
pub fn range(span: Span) -> Range<usize> {
    span.start as usize..span.end as usize
}
