//! Changing the text of programs, word by word.

use mosaic_base::{FileId, Span};
use mosaic_syntax::token::Token;

/// The words of a text.
pub struct Tokens<'t> {
    text: &'t str,
    all: Vec<Token>,
}

impl<'t> Tokens<'t> {
    pub fn of(file: FileId, text: &'t str) -> Self {
        Self {
            text,
            all: mosaic_syntax::lexer::lex(file, text).tokens,
        }
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    /// A word, or nothing after the last one.
    pub fn word(&self, i: usize) -> &'t str {
        self.all.get(i).map_or("", |t| {
            &self.text[t.span.start as usize..t.span.end as usize]
        })
    }

    pub fn span(&self, i: usize) -> Span {
        self.all[i].span
    }

    /// The bracket that belongs to the one at `open`, or the last word.
    pub fn end_of(&self, open: usize) -> usize {
        let mut depth = 0;
        for i in open..self.len() {
            match self.word(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return i;
            }
        }
        self.len() - 1
    }
}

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

/// Gives functions other names: where they are declared, and where they are called without anything before the name.
pub fn renamed(text: &str, name: impl Fn(&str) -> Option<String>) -> String {
    let tokens = Tokens::of(FileId(0), text);
    let mut edits = Vec::new();
    for i in 0..tokens.len() {
        if tokens.word(i + 1) == "(" && (i == 0 || tokens.word(i - 1) != ".") {
            edits.extend(name(tokens.word(i)).map(|new| Edit::replace(tokens.span(i), new)));
        }
    }
    edited(text, edits)
}

/// Puts expressions in the place of names that stand alone, as a call does with parameters.
pub fn substituted(text: &str, values: &[(String, String)]) -> String {
    let tokens = Tokens::of(FileId(0), text);
    let mut edits = Vec::new();
    for i in 0..tokens.len() {
        // `name:` is the label of an argument, and `.name` a part of something else.
        let is_other = (i > 0 && tokens.word(i - 1) == ".")
            || (tokens.word(i + 1) == ":" && matches!(tokens.word(i.wrapping_sub(1)), "(" | ","));
        let value = values
            .iter()
            .find(|(name, _)| !is_other && *name == tokens.word(i));
        edits.extend(value.map(|(_, value)| Edit::replace(tokens.span(i), format!("({value})"))));
    }
    edited(text, edits)
}
