//! Parts of components and tests under the names that other libraries give them.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use super::super::naming::to_snake;
use crate::ast::{Expr, ExprKind, Ident, Test};
use crate::token::TokenKind as T;

/// What runs when a view appears.
const APPEARS: &[&str] = &[
    "on_mount",
    "on_mounted",
    "mounted",
    "on_appear",
    "on_create",
];

/// What runs when it leaves.
const LEAVES: &[&str] = &[
    "unmount",
    "unmounted",
    "on_unmount",
    "on_unmounted",
    "on_destroy",
    "on_disappear",
    "on_cleanup",
    "cleanup",
    "dispose",
];

/// What runs again when something that it has read changes.
const EFFECTS: &[&str] = &[
    "effect",
    "use_effect",
    "create_effect",
    "watch_effect",
    "watch",
];

impl Parser<'_> {
    // Members.

    /// `onMount { … }`, `unmount { … }`, `effect { … }` and `watch { … }`, at the word, which is read as `mount`.
    #[cold]
    pub(in super::super) fn foreign_mount(&mut self) {
        let word = self.tok.span;
        let text = to_snake(self.word());
        let is_one_of = |words: &[&str]| words.contains(&text.as_str());
        let error = |message| Diagnostic::error("syntax.keyword", word, message);
        let diagnostic = if is_one_of(APPEARS) {
            error("what happens when a view appears stands in `mount { … }`").fix(
                FixStatus::Likely,
                "write `mount`",
                word,
                "mount",
            )
        } else if is_one_of(LEAVES) {
            let diagnostic = error("what happens when a view leaves is a `defer` in its `mount`");
            match self.pair(self.pos + 1) {
                Some(close) => {
                    let close = self.tokens[close].span.end;
                    let edits = vec![
                        self.edit(word.start, word.end, "mount { defer"),
                        self.edit(close, close, " }"),
                    ];
                    let title = "write `mount { defer { … } }`";
                    diagnostic.fix_edits(FixStatus::Likely, title, edits)
                }
                None => diagnostic,
            }
        } else if is_one_of(EFFECTS) {
            error("`watch` names the value that it follows: `watch value { … }`")
                .note("`mount { … }` runs when the view appears, and what follows from other values is a `computed`.")
        } else {
            return;
        };
        self.report(diagnostic);
        self.tok.kind = T::Mount;
    }

    /// `watch n (new, old) { … }`, from Vue, where `value` is `n(new, old)`.
    #[inline(never)]
    pub(in super::super) fn without_old_value(&mut self, mut value: Expr) -> Expr {
        let ExprKind::Call(call) = &mut value.kind else {
            return value;
        };
        let args = call.args.as_deref().unwrap_or_default();
        let names: Vec<&str> = args.iter().map(|arg| self.slice(arg.span)).collect();
        let is_old = |name: &&str| to_snake(name).starts_with("old") || name.starts_with("prev");
        let [_, second] = names[..] else {
            return value;
        };
        if !is_old(&second) {
            return value;
        }
        let (callee, span) = (call.callee.span, value.span);
        let message = format!(
            "the block of a `watch` has no parameters; `{}` has its new value in it",
            self.slice(callee)
        );
        self.report(
            Diagnostic::error("syntax.expected", Span::new(self.file, callee.end, span.end), message)
                .note("A `state` can keep the old one: the block uses it and then gives it the new value."),
        );
        match value.kind {
            ExprKind::Call(call) => call.callee,
            _ => value,
        }
    }

    /// `consume { a, b }`, behind the word.
    #[cold]
    pub(in super::super) fn consumed_in_braces(&mut self) -> Vec<Ident> {
        let open = self.tok.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.expected",
            open,
            "the names stand right behind `consume`, without braces",
        );
        let close = self.pair(self.pos).unwrap_or(self.pos);
        let inside = self.tokens[self.pos..close].get(1..).unwrap_or_default();
        let is_list = inside.len() % 2 == 1
            && inside.iter().enumerate().all(|(i, t)| match i % 2 {
                0 => t.kind.is_name(),
                _ => t.kind == T::Comma,
            });
        if let (true, [first, ..], [.., last]) = (is_list, inside, inside) {
            let edits = vec![
                self.edit(open.start, first.span.start, ""),
                self.edit(last.span.end, self.tokens[close].span.end, ""),
            ];
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "remove the braces", edits);
        }
        self.report(diagnostic);
        if !is_list {
            self.skip_one();
            return Vec::new();
        }
        let mut names = Vec::new();
        while self.pos < close {
            self.bump();
            names.push(self.ident());
        }
        self.bump();
        names
    }

    /// `consume store as s`, at `as`.
    #[cold]
    pub(in super::super) fn consumed_as(&mut self) {
        let start = self.prev.span.end;
        let word = self.tok.span;
        self.bump();
        self.bump();
        let edit = self.edit(start, self.prev.span.end, "");
        self.report(
            Diagnostic::error(
                "syntax.expected",
                word.to(self.prev.span),
                "what is consumed keeps its name, so there is no `as` here",
            )
            .fix_edits(FixStatus::Likely, "remove it", vec![edit]),
        );
    }

    /// Whether an `await` stands on this line before the current token.
    #[cold]
    pub(in super::super) fn awaits_on_line(&self) -> bool {
        let before = &self.tokens[..self.pos];
        let start = before.iter().rposition(|t| t.newline_before);
        let line = &before[start.unwrap_or(0)..];
        line.iter().any(|t| t.kind == T::Await)
    }

    // Tests.

    /// `with { Fake() }`, behind the name.
    #[cold]
    pub(in super::super) fn nameless_service(&mut self, name: Ident) {
        self.report(Diagnostic::error(
            "syntax.expected",
            name.span,
            format!(
                "what takes the place of a service stands behind its name: `with {{ store: {}() }}`",
                name.name
            ),
        ));
        self.skip_one();
    }

    /// At `test`, `it` or `describe`: whether this is written as in JavaScript.
    pub(in super::super) fn at_test_call(&mut self) -> bool {
        let has_dot = self.nth(1) == T::Dot;
        let at = self.pos + if has_dot { 3 } else { 1 };
        let kind = |at: usize| self.tokens.get(at).map_or(T::Eof, |t| t.kind);
        if has_dot && kind(at) == T::Str {
            // `test.skip "a" { … }`
            return true;
        }
        if kind(at) != T::LParen || kind(at + 1) != T::Str {
            return false;
        }
        let has_block = self.arrow_block(at + 2).is_some();
        has_block
            || self.pair(at).is_some_and(|close| {
                let after = self.tokens[close + 1];
                after.kind == T::LBrace && !after.newline_before
            })
    }

    /// Where the block of `, () => { … }` begins, if this stands at `at`.
    fn arrow_block(&self, at: usize) -> Option<usize> {
        let kind = |n: usize| self.tokens.get(at + n).map_or(T::Eof, |t| t.kind);
        let first = if kind(1) == T::Async { 2 } else { 1 };
        let arrow = [T::LParen, T::RParen, T::FatArrow, T::LBrace];
        let is_arrow = arrow.iter().enumerate().all(|(i, k)| kind(first + i) == *k);
        (kind(0) == T::Comma && is_arrow).then_some(at + first + 3)
    }

    /// `test("a") { … }`, `it("a", () => { … })` and `test.skip "a" { … }`, at the word. `None` for a group of tests.
    #[cold]
    pub(in super::super) fn test_call(&mut self) -> Option<Test> {
        let word = self.tok.span;
        let is_group = matches!(self.word(), "describe" | "suite");
        self.bump();
        if is_group {
            let group = self.nth_word(1).trim_matches(['"', '\'']);
            let message = "tests have no groups; each of them has a name of its own";
            self.report(
                Diagnostic::error("syntax.keyword", word, message)
                    .note(format!("For example `test \"{group}: …\" {{ … }}`.")),
            );
            self.skip_one();
            if self.at(T::LBrace) {
                self.skip_one();
            }
            return None;
        }
        // Without `.skip` the test runs, so somebody has to look at it.
        let has_dot = self.eat(T::Dot);
        let (status, message) = if has_dot {
            self.bump();
            let message = "a test always runs, or never if it stands in a comment";
            (FixStatus::Likely, message)
        } else {
            let message = "a test is written `test \"name\" { … }`";
            (FixStatus::Certain, message)
        };
        let span = self.span_from(word.start);
        let close = if self.at(T::LParen) {
            self.pair(self.pos)
        } else {
            None
        };
        if close.is_some() {
            self.bump();
        }
        let mut edits = vec![self.edit(word.start, self.tok.span.start, "test ")];
        let name = self.str_lit("the name of the test in quotes");
        let block = self.arrow_block(self.pos);
        if let Some(close) = close {
            let end = self.prev.span.end;
            // `)` or `, () =>`
            for _ in self.pos..block.unwrap_or(self.pos + 1) {
                self.bump();
            }
            edits.push(self.edit(end, self.tok.span.start, " "));
            if block.is_some() {
                let before = self.tokens[close - 1].span.end;
                edits.push(self.edit(before, self.tokens[close].span.end, ""));
            }
        }
        let mut diagnostic = Diagnostic::error("syntax.keyword", span, message);
        if has_dot {
            diagnostic = diagnostic.note(
                "`mosaic test` can take a part of a name, and runs only the tests that have it.",
            );
        }
        self.report(diagnostic.fix_edits(status, "write `test \"name\" { … }`", edits));
        let body = self.test_block();
        if block.is_some() {
            self.eat(T::RParen);
        }
        Some(Test {
            name,
            with: Vec::new(),
            body,
        })
    }
}
