//! Operators.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    BinaryOp, BlockId, Expr, ExprKind, Pattern, Stmt, StmtKind, Ty, TyId, TypeTable, UnaryOp,
};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::call::after;
use super::expr::dimension;
use super::flexible::is_float_literal;
use super::infer::is_inert;
use super::{Body, VarKind, Want};
use crate::decl::Structural;
use crate::text::is_inside;

/// Whether an operator compares its sides, or looks for one in the other.
pub(super) fn is_test(op: Op) -> bool {
    matches!(
        op,
        Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::In
    )
}

/// The left side of an operator: written, or already found, as in `t += e`.
struct Side<'a> {
    ast: &'a ast::Expr,
    found: Option<Expr>,
}

/// How a value becomes a condition.
pub(super) struct Test {
    pub title: &'static str,
    pub before: String,
    pub after: String,
}

/// Whether some code reads a variable, and never assigns it.
fn uses(code: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    if !name.chars().all(is_part) {
        return false;
    }
    // Strings and the code in them, which take turns.
    let mut open: Vec<char> = Vec::new();
    let mut found = false;
    let mut before = ' ';
    let mut chars = code.char_indices();
    while let Some((at, c)) = chars.next() {
        let is_text = open.last() == Some(&'"');
        match c {
            '\\' if is_text => {
                chars.next();
            }
            '"' if is_text => {
                open.pop();
            }
            '"' => open.push('"'),
            '{' if !is_text || before == '$' => open.push('{'),
            '}' if !is_text => {
                open.pop();
            }
            _ => {}
        }
        let rest = &code[at..];
        let starts = !is_part(before) && before != '.' && (!is_text || before == '$');
        before = c;
        let Some(after) = rest.strip_prefix(name).filter(|_| starts) else {
            continue;
        };
        if after.starts_with(is_part) {
            continue;
        }
        let after = after.trim_start();
        if !is_text && after.starts_with('=') && !after.starts_with("==") {
            return false;
        }
        // `Card(user: …)` names a property.
        found |= is_text || !after.starts_with(':');
    }
    found
}

impl<'a> Body<'_, 'a> {
    pub(super) fn unary(
        &mut self,
        op: ast::UnaryOp,
        operand: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        match op {
            ast::UnaryOp::Neg => {
                if let ast::ExprKind::Number(number) = &operand.kind {
                    let value = self.number(number, true, span, want);
                    self.c.index.types.push((operand.span, value.ty));
                    return value;
                }
                let want = want.filter(|_| self.is_flexible(operand));
                let value = self.value(operand, want);
                let value = self.without_refinement(value);
                let ty = value.ty;
                match self.c.kind(ty) {
                    Ty::Error | Ty::Never => return value,
                    Ty::Int(int) if int.signed() => {}
                    Ty::Float | Ty::Float32 | Ty::Dim(_) => {}
                    _ if let Some(id) = self.vector(ty) => {
                        return self.negative_vector(id, value, span);
                    }
                    _ => {
                        let shown = self.show(ty);
                        self.report(Diagnostic::error(
                            "type.operator",
                            span,
                            format!("a `{shown}` has no negative, so `-` doesn't work on it"),
                        ));
                        return self.error(span);
                    }
                }
                Expr::new(ExprKind::Unary(UnaryOp::Neg, Box::new(value)), ty, span)
            }
            ast::UnaryOp::Not => {
                let value = self.value(operand, None);
                let value = self.without_refinement(value);
                let ty = value.ty;
                match self.c.kind(ty) {
                    Ty::Error | Ty::Never => value,
                    Ty::Bool | Ty::Int(_) => {
                        self.not_the_view(operand);
                        Expr::new(ExprKind::Unary(UnaryOp::Not, Box::new(value)), ty, span)
                    }
                    _ => {
                        if self.meant_as_whole(ty, operand.span, span) {
                            return self.error(span);
                        }
                        if !self.own_in_rule(operand, ty) {
                            self.not_a_bool(ty, operand.span, span);
                        }
                        Expr::new(ExprKind::Error, TypeTable::BOOL, span)
                    }
                }
            }
        }
    }

    /// Remembers that a test starts with `!`.
    pub(super) fn not_first(&mut self, first: &ast::Expr, whole: Span) {
        if matches!(first.kind, ast::ExprKind::Unary(ast::UnaryOp::Not, _)) {
            self.not_first = Some((first.span, whole));
        }
    }

    /// Reports `!a == b` and `!a is p` where `a` isn't a `bool`. Then `!` is meant for all of it.
    fn meant_as_whole(&mut self, ty: TyId, operand: Span, not: Span) -> bool {
        let Some((_, whole)) = self.not_first.filter(|(first, _)| *first == not) else {
            return false;
        };
        let shown = self.show(ty);
        let text = self.c.text(operand);
        let edits = vec![
            Edit {
                span: operand.at_start(),
                text: "(".into(),
            },
            Edit {
                span: whole.at_end(),
                text: ")".into(),
            },
        ];
        self.report(
            Diagnostic::error(
                "type.operator",
                Span::new(not.file, not.start, operand.start),
                format!("this `!` is only for `{text}`, which is a `{shown}` and not a `bool`"),
            )
            .fix_edits(FixStatus::Certain, "put the test into parentheses", edits),
        );
        true
    }

    /// `!x` with something that isn't a `bool`, with the test that is most likely meant.
    fn not_a_bool(&mut self, ty: TyId, span: Span, whole: Span) {
        if self.c.has_error(ty) {
            return;
        }
        let shown = self.show(ty);
        let text = self.c.text(span);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("`!` works on a `bool`, and this is a `{shown}`"),
        );
        if matches!(self.c.kind(ty), Ty::Optional(_)) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "test whether there is no value",
                whole,
                format!("{text} == none"),
            );
        }
        self.report(diagnostic);
    }

    /// A condition for `while`, a guard, `&&` and `||`.
    pub(super) fn condition(&mut self, e: &'a ast::Expr) -> Expr {
        self.condition_for(e, None, None)
    }

    /// A condition, and what runs if it holds. `binding` is the block of views that gets the names of `let`.
    pub(super) fn condition_for(
        &mut self,
        e: &'a ast::Expr,
        body: Option<Span>,
        binding: Option<BlockId>,
    ) -> Expr {
        let value = self.value(e, Some(TypeTable::BOOL));
        if self.fits(value.ty, TypeTable::BOOL) {
            self.not_the_view(e);
            return self.convert(value, TypeTable::BOOL, e.span);
        }
        if self.own_in_rule(e, value.ty) {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, e.span);
        }
        let shown = self.show(value.ty);
        let mut diagnostic = Diagnostic::error(
            "type.mismatch",
            e.span,
            format!("a condition is a `bool`, and this is a `{shown}`"),
        );
        if let Some(Test {
            title,
            before,
            after,
        }) = self.test_for(value.ty, e.span, body)
        {
            let edit = |span: Span, text: String| Edit { span, text };
            let edits = [
                edit(e.span.at_start(), before),
                edit(e.span.at_end(), after),
            ];
            let is_let = !edits[0].text.is_empty();
            let edits = edits.into_iter().filter(|e| !e.text.is_empty()).collect();
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
            if is_let {
                self.name_again(value.ty, e.span, binding);
            }
        } else if let ast::ExprKind::Unary(ast::UnaryOp::Not, inner) = &e.kind
            && let Some(test) = self.test_for(value.ty, inner.span, None)
        {
            // `!xs.count`: `!` changes the bits of an integer.
            let new = format!("{} == 0", self.c.text(inner.span));
            diagnostic = diagnostic.fix(FixStatus::Likely, test.title, e.span, new);
        } else if self.is_optional_event(e) {
            let title = "ask whether somebody handles it";
            diagnostic = diagnostic.fix(FixStatus::Likely, title, e.span.at_end(), " != none");
        }
        self.report(diagnostic);
        Expr::new(ExprKind::Error, TypeTable::BOOL, e.span)
    }

    /// Gives a value its name again, now that there is one, as `let user = user` does. Then what follows is checked as
    /// if that was written.
    pub(super) fn name_again(&mut self, ty: TyId, at: Span, binding: Option<BlockId>) {
        if let Ty::Optional(inner) = *self.c.kind(ty) {
            let name = Symbol::new(self.c.text(at));
            let outer = std::mem::replace(&mut self.binding, binding);
            self.bind_name(ast::Ident { name, span: at }, inner, VarKind::Pattern);
            self.binding = outer;
        }
    }

    /// The condition that is most likely meant by a value that isn't a `bool`. `body` is what runs if it holds.
    pub(super) fn test_for(&self, ty: TyId, at: Span, body: Option<Span>) -> Option<Test> {
        let text = self.c.text(at);
        let mut chars = text.chars();
        if !chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) {
            return None;
        }
        let (title, after) = match self.c.kind(ty) {
            Ty::Optional(_) if body.is_some_and(|body| uses(self.c.text(body), text)) => {
                return Some(Test {
                    title: "take its value if there is one",
                    before: format!("let {text} = "),
                    after: String::new(),
                });
            }
            Ty::Optional(_) => ("test whether there is a value", " != none"),
            Ty::Int(_) => ("compare it with 0", " != 0"),
            Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Str => {
                ("test whether it has something", ".count > 0")
            }
            _ => return None,
        };
        Some(Test {
            title,
            before: String::new(),
            after: after.into(),
        })
    }

    pub(super) fn binary(
        &mut self,
        op: Op,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        match op {
            Op::And | Op::Or => self.logic(op, a, b, span),
            Op::Coalesce => self.or_else(a, b, span, want),
            Op::In => self.contained_in(a, b, span),
            Op::Eq | Op::Ne => self.equality(op, a, b, span),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => self.comparison(op, a, b, span),
            _ => {
                let side = Side {
                    ast: a,
                    found: None,
                };
                self.arithmetic(op, side, b, span, want)
            }
        }
    }

    /// `a + b` for `a += b`, where `a` was found before.
    pub(super) fn binary_with(
        &mut self,
        op: Op,
        read: Expr,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
    ) -> Expr {
        let side = Side {
            ast: a,
            found: Some(read),
        };
        self.arithmetic(op, side, b, span, None)
    }

    fn logic(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
        let left = self.condition(a);
        let before = self.flow.fork();
        self.assume(&left, op == Op::And);
        let right = self.condition(b);
        self.flow.back(before);
        let (left, right) = (Box::new(left), Box::new(right));
        let kind = if op == Op::And {
            ExprKind::And(left, right)
        } else {
            ExprKind::Or(left, right)
        };
        Expr::new(kind, TypeTable::BOOL, span)
    }

    // Arithmetic

    /// Finds both sides of an operator between numbers.
    fn numbers(&mut self, a: Side<'a>, b: &'a ast::Expr, want: Want) -> (Expr, Expr) {
        let a_flexible = a.found.is_none() && self.is_flexible(a.ast);
        let b_flexible = self.is_flexible(b);
        let left = |s: &mut Self, want: Want| match a.found.clone() {
            Some(found) => found,
            None => s.value(a.ast, want),
        };
        match (a_flexible, b_flexible) {
            (true, true) => {
                let want = want.map(|w| {
                    let below = self.c.below_optionals(w);
                    self.c.underlying(below)
                });
                let is_number = want.is_some_and(|w| self.is_number(w));
                let ty = Some(want.filter(|_| is_number).unwrap_or(TypeTable::INT));
                let left = left(self, ty);
                (left, self.value(b, ty))
            }
            (true, false) => {
                let right = self.value(b, None);
                let ty = self.type_beside(right.ty);
                (left(self, ty), right)
            }
            (false, true) => {
                let left = left(self, None);
                let ty = self.type_beside(left.ty);
                let right = self.value(b, ty);
                (left, right)
            }
            (false, false) => {
                // A `float` literal beside a `float32` is one too.
                if is_float_literal(b) {
                    let left = left(self, None);
                    let ty = self.c.underlying(left.ty);
                    let right = self.value(b, Some(ty).filter(|t| *t == TypeTable::FLOAT32));
                    return (left, right);
                }
                if a.found.is_none() && is_float_literal(a.ast) {
                    let right = self.value(b, None);
                    let ty = self.c.underlying(right.ty);
                    let ty = Some(ty).filter(|t| *t == TypeTable::FLOAT32);
                    return (left(self, ty), right);
                }
                let left = left(self, None);
                (left, self.value(b, None))
            }
        }
    }

    /// What integer literals become beside a value of a type.
    fn type_beside(&mut self, ty: TyId) -> Want {
        let base = self.c.underlying(ty);
        match self.c.kind(base) {
            Ty::Dim(_) => Some(TypeTable::FLOAT),
            Ty::Error => Some(TypeTable::ERROR),
            _ if self.is_number(base) => Some(base),
            _ if self.vector(base).is_some() => Some(TypeTable::FLOAT),
            _ => None,
        }
    }

    fn is_number(&self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Int(_) | Ty::Float | Ty::Float32)
    }

    fn arithmetic(
        &mut self,
        op: Op,
        a: Side<'a>,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        let a_ast = a.ast;
        if matches!(op, Op::Shl | Op::Shr) {
            return self.shift(op, a, b, span, want);
        }
        let (left, right) = self.numbers(a, b, want);
        let (left, right) = (
            self.without_refinement(left),
            self.without_refinement(right),
        );
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return self.error(span);
        }
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            Op::Mul => BinaryOp::Mul,
            Op::Div => BinaryOp::Div,
            Op::Rem => BinaryOp::Rem,
            Op::BitAnd => BinaryOp::BitAnd,
            Op::BitOr => BinaryOp::BitOr,
            _ => BinaryOp::BitXor,
        };
        let (x, y) = (left.ty, right.ty);
        let make = |a: Expr, b: Expr, ty: TyId| {
            Expr::new(ExprKind::Binary(ir, Box::new(a), Box::new(b)), ty, span)
        };
        if matches!(op, Op::BitAnd | Op::BitOr | Op::BitXor) {
            if x == y && matches!(self.c.kind(x), Ty::Int(_)) {
                return make(left, right, x);
            }
            self.wrong_operands(op, &left, &right, a_ast, b, span);
            return self.error(span);
        }
        if x == y && self.is_number(x) {
            return make(left, right, x);
        }
        if x == TypeTable::STR && y == TypeTable::STR && op == Op::Add {
            let mut parts = match left.kind {
                ExprKind::Concat(parts) => parts,
                _ => vec![left],
            };
            parts.push(right);
            return Expr::new(ExprKind::Concat(parts), TypeTable::STR, span);
        }
        if op == Op::Mul {
            self.check_share(&left, b);
            self.check_share(&right, a_ast);
        }
        let (left, right) = match self.moments(op, left, right, span) {
            Ok(value) => return value,
            Err(operands) => *operands,
        };
        let (left, right) = match self.vectors(op, left, right, span) {
            Ok(value) => return value,
            Err(operands) => *operands,
        };
        match self.dimensions(op, left, right, span) {
            Ok(value) => value,
            Err(operands) => {
                let (left, right) = *operands;
                self.wrong_operands(op, &left, &right, a_ast, b, span);
                self.error(span)
            }
        }
    }

    /// Arithmetic with dimensions, in the order of the table of chapter 4. Gives the operands back if there is none.
    fn dimensions(
        &mut self,
        op: Op,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<Expr, Box<(Expr, Expr)>> {
        let (x, y) = (left.ty, right.ty);
        let a_dim = dimension(self.c.kind(x)).is_some();
        let b_dim = dimension(self.c.kind(y)).is_some();
        let ratio = TypeTable::RATIO;
        let ir = match op {
            Op::Add => BinaryOp::Add,
            Op::Sub => BinaryOp::Sub,
            Op::Mul => BinaryOp::Mul,
            Op::Div => BinaryOp::Div,
            _ => BinaryOp::Rem,
        };
        let make = |a: Expr, b: Expr, ty: TyId| {
            Expr::new(ExprKind::Binary(ir, Box::new(a), Box::new(b)), ty, span)
        };
        let is_sum = matches!(op, Op::Add | Op::Sub | Op::Rem);
        if is_sum && a_dim && x == y {
            return Ok(make(left, right, x));
        }
        // The number that a factor is.
        let factor = |s: &mut Self, value: Expr| s.try_convert(value, TypeTable::FLOAT);
        match op {
            Op::Mul | Op::Div if a_dim && (!b_dim || y == ratio) && !(op == Op::Div && x == y) => {
                match factor(self, right) {
                    Ok(right) => Ok(make(left, right, x)),
                    Err(right) => Err(Box::new((left, right))),
                }
            }
            Op::Mul if b_dim && (!a_dim || x == ratio) => match factor(self, left) {
                Ok(left) => {
                    let ty = y;
                    // The dimension stands on the left in the intermediate representation, and is still evaluated second.
                    let mut before = Vec::new();
                    let left = if is_inert(&right) || is_inert(&left) {
                        left
                    } else {
                        self.name_value(left, &mut before)
                    };
                    Ok(after(before, make(right, left, ty)))
                }
                Err(left) => Err(Box::new((left, right))),
            },
            Op::Div if a_dim && x == y => Ok(make(left, right, TypeTable::FLOAT)),
            _ if x == ratio && !b_dim || y == ratio && !a_dim => {
                let left = match factor(self, left) {
                    Ok(left) => left,
                    Err(left) => return Err(Box::new((left, right))),
                };
                match factor(self, right) {
                    Ok(right) => Ok(make(left, right, TypeTable::FLOAT)),
                    Err(right) => Err(Box::new((left, right))),
                }
            }
            _ => Err(Box::new((left, right))),
        }
    }

    /// An operator with a side that never gives a value.
    fn never_both(&mut self, left: Expr, right: Expr, span: Span) -> Expr {
        let stmt = |value: Expr| Stmt {
            span: value.span,
            kind: StmtKind::Expr(value),
        };
        Expr::new(
            ExprKind::Block(vec![stmt(left), stmt(right)], None),
            TypeTable::NEVER,
            span,
        )
    }

    fn shift(&mut self, op: Op, a: Side<'a>, b: &'a ast::Expr, span: Span, want: Want) -> Expr {
        let left = match a.found {
            Some(found) => found,
            None => {
                // `float(3 << x)` shifts integers all the same.
                let is_int = |s: &Self, w: TyId| {
                    let below = s.c.underlying(s.c.below_optionals(w));
                    matches!(s.c.kind(below), Ty::Int(_))
                };
                let want = want.filter(|w| is_int(self, *w) && self.is_flexible(a.ast));
                self.value(a.ast, want)
            }
        };
        let left = self.without_refinement(left);
        let right = self.value(b, Some(TypeTable::INT));
        if self.c.has_error(left.ty) || self.c.has_error(right.ty) {
            return self.error(span);
        }
        let ty = left.ty;
        if !matches!(self.c.kind(ty), Ty::Int(_)) || !self.fits(right.ty, TypeTable::INT) {
            self.wrong_operands(op, &left, &right, a.ast, b, span);
            return self.error(span);
        }
        let right = self.convert(right, TypeTable::INT, b.span);
        let ir = if op == Op::Shl {
            BinaryOp::Shl
        } else {
            BinaryOp::Shr
        };
        Expr::new(
            ExprKind::Binary(ir, Box::new(left), Box::new(right)),
            ty,
            span,
        )
    }

    // Comparing

    /// Both sides of a comparison, with a type in common, or `None` after a report.
    fn alike(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr) -> Option<(Expr, Expr)> {
        let (left, right) = match (self.is_flexible(a), self.is_flexible(b)) {
            (true, false) => {
                let right = self.value(b, None);
                let left = self.beside(a, right.ty);
                (left, right)
            }
            (false, true) => {
                let left = self.value(a, None);
                let right = self.beside(b, left.ty);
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
            (false, false) => {
                let left = self.value(a, None);
                let is_narrow =
                    is_float_literal(b) && self.c.underlying(left.ty) == TypeTable::FLOAT32;
                let right = self.value(b, is_narrow.then_some(TypeTable::FLOAT32));
                (left, right)
            }
        };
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
        let left = self.below_optional(left, ty);
        let left = self.convert(left, ty, a.span);
        let right = self.below_optional(right, ty);
        Some((left, self.convert(right, ty, b.span)))
    }

    /// A flexible side of a comparison, beside a value of a type.
    fn beside(&mut self, e: &'a ast::Expr, ty: TyId) -> Expr {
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
        let span = a.span.to(b.span);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            span,
            format!("`{}` can't compare a `{x}` with a `{y}`", op.text()),
        );
        for (value, e) in [(left, a), (right, b)] {
            if self.loaded_type(value.ty).is_some() {
                self.report(diagnostic.note(self.how_to_read(e.span)));
                return;
            }
        }
        if let Some((at, new)) = self.compares_case_with_text((left, a), (right, b)) {
            let title = format!("use `{new}`");
            self.report(diagnostic.fix(FixStatus::Certain, title, at, new));
            return;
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

    fn equality(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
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

    fn comparison(&mut self, op: Op, a: &'a ast::Expr, b: &'a ast::Expr, span: Span) -> Expr {
        let Some((left, right)) = self.alike(op, a, b) else {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        };
        if left.ty == TypeTable::NEVER || right.ty == TypeTable::NEVER {
            return self.never_both(left, right, span);
        }
        let reported = self.c.diagnostics.len();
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
        let mut diagnostic = Diagnostic::error(
            "type.not_comparable",
            span,
            format!("values of type `{shown}` have no order, because it isn't `Comparable`"),
        );
        diagnostic = match self.c.kind(ty) {
            Ty::Param(..) => self.c.with_bound(diagnostic, ty, "Comparable", span),
            Ty::Optional(_) => diagnostic.note("`??` or `if let` take care of `none` first"),
            Ty::Struct(..) | Ty::Enum(..) => diagnostic.note(format!(
                "`extend {shown}: Comparable {{ func compare(other: {shown}) -> Order … }}` gives them one"
            )),
            _ => diagnostic,
        };
        self.report(diagnostic);
        false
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

    // Indexes

    /// `a[i]`
    pub(super) fn index(&mut self, of: Expr, index: &'a ast::Expr, span: Span) -> Expr {
        let of = self.without_refinement(of);
        match *self.c.kind(of.ty) {
            Ty::List(item) => {
                let index = self.position(index);
                let Some(func) = self.c.lang.list_at else {
                    return self.error(span);
                };
                Expr::new(
                    ExprKind::Call(func, vec![item], vec![of, index]),
                    item,
                    span,
                )
            }
            Ty::Map(k, v) => {
                let key = self.check(index, k);
                let ty = self.c.optional(v);
                let Some(func) = self.c.lang.map_get else {
                    return self.error(span);
                };
                Expr::new(ExprKind::Call(func, vec![k, v], vec![of, key]), ty, span)
            }
            Ty::Error | Ty::Never => {
                self.value(index, Some(TypeTable::ERROR));
                self.error(span)
            }
            Ty::Optional(_)
                if self.is_entry(&of) && self.assigning.is_some_and(|a| is_inside(span, a)) =>
            {
                self.value(index, None);
                self.change_in_entry(of.span, index.span);
                self.error(span)
            }
            _ => {
                self.value(index, None);
                let shown = self.show(of.ty);
                let mut diagnostic = Diagnostic::error(
                    "type.operator",
                    span,
                    format!("`[ ]` gives an item of a list or map, and this is a `{shown}`"),
                );
                diagnostic = match self.c.kind(of.ty) {
                    Ty::Str => diagnostic.note(
                        "`chars()` gives the characters, and `slice(a, b)` a part of the text",
                    ),
                    Ty::Optional(_) => {
                        diagnostic.note("`?.` or `if let` take care of `none` first")
                    }
                    Ty::Tuple(_) => {
                        diagnostic.note("the parts of a tuple are `.0`, `.1` and so on")
                    }
                    _ => diagnostic,
                };
                self.report(diagnostic);
                self.error(span)
            }
        }
    }
}

/// `!e`
pub(super) fn not(e: Expr) -> Expr {
    let span = e.span;
    Expr::new(
        ExprKind::Unary(UnaryOp::Not, Box::new(e)),
        TypeTable::BOOL,
        span,
    )
}

fn is_none(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::None => true,
        ast::ExprKind::Paren(inner) => is_none(inner),
        _ => false,
    }
}
