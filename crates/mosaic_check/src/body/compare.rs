//! `==`, `<` and the like: both sides get a type in common, which has to be one that can be compared.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{BinaryOp, Expr, ExprKind, Pattern, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::Body;
use super::flexible::{is_float_literal, is_written};
use super::operands::PERCENT;
use super::ops::not;
use super::unit_word;
use crate::checker::Checker;
use crate::decl::{MemberKind, Structural};
use crate::members::{Candidate, Written};

impl<'a> Body<'_, 'a> {
    /// Both sides of a comparison, with a type in common, or `None` after a report.
    pub(super) fn alike(
        &mut self,
        op: Op,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
    ) -> Option<(Expr, Expr)> {
        let a_flexible = self.is_flexible(a) || self.lacks_type(a, None);
        let b_flexible = self.is_flexible(b) || self.lacks_type(b, None);
        let mut parts = self.parts_begin();
        let (left, right) = match (a_flexible, b_flexible) {
            (true, false) => {
                let right = self.ordered(&mut parts, b.span, |s| s.value(b, None));
                let left = self.ordered(&mut parts, a.span, |s| s.beside(a, right.ty));
                (left, right)
            }
            (false, true) => {
                let left = self.ordered(&mut parts, a.span, |s| s.value(a, None));
                let reported = self.c.diagnostics.len();
                let right = self.ordered(&mut parts, b.span, |s| s.beside(b, left.ty));
                self.is_named_key(op, (left.ty, a), b, reported);
                (left, right)
            }
            (true, true) => {
                let (mut values, ty) = self.joined(&[a, b], None);
                if ty == TypeTable::ERROR {
                    return None;
                }
                let right = values.pop()?;
                return Some((values.pop()?, right));
            }
            // `(x, y) == point` and `["a"] == names`
            (false, false) if is_written(a) && !is_written(b) => {
                let right = self.ordered(&mut parts, b.span, |s| s.value(b, None));
                let want = self.c.shape_of(a, right.ty).then_some(right.ty);
                let left = self.ordered(&mut parts, a.span, |s| s.value(a, want));
                (left, right)
            }
            (false, false) if is_written(b) => {
                let left = self.ordered(&mut parts, a.span, |s| s.value(a, None));
                let want = self.c.shape_of(b, left.ty).then_some(left.ty);
                let right = self.ordered(&mut parts, b.span, |s| s.value(b, want));
                (left, right)
            }
            (false, false) => {
                let left = self.ordered(&mut parts, a.span, |s| s.value(a, None));
                let is_narrow =
                    is_float_literal(b) && self.c.underlying(left.ty) == TypeTable::FLOAT32;
                let want = is_narrow.then_some(TypeTable::FLOAT32);
                let right = self.ordered(&mut parts, b.span, |s| s.value(b, want));
                (left, right)
            }
        };
        self.parts_end(&parts);
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return None;
        }
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return Some((left, right));
        }
        let ratio = |s: &Self, ty: TyId| s.c.underlying(ty) == TypeTable::RATIO;
        let float = |s: &Self, ty: TyId| s.c.underlying(ty) == TypeTable::FLOAT;
        let joined = if ratio(self, left.ty) && float(self, right.ty)
            || float(self, left.ty) && ratio(self, right.ty)
        {
            Some(TypeTable::FLOAT)
        } else {
            self.join_two(left.ty, right.ty)
        };
        let Some(ty) = joined else {
            self.not_alike(op, &left, &right, a, b);
            return None;
        };
        let left = self.part_again(&mut parts, a.span, |s| {
            let left = s.below_optional(left, ty);
            s.convert(left, ty, a.span)
        });
        let right = self.part_again(&mut parts, b.span, |s| {
            let right = s.below_optional(right, ty);
            s.convert(right, ty, b.span)
        });
        self.parts_end(&parts);
        Some((left, right))
    }

    /// A flexible side of a comparison, beside a value of a type.
    pub(super) fn beside(&mut self, e: &'a ast::Expr, ty: TyId) -> Expr {
        if self.c.has_error(ty) {
            return self.value(e, Some(TypeTable::ERROR));
        }
        if super::expr::can_be_none(e) && !matches!(self.c.kind(ty), Ty::Optional(_)) {
            let shown = self.show(ty);
            self.report(Diagnostic::error(
                "type.not_optional",
                e.span,
                format!("the other side is a `{shown}`, which is never `none`"),
            ));
            return self.error(e.span);
        }
        // Integer literals beside a dimension stay numbers, so that the message is about the comparison.
        let base = self.c.underlying(ty);
        if matches!(e.kind, ast::ExprKind::Number(_)) && matches!(self.c.kind(base), Ty::Dim(_)) {
            let want = (base == TypeTable::RATIO).then_some(TypeTable::FLOAT);
            return self.value(e, want);
        }
        self.value(e, Some(ty))
    }

    fn not_alike(&mut self, op: Op, left: &Expr, right: &Expr, a: &ast::Expr, b: &ast::Expr) {
        let (x, y) = (self.show(left.ty), self.show(right.ty));
        if self.is_there_twice(&x, &y) {
            return;
        }
        let lost = self.lost_fraction(left, right.ty);
        if let Some(lost) = lost.or_else(|| self.lost_fraction(right, left.ty)) {
            self.report(lost);
            return;
        }
        let span = a.span.to(b.span);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("`{}` can't compare a `{x}` with a `{y}`", op.text()),
        );
        for (value, e, other) in [(left, a, right), (right, b, left)] {
            if self.loaded_type(value.ty).is_some() && self.loaded_type(other.ty).is_none() {
                self.report(diagnostic.note(self.how_to_read(value.ty, e.span)));
                return;
            }
        }
        if let Some((at, new)) = self.compares_case_with_text((left, a), (right, b)) {
            let title = format!("use `{new}`");
            self.report(diagnostic.fix(FixStatus::Certain, title, at, new));
            return;
        }
        if let Some(meant) = self.key_beside_text(op, (left.ty, a.span), b, &diagnostic) {
            self.report(meant);
            return;
        }
        if let Some(side) =
            self.value_beside([(left.ty, a.span, right.ty), (right.ty, b.span, left.ty)])
        {
            let new = format!("{}.value", self.as_object(side));
            self.report(diagnostic.fix(FixStatus::Likely, "use its `value`", side, new));
            return;
        }
        for (value, other, e) in [(left, right, a), (right, left, b)] {
            if self.c.is_sent(self.c.below_optionals(value.ty))
                && let Some(instead) = self.sent_instead(value.ty, other.ty, e.span)
            {
                self.report(instead.say(diagnostic));
                return;
            }
        }
        // `system.platform == "web"`
        for (value, other, e) in [(left, right, a), (right, left, b)] {
            if let Ty::Func { params, ret, .. } = self.c.kind(value.ty)
                && params.is_empty()
                && *ret == other.ty
            {
                let fixed = diagnostic.fix(FixStatus::Likely, "call it", e.span.at_end(), "()");
                self.report(fixed);
                return;
            }
        }
        // One side converts to the other.
        for (value, ty, e, name) in [(left, right.ty, a, &y), (right, left.ty, b, &x)] {
            let is_number = matches!(
                self.c.kind(self.c.underlying(ty)),
                Ty::Int(_) | Ty::Float | Ty::Float32
            );
            if is_number && self.fits(value.ty, ty) {
                let text = self.c.text(e.span);
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("make it a `{name}`"),
                    e.span,
                    format!("{name}({text})"),
                );
                break;
            }
            if value.ty == TypeTable::RATIO {
                diagnostic = diagnostic.note(PERCENT);
                break;
            }
            if let ast::ExprKind::Number(_) = e.kind
                && let Ty::Dim(_) = self.c.kind(self.c.underlying(ty))
            {
                let unit = super::call::unit_word(self.c.underlying(ty)).trim_start_matches('1');
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("give the number the unit `{unit}`"),
                    e.span.at_end(),
                    unit,
                );
                break;
            }
        }
        self.report(diagnostic);
    }

    pub(super) fn equality(
        &mut self,
        op: Op,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) -> Expr {
        // `x == none` works for every optional.
        for (value, none) in [(a, b), (b, a)] {
            if !is_none(none) || is_none(value) {
                continue;
            }
            if let Some(handled) = self.is_handled(value) {
                return if op == Op::Eq { not(handled) } else { handled };
            }
            let found = self.value(value, None);
            if self.c.has_error(found.ty) {
                return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
            }
            if !matches!(self.c.kind(found.ty), Ty::Optional(_) | Ty::Never) {
                let shown = self.show(found.ty);
                let message = format!("this is a `{shown}`, which is never `none`");
                let diagnostic = Diagnostic::error("type.not_optional", value.span, message);
                self.report(self.is_never_none(diagnostic, &found, |d| d));
                return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
            }
            self.c.index.types.push((none.span, found.ty));
            let test = Expr::new(
                ExprKind::Is(Box::new(found), Box::new(Pattern::None)),
                TypeTable::BOOL,
                span,
            );
            return if op == Op::Eq { test } else { not(test) };
        }
        let Some((left, right)) = self.alike(op, a, b) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        if !self.c.has(left.ty, Structural::Equatable, &self.env) {
            let shown = self.show(left.ty);
            let mut diagnostic = Diagnostic::error(
                "type.not_equatable",
                span,
                format!(
                    "two values of type `{shown}` can't be compared with `{}`",
                    op.text()
                ),
            );
            let part = self.c.culprit(left.ty, Structural::Equatable, &self.env);
            if let Some(part) = part {
                diagnostic = diagnostic.note(format!("it holds a `{}`", self.show(part)));
            }
            if Some(left.ty) == self.c.theme_ty() {
                diagnostic = diagnostic.note("a `state` can remember which one was chosen, and `look.dark` tells whether the theme of a view is dark");
            }
            let part = part.unwrap_or(left.ty);
            diagnostic = self.c.with_bound(diagnostic, part, "Equatable", span);
            self.report(diagnostic);
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        let ir = if op == Op::Eq {
            BinaryOp::Eq
        } else {
            BinaryOp::Ne
        };
        Expr::new(
            ExprKind::Binary(ir, Box::new(left), Box::new(right)),
            TypeTable::BOOL,
            span,
        )
    }

    pub(super) fn comparison(
        &mut self,
        op: Op,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) -> Expr {
        let Some((left, right)) = self.alike(op, a, b) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        let reported = self.c.diagnostics.len();
        if let Some(diagnostic) = self.by_what_is_between(op, left.ty, (a, b), span) {
            self.report(diagnostic);
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        if !self.must_be_comparable(left.ty, span) {
            for side in [a.span, b.span] {
                let ty = self.type_at(side).unwrap_or(TypeTable::ERROR);
                if let Ty::Optional(_) = self.c.kind(ty)
                    && let Some(diagnostic) = self.c.diagnostics.get_mut(reported)
                {
                    let new = diagnostic.clone().label(side, "this can be `none`");
                    *diagnostic = new;
                }
            }
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        self.compare(op, left, right, span)
    }

    pub(super) fn must_be_comparable(&mut self, ty: TyId, span: Span) -> bool {
        if self.c.is_comparable(ty, &self.env) {
            return true;
        }
        let shown = self.show(ty);
        let diagnostic = self.no_order(ty, span);
        let diagnostic = match self.c.kind(ty) {
            Ty::Param(..) => self.c.with_bound(diagnostic, ty, "Comparable", span),
            Ty::Optional(_) => diagnostic.note("`??` or `if let` take care of `none` first"),
            Ty::Struct(..) | Ty::Enum(..) if let Some(of) = self.c.lang.comparable => {
                if self.c.can_give(ty, of, span) {
                    diagnostic.note(format!(
                        "`extend {shown}: Comparable {{ func compare(other: {shown}) -> Order … }}` gives them one"
                    ))
                } else {
                    let parts = self.c.parts_with(ty, (of, &[]), span, &self.env);
                    diagnostic.note(match parts.is_empty() {
                        true => self.c.why_foreign(ty, of),
                        false => format!("{} one", self.c.which_have(ty, &parts)),
                    })
                }
            }
            _ => diagnostic,
        };
        self.report(diagnostic);
        false
    }

    fn no_order(&self, ty: TyId, span: Span) -> Diagnostic {
        let shown = self.show(ty);
        Diagnostic::error(
            "type.not_comparable",
            span,
            format!("values of type `{shown}` have no order, because it isn't `Comparable`"),
        )
    }

    /// `a - b >= 0s` for `a >= b`: values without an order, and a `-` that gives how much is between two of them. A function whose
    /// name says that it is less than nothing for the earlier one does the same.
    fn by_what_is_between(
        &mut self,
        op: Op,
        ty: TyId,
        (a, b): (&ast::Expr, &ast::Expr),
        span: Span,
    ) -> Option<Diagnostic> {
        if self.c.is_comparable(ty, &self.env) {
            return None;
        }
        if let Some(between) = self.with_sign(ty, Op::Sub, ty, span)
            && let Some(zero) = self.nothing_of(between)
        {
            let instead = format!("{} {} {zero}", self.signed(a, Op::Sub, b), op.text());
            return Some(self.between(ty, span, instead, &zero));
        }
        let names = self.c.member_names(ty, true, Written::Dotted, &self.env);
        let mut names = names.into_iter();
        let name = names.find(|n| n.as_str() == "since" || n.as_str().ends_with("_since"))?;
        let found = self.c.value_members(ty, name, &self.env);
        let [Candidate::Member { id, .. }] = found[..] else {
            return None;
        };
        let MemberKind::Func(func) = self.c.members[id].kind else {
            return None;
        };
        let sig = self.c.sig(func);
        if sig.params.len() != 1 || sig.params[0].ty != ty {
            return None;
        }
        let zero = self.nothing_of(sig.ret)?;
        let earlier = match &b.kind {
            ast::ExprKind::Paren(inner) => inner.span,
            _ => b.span,
        };
        let between = format!("{}.{name}({})", self.object_of(a), self.c.text(earlier));
        let instead = format!("{between} {} {zero}", op.text());
        Some(self.between(ty, span, instead, &zero))
    }

    fn between(&self, ty: TyId, span: Span, instead: String, zero: &str) -> Diagnostic {
        let title = match instead.len() {
            ..=40 => format!("write `{instead}`"),
            _ => format!("compare what is between them with `{zero}`"),
        };
        let diagnostic = self.no_order(ty, span);
        diagnostic.fix(FixStatus::Likely, title, span, instead)
    }

    /// `0s` for a `Duration`, and the same for other numbers.
    fn nothing_of(&self, ty: TyId) -> Option<String> {
        let ty = self.c.underlying(ty);
        Some(match self.c.kind(ty) {
            Ty::Dim(_) if ty == TypeTable::DURATION => "0s".to_owned(),
            Ty::Dim(_) => unit_word(ty).replace('1', "0"),
            Ty::Int(_) => "0".to_owned(),
            Ty::Float => "0.0".to_owned(),
            _ => return None,
        })
    }

    /// `<` and the others, for two values of the same type that has an order.
    pub(super) fn compare(&mut self, op: Op, left: Expr, right: Expr, span: Span) -> Expr {
        // A refinement type is ordered like its base.
        let (left, right) = (
            self.without_refinement(left),
            self.without_refinement(right),
        );
        let ty = left.ty;
        let is_primitive = matches!(
            self.c.kind(ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char | Ty::Str | Ty::Bool
        );
        if is_primitive {
            let ir = match op {
                Op::Lt => BinaryOp::Lt,
                Op::Le => BinaryOp::Le,
                Op::Gt => BinaryOp::Gt,
                _ => BinaryOp::Ge,
            };
            return Expr::new(
                ExprKind::Binary(ir, Box::new(left), Box::new(right)),
                TypeTable::BOOL,
                span,
            );
        }
        let (Some(of), Some(order)) = (self.c.lang.comparable, self.c.lang.order) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        let func = self.c.program.traits[of].methods[0];
        self.effect(crate::effects::EffectKind::Call(func), span);
        let order_ty = self.c.ty(Ty::Enum(order, Vec::new()));
        let compared = Expr::new(
            ExprKind::CallTrait {
                of,
                args: Vec::new(),
                method: 0,
                self_ty: ty,
                type_args: Vec::new(),
                values: vec![left, right],
            },
            order_ty,
            span,
        );
        // `<=` is `!(… is .greater)`.
        let (case, holds) = match op {
            Op::Lt => ("less", true),
            Op::Gt => ("greater", true),
            Op::Le => ("greater", false),
            _ => ("less", false),
        };
        let cases = &self.c.program.enums[order].cases;
        let case = cases.iter().position(|c| c.name == case).unwrap_or(0) as u32;
        let test = Expr::new(
            ExprKind::Is(
                Box::new(compared),
                Box::new(Pattern::Variant(case, Vec::new())),
            ),
            TypeTable::BOOL,
            span,
        );
        if holds { test } else { not(test) }
    }
}

fn is_none(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::None => true,
        ast::ExprKind::Paren(inner) => is_none(inner),
        _ => false,
    }
}

impl Checker<'_> {
    /// Whether a list, a map or a tuple that is written out can be of this type, whatever its parts are. Only then the type is asked of it, since
    /// otherwise the message is about the two sides and not about their parts.
    fn shape_of(&self, e: &ast::Expr, ty: TyId) -> bool {
        let ty = self.underlying(self.below_optionals(ty));
        match (&e.kind, self.kind(ty)) {
            (ast::ExprKind::Paren(e), _) => self.shape_of(e, ty),
            (ast::ExprKind::List(_), Ty::List(_) | Ty::Set(_)) => true,
            (ast::ExprKind::Map(_), Ty::Map(..)) => true,
            (ast::ExprKind::Tuple(parts), Ty::Tuple(types)) => parts.len() == types.len(),
            _ => false,
        }
    }
}
