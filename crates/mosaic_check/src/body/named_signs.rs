//! `price.plus(shipping)` for a type that has `+`: other languages and older programs give such a function a name.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::Body;
use super::infer::Given;
use super::signs::is_implied;
use crate::suggest::same_words;

/// Names of functions that do what a sign does. Those that the library had itself are certain.
const NAMES: [(&str, Op, FixStatus); 20] = [
    ("plus", Op::Add, FixStatus::Certain),
    ("adding", Op::Add, FixStatus::Certain),
    ("add", Op::Add, FixStatus::Likely),
    ("minus", Op::Sub, FixStatus::Certain),
    ("since", Op::Sub, FixStatus::Certain),
    ("sub", Op::Sub, FixStatus::Likely),
    ("subtract", Op::Sub, FixStatus::Likely),
    ("subtracting", Op::Sub, FixStatus::Likely),
    ("difference", Op::Sub, FixStatus::Likely),
    ("duration_since", Op::Sub, FixStatus::Likely),
    ("times", Op::Mul, FixStatus::Likely),
    ("mul", Op::Mul, FixStatus::Likely),
    ("multiply", Op::Mul, FixStatus::Likely),
    ("multiplied", Op::Mul, FixStatus::Likely),
    ("scaled", Op::Mul, FixStatus::Likely),
    ("div", Op::Div, FixStatus::Likely),
    ("divide", Op::Div, FixStatus::Likely),
    ("divided", Op::Div, FixStatus::Likely),
    ("divided_by", Op::Div, FixStatus::Likely),
    ("rem", Op::Rem, FixStatus::Likely),
];

/// Longer titles say what is done, and not all of it.
const LONGEST: usize = 40;

impl<'a> Body<'_, 'a> {
    /// Adds the repair `a + b` to the message that a type has no `plus`, if it has the sign for this argument.
    pub(super) fn sign_in_place_of(
        &mut self,
        (object, ty, name): (&'a ast::Expr, TyId, ast::Ident),
        given: Given<'a>,
        argument: TyId,
    ) {
        if name.span != given.name || given.children.is_some() || !given.type_args.is_empty() {
            return;
        }
        let [arg] = given.args else {
            return;
        };
        let ast::ArgKind::Value {
            mode: ast::ArgMode::Plain,
            value,
            ..
        } = &arg.kind
        else {
            return;
        };
        let named = NAMES
            .iter()
            .find(|(of, ..)| same_words(of, name.name.as_str()));
        let Some(&(_, op, status)) = named else {
            return;
        };
        let between = Span::new(name.span.file, object.span.end, name.span.start);
        if self.c.text(between).trim() != "." || !self.has_sign_for(op, ty, value, argument) {
            return;
        }
        let is_it = |d: &Diagnostic| d.code == "type.unknown_member" && d.span == name.span;
        let Some(at) = self.c.diagnostics.iter().rposition(is_it) else {
            return;
        };
        let mut instead = self.signed(object, op, value);
        if !self.stands_free(given.span) {
            instead = format!("({instead})");
        }
        let title = match instead.len() {
            ..=LONGEST => format!("write `{instead}`"),
            _ => format!("write it with `{}`", op.text()),
        };
        // Other names that are like this one don't matter any more.
        let message = self.c.diagnostics[at].message.clone();
        self.c.diagnostics[at] = Diagnostic::error("type.unknown_member", name.span, message)
            .note(format!("a `{}` has `{}`", self.show(ty), op.text()))
            .fix(status, title, given.span, instead);
    }

    /// Whether `a ∘ b` is right for two types, one of the language or a function of the first.
    fn has_sign_for(&mut self, op: Op, ty: TyId, value: &ast::Expr, argument: TyId) -> bool {
        if is_implied(value) {
            let sign = Symbol::new(op.text());
            let funcs = self.c.sign_funcs(ty, sign, 1, true, &self.env);
            return !funcs.is_empty();
        }
        // What is wrong in the argument is only said when this is right, so `a.plus(b.plus(c))` is changed from the outside in.
        let is_open = self.c.has_error(argument);
        let operands = match is_open {
            true => vec![ty, TypeTable::DURATION, TypeTable::FLOAT],
            false => vec![argument],
        };
        operands
            .iter()
            .any(|operand| self.with_sign(ty, op, *operand, value.span).is_some())
    }

    /// The type of `a ∘ b` for two types.
    pub(super) fn with_sign(&mut self, a: TyId, op: Op, b: TyId, at: Span) -> Option<TyId> {
        let one = |ty: TyId| Expr::new(ExprKind::Error, ty, at);
        let value = self.operate(op, one(a), one(b), at, true).ok()?;
        (value.ty != TypeTable::ERROR).then_some(value.ty)
    }

    /// `a ∘ b` as it is written, with parentheses around what binds less than the sign.
    pub(super) fn signed(&self, a: &ast::Expr, op: Op, b: &ast::Expr) -> String {
        let is_inner = |e: &ast::Expr, least: u8| match &e.kind {
            ast::ExprKind::Binary(of, ..) => of.precedence() >= least,
            ast::ExprKind::Name(_)
            | ast::ExprKind::SelfValue
            | ast::ExprKind::Implied(_)
            | ast::ExprKind::Number(_)
            | ast::ExprKind::Member { .. }
            | ast::ExprKind::Index(..)
            | ast::ExprKind::Call(_) => true,
            _ => false,
        };
        let part = |e: &ast::Expr, least: u8| {
            let inside: &ast::Expr = match &e.kind {
                ast::ExprKind::Paren(inside) => inside,
                _ => e,
            };
            let text = self.c.text(inside.span);
            if is_inner(inside, least) {
                text.to_owned()
            } else {
                format!("({text})")
            }
        };
        // `a - b - c` is `(a - b) - c`.
        let strength = op.precedence();
        format!(
            "{} {} {}",
            part(a, strength),
            op.text(),
            part(b, strength + 1)
        )
    }

    /// Whether `a ∘ b` can stand at a place without parentheses, as far as the text around it says. If in doubt it can't.
    fn stands_free(&self, span: Span) -> bool {
        let text = &*self.c.project.sources.file(span.file).text;
        let (before, after) = (&text[..span.start as usize], &text[span.end as usize..]);
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        let is_first = before[line..].trim().is_empty();
        let before = before.trim_end();
        let word = before
            .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
            .next();
        let is_begun = before.is_empty()
            || before.ends_with(['(', '[', '{', ',', ';', ':', '='])
            || ["&&", "||", "=>", " <", " >", "..", "..<"]
                .iter()
                .any(|end| before.ends_with(end))
            || matches!(
                word,
                Some("expect" | "return" | "if" | "while" | "in" | "else" | "match")
            )
            || is_first
                && !before.ends_with([
                    '+', '-', '*', '/', '%', '&', '|', '^', '!', '<', '>', '?', '~', '.',
                ]);
        if !is_begun {
            return false;
        }
        let after = after.trim_start();
        let goes_on = |sign: &str| after.starts_with(sign);
        let is_same = ["==", "!=", "&&", "||", "..", "//", "/*"]
            .into_iter()
            .any(goes_on);
        is_same
            || !after.starts_with(['.', '?', '[', '(', '*', '/', '%', '&', '|', '^', '!'])
                && !["<<", ">>"].into_iter().any(goes_on)
    }
}
