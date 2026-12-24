//! Habits from other languages.
//!
//! People and models bring the syntax they know. Where the meaning is clear, the parser reports it once, offers the
//! exact edit, and continues with the tree the fixed program would have.

mod arm;
mod block;
mod decl;
mod expr;
mod func;
mod import;
mod loops;
mod stmt;
mod types;
mod view;

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus, Span};

pub(super) use block::Stray;

use super::Parser;
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// Reports that `span` holds another language's word for `better`.
    #[cold]
    pub(super) fn keyword_mistake(&mut self, span: Span, better: &str) {
        let word = self.slice(span);
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                span,
                format!("`{word}` is written `{better}`"),
            )
            .fix(
                FixStatus::Certain,
                format!("write `{better}`"),
                span,
                better,
            ),
        );
    }

    /// At a name in front of another: reads a misspelled keyword as the one from `words` it resembles.
    #[cold]
    pub(super) fn misspelled(&mut self, words: &[T]) -> bool {
        let word = self.word();
        if !self.same_line_name(1) || word.len() < 3 {
            return false;
        }
        // `closest` takes a while, and allows this much difference at most.
        let limit = (word.len() / 3).max(1);
        let known = words
            .iter()
            .filter_map(|w| w.text())
            .filter(|w| w.len().abs_diff(word.len()) <= limit);
        let Some(better) = closest(word, known) else {
            return false;
        };
        self.read_as(T::of_word(better));
        true
    }

    /// Reports the current token as another word for `kind` and reads it as `kind`.
    #[cold]
    pub(super) fn read_as(&mut self, kind: T) {
        self.keyword_mistake(self.tok.span, kind.text().unwrap_or_default());
        self.tok.kind = kind;
    }

    /// Reports the current word as meaningless and passes over it. The fix removes it with the space after it.
    #[cold]
    pub(super) fn drop_word(&mut self, code: &'static str, message: String, note: Option<&str>) {
        let span = self.tok.span;
        let end = self.nth_token(1).span.start.max(span.end);
        let edit = self.edit(span.start, end, "");
        let mut diagnostic = Diagnostic::error(code, span, message).fix_edits(
            FixStatus::Certain,
            format!("remove `{}`", self.word()),
            vec![edit],
        );
        if let Some(note) = note {
            diagnostic = diagnostic.note(note);
        }
        self.report(diagnostic);
        let newline = self.tok.newline_before;
        self.bump();
        // What follows now starts the line.
        self.tok.newline_before |= newline;
    }

    /// A hard keyword where a name belongs.
    #[cold]
    pub(super) fn reserved_name(&mut self) -> crate::ast::Ident {
        let span = self.tok.span;
        let word = self.word();
        self.report(
            Diagnostic::error(
                "syntax.reserved",
                span,
                format!("`{word}` is a keyword and can't be a name"),
            )
            .fix(
                FixStatus::Likely,
                format!("write `{word}_`"),
                span.at_end(),
                "_",
            ),
        );
        self.ident()
    }

    /// `,` between things that are separated by line breaks. Repeated in one block, it is one mistake.
    #[cold]
    pub(super) fn odd_comma(&mut self, group: usize, message: &str) {
        let span = self.tok.span;
        let glued = self.nth_token(1).span.start == span.end;
        let edit = self.edit(span.start, span.end, if glued { " " } else { "" });
        self.grouped(
            group,
            Diagnostic::error("syntax.separator", span, message).fix_edits(
                FixStatus::Certain,
                "remove the commas",
                vec![edit],
            ),
        );
        self.bump();
    }
}
