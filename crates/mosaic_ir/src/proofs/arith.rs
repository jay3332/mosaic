//! Arithmetic on numbers that are known in part.

use super::facts::{INF, Lin, Origin, State, ZERO};
use crate::BinaryOp;

impl State {
    /// The value of an operation on integers, before asking whether it fits into a type. False when the operands themselves can stop it:
    /// a divisor of zero, or a shift that is too wide. `bits` is the width of the type, and `lo` and `hi` its ends.
    pub fn calculate(
        &mut self,
        op: BinaryOp,
        a: Lin,
        b: Lin,
        bits: u32,
        (lo, hi): (i128, i128),
    ) -> (Lin, bool) {
        match op {
            BinaryOp::Add => (self.sum(a, b), true),
            BinaryOp::Sub => (self.difference(a, b), true),
            BinaryOp::Mul => (self.product(a, b), true),
            BinaryOp::Div | BinaryOp::Rem => {
                let is_safe = self.lo(b) > 0 || self.hi(b) < 0 || self.is_not(b) == Some(0);
                self.assume_ne(b, Lin::constant(0));
                let value = if op == BinaryOp::Div {
                    self.quotient(a, b)
                } else {
                    self.rest(a, b)
                };
                (value, is_safe)
            }
            BinaryOp::Shl | BinaryOp::Shr => {
                let most = i128::from(bits) - 1;
                let is_safe = self.lo(b) >= 0 && self.hi(b) <= most;
                self.assume_within(b, 0, most);
                let value = if op == BinaryOp::Shl {
                    self.shifted_left(a, b, (lo, hi))
                } else {
                    self.shifted_right(a, b)
                };
                (value, is_safe)
            }
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                (self.bitwise(op, a, b, (lo, hi)), true)
            }
            _ => (self.fresh(lo, hi), true),
        }
    }

    pub fn sum(&mut self, a: Lin, b: Lin) -> Lin {
        for (x, y) in [(a, b), (b, a)] {
            if y.sym == ZERO
                && let Some(x) = x.plus(y.plus.into())
            {
                return x;
            }
        }
        // `a + (p - a)` is `p`.
        for (x, y) in [(a, b), (b, a)] {
            if let Origin::Difference(p, q) = self.origin(y.sym)
                && q.sym == x.sym
                && let Some(value) =
                    p.plus(i128::from(y.plus) + i128::from(x.plus) - i128::from(q.plus))
            {
                return value;
            }
        }
        let (lo, hi) = (self.lo(a) + self.lo(b), self.hi(a) + self.hi(b));
        let new = self.fresh_from(lo, hi, Origin::Sum(a, b));
        for (x, y) in [(a, b), (b, a)] {
            let (least, greatest) = (self.lo(y), self.hi(y));
            self.assume_le(new, x, greatest);
            self.assume_le(x, new, -least);
            // `y <= (p - x) + c` makes it at most `p + c`.
            let mut limits: Vec<(Lin, i128)> = Vec::new();
            self.reach(y.sym, true, 2, &mut |to, by| {
                if let Origin::Difference(p, q) = self.origin(to)
                    && q.sym == x.sym
                {
                    let plus = i128::from(y.plus) + i128::from(x.plus) - i128::from(q.plus);
                    limits.push((p, by + plus));
                }
                true
            });
            for (p, by) in limits {
                self.assume_le(new, p, by);
            }
            // `x % n + n` is more than zero.
            if let Origin::Rest(n) = self.origin(x.sym)
                && x.plus == 0
                && n == y
                && self.lo(n) > 0
            {
                self.assume_within(new, 1, INF);
            }
        }
        new
    }

    pub fn difference(&mut self, a: Lin, b: Lin) -> Lin {
        if b.sym == ZERO
            && let Some(value) = a.plus(-i128::from(b.plus))
        {
            return value;
        }
        if a.sym == b.sym {
            let value = i128::from(a.plus) - i128::from(b.plus);
            return self.fresh(value, value);
        }
        // `(p + q) - p` is `q`.
        if let Origin::Sum(p, q) = self.origin(a.sym) {
            for (p, q) in [(p, q), (q, p)] {
                if p.sym == b.sym
                    && let Some(value) =
                        q.plus(i128::from(a.plus) + i128::from(p.plus) - i128::from(b.plus))
                {
                    return value;
                }
            }
        }
        let (least, greatest) = (-self.gap(b, a), self.gap(a, b));
        let new = self.fresh_from(least, greatest, Origin::Difference(a, b));
        let (lo, hi) = (self.lo(b), self.hi(b));
        self.assume_le(new, a, -lo);
        self.assume_le(a, new, hi);
        new
    }

    pub fn product(&mut self, a: Lin, b: Lin) -> Lin {
        for (x, y) in [(a, b), (b, a)] {
            if y.sym == ZERO && y.plus == 1 {
                return x;
            }
        }
        let (a_ends, b_ends) = ([self.lo(a), self.hi(a)], [self.lo(b), self.hi(b)]);
        let (lo, hi) = ends(a_ends, b_ends, |x, y| x.saturating_mul(y).clamp(-INF, INF));
        let new = self.fresh(lo, hi);
        for (one, x, y) in [(a, a_ends, b_ends), (b, b_ends, a_ends)] {
            // Times something from 1 on, a number that isn't negative doesn't get smaller.
            if y[0] >= 1 && x[0] >= 0 {
                self.assume_le(one, new, 0);
            }
        }
        new
    }

    fn quotient(&mut self, a: Lin, b: Lin) -> Lin {
        if b.sym == ZERO && b.plus == 1 {
            return a;
        }
        let (a_lo, a_hi) = (self.lo(a), self.hi(a));
        let (b_lo, b_hi) = (self.lo(b), self.hi(b));
        // Divisors next to zero give the largest results.
        let mut divisors = vec![b_lo, b_hi];
        divisors.extend([-1, 1].into_iter().filter(|d| b_lo <= *d && *d <= b_hi));
        divisors.retain(|d| *d != 0);
        let mut range = (INF, -INF);
        for d in divisors {
            for x in [a_lo, a_hi] {
                range = (range.0.min(x / d), range.1.max(x / d));
            }
        }
        if a_lo <= 0 && 0 <= a_hi {
            range = (range.0.min(0), range.1.max(0));
        }
        if range.0 > range.1 {
            range = (-INF, INF);
        }
        let new = self.fresh(range.0, range.1);
        if b_lo >= 1 && a_lo >= 0 {
            // Half of one or more is less.
            let less = i128::from(b_lo >= 2 && a_lo >= 1);
            self.assume_le(new, a, -less);
        }
        // `(p + q) / 2` is between them.
        if b == Lin::constant(2)
            && a.plus == 0
            && let Origin::Sum(p, q) = self.origin(a.sym)
        {
            for (p, q) in [(p, q), (q, p)] {
                let gap = self.gap(p, q);
                if gap <= 0 {
                    self.assume_le(p, new, 0);
                    let less = i128::from(gap < 0 && a_lo >= 0);
                    self.assume_le(new, q, -less);
                }
            }
        }
        new
    }

    fn rest(&mut self, a: Lin, b: Lin) -> Lin {
        let (a_lo, a_hi) = (self.lo(a), self.hi(a));
        let (b_lo, b_hi) = (self.lo(b), self.hi(b));
        if b_lo > 0 && a_lo >= 0 && self.gap(a, b) < 0 {
            return a;
        }
        let most = b_lo.abs().max(b_hi.abs()) - 1;
        let lo = if a_lo >= 0 { 0 } else { (-most).max(a_lo) };
        let hi = if a_hi <= 0 { 0 } else { most.min(a_hi) };
        let new = self.fresh_from(lo.min(hi), hi.max(lo), Origin::Rest(b));
        if b_lo > 0 {
            self.assume_le(new, b, -1);
        }
        if a_lo >= 0 {
            self.assume_le(new, a, 0);
        }
        new
    }

    fn shifted_left(&mut self, a: Lin, b: Lin, (lo, hi): (i128, i128)) -> Lin {
        let (a_lo, a_hi) = (self.lo(a), self.hi(a));
        let (b_lo, b_hi) = (self.lo(b).clamp(0, 63), self.hi(b).clamp(0, 63));
        let (least, greatest) = ends([a_lo, a_hi], [1 << b_lo, 1 << b_hi], |x, y| {
            x.saturating_mul(y).clamp(-INF, INF)
        });
        // Bits that are lost could give anything.
        if least < lo || greatest > hi {
            return self.fresh(lo, hi);
        }
        self.fresh(least, greatest)
    }

    fn shifted_right(&mut self, a: Lin, b: Lin) -> Lin {
        let (a_lo, a_hi) = (self.lo(a), self.hi(a));
        let (b_lo, b_hi) = (self.lo(b).clamp(0, 63), self.hi(b).clamp(0, 63));
        let (lo, hi) = ends([a_lo, a_hi], [b_lo, b_hi], |x, by| x >> by);
        let new = self.fresh(lo, hi);
        if a_lo >= 0 {
            self.assume_le(new, a, 0);
        }
        new
    }

    fn bitwise(&mut self, op: BinaryOp, a: Lin, b: Lin, (lo, hi): (i128, i128)) -> Lin {
        let (a_lo, a_hi) = (self.lo(a), self.hi(a));
        let (b_lo, b_hi) = (self.lo(b), self.hi(b));
        // All bits up to the highest one that can be set.
        let filled = |x: i128| (1i128 << (128 - x.max(0).leading_zeros())) - 1;
        if op == BinaryOp::BitAnd {
            // With one that isn't negative, only its bits are left.
            if a_lo >= 0 || b_lo >= 0 {
                let most = match (a_lo >= 0, b_lo >= 0) {
                    (true, true) => a_hi.min(b_hi),
                    (true, false) => a_hi,
                    _ => b_hi,
                };
                let new = self.fresh(0, most);
                for (x, least) in [(a, a_lo), (b, b_lo)] {
                    if least >= 0 {
                        self.assume_le(new, x, 0);
                    }
                }
                return new;
            }
        } else if a_lo >= 0 && b_lo >= 0 {
            let most = filled(a_hi.max(b_hi)).min(hi);
            if op == BinaryOp::BitXor {
                return self.fresh(0, most);
            }
            let new = self.fresh(a_lo.max(b_lo), most);
            self.assume_le(a, new, 0);
            self.assume_le(b, new, 0);
            return new;
        }
        self.fresh(lo, hi)
    }
}

/// Least and greatest result over the ends of two ranges.
fn ends(a: [i128; 2], b: [i128; 2], f: impl Fn(i128, i128) -> i128) -> (i128, i128) {
    let mut range = (INF, -INF);
    for x in a {
        for y in b {
            let value = f(x, y);
            range = (range.0.min(value), range.1.max(value));
        }
    }
    range
}
