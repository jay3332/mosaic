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

    /// `enum Level = uint8 { … }`: the type of the numbers stands behind a `:`.
    pub(in super::super) fn number_type_after_equals(&mut self) {
        if !self.nth(1).is_name() || self.nth(2) != T::LBrace || self.nth_token(1).newline_before {
            return;
        }
        let sign = self.tok.span;
        let gap = self.edit(self.prev.span.end, sign.end, ":");
        self.report(
            Diagnostic::error(
                "syntax.expected",
                sign,
                "the type of the numbers of an enum stands behind a `:`",
            )
            .fix_edits(FixStatus::Certain, "write `:`", vec![gap]),
        );
        self.tok.kind = T::Colon;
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
