//! Changing parts of the text of a program.

use mosaic_base::Span;

/// New text in the place of a part of the old one.
pub struct Edit {
    from: usize,
    to: usize,
    text: String,
}

impl Edit {
    pub fn replace(span: Span, text: String) -> Self {
        Self {
            from: span.start as usize,
            to: span.end as usize,
            text,
        }
    }
}

/// A text after edits, which stand in the order of the text.
pub fn edited(text: &str, edits: Vec<Edit>) -> String {
    let (mut out, mut done) = (String::new(), 0);
    for edit in edits {
        out.push_str(&text[done..edit.from]);
        out.push_str(&edit.text);
        done = edit.to;
    }
    out.push_str(&text[done..]);
    out
}
