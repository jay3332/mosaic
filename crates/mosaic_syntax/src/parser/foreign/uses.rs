//! `use` with a condition in it, which has to stand around it.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::expr::starts_operand;
use crate::ast::{Block, ConditionPart, Expr, ExprKind, Path, StmtKind, Style, StyleKind, Use};
use crate::token::TokenKind as T;

/// How many tokens a condition in front of `?` has at most.
const CONDITION: usize = 32;

impl Parser<'_> {
    /// At `use`: whether `if c { A } else { B }` or `c ? A : B` follows.
    pub(in super::super) fn at_use_with_choice(&self) -> bool {
        // `use?` and `use.a?` are values of something called `use`.
        if !self.at_prefix() {
            return false;
        }
        if self.nth(1) == T::If {
            return true;
        }
        let mut depth = 0u32;
        for (n, token) in (self.tokens[self.pos + 1..].iter().enumerate()).take(CONDITION) {
            match token.kind {
                // `use A  set b = c?.d` is two rules.
                T::Set | T::Use | T::When
                    if n > 0
                        && depth == 0
                        && self.nth(n) != T::Dot
                        && starts_operand(self.nth(n + 2)) =>
                {
                    return false;
                }
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace if depth > 0 => depth -= 1,
                T::Question if depth == 0 => return true,
                T::RParen | T::RBracket | T::RBrace | T::Comma | T::Semi | T::Eof if depth == 0 => {
                    return false;
                }
                _ if depth == 0 && token.newline_before => return false,
                _ => {}
            }
        }
        false
    }

    /// `use if c { A } else { B }` at `use`: the condition, and all that is used. `between` separates two rules.
    #[cold]
    pub(in super::super) fn use_with_choice(&mut self, between: &str) -> (Expr, Vec<Style>) {
        let start = self.tok.span.start;
        self.bump();
        let known = self.diagnostics.len();
        let value = self.expr();
        // The same mistake.
        self.drop_since(known, |d| d.code == "syntax.ternary");
        let span = self.span_from(start);
        let mut diagnostic = Diagnostic::error(
            "syntax.expected",
            span,
            "`use` names one template, and has no condition",
        );
        let mut rules = Vec::new();
        let ExprKind::If(choice) = value.kind else {
            self.report(diagnostic.note("`when c { use A }` uses it while `c` holds"));
            return (value, rules);
        };
        let choice = *choice;
        let yes = self.only_use(&choice.then);
        let no = choice.or_else.as_ref().map(|block| self.only_use(block));
        let mut parts = choice.cond.parts;
        let cond = match (parts.pop(), parts.is_empty()) {
            (Some(ConditionPart::Expr(cond)), true) => Some(cond),
            _ => None,
        };
        let text = cond.as_ref().map(|cond| self.slice(cond.span));
        let new = match (text, &yes, &no) {
            (Some(text), Some((yes, _)), None) => Some(format!("when {text} {{ use {yes} }}")),
            (Some(text), Some((yes, _)), Some(Some((no, _)))) => Some(format!(
                "when {text} {{ use {yes} }}{between}when {} {{ use {no} }}",
                opposite(text)
            )),
            _ => None,
        };
        diagnostic = match new {
            Some(new) => diagnostic.fix(
                FixStatus::Likely,
                "write the condition around it, with `when`",
                span,
                new,
            ),
            None => diagnostic.note("`when c { use A }` uses it while `c` holds"),
        };
        let used = yes.into_iter().chain(no.flatten());
        rules.extend(used.map(|(_, rule)| rule));
        self.report(diagnostic);
        let cond = cond.unwrap_or(Expr {
            span,
            kind: ExprKind::Error,
        });
        (cond, rules)
    }

    /// `A` or `A(…)` alone in a block, as text and as what is used.
    fn only_use(&self, block: &Block) -> Option<(&str, Style)> {
        let [stmt] = &block.stmts[..] else {
            return None;
        };
        let StmtKind::Expr(value) = &stmt.kind else {
            return None;
        };
        let (callee, args) = match &value.kind {
            ExprKind::Call(call) if call.children.is_none() => (&call.callee, call.args.clone()),
            _ => (value, None),
        };
        let name = path(callee)?;
        let kind = StyleKind::Use(Use { name, args });
        let span = value.span;
        Some((self.slice(span), Style { span, kind }))
    }
}

fn path(e: &Expr) -> Option<Path> {
    match &e.kind {
        ExprKind::Name(name) => Some(Path {
            parts: vec![crate::ast::Ident {
                name: *name,
                span: e.span,
            }],
        }),
        ExprKind::Member { object, name, .. } => {
            let mut path = path(object)?;
            path.parts.push(*name);
            Some(path)
        }
        _ => None,
    }
}

/// When a condition doesn't hold.
fn opposite(cond: &str) -> String {
    let is_simple = |text: &str| {
        text.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
    };
    match cond.strip_prefix('!') {
        Some(rest) if is_simple(rest) => rest.to_owned(),
        _ if is_simple(cond) => format!("!{cond}"),
        _ => format!("!({cond})"),
    }
}
