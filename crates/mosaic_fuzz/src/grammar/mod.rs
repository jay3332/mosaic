//! The grammar of the specification, run as it is written: a recognizer that says whether a text is
//! a program, and a writer of random programs and texts that are almost programs.
//!
//! The productions are read from the chapters, so the recognizer changes with them.
//! `spec/check_grammar.py` does the same; this one is fast enough for hundreds of thousands of
//! texts.

mod engine;
mod lexer;
mod notation;
mod random;
mod texts;

pub use engine::Grammar;
pub use lexer::{HARD, Kind, SYMBOLS, Token, Wrong, tokens};
pub use notation::{Node, productions};
pub use random::{Damage, Writer, damaged};
pub use texts::Texts;

/// The chapters of the specification, in their Typst source.
pub const CHAPTERS: [&str; 20] = [
    include_str!("../../../../spec/src/chapters/01-introduction.typ"),
    include_str!("../../../../spec/src/chapters/02-lexical.typ"),
    include_str!("../../../../spec/src/chapters/03-grammar.typ"),
    include_str!("../../../../spec/src/chapters/04-types.typ"),
    include_str!("../../../../spec/src/chapters/05-expressions.typ"),
    include_str!("../../../../spec/src/chapters/06-statements.typ"),
    include_str!("../../../../spec/src/chapters/07-declarations.typ"),
    include_str!("../../../../spec/src/chapters/08-components.typ"),
    include_str!("../../../../spec/src/chapters/09-views.typ"),
    include_str!("../../../../spec/src/chapters/10-style.typ"),
    include_str!("../../../../spec/src/chapters/11-layout.typ"),
    include_str!("../../../../spec/src/chapters/12-text.typ"),
    include_str!("../../../../spec/src/chapters/13-input.typ"),
    include_str!("../../../../spec/src/chapters/14-execution.typ"),
    include_str!("../../../../spec/src/chapters/15-async.typ"),
    include_str!("../../../../spec/src/chapters/16-specs.typ"),
    include_str!("../../../../spec/src/chapters/17-kernels.typ"),
    include_str!("../../../../spec/src/chapters/18-interop.typ"),
    include_str!("../../../../spec/src/chapters/19-tests.typ"),
    include_str!("../../../../spec/src/chapters/20-apps.typ"),
];

/// The chapter with the grammar.
pub const CHAPTER: &str = CHAPTERS[2];

/// The programs in the specification that are right.
pub fn examples() -> Vec<String> {
    let mut all = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in CHAPTERS.iter().flat_map(|chapter| chapter.lines()) {
        match &mut block {
            None if line.trim_end().ends_with("```mosaic") => block = Some(Vec::new()),
            None => {}
            Some(_) if line.trim_start().starts_with("```") => {
                let lines = block.take().expect("a block is open");
                let indent = lines
                    .iter()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.len() - l.trim_start().len())
                    .min();
                all.push(
                    lines
                        .iter()
                        .map(|l| format!("{}\n", l.get(indent.unwrap_or(0)..).unwrap_or_default()))
                        .collect(),
                );
            }
            Some(lines) => lines.push(line),
        }
    }
    all
}

#[cfg(test)]
mod tests;
