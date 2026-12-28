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
        let again = self.set_again(object, given.span);
        let is_arithmetic = match &value.kind {
            ast::ExprKind::Binary(of, ..) => of.precedence() >= Op::Add.precedence(),
            _ => false,
        };
        // A moment that is `-3h` later is one that is `3h` earlier.
        let later = self.c.underlying(argument) == TypeTable::DURATION && self.is_moment(ty);
        let (op, right) = match self.c.text(value.span).strip_prefix('-') {
            Some(rest) if op == Op::Add && later && is_below_zero(value) => {
                (Op::Sub, rest.trim_start().to_owned())
            }
            // `a *= b + c` needs no parentheses.
            _ if again.is_some() && is_arithmetic => (op, self.c.text(value.span).to_owned()),
            _ => (op, self.written_side(value, op, true)),
        };
        let (place, instead) = match again {
            Some(place) => {
                let left = self.c.text(object.span);
                (place, format!("{left} {}= {right}", op.text()))
            }
            None => {
                let left = self.written_side(object, op, false);
                let whole = format!("{left} {} {right}", op.text());
                match self.stands_free(given.span, op) {
                    true => (given.span, whole),
                    false => (given.span, format!("({whole})")),
                }
            }
        };
        let title = match instead.len() {
            ..=LONGEST => format!("write `{instead}`"),
            _ => format!("write it with `{}`", op.text()),
        };
        // Other names that are like this one don't matter any more.
        let message = self.c.diagnostics[at].message.clone();
        self.c.diagnostics[at] = Diagnostic::error("type.unknown_member", name.span, message)
            .note(format!("a `{}` has `{}`", self.show(ty), op.text()))
            .fix(status, title, place, instead);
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
        // A type with a condition has the signs of its base.
        let (a, b) = (self.c.underlying(a), self.c.underlying(b));
        let value = self.operate(op, one(a), one(b), at, true).ok()?;
        (value.ty != TypeTable::ERROR).then_some(value.ty)
    }

    /// `a ∘ b` as it is written, with parentheses around what binds less than the sign.
    pub(super) fn signed(&self, a: &ast::Expr, op: Op, b: &ast::Expr) -> String {
        let (left, right) = (
            self.written_side(a, op, false),
            self.written_side(b, op, true),
        );
        format!("{left} {} {right}", op.text())
    }

    /// One side of a sign, in parentheses if it needs them.
    fn written_side(&self, side: &ast::Expr, op: Op, is_right: bool) -> String {
        let inside: &ast::Expr = match &side.kind {
            ast::ExprKind::Paren(inside) => inside,
            _ => side,
        };
        let text = self.c.text(inside.span);
        let is_sum = op.precedence() == Op::Add.precedence();
        // `a - b - c` is `(a - b) - c`.
        let least = op.precedence() + u8::from(is_right);
        let is_inner = match &inside.kind {
            // `a + -b * c` is right, and hard to read.
            ast::ExprKind::Binary(of, ..) => {
                of.precedence() >= least && !(is_right && is_sum && text.starts_with('-'))
            }
            ast::ExprKind::Unary(..) => is_right && !is_sum,
            ast::ExprKind::Name(_)
            | ast::ExprKind::SelfValue
            | ast::ExprKind::Implied(_)
            | ast::ExprKind::Number(_)
            | ast::ExprKind::Member { .. }
            | ast::ExprKind::Index(..)
            | ast::ExprKind::Call(_) => true,
            _ => false,
        };
        match is_inner {
            true => text.to_owned(),
            false => format!("({text})"),
        }
    }

    /// For `x = x.plus(y)`, which is `x += y`: everything from the first `x`. If in doubt there is nothing.
    fn set_again(&self, object: &ast::Expr, call: Span) -> Option<Span> {
        if !is_place(object) {
            return None;
        }
        let text = &*self.c.project.sources.file(call.file).text;
        let (before, after) = (&text[..call.start as usize], &text[call.end as usize..]);
        let place = self.c.text(object.span);
        let before = before.strip_suffix(" = ")?.strip_suffix(place)?;
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        let line = before[line..].trim_end();
        let is_statement = line.is_empty() || line.ends_with(['{', ';']) || line.ends_with("=>");
        let next = after.trim_start();
        let goes_on = next.starts_with([
            '.', '?', '(', '[', '+', '-', '*', '/', '%', '&', '|', '^', '!', '<', '>', '=',
        ]);
        let is_end = next.is_empty()
            || after
                .trim_start_matches(' ')
                .starts_with(['\n', '\r', '}', ')', ',', ';']);
        let start = before.len() as u32;
        (is_statement && is_end && !goes_on).then(|| Span::new(call.file, start, call.end))
    }

    /// Whether `a ∘ b` can stand at a place without parentheses, as far as the text around it says. If in doubt it can't.
    fn stands_free(&self, span: Span, op: Op) -> bool {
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
            || word.is_some_and(is_before_value)
            || is_first
                && !before.ends_with([
                    '+', '-', '*', '/', '%', '&', '|', '^', '!', '<', '>', '?', '~', '.',
                ]);
        // `a + b * c` needs none. A `-` without a value before it belongs to `b` alone.
        let is_product = op.precedence() == Op::Mul.precedence();
        let is_summand = before.strip_suffix(['+', '-']).is_some_and(|left| {
            let left = left.trim_end_matches(' ');
            let word = left
                .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
                .next();
            left.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | ')' | ']'))
                && !word.is_some_and(is_before_value)
        });
        if !is_begun && !(is_product && is_summand) {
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

/// Words that a value follows.
fn is_before_value(word: &str) -> bool {
    matches!(
        word,
        "expect" | "return" | "if" | "while" | "in" | "else" | "match"
    )
}

/// `-a`, `-a * b`, `-a / b`: without the first sign it is the same amount in the other direction.
fn is_below_zero(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Unary(ast::UnaryOp::Neg, _) => true,
        ast::ExprKind::Binary(Op::Mul | Op::Div, first, _) => is_below_zero(first),
        _ => false,
    }
}

/// A name, a part of one, or one of a list, which nothing has to be done for to find it.
fn is_place(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Name(_) | ast::ExprKind::SelfValue => true,
        ast::ExprKind::Member {
            object,
            optional: false,
            ..
        } => is_place(object),
        ast::ExprKind::Index(list, at) => {
            is_place(list) && matches!(at.kind, ast::ExprKind::Name(_) | ast::ExprKind::Number(_))
        }
        _ => false,
    }
}
