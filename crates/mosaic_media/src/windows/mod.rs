//! What the parts for Windows have in common.

pub(crate) mod com;

/// A text as Windows wants it.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .filter(|unit| *unit != 0)
        .chain([0])
        .collect()
}
