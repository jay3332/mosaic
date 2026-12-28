//! `@allow(code, "why")` in front of a declaration, a member, a statement or a view.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};

use super::Parser;
use crate::ast::{Annotation, AnnotationPart, Ident};
use crate::token::TokenKind as T;

/// The names behind an `@`. Everything else there comes from another language.
const NAMES: [&str; 1] = ["allow"];

/// What stands between the parentheses.
const PART: &str = "a name such as `layout.overflow`, or a text";

/// What an annotation can be about.
pub(super) const PLACE: &str =
    "`@allow` stands in front of a declaration, a member, a statement or a view";

/// Annotations whose declaration follows.
#[derive(Clone, Copy)]
pub(super) struct Before {
    /// The number of the first one.
    first: usize,
    /// The token after them.
    pos: usize,
}

impl Parser<'_> {
    /// The annotations that stand here. What they belong to is known when it has been read: see [`Self::annotated`].
    #[inline]
    pub(super) fn annotations(&mut self) -> Option<Before> {
        (self.at(T::AtSign) && self.is_annotation()).then(|| self.some_annotations())
    }

    pub(super) fn is_annotation(&self) -> bool {
        let name = self.nth_token(1);
        name.kind == T::Ident && NAMES.contains(&self.slice(name.span))
    }

    #[cold]
    fn some_annotations(&mut self) -> Before {
        let first = self.annotations.len();
        while self.at(T::AtSign) && self.is_annotation() {
            // The text about the declaration can stand above them.
            let docs = self.docs();
            self.annotation();
            self.kept_docs = docs;
        }
        Before {
            first,
            pos: self.pos,
        }
    }

    /// An annotation in front of a value, or behind a word that belongs to a declaration.
    #[cold]
    pub(super) fn misplaced_annotation(&mut self) {
        self.annotation();
        // It isn't about anything, so it doesn't count.
        if let Some(annotation) = self.annotations.pop() {
            let gap = annotation.span.to(self.tok.span.at_start());
            self.report(
                Diagnostic::error("syntax.attribute", annotation.span, PLACE).fix(
                    FixStatus::Likely,
                    "remove it",
                    gap,
                    "",
                ),
            );
        }
    }

    fn annotation(&mut self) {
        let start = self.tok.span.start;
        self.bump();
        self.close_gap("`@` and its name stand together");
        let name = self.ident();
        let mut parts = Vec::new();
        if self.at(T::LParen) && self.same_line() {
            self.close_gap("the name and its `(` stand together");
            parts = self.list(PART, Self::annotation_part);
        }
        self.annotations.push(Annotation {
            span: self.span_from(start),
            name,
            parts,
            covers: Vec::new(),
        });
    }

    fn annotation_part(&mut self) -> Option<AnnotationPart> {
        if matches!(self.tok.kind, T::Str | T::StrStart) {
            return Some(AnnotationPart::Text(self.str_lit("the reason")));
        }
        if !self.tok.kind.is_word() {
            return None;
        }
        let start = self.tok.span.start;
        let mut name = self.slice(self.tok.span).to_owned();
        self.bump();
        // Spaces and comments between the words don't belong to the name.
        while self.at(T::Dot) && self.nth(1).is_word() {
            self.bump();
            name.push('.');
            name.push_str(self.slice(self.tok.span));
            self.bump();
        }
        let span = self.span_from(start);
        let name = Symbol::new(&name);
        Some(AnnotationPart::Name(Ident { name, span }))
    }

    /// Reports a space before the current token, where none may be.
    fn close_gap(&mut self, message: &str) {
        if self.touching() {
            return;
        }
        let gap = Span::new(self.file, self.prev.span.end, self.tok.span.start);
        self.report(Diagnostic::error("syntax.attribute", gap, message).fix(
            FixStatus::Certain,
            "remove the space",
            gap,
            "",
        ));
    }

    /// What `before` belongs to ends with the last token.
    #[inline]
    pub(super) fn annotated(&mut self, before: Option<Before>) {
        if let Some(before) = before {
            self.cover(before);
        }
    }

    /// An annotation is about what follows it, but not about what stands in braces there.
    #[cold]
    fn cover(&mut self, before: Before) {
        self.kept_docs = None;
        let mut covers = Vec::new();
        let mut depth = 0;
        let mut from = None;
        let mut last = Span::default();
        for token in &self.tokens[before.pos..self.pos.max(before.pos)] {
            if token.kind == T::RBrace {
                depth -= 1;
            }
            if depth == 0 {
                from = from.or(Some(token.span));
                last = token.span;
            }
            if token.kind == T::LBrace {
                covers.extend(from.take().map(|from: Span| from.to(token.span)));
                depth += 1;
            }
        }
        covers.extend(from.map(|from| from.to(last)));
        for annotation in &mut self.annotations[before.first..] {
            // Those of what is inside have theirs already.
            if annotation.covers.is_empty()
                && annotation.span.end <= self.tokens[before.pos].span.start
            {
                annotation.covers.clone_from(&covers);
            }
        }
    }
}
