//! What is inside enums, traits and structs in other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::func::Modifiers;
use super::super::naming::Case;
use crate::ast::{CasePart, Func};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `enum class E`, at `class`.
    pub(in super::super) fn enum_class(&mut self) {
        if self.word_in(&["class", "struct"]) && self.same_line_name(1) {
            let message = format!("`enum` stands alone, without `{}`", self.word());
            self.drop_word("syntax.keyword", message, None);
        }
    }

    /// Whether the name of another case follows a `,`, and not a member such as `computed a: int = 1`.
    pub(in super::super) fn at_case_name(&self) -> bool {
        let next = self.nth_token(1);
        let is_member = next.kind.is_word() && next.kind != T::Case && !next.newline_before;
        self.tok.kind.is_name() && !is_member
    }

    /// `red` instead of `case red`, also after the `,` of `case green, red`.
    #[cold]
    pub(in super::super) fn missing_case_word(&mut self, group: usize, message: &str) {
        let span = self.tok.span;
        let text = if self.prev.kind == T::Comma && self.prev.span.end == span.start {
            " case "
        } else {
            "case "
        };
        self.grouped(
            group,
            Diagnostic::error("syntax.case", span, message).fix(
                FixStatus::Certain,
                "add `case`",
                span.at_start(),
                text,
            ),
        );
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
