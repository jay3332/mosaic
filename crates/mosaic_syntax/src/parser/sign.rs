//! Functions that are called with a sign: `func +(other: Money) -> Money`, and what other languages write for them.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::Parser;
use crate::ast::{Func, FuncBody, Ident, is_sign};
use crate::token::TokenKind as T;

/// What Python calls the functions for signs, and Kotlin those with `operator` in front.
const NAMES: &[(&str, &str)] = &[
    ("__add__", "+"),
    ("__and__", "&"),
    ("__eq__", "=="),
    ("__floordiv__", "/"),
    ("__ge__", ">="),
    ("__gt__", ">"),
    ("__iadd__", "+="),
    ("__imul__", "*="),
    ("__invert__", "!"),
    ("__isub__", "-="),
    ("__itruediv__", "/="),
    ("__le__", "<="),
    ("__lshift__", "<<"),
    ("__lt__", "<"),
    ("__mod__", "%"),
    ("__mul__", "*"),
    ("__ne__", "!="),
    ("__neg__", "-"),
    ("__or__", "|"),
    ("__rshift__", ">>"),
    ("__sub__", "-"),
    ("__truediv__", "/"),
    ("__xor__", "^"),
    ("compareTo", "<"),
    ("compare_to", "<"),
    ("div", "/"),
    ("divAssign", "/="),
    ("equals", "=="),
    ("minus", "-"),
    ("minusAssign", "-="),
    ("not", "!"),
    ("plus", "+"),
    ("plusAssign", "+="),
    ("rem", "%"),
    ("times", "*"),
    ("timesAssign", "*="),
    ("unaryMinus", "-"),
    ("unary_minus", "-"),
];

const HOW: &str =
    "an operator is a function with the sign as its name: `func +(other: Money) -> Money`";

fn sign_named(word: &str) -> Option<&'static str> {
    let found = NAMES.iter().find(|(name, _)| *name == word);
    found.map(|(_, sign)| *sign)
}

/// Tokens that signs are made of, also those of other languages and those that can't be defined.
fn is_part(kind: T) -> bool {
    matches!(
        kind,
        T::DotDot
            | T::DotDotLt
            | T::Question
            | T::QuestionDot
            | T::QuestionQuestion
            | T::Eq
            | T::EqEq
            | T::Not
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Shl
            | T::ShlEq
            | T::Gt
            | T::Ge
            | T::Plus
            | T::PlusEq
            | T::Minus
            | T::MinusEq
            | T::Star
            | T::StarEq
            | T::Slash
            | T::SlashEq
            | T::Percent
            | T::PercentEq
            | T::Amp
            | T::AmpEq
            | T::AmpAmp
            | T::Pipe
            | T::PipeEq
            | T::PipePipe
            | T::Caret
            | T::CaretEq
            | T::LBracket
            | T::RBracket
    )
}

impl Parser<'_> {
    /// Whether the token `n` after the current one can name a function: a name or a sign.
    pub(super) fn names_func(&self, n: usize) -> bool {
        let kind = self.nth(n);
        kind.is_name() || kind.text().is_some_and(is_sign)
    }

    /// The sign after `func`. One that can't be defined is reported, and gives a missing name.
    pub(super) fn sign_name(&mut self) -> Option<Ident> {
        if !self.same_line() || !is_part(self.tok.kind) {
            return None;
        }
        // `>>`, `[]` and `**` are several tokens that touch.
        let mut count = 1;
        while is_part(self.nth(count))
            && self.nth_token(count).span.start == self.nth_token(count - 1).span.end
        {
            count += 1;
        }
        let first = self.tok;
        // `func +<T>(…)`: the name ends at the `<`.
        let is_generic = self.nth(1) == T::Lt && self.nth(2).is_name();
        if (count == 1 || is_generic)
            && let Some(text) = first.kind.text().filter(|text| is_sign(text))
        {
            self.bump();
            return Some(Ident {
                name: self.names.get(text),
                span: first.span,
            });
        }
        if self.nth(count) != T::LParen {
            return None;
        }
        let span = first.span.to(self.nth_token(count - 1).span);
        self.no_such_sign(self.slice(span), span);
        for _ in 0..count {
            self.bump();
        }
        Some(self.missing_ident())
    }

    /// Reports a sign that no function can have.
    #[cold]
    fn no_such_sign(&mut self, sign: &str, span: Span) {
        let changes = sign.strip_suffix('=').filter(|sign| is_sign(sign));
        let (message, note) = match sign {
            "==" | "!=" | "===" | "!==" => (
                format!("`{sign}` can't be defined: two values are equal if all their parts are"),
                "Keep each value in one form, such as 1.50 as 15 with one place, and `==` is right."
                    .to_owned(),
            ),
            "<" | "<=" | ">" | ">=" | "<=>" => (
                format!("`{sign}` can't be defined: it comes from the trait `Comparable`"),
                "`extend Money: Comparable { func compare(other: Money) -> Order = … }` gives a `Money` all of `<`, `<=`, `>` and `>=`."
                    .to_owned(),
            ),
            _ if let Some(of) = changes => (
                format!("`{sign}` can't be defined, because it follows from `{of}`"),
                format!("`a {sign} b` is `a = a {of} b`."),
            ),
            _ => (
                format!("`{sign}` can't be defined"),
                "Give the function a name.".to_owned(),
            ),
        };
        self.report(Diagnostic::error("operator.sign", span, message).note(note));
    }

    /// `__add__` from Python, and `plus` after the `operator` of Kotlin, at the name after `func`.
    pub(super) fn sign_by_name(&mut self) -> Option<Ident> {
        let span = self.tok.span;
        let is_known = self.recovery.operator == Some(span.start);
        if !is_known && !(self.in_type && self.word().starts_with("__")) {
            return None;
        }
        let sign = sign_named(self.word())?;
        if !is_sign(sign) {
            if !is_known {
                self.no_such_sign(sign, span);
            }
            self.bump();
            return Some(self.missing_ident());
        }
        if !is_known {
            let title = format!("write `func {sign}`");
            self.report(Diagnostic::error("syntax.expected", span, HOW).fix(
                FixStatus::Certain,
                title,
                span,
                sign,
            ));
        }
        self.bump();
        Some(Ident {
            name: self.names.get(sign),
            span,
        })
    }

    /// `operator fun plus(…)`, from Kotlin, at `operator`. False if it is something else.
    pub(super) fn operator_word(&mut self) -> bool {
        let func = self.nth_token(1);
        let name = self.nth_token(2);
        if self.word() != "operator"
            || !(func.kind == T::Func || self.func_word_at(1))
            || func.newline_before
            || name.newline_before
        {
            return false;
        }
        let first = self.tok.span;
        let newline = self.tok.newline_before;
        let sign = sign_named(self.slice(name.span));
        let known = sign.filter(|sign| is_sign(sign));
        if let Some(sign) = sign.filter(|sign| !is_sign(sign)) {
            self.no_such_sign(sign, first.to(name.span));
            self.recovery.operator = Some(name.span.start);
        } else {
            let whole = match known {
                Some(_) => first.to(name.span),
                None => first,
            };
            let (title, edit) = match known {
                Some(sign) => {
                    let new = format!("func {sign}");
                    (
                        format!("write `{new}`"),
                        self.edit(first.start, name.span.end, new),
                    )
                }
                None => {
                    let new = self.edit(first.start, func.span.end, "func");
                    ("remove `operator`".to_owned(), new)
                }
            };
            // `operator func +(…)` only has a word too many.
            let is_certain = known.is_some() || is_part(name.kind);
            let status = match is_certain {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            self.report(Diagnostic::error("syntax.expected", whole, HOW).fix_edits(
                status,
                title,
                vec![edit],
            ));
            self.recovery.operator = known.map(|_| name.span.start);
        }
        self.bump();
        self.tok.kind = T::Func;
        self.tok.newline_before |= newline;
        true
    }

    /// Reports what the grammar allows for a function with a sign, and what can be said without knowing any type.
    pub(super) fn sign_func(&mut self, func: &Func) {
        let sign = func.name.name;
        if !self.in_type {
            let mut diagnostic = Diagnostic::error(
                "operator.shape",
                func.name.span,
                format!(
                    "`{sign}` belongs to a type, so it stands in a struct, an enum, a trait or an `extend`"
                ),
            );
            if let Some(ty) = func.params.first().and_then(|param| param.ty.as_ref()) {
                let ty = self.slice(ty.span);
                // The types of the language have their signs.
                if ty.starts_with(char::is_uppercase) {
                    diagnostic = diagnostic.note(format!(
                        "In `extend {ty} {{ … }}`, what stands before the sign is `self`."
                    ));
                }
            }
            self.report(diagnostic);
            return;
        }
        if let Some(generic) = func.generics.first() {
            let span = generic.name.span;
            let message =
                format!("`{sign}` has no type parameters of its own, only those of its type");
            self.report(Diagnostic::error("operator.shape", span, message));
            return;
        }
        let is_unary = func.params.len() == 1 && matches!(sign.as_str(), "-" | "!");
        if func.is_static && (func.params.len() == 2 || is_unary) {
            self.static_sign(func);
        }
    }

    /// `static func +(a: Money, b: Money)`, from Swift.
    #[cold]
    fn static_sign(&mut self, func: &Func) {
        let sign = func.name.name;
        let name = func.name.span;
        let at = |p: &Self, start: u32| p.tokens.partition_point(|t| t.span.start < start);
        let (from, to) = (at(self, func.span.start), at(self, name.start));
        let is_static = |t: &&crate::token::Token| t.kind == T::Static;
        let word = self.tokens[from..to].iter().find(is_static).copied();
        let message = match &func.params[..] {
            [_] => format!(
                "`{sign}` in front of a value has no parameter, because the value is `self`"
            ),
            _ => format!("`{sign}` has one operand behind the sign; the one before it is `self`"),
        };
        let diagnostic = Diagnostic::error("operator.shape", name, message);
        let Some(word) = word else {
            self.report(diagnostic);
            return;
        };
        let after = &self.text[word.span.end as usize..];
        let space = after.len() - after.trim_start().len();
        let mut edits = vec![self.edit(word.span.start, word.span.end + space as u32, "")];
        let mut status = FixStatus::Certain;
        let first = func.params[0].name;
        let body = match &func.body {
            Some(FuncBody::Expr(value)) => value.span,
            Some(FuncBody::Block(block)) => block.span,
            None => name.at_end(),
        };
        let body = at(self, body.start)..at(self, body.end);
        let mut renames = vec![(self.slice(first.span), "self")];
        if let Some(second) = func.params.get(1) {
            edits.push(self.edit(first.span.start, second.name.span.start, ""));
            let text = self.slice(second.name.span);
            let is_taken = self.tokens[body.clone()]
                .iter()
                .any(|t| self.slice(t.span).trim_start_matches('$') == "other");
            if !is_taken && text != "other" {
                edits.push(self.edit(second.name.span.start, second.name.span.end, "other"));
                renames.push((text, "other"));
            }
        } else if let Some(close) = self.pair(at(self, name.end)) {
            edits.push(self.edit(first.span.start, self.tokens[close].span.start, ""));
        }
        for i in body {
            let (before, token, next) = (self.tokens[i - 1], self.tokens[i], self.tokens[i + 1]);
            let skip = match token.kind {
                kind if kind.is_name() && !matches!(before.kind, T::Dot | T::QuestionDot) => 0,
                T::StrName => 1,
                _ => continue,
            };
            let start = token.span.start + skip;
            let text = &self.text[start as usize..token.span.end as usize];
            let Some((_, new)) = renames.iter().find(|(old, _)| *old == text) else {
                continue;
            };
            // Another variable with this name, or the name of an argument.
            if matches!(before.kind, T::Let | T::Var | T::For)
                || matches!(next.kind, T::FatArrow | T::Colon)
            {
                status = FixStatus::Likely;
                continue;
            }
            edits.push(self.edit(start, token.span.end, *new));
        }
        let title = match func.params.len() {
            1 => format!("write `func {sign}()`"),
            _ => format!("write `func {sign}` with one parameter"),
        };
        self.report(diagnostic.fix_edits(status, title, edits));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_and_signs() {
        assert!(NAMES.is_sorted_by(|a, b| a.0 < b.0));
        assert_eq!(sign_named("__add__"), Some("+"));
        assert_eq!(sign_named("add"), None);
    }
}
