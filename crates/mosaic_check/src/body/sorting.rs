//! Lists sorted downwards or with a function for two items, as other languages write it. Here `sorted` takes what to sort by
//! from one item, `reversed()` turns the list around, and `sorted_with` compares two items.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_syntax::ast::{self, ArgKind, BinaryOp, ExprKind, Ident};

use super::Body;
use super::infer::Given;
use crate::decl::Sig;
use crate::text::has_word;

const AROUND: &str = "use `reversed()` after it";

/// The word `sorted`, and the parentheses behind it.
struct Sorted {
    word: Span,
    parens: Span,
}

impl<'a> Body<'_, 'a> {
    /// `xs.sorted(by: …, descending: true)`
    pub(super) fn sorted_downwards(
        &self,
        sig: &Sig,
        name: Ident,
        given: Given<'a>,
    ) -> Option<Diagnostic> {
        let is_down = match name.name.as_str() {
            "descending" | "desc" | "reverse" | "reversed" => true,
            "ascending" | "asc" => false,
            _ => return None,
        };
        if sig.name != "sorted" || sig.this.and_then(|this| self.list_item(this)).is_none() {
            return None;
        }
        let diagnostic = Diagnostic::error(
            "call.unknown_name",
            name.span,
            format!("`sorted` has no parameter `{}`", name.name),
        )
        .note("it puts the smallest first, and `reversed()` turns a list around");
        let args = given.args;
        let found = args
            .iter()
            .enumerate()
            .find_map(|(i, arg)| match &arg.kind {
                ArgKind::Value {
                    name: Some(own),
                    value,
                    ..
                } if own.span == name.span => Some((i, &value.kind)),
                _ => None,
            });
        let Some((i, &ExprKind::Bool(says))) = found else {
            return Some(diagnostic);
        };
        let at = args[i].span;
        let whole = match (i.checked_sub(1), args.get(i + 1)) {
            (Some(before), _) => Span::new(at.file, args[before].span.end, at.end),
            (None, Some(after)) => Span::new(at.file, at.start, after.span.start),
            (None, None) => at,
        };
        let remove = Edit {
            span: whole,
            text: String::new(),
        };
        if says != is_down {
            let title = format!("remove `{}`", name.name);
            return Some(diagnostic.fix_edits(FixStatus::Likely, title, vec![remove]));
        }
        if given.children.is_some() {
            return Some(diagnostic);
        }
        let around = turned_around(given.span);
        Some(diagnostic.fix_edits(FixStatus::Likely, AROUND, vec![remove, around]))
    }

    /// `xs.sorted(by: (a, b) => a.day > b.day)`: adds what to write to the diagnostic for the lambda at `span`.
    pub(super) fn sorted_by_two(
        &self,
        diagnostic: Diagnostic,
        l: &ast::Lambda,
        span: Span,
    ) -> Diagnostic {
        let (Some(call), [a, b]) = (self.sorted_around(span), &l.params[..]) else {
            return diagnostic;
        };
        let (a, b) = (a.name.name.as_str(), b.name.name.as_str());
        let body = inside(&l.body);
        if let Some((key, is_down)) = self.key_of_two(body, a, b) {
            let mut new = match key {
                "" => "()".to_owned(),
                _ => format!("(by: {a} => {a}{key})"),
            };
            if is_down {
                new += ".reversed()";
            }
            let title = format!("write `sorted{new}`");
            return diagnostic
                .note("`sorted` takes what to sort by from one item")
                .fix(FixStatus::Likely, title, call.parens, new);
        }
        let gives_order = match &body.kind {
            ExprKind::Call(call) => match &call.callee.kind {
                ExprKind::Member { name, .. } => ["compare", "then"].contains(&name.name.as_str()),
                _ => false,
            },
            ExprKind::Member { object, name, .. } => {
                name.name == "reversed" && matches!(object.kind, ExprKind::Call(_))
            }
            _ => false,
        };
        if gives_order {
            let before = Span::new(span.file, call.word.start, span.start);
            return diagnostic.fix(
                FixStatus::Likely,
                "use `sorted_with`, which compares two items",
                before,
                "sorted_with(",
            );
        }
        diagnostic.note(format!(
            "`sorted` takes what to sort by from one item, and `sorted_with(({a}, {b}) => {a}.compare({b}))` compares two"
        ))
    }

    /// `xs.sorted(by: e => -e.day)`, where `-e.day` at `span` means nothing: adds what to write.
    pub(super) fn sorted_by_negative(
        &mut self,
        diagnostic: Diagnostic,
        operand: Span,
        span: Span,
    ) -> Diagnostic {
        let lambda = self.frame().lambda.filter(|lambda| lambda.end == span.end);
        let Some(call) = lambda.and_then(|lambda| self.sorted_around(lambda)) else {
            return diagnostic;
        };
        let sign = Edit {
            span: Span::new(span.file, span.start, operand.start),
            text: String::new(),
        };
        let edits = vec![sign, turned_around(call.parens)];
        diagnostic.fix_edits(FixStatus::Likely, AROUND, edits)
    }

    /// The call of `sorted` whose only argument is the lambda at a place.
    fn sorted_around(&self, lambda: Span) -> Option<Sorted> {
        let text = &self.c.project.sources.file(lambda.file).text;
        let before = text[..lambda.start as usize].trim_end();
        let before = match before.strip_suffix(':').map(str::trim_end) {
            Some(named) => named.strip_suffix("by")?.trim_end(),
            None => before,
        };
        let before = before.strip_suffix('(')?;
        if !before.ends_with(".sorted") {
            return None;
        }
        let after = &text[lambda.end as usize..];
        let rest = after.trim_start().strip_prefix(')')?;
        let open = before.len() as u32;
        let close = (text.len() - rest.len()) as u32;
        Some(Sorted {
            word: Span::new(lambda.file, open - "sorted".len() as u32, open),
            parens: Span::new(lambda.file, open, close),
        })
    }

    /// What a comparison of the same part of two items compares: `.day` for `a.day > b.day`, and whether the greatest comes
    /// first then.
    fn key_of_two(&self, body: &ast::Expr, a: &str, b: &str) -> Option<(&'a str, bool)> {
        let ExprKind::Binary(op, left, right) = &body.kind else {
            return None;
        };
        let is_down = match op {
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Sub => false,
            BinaryOp::Gt | BinaryOp::Ge => true,
            _ => return None,
        };
        let (left, right) = (self.c.text(left.span), self.c.text(right.span));
        let same = |a: &str, b: &str| -> Option<&'a str> {
            let key = left.strip_prefix(a)?;
            let is_same =
                right.strip_prefix(b)? == key && (key.is_empty() || key.starts_with(['.', '[']));
            is_same.then_some(key)
        };
        let (key, is_turned) = match same(a, b) {
            Some(key) => (key, false),
            None => (same(b, a)?, true),
        };
        let is_alone = !has_word(key, a) && !has_word(key, b);
        is_alone.then_some((key, is_down != is_turned))
    }
}

/// Adds `.reversed()` after a call.
fn turned_around(call: Span) -> Edit {
    Edit {
        span: call.at_end(),
        text: ".reversed()".to_owned(),
    }
}

fn inside(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        ExprKind::Paren(inner) => inside(inner),
        _ => e,
    }
}
