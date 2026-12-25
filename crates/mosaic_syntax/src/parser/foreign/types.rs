//! What is inside enums, traits and structs in other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::func::Modifiers;
use super::super::naming::Case;
use crate::ast::{CasePart, Func};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `if let x: int = a`, `for x: int in b` and `case x: int => c`, at the `:`, where `next` is what comes after the
    /// type.
    #[inline]
    pub(in super::super) fn type_in_pattern(&mut self, next: T) {
        if self.at(T::Colon) {
            self.drop_type(next);
        }
    }

    #[cold]
    fn drop_type(&mut self, next: T) {
        let end = self.scan_type(self.pos + 1, 0);
        let Some(end) = end.filter(|end| self.tokens[*end].kind == next) else {
            return;
        };
        let span = self.tok.span.to(self.tokens[end - 1].span);
        self.report(
            Diagnostic::error(
                "syntax.type",
                span,
                "a name in a pattern has the type of what it stands for, so none is written",
            )
            // C++ and Scala convert the value or ask for its type there.
            .fix(FixStatus::Likely, "remove the type", span, ""),
        );
        while self.pos < end {
            self.bump();
        }
    }

    /// `enum class E`, at `class`.
    pub(in super::super) fn enum_class(&mut self) {
        if self.word_in(&["class", "struct"]) && self.same_line_name(1) {
            let message = format!("`enum` stands alone, without `{}`", self.word());
            self.drop_word("syntax.keyword", message, None);
        }
    }

    /// `case a, b`, at `,`.
    #[cold]
    pub(in super::super) fn several_cases(&mut self, group: usize) {
        let span = self.tok.span;
        let next = self.nth_token(1);
        let text = if next.span.start == span.end {
            " case "
        } else {
            " case"
        };
        let edit = self.edit(span.start, span.end, text);
        self.grouped(
            group,
            Diagnostic::error("syntax.case", span, "each `case` declares one case").fix_edits(
                FixStatus::Certain,
                "write `case` before each",
                vec![edit],
            ),
        );
        self.bump();
    }

    /// `indirect case node(Tree)`, from Swift.
    #[cold]
    pub(in super::super) fn indirect_case(&mut self) {
        let message = "there is no `indirect`; every enum can hold itself".to_owned();
        self.drop_word("syntax.modifier", message, None);
    }

    /// At a name in an enum: false for `size: int` and `final int size`, which declare something else.
    pub(in super::super) fn ends_case_name(&self) -> bool {
        let next = self.nth_token(1);
        !matches!(next.kind, T::Colon | T::Dot) && (next.newline_before || !next.kind.is_word())
    }

    /// `red` instead of `case red`.
    #[cold]
    pub(in super::super) fn missing_case_word(&mut self, group: usize) {
        let span = self.tok.span;
        self.grouped(
            group,
            Diagnostic::error(
                "syntax.case",
                span,
                "each case of an enum starts with `case`",
            )
            .fix(FixStatus::Certain, "add `case`", span.at_start(), "case "),
        );
    }

    /// The `,` after a case without `case`.
    #[cold]
    pub(in super::super) fn comma_after_case(&mut self, group: usize) {
        let span = self.tok.span;
        self.grouped(
            group,
            Diagnostic::error("syntax.case", span, "cases are separated by line breaks").fix(
                FixStatus::Certain,
                "remove the commas",
                span,
                "",
            ),
        );
        self.bump();
    }

    /// `circle { radius: float }`, from Rust, at `{`.
    #[cold]
    pub(in super::super) fn braces_payload(&mut self) -> Vec<CasePart> {
        let from = self.prev.span.end;
        let open = self.tok.span;
        let payload = self.list("a name and type", |p| {
            if !(p.tok.kind.is_name() && p.nth(1) == T::Colon) {
                return None;
            }
            let name = p.ident();
            p.declare(name, Case::Snake, "payload");
            p.bump();
            Some(CasePart {
                name: Some(name),
                ty: p.ty_after("`:`"),
                default: None,
            })
        });
        if self.prev.kind == T::RBrace {
            let close = self.prev.span;
            let edits = vec![
                self.edit(from, open.end, "("),
                self.edit(close.start, close.end, ")"),
            ];
            self.report(
                Diagnostic::error(
                    "syntax.payload",
                    open,
                    "what a case carries goes in parentheses: `case circle(radius: float)`",
                )
                .fix_edits(FixStatus::Certain, "use parentheses", edits),
            );
        }
        payload
    }

    /// `case a = 1`, at `=`.
    #[cold]
    pub(in super::super) fn raw_value(&mut self) {
        let from = self.prev.span.end;
        let span = self.tok.span;
        self.bump();
        self.beside(|p| p.expr_after("`=`"));
        let edit = self.edit(from, self.prev.span.end, "");
        self.report(
            Diagnostic::error(
                "syntax.case",
                span,
                "a case stands for itself and has no other value",
            )
            .note("Add a `computed` that matches on `self` to give each case a number or text.")
            .fix_edits(FixStatus::Likely, "remove the value", vec![edit]),
        );
    }

    /// A member of a trait that is not a function: `area(): float` or `name: string`, from TypeScript.
    #[cold]
    pub(in super::super) fn trait_member(&mut self, funcs: &mut Vec<Func>, docs: Option<String>) {
        let span = self.tok.span;
        if self.nth(1) == T::LParen {
            self.report(
                Diagnostic::error("syntax.keyword", span, "a function starts with `func`").fix(
                    FixStatus::Certain,
                    "add `func`",
                    span.at_start(),
                    "func ",
                ),
            );
            // As if `func` were in front of it.
            self.tok.newline_before = false;
            funcs.push(self.func_after_word(docs, Modifiers::default(), span.start));
        } else {
            self.structural(|p| {
                // In `computed label: string`, the name is the second word.
                let second = p.nth_token(1);
                let has_two = second.kind.is_name() && !second.newline_before;
                let name = p.nth_word(usize::from(has_two));
                Diagnostic::error("syntax.misplaced", span, "a trait lists functions only")
                    .note(format!("Ask for a value with `func {name}() -> T`."))
            });
            self.bump();
            self.skip_line();
        }
    }
}
