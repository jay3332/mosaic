//! Operators and conversions.

use std::collections::HashSet;

use mosaic_ir::{BinaryOp, Conversion, Dim, IntTy, Ty, TyId, UnaryOp, const_intrinsics as c};
use mosaic_solver::{Definition, Formula, Rational, Term};

use super::expr::whole;
use super::unknown::int_range;
use super::{Machine, Rounded};
use crate::math::{Range, is_false, is_true};
use crate::text::{Shown, Text};
use crate::value::{List, Value};

/// How numbers of a type are stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// An integer type, or `ByteSize` as `int64`.
    Int(IntTy),
    /// `float32`
    Single,
    /// `float`
    Double,
    /// A dimension. Lengths and times are computed with 64 bits. Where they aren't constant, terms for them are exact, and where the program
    /// compares what it has computed, either answer is possible if both are almost the same: see [`Machine::order`].
    Exact,
}

impl Machine<'_> {
    /// The type without refinements.
    pub(crate) fn base(&self, mut ty: TyId) -> &Ty {
        while let Ty::Refined(id) = self.program.types.get(ty) {
            ty = self.program.refined[*id].base;
        }
        self.program.types.get(ty)
    }

    pub(super) fn kind(&self, ty: TyId) -> Kind {
        match self.base(ty) {
            Ty::Int(int) => Kind::Int(*int),
            Ty::Dim(Dim::Bytes) => Kind::Int(IntTy::I64),
            Ty::Dim(_) => Kind::Exact,
            Ty::Float32 => Kind::Single,
            _ => Kind::Double,
        }
    }

    /// `!a`, `-a`
    pub(super) fn unary(&mut self, op: UnaryOp, ty: TyId, a: &Value) -> Value {
        match (op, self.base(ty)) {
            (UnaryOp::Not, Ty::Int(int)) => {
                let int = *int;
                let a = self.num(a);
                // Flips every bit: `-a - 1`, or what is left to the greatest number.
                let (_, most) = int.range();
                Value::Num(if int.signed() {
                    -a - 1
                } else {
                    Term::from(whole(most)) - a
                })
            }
            (UnaryOp::Not, _) => Value::Bool(!self.truth(a)),
            (UnaryOp::Neg, _) => {
                let a = -self.num(a);
                match self.kind(ty) {
                    Kind::Int(int) => self.checked(int, a),
                    _ => Value::Num(a),
                }
            }
        }
    }

    /// The number, if the type has it. Otherwise the program stops.
    fn checked(&mut self, int: IntTy, exact: Term) -> Value {
        let range = int_range(int);
        let (least, most) = (range.lo.expect("limited"), range.hi.expect("limited"));
        let inside = self.g.cx.le(&least.into(), &exact) & self.g.cx.le(&exact, &most.into());
        if is_false(&inside) {
            // Whatever comes after this doesn't matter, but it would go on with a longer number.
            self.stop_if(Formula::TRUE, "this number is too large for its type");
            return Value::Num(Term::zero());
        }
        // In a loop, numbers would get longer with each round.
        let limit = Rational::from(1i64 << 50) * Rational::from(1i64 << 50);
        let is_long = !self.g.cx.range(&exact).is_within(&-&limit, &limit);
        let result = if is_long && exact.as_constant().is_none() {
            let why = self.g.cx.note("a number that is too large for its type");
            let result = self.g.cx.loose_int(why, int_range(int));
            self.g.cx.fact_when(&inside, result.eq(&exact));
            result
        } else {
            exact
        };
        self.stop_if(!inside, "this number is too large for its type");
        Value::Num(result)
    }

    /// `a op b`, where `a` has type `ty` and `b` has type `other`.
    pub(super) fn binary(
        &mut self,
        op: BinaryOp,
        ty: TyId,
        other: TyId,
        a: &Value,
        b: &Value,
    ) -> Value {
        use BinaryOp::*;
        match op {
            Eq => return Value::Bool(self.equal_as(ty, a, b)),
            Ne => return Value::Bool(!self.equal_as(ty, a, b)),
            Lt | Le | Gt | Ge => return Value::Bool(self.compare(op, a, b)),
            Add if matches!(self.base(ty), Ty::Str | Ty::List(_)) => return self.append(a, b),
            _ => {}
        }
        if matches!(self.base(ty), Ty::Bool) {
            let (a, b) = (self.truth(a), self.truth(b));
            return Value::Bool(match op {
                BitAnd => a & b,
                BitOr => a | b,
                _ => !a.iff(b),
            });
        }
        let (x, y) = (self.num(a), self.num(b));
        match (self.kind(ty), self.kind(other)) {
            (Kind::Int(int), Kind::Int(_)) => {
                if *self.base(ty) == Ty::Dim(Dim::Bytes) && op == Div {
                    self.outside_if(self.g.cx.eq(&y, &Term::zero()), "a division by 0");
                    let quotient = self.g.cx.div(&x, &y);
                    return Value::Num(self.g.cx.rounded(quotient, true));
                }
                self.int_op(op, int, &x, &y)
            }
            // `ByteSize` times or divided by a `float`.
            (Kind::Int(int), _) => {
                let exact = if op == Mul {
                    self.g.cx.mul_where(&x, &y, &self.path)
                } else {
                    self.stop_if(self.g.cx.eq(&y, &Term::zero()), "a size is divided by 0");
                    self.g.cx.div(&x, &y)
                };
                if let (Some(x), Some(y)) = (x.as_constant(), y.as_constant())
                    && let Some(x) = x.to_i64()
                {
                    return match c::bytes_scale(op, x.into(), y.to_f64()) {
                        Ok(value) => Value::Num(whole(value).into()),
                        Err(_) => {
                            self.stop_if(Formula::TRUE, "this size is too large");
                            Value::Num(Term::zero())
                        }
                    };
                }
                let exact = self.g.cx.rounded(exact, true);
                let result = self.nearest(&exact);
                self.checked(int, result)
            }
            (Kind::Exact, _) | (_, Kind::Exact) => Value::Num(self.float_op(op, &x, &y, None)),
            (Kind::Single, _) => Value::Num(self.float_op(op, &x, &y, Some(23))),
            (Kind::Double, _) => Value::Num(self.float_op(op, &x, &y, Some(52))),
        }
    }

    /// The nearest whole number, halves away from 0.
    pub(super) fn nearest(&mut self, x: &Term) -> Term {
        let half = Rational::new(1, 2);
        let up = self.g.cx.floor(&(x + half.clone()));
        if self.g.cx.range(x).is_never_negative() {
            return up;
        }
        let down = -self.g.cx.floor(&(-x + half));
        let positive = self.g.cx.le(&Term::zero(), x);
        self.g.cx.ite(&positive, up, down)
    }

    /// The digits say how the result is rounded.
    fn float_op(&mut self, op: BinaryOp, x: &Term, y: &Term, digits: Option<u32>) -> Term {
        if let (Some(a), Some(b)) = (x.as_constant(), y.as_constant()) {
            let mut result = c::float_op(op, a.to_f64(), b.to_f64());
            if digits == Some(23) {
                result = f64::from(result as f32);
            }
            return match Rational::from_f64(result) {
                Some(result) => result.into(),
                None => {
                    self.outside_if(Formula::TRUE, "a result that isn't a finite number");
                    Term::zero()
                }
            };
        }
        let exact = match op {
            BinaryOp::Add => x + y,
            BinaryOp::Sub => x - y,
            BinaryOp::Mul => self.g.cx.mul_where(x, y, &self.path),
            BinaryOp::Div => {
                self.outside_if(self.g.cx.eq(y, &Term::zero()), "a division by 0");
                self.g.cx.div(x, y)
            }
            _ => {
                self.outside_if(self.g.cx.eq(y, &Term::zero()), "a division by 0");
                return self.float_rem(x, y);
            }
        };
        let products = !matches!(op, BinaryOp::Add | BinaryOp::Sub);
        self.outside_unless_finite(&exact, digits);
        match digits {
            None => {
                let before = self.how_rounded(x).max(self.how_rounded(y));
                let often = match before {
                    _ if self.is_never_rounded(op, x, y, &exact) => before,
                    None => Some(Rounded::Once),
                    Some(before) => Some(before.max(Rounded::Often)),
                };
                let Some(often) = often else {
                    return exact;
                };
                let is_input = exact.constant().is_zero() && exact.parts().len() == 1;
                let result = if is_input && self.how_rounded(&exact).is_none() {
                    // `d * 3 / 3` isn't always `d`, which nobody has rounded, so it gets a name of its own.
                    let own = self.g.cx.real("", self.g.cx.range(&exact));
                    let same = self.g.cx.eq(&own, &exact);
                    self.g.cx.fact(same);
                    own
                } else {
                    exact
                };
                let known = self.computed.entry(result.clone()).or_insert(often);
                *known = often.max(*known);
                result
            }
            Some(digits) => self.g.cx.rounded_to(exact, products, digits),
        }
    }

    /// A `float` can be too large for its type. A size without a limit is one of the layout, which is finite.
    fn outside_unless_finite(&mut self, exact: &Term, digits: Option<u32>) {
        let largest = if digits == Some(23) {
            f64::from(f32::MAX)
        } else {
            f64::MAX
        };
        let largest = Rational::from_f64(largest).expect("finite");
        let range = self.g.cx.range(exact);
        let is_size = digits.is_none();
        let is_over = |limit: &Option<Rational>| match limit {
            Some(limit) => limit.abs() > largest,
            None => !is_size,
        };
        if is_over(&range.lo) || is_over(&range.hi) {
            let fits = Formula::and([
                self.g.cx.le(exact, &largest.clone().into()),
                self.g.cx.le(&(-largest).into(), exact),
            ]);
            self.outside_if(!fits, "a result that isn't a finite number");
        }
    }

    /// `x % y`, which is exact.
    fn float_rem(&mut self, x: &Term, y: &Term) -> Term {
        if let Some(divisor) = y.as_constant().filter(|d| !d.is_zero()) {
            let size = divisor.abs();
            let parts = x / size.clone();
            let (up, down) = (self.g.cx.floor(&parts), -self.g.cx.floor(&-&parts));
            let positive = self.g.cx.le(&Term::zero(), x);
            let quotient = self.g.cx.ite(&positive, up, down);
            return x - quotient * size;
        }
        let why = self
            .g
            .cx
            .note("the rest of a division by a value that isn't constant");
        let rest = self.g.cx.loose_real(why, Range::ANY);
        self.g.cx.fact(x.ge(0).implies(rest.ge(0) & rest.le(x)));
        self.g.cx.fact(x.le(0).implies(rest.le(0) & rest.ge(x)));
        rest
    }

    fn int_op(&mut self, op: BinaryOp, int: IntTy, x: &Term, y: &Term) -> Value {
        use BinaryOp::*;
        // Where the program has stopped, values needn't be those of their types.
        let wide = |t: &Term, int: IntTy| {
            let value = t.as_constant()?.to_string().parse::<i128>().ok()?;
            let (least, most) = int.range();
            Some(value.clamp(least, most))
        };
        let right = if matches!(op, Shl | Shr) {
            IntTy::I32
        } else {
            int
        };
        // A product of constants is exact below too, and may be longer than 128 bits.
        if let (Some(a), Some(b)) = (wide(x, int), wide(y, right))
            && op != Mul
        {
            return match c::int_op(op, int, a, b) {
                Ok(value) => Value::Num(whole(value).into()),
                Err(stop) => {
                    self.stop_if(Formula::TRUE, stopped(stop));
                    Value::Num(Term::zero())
                }
            };
        }
        match op {
            Add => self.checked(int, x + y),
            Sub => self.checked(int, x - y),
            Mul => {
                let exact = self.g.cx.mul_where(x, y, &self.path);
                self.checked(int, exact)
            }
            Div | Rem => {
                self.stop_if(self.g.cx.eq(y, &Term::zero()), "a division by 0");
                let (quotient, rest) = self.divided(x, y);
                if op == Div {
                    self.checked(int, quotient)
                } else {
                    Value::Num(rest)
                }
            }
            BitAnd | BitOr | BitXor => Value::Num(self.bits(op, int, x, y)),
            Shl | Shr => {
                let bits = Term::from(i64::from(int.bits()));
                let inside = self.g.cx.le(&Term::zero(), y) & self.g.cx.lt(y, &bits);
                self.stop_if(!inside, "a shift by this many bits");
                self.shifted(op, int, x, y)
            }
            _ => unreachable!("compared before"),
        }
    }

    /// Quotient and rest of whole numbers.
    fn divided(&mut self, x: &Term, y: &Term) -> (Term, Term) {
        if let Some(divisor) = y.as_constant() {
            return if divisor.is_zero() {
                (Term::zero(), Term::zero())
            } else {
                self.g.cx.div_rem(x, divisor)
            };
        }
        if let Some(choices) = self.g.cx.choices(y) {
            let parts: Vec<_> = choices
                .iter()
                .map(|(_, divisor)| match divisor.is_zero() {
                    true => (Term::zero(), Term::zero()),
                    false => self.g.cx.div_rem(x, divisor),
                })
                .collect();
            let mut result = (Term::zero(), Term::zero());
            for (i, ((when, _), (quotient, rest))) in choices.iter().zip(parts).enumerate() {
                result = if i == 0 {
                    (quotient, rest)
                } else {
                    (
                        self.g.cx.ite(when, quotient, result.0),
                        self.g.cx.ite(when, rest, result.1),
                    )
                };
            }
            return result;
        }
        let why = self.g.cx.note("a division by a value that isn't constant");
        let quotient = self.g.cx.loose_int(why, Range::ANY);
        let rest = self.g.cx.loose_int(why, Range::ANY);
        let (size, limit) = (self.g.cx.abs(x.clone()), self.g.cx.abs(y.clone()));
        let part = self.g.cx.abs(quotient.clone());
        self.g.cx.fact(part.le(&size));
        let left = self.g.cx.abs(rest.clone());
        let any = y.ne(0);
        self.g.cx.fact(any.clone().implies(left.lt(&limit)));
        self.g.cx.fact(left.le(&size));
        self.g.cx.fact(x.ge(0).implies(rest.ge(0)));
        self.g.cx.fact(x.le(0).implies(rest.le(0)));
        let same_sign = (x.ge(0) & y.ge(0)) | (x.le(0) & y.le(0));
        self.g.cx.fact(same_sign.clone().implies(quotient.ge(0)));
        self.g.cx.fact((!same_sign).implies(quotient.le(0)));
        self.g
            .cx
            .fact((any & size.lt(&limit)).implies(quotient.eq(0) & rest.eq(x)));
        (quotient, rest)
    }

    fn bits(&mut self, op: BinaryOp, int: IntTy, x: &Term, y: &Term) -> Term {
        // `x & 0b111` is a rest, which many programs use.
        for (value, mask) in [(x, y), (y, x)] {
            let mask = mask.as_constant().and_then(Rational::to_i64);
            if op == BinaryOp::BitAnd
                && let Some(mask) = mask.filter(|m| *m >= 0)
                && let Some(size) = mask.checked_add(1).filter(|size| size & mask == 0)
            {
                let rounds = self.g.cx.floor(&(value / Rational::from(size)));
                return value - rounds * Rational::from(size);
            }
        }
        let why = self.g.cx.note("bits of values that aren't constant");
        let result = self.g.cx.loose_int(why, int_range(int));
        // Numbers that don't fit their type come from code that has stopped.
        let most = Term::from(whole(int.range().1));
        let (a, b) = (
            x.ge(0) & self.g.cx.le(x, &most),
            y.ge(0) & self.g.cx.le(y, &most),
        );
        match op {
            BinaryOp::BitAnd => {
                self.g.cx.fact(a.implies(result.ge(0) & result.le(x)));
                self.g.cx.fact(b.implies(result.ge(0) & result.le(y)));
            }
            BinaryOp::BitOr => {
                let least = self.g.cx.max([x.clone(), y.clone()]);
                let limits = result.ge(least) & result.le(x + y);
                self.g.cx.fact((a & b).implies(limits));
            }
            _ => {
                let limits = result.ge(0) & result.le(x + y);
                self.g.cx.fact((a & b).implies(limits));
            }
        }
        result
    }

    fn shifted(&mut self, op: BinaryOp, int: IntTy, x: &Term, y: &Term) -> Value {
        if let Some(by) = y.as_constant().and_then(Rational::to_i64)
            && (0..62).contains(&by)
        {
            let factor = Rational::from(1i64 << by);
            if op == BinaryOp::Shr {
                return Value::Num(self.g.cx.floor(&(x / factor)));
            }
            let exact = x * factor;
            let range = int_range(int);
            let (least, most) = (range.lo.expect("limited"), range.hi.expect("limited"));
            if self.g.cx.range(&exact).is_within(&least, &most) {
                return Value::Num(exact);
            }
        }
        let why = self.g.cx.note("a shift");
        Value::Num(self.g.cx.loose_int(why, int_range(int)))
    }

    /// `<`, `<=`, `>`, `>=`
    fn compare(&mut self, op: BinaryOp, a: &Value, b: &Value) -> Formula {
        let (a, b) = (self.settle(a), self.settle(b));
        if let (Value::Str(a), Value::Str(b)) = (&a, &b) {
            if let (Some(a), Some(b)) = (a.as_const(), b.as_const()) {
                return c::int_compare(op, Some(a.cmp(b))).into();
            }
            if a.is_same(b) {
                return matches!(op, BinaryOp::Le | BinaryOp::Ge).into();
            }
            let why = self.g.cx.note("the order of two strings");
            return self.g.cx.loose_truth(why);
        }
        let (a, b) = (self.num(&a), self.num(&b));
        if let Some((is_less, is_equal)) = self.order(&a, &b) {
            return match op {
                BinaryOp::Lt => is_less,
                BinaryOp::Le => is_less | is_equal,
                BinaryOp::Gt => !(is_less | is_equal),
                _ => !is_less,
            };
        }
        match op {
            BinaryOp::Lt => self.g.cx.lt(&a, &b),
            BinaryOp::Le => self.g.cx.le(&a, &b),
            BinaryOp::Gt => self.g.cx.lt(&b, &a),
            _ => self.g.cx.le(&b, &a),
        }
    }

    /// Whether an operation on two sizes always gives a number that a `float` has.
    fn is_never_rounded(&self, op: BinaryOp, x: &Term, y: &Term, exact: &Term) -> bool {
        let is_whole = |t: &Term| self.g.cx.is_whole(t);
        if is_whole(x) && is_whole(y) && is_whole(exact) {
            return true;
        }
        let is_power = |t: &Term| {
            let value = t.as_constant().map(|v| v.to_f64().abs());
            value.is_some_and(|v| v.is_normal() && v.to_bits() << 12 == 0)
        };
        match op {
            BinaryOp::Mul => is_power(x) || is_power(y),
            BinaryOp::Div => is_power(y),
            // Sizes that the window gives are multiples of 1/64, and so are their sums.
            _ => {
                let g = &self.g;
                let given = [&g.given_width, &g.given_height, &g.window.0, &g.window.1];
                let is_fine = |t: &Term| {
                    let is_part = |v: &Rational| (v * &Rational::from(64)).is_integer();
                    is_part(t.constant())
                        && (t.parts().iter())
                            .all(|(var, by)| by.is_integer() && given.contains(&&Term::from(*var)))
                };
                is_fine(x) && is_fine(y)
            }
        }
    }

    /// How a size was rounded, or `None` if it never was. The largest of some and one of two are as rounded as
    /// what they are chosen from.
    fn how_rounded(&self, size: &Term) -> Option<Rounded> {
        let mut seen = HashSet::new();
        let mut open = vec![size];
        let mut often = None;
        while let Some(size) = open.pop() {
            if let Some(known) = self.computed.get(size) {
                often = often.max(Some(*known));
                continue;
            }
            for (var, _) in size.parts() {
                if !seen.insert(*var) {
                    continue;
                }
                match &self.g.cx.solver.vars().info(*var).definition {
                    Some(Definition::Ite(_, terms)) => open.extend(terms),
                    Some(Definition::Max(terms) | Definition::Min(terms)) => open.extend(terms),
                    None => {}
                }
            }
        }
        often
    }

    /// Whether a size is less than another one, and whether it is the same, if the program has rounded one of them and they may be almost the
    /// same: then either is possible.
    pub(super) fn order(&mut self, a: &Term, b: &Term) -> Option<(Formula, Formula)> {
        if self.computed.is_empty() {
            return None;
        }
        // Rounding once keeps the order, so what is at most a `float` isn't more than it afterwards.
        let (of_a, of_b) = (self.how_rounded(a), self.how_rounded(b));
        let most = of_a.max(of_b)?;
        let keeps_order = most == Rounded::Once && (of_a.is_none() || of_b.is_none());
        // Far more than rounding makes of the largest sizes that there are, and far less than anybody sees.
        let slack = match most {
            Rounded::InLayout => Rational::new(1, 64),
            _ => Rational::new(1, 1 << 24),
        };
        let slack = Term::from(slack);
        let is_less = self.g.cx.lt(&(a + &slack), b);
        let is_more = self.g.cx.lt(&(b + &slack), a);
        if is_true(&is_less) || is_true(&is_more) {
            return Some((is_less, Formula::FALSE));
        }
        // The same question has the same answer.
        if let Some(known) = self.orders.get(&(a.clone(), b.clone())) {
            return Some(known.clone());
        }
        let why = self
            .g
            .cx
            .note("which of two computed sizes is larger if they are almost the same");
        let [less, equal] = [(), ()].map(|()| self.g.cx.loose_truth(why));
        self.g.cx.fact(is_less.clone().implies(less.clone()));
        self.g.cx.fact(less.clone().implies(!&is_more));
        self.g
            .cx
            .fact(equal.clone().implies(!&less & !is_less & !is_more));
        let more = !(less.clone() | &equal);
        if keeps_order {
            self.g.cx.fact(self.g.cx.le(a, b).implies(!&more));
            self.g.cx.fact(self.g.cx.le(b, a).implies(!&less));
        }
        // Most runs decide as if nothing was rounded. Without this, the smallest example is one that only the slack allows, and it fails.
        let exactly = [
            less.clone().iff(self.g.cx.lt(a, b)),
            equal.clone().iff(self.g.cx.eq(a, b)),
        ];
        self.g.cx.usual.extend(exactly);
        let turned = (more, equal.clone());
        self.orders.insert((b.clone(), a.clone()), turned);
        let known = (less, equal);
        self.orders.insert((a.clone(), b.clone()), known.clone());
        Some(known)
    }

    /// Strings or lists, one after the other.
    pub(super) fn append(&mut self, a: &Value, b: &Value) -> Value {
        let (x, y) = (self.settle(a), self.settle(b));
        match (&x, &y) {
            (Value::Str(x), Value::Str(y)) => {
                Value::Str(self.one_of_few(Text::joined([x.clone(), y.clone()])))
            }
            (Value::List(List::Known(x)), Value::List(List::Known(y))) => {
                Value::list(x.iter().chain(y.iter()).cloned().collect())
            }
            (Value::List(_), Value::List(_)) => {
                let count = self.count(&x) + self.count(&y);
                let ((Value::List(List::Unknown(list)), _) | (_, Value::List(List::Unknown(list)))) =
                    (&x, &y)
                else {
                    unreachable!("one of them isn't known")
                };
                let inside = self.g.cx.le(&count, &i32::MAX.into());
                self.stop_if(!inside, "this list is too long");
                self.other_items(list, count)
            }
            (Value::Either(both), _) => {
                let then = self.append(&both.then, &y);
                let otherwise = self.append(&both.otherwise, &y);
                self.join(&both.when, then, otherwise)
            }
            (_, Value::Either(both)) => {
                let then = self.append(&x, &both.then);
                let otherwise = self.append(&x, &both.otherwise);
                self.join(&both.when, then, otherwise)
            }
            _ => self.any("a value of an unknown type", mosaic_ir::TypeTable::ERROR),
        }
    }

    /// A conversion that the checker allowed.
    pub(super) fn convert(&mut self, how: Conversion, from: TyId, to: TyId, value: Value) -> Value {
        if is_false(&self.path) {
            return Value::Void;
        }
        match how {
            Conversion::IntToInt | Conversion::Retag | Conversion::Refine => value,
            Conversion::FromNever => Value::Void,
            Conversion::Wrap => Value::some(value),
            Conversion::TextView => {
                let text = self.text(&value);
                Value::View(std::rc::Rc::new(crate::value::Fragment::Text(text)))
            }
            Conversion::IntToFloat | Conversion::FloatToFloat => {
                let value = self.num(&value);
                let digits = if self.kind(to) == Kind::Single {
                    23
                } else {
                    52
                };
                if how == Conversion::FloatToFloat && digits == 52 {
                    return Value::Num(value);
                }
                Value::Num(self.rounded_to(value, digits))
            }
            Conversion::ToString => self.as_text(from, &value),
        }
    }

    /// The nearest `float` or `float32`.
    fn rounded_to(&mut self, value: Term, digits: u32) -> Term {
        if let Some(constant) = value.as_constant() {
            let near = constant.to_f64();
            let near = if digits == 23 {
                f64::from(near as f32)
            } else {
                near
            };
            return match Rational::from_f64(near) {
                Some(near) => near.into(),
                None => {
                    self.outside_if(Formula::TRUE, "a number that is too large for `float32`");
                    value
                }
            };
        }
        self.outside_unless_finite(&value, Some(digits));
        self.g.cx.rounded_to(value, true, digits)
    }

    /// A primitive as text.
    fn as_text(&mut self, from: TyId, value: &Value) -> Value {
        let ty = self.base(from).clone();
        let shown = match ty {
            Ty::Str => return value.clone(),
            Ty::Bool => {
                let when = self.truth(value);
                let (yes, no) = (Text::constant("true"), Text::constant("false"));
                return Value::Str(Text::either(&when, yes, no));
            }
            Ty::Int(_) => Shown::Int,
            Ty::Float => Shown::Float,
            Ty::Float32 => Shown::Float32,
            Ty::Dim(dim) => Shown::Dim(dim),
            Ty::Char => Shown::Char,
            Ty::Color => Shown::Color,
            _ => return self.any("a value as text", mosaic_ir::TypeTable::STR),
        };
        let value = self.num(value);
        Value::Str(Text::number(value, shown))
    }
}

/// Why an operation on integers stops the program.
fn stopped(stop: c::Stop) -> &'static str {
    match stop {
        c::Stop::Overflow => "this number is too large for its type",
        c::Stop::DivisionByZero => "a division by 0",
        c::Stop::ShiftAmount => "a shift by this many bits",
    }
}
