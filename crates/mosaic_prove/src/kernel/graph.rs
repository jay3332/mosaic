//! What code computes, as a graph of [operations](super::op::Op) on numbers.
//!
//! Equal operations on equal operands are one node, and the functions that make nodes leave out work that ranges and constants show to be
//! useless. So a graph of code that runs on known values is only constants.

use std::collections::HashMap;
use std::sync::Arc;

use super::op::{Bits, Func, Id, Op, RealOp, Scalar, amount, real_bits};

/// Which numbers a node can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Range {
    Int(i128, i128),
    Real,
}

/// See the [module](self).
#[derive(Clone, Default)]
pub(crate) struct Graph {
    ops: Vec<Op>,
    ranges: Vec<Range>,
    /// Bits that can be ones, of the number in 128 bits with a sign.
    may: Vec<u128>,
    known: HashMap<Op, Id>,
    /// The ranges of the inputs.
    pub inputs: Vec<Range>,
    pub tables: Vec<Arc<[i128]>>,
    known_tables: HashMap<Arc<[i128]>, u32>,
}

pub(crate) const FALSE: i128 = 0;
pub(crate) const TRUE: i128 = 1;

impl Graph {
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn op(&self, id: Id) -> Op {
        self.ops[id.index()]
    }

    pub fn range(&self, id: Id) -> Range {
        self.ranges[id.index()]
    }

    /// Least and greatest value of an integer.
    pub fn bounds(&self, id: Id) -> (i128, i128) {
        match self.range(id) {
            Range::Int(least, most) => (least, most),
            Range::Real => unreachable!("a float has no bounds"),
        }
    }

    pub fn is_real(&self, id: Id) -> bool {
        self.range(id) == Range::Real
    }

    /// The value of a constant.
    pub fn constant(&self, id: Id) -> Option<Scalar> {
        match self.op(id) {
            Op::Int(value) => Some(Scalar::Int(value)),
            Op::Real(bits) => Some(Scalar::Real(f64::from_bits(bits))),
            _ => None,
        }
    }

    pub fn known_int(&self, id: Id) -> Option<i128> {
        match self.op(id) {
            Op::Int(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_true(&self, id: Id) -> bool {
        self.op(id) == Op::Int(TRUE)
    }

    pub fn is_false(&self, id: Id) -> bool {
        self.op(id) == Op::Int(FALSE)
    }

    /// A new input.
    pub fn input(&mut self, range: Range) -> Id {
        self.inputs.push(range);
        self.push(Op::Input(self.inputs.len() as u32 - 1))
    }

    /// Says that an input is always in a smaller range. Nothing may have been made of it yet.
    pub fn narrow_input(&mut self, id: Id, (least, most): (i128, i128)) {
        let Op::Input(input) = self.op(id) else {
            unreachable!("only inputs are narrowed");
        };
        self.inputs[input as usize] = Range::Int(least, most);
        self.ranges[id.index()] = Range::Int(least, most);
        self.may[id.index()] = ones(self.ranges[id.index()]);
    }

    /// Says that a node is never outside of a range, where that is known from something else than its operands.
    pub fn narrow(&mut self, id: Id, (least, most): (i128, i128)) {
        if let Range::Int(known_least, known_most) = self.range(id) {
            let range = Range::Int(least.max(known_least), most.min(known_most));
            self.ranges[id.index()] = range;
            self.may[id.index()] &= ones(range);
        }
    }

    /// Bits that can be ones, of the number in 128 bits with a sign.
    pub fn may(&self, id: Id) -> u128 {
        self.may[id.index()]
    }

    /// The node of an operation, as it is. The other functions simplify more.
    pub fn push(&mut self, op: Op) -> Id {
        if let Some(id) = self.known.get(&op) {
            return *id;
        }
        let mut is_known = !matches!(op, Op::Input(_) | Op::Int(_) | Op::Real(_));
        op.operands(|id| is_known &= self.constant(id).is_some());
        if is_known {
            let value = op.apply(
                |_| unreachable!("inputs aren't known"),
                |id| self.constant(id).expect("all operands are known"),
                |table, at| self.item_of(table, at),
            );
            return self.scalar(value);
        }
        let id = Id(self.ops.len() as u32);
        let range = self.range_of(op);
        self.may.push(self.may_of(op, range));
        self.ranges.push(range);
        self.ops.push(op);
        self.known.insert(op, id);
        id
    }

    pub fn scalar(&mut self, value: Scalar) -> Id {
        match value {
            Scalar::Int(value) => self.int(value),
            Scalar::Real(value) => self.real(value),
        }
    }

    pub fn int(&mut self, value: i128) -> Id {
        self.push(Op::Int(value))
    }

    pub fn real(&mut self, value: f64) -> Id {
        self.push(Op::Real(real_bits(value)))
    }

    pub fn truth(&mut self, value: bool) -> Id {
        self.int(value.into())
    }

    pub fn table(&mut self, items: Vec<i128>) -> u32 {
        let items: Arc<[i128]> = items.into();
        *self.known_tables.entry(items.clone()).or_insert_with(|| {
            self.tables.push(items);
            self.tables.len() as u32 - 1
        })
    }

    pub fn item_of(&self, table: u32, at: i128) -> Scalar {
        let items = &self.tables[table as usize];
        let found = usize::try_from(at).ok().and_then(|at| items.get(at));
        Scalar::Int(found.copied().unwrap_or(0))
    }

    /// The range that follows from those of the operands. Overflow of the range means that a node doesn't fit the model, which whoever makes
    /// it avoids.
    fn range_of(&self, op: Op) -> Range {
        let bounds = |id: Id| self.bounds(id);
        let (least, most) = match op {
            Op::Input(i) => return self.inputs[i as usize],
            Op::Int(value) => (value, value),
            Op::Real(_)
            | Op::Arith(..)
            | Op::Neg(_)
            | Op::Sqrt(_)
            | Op::Floored(_)
            | Op::Single(_)
            | Op::ToReal(_)
            | Op::ToSingle(_) => return Range::Real,
            Op::Add(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                (a + c, b + d)
            }
            Op::Sub(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                (a - d, b - c)
            }
            Op::Mul(a, b) => product(bounds(a), bounds(b)).expect("a product fits into 128 bits"),
            Op::Div(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                let largest = a.abs().max(b.abs());
                if c > 0 {
                    ((a / c).min(a / d), (b / c).max(b / d))
                } else {
                    (-largest, largest)
                }
            }
            Op::Rem(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                let most = (c.abs().max(d.abs()) - 1).max(0);
                ((-most).max(a).min(0), most.min(b).max(0))
            }
            Op::BitAnd(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                match (a >= 0, c >= 0) {
                    (true, true) => (0, b.min(d)),
                    (true, false) => (0, b),
                    (false, true) => (0, d),
                    (false, false) => (-filled(-a.min(c) - 1) - 1, b.max(d).max(-1)),
                }
            }
            Op::BitOr(a, b) | Op::BitXor(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                let ones = filled([b, d, -a - 1, -c - 1].into_iter().max().unwrap_or(0).max(0));
                if a >= 0 && c >= 0 {
                    (0, ones)
                } else {
                    (-ones - 1, ones)
                }
            }
            Op::Shl(_, _, bits) | Op::MulLow(_, _, bits) => bits.range(),
            Op::Wrap(a, bits) => {
                let (least, most) = bits.range();
                let (a, b) = bounds(a);
                if a >= least && b <= most {
                    (a, b)
                } else {
                    (least, most)
                }
            }
            Op::Shr(a, by) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(by));
                // An amount that is out of range counts as 0.
                let (c, d) = if c < 0 || d > 63 {
                    (0, 63)
                } else {
                    (amount(c), amount(d))
                };
                ((a >> c).min(a >> d), (b >> c).max(b >> d))
            }
            Op::Min(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                (a.min(c), b.min(d))
            }
            Op::Max(a, b) => {
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                (a.max(c), b.max(d))
            }
            Op::MulOver(..)
            | Op::Eq(..)
            | Op::Lt(..)
            | Op::RealEq(..)
            | Op::RealLt(..)
            | Op::RealLe(..)
            | Op::Same(..) => (0, 1),
            Op::If(_, a, b) => {
                if self.is_real(a) {
                    return Range::Real;
                }
                let ((a, b), (c, d)) = (bounds(a), bounds(b));
                (a.min(c), b.max(d))
            }
            Op::Item(table, at) => {
                let items = &self.tables[table as usize];
                let (first, last) = bounds(at);
                let is_inside = first >= 0 && last < items.len() as i128;
                let from = first.clamp(0, items.len() as i128) as usize;
                let to = (last + 1).clamp(from as i128, items.len() as i128) as usize;
                let zero = (!is_inside).then_some(0);
                let all = || items[from..to].iter().copied().chain(zero);
                (all().min().unwrap_or(0), all().max().unwrap_or(0))
            }
            Op::Call(func, _) => match func.range() {
                Some(range) => range,
                None => return Range::Real,
            },
        };
        Range::Int(least, most)
    }

    fn may_of(&self, op: Op, range: Range) -> u128 {
        let may = |id: Id| self.may(id);
        let kept = |bits: Bits, may: u128| {
            let mask = Bits::unsigned(bits.count).range().1 as u128;
            // A sign goes into all bits above.
            if bits.is_signed && may >> (bits.count - 1) & 1 != 0 {
                u128::MAX
            } else {
                may & mask
            }
        };
        let own = match op {
            Op::Int(value) => value as u128,
            Op::BitAnd(a, b) => may(a) & may(b),
            Op::BitOr(a, b) | Op::BitXor(a, b) => may(a) | may(b),
            Op::Add(a, b) if may(a) & may(b) == 0 => may(a) | may(b),
            Op::If(_, a, b) if range != Range::Real => may(a) | may(b),
            Op::Min(a, b) | Op::Max(a, b) => may(a) | may(b),
            Op::Wrap(a, bits) => kept(bits, may(a)),
            Op::Shl(a, by, bits) => match self.known_int(by) {
                Some(by) => kept(bits, may(a) << amount(by)),
                None => u128::MAX,
            },
            // The highest bit is the sign, which is kept.
            Op::Shr(a, by) => match self.known_int(by) {
                Some(by) => (may(a) as i128 >> amount(by)) as u128,
                None => u128::MAX,
            },
            _ => u128::MAX,
        };
        own & ones(range)
    }

    /// Whether [`Graph::mul`] can be used.
    pub fn has_product(&self, a: Id, b: Id) -> bool {
        product(self.bounds(a), self.bounds(b)).is_some()
    }

    pub fn add(&mut self, a: Id, b: Id) -> Id {
        match (self.known_int(a), self.known_int(b)) {
            (Some(0), _) => b,
            (_, Some(0)) => a,
            _ => self.push(Op::Add(a.min(b), a.max(b))),
        }
    }

    pub fn sub(&mut self, a: Id, b: Id) -> Id {
        if self.known_int(b) == Some(0) {
            return a;
        }
        if a == b {
            return self.int(0);
        }
        self.push(Op::Sub(a, b))
    }

    pub fn mul(&mut self, a: Id, b: Id) -> Id {
        match (self.known_int(a), self.known_int(b)) {
            (Some(0), _) | (_, Some(1)) => a,
            (Some(1), _) | (_, Some(0)) => b,
            _ => self.push(Op::Mul(a.min(b), a.max(b))),
        }
    }

    pub fn and(&mut self, a: Id, b: Id) -> Id {
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return a;
        }
        for (x, y) in [(a, b), (b, a)] {
            match self.known_int(x) {
                Some(0) => return x,
                Some(-1) => return y,
                // All bits that the other one can have.
                Some(mask) if self.may(y) != u128::MAX && self.may(y) & !(mask as u128) == 0 => {
                    return y;
                }
                Some(mask) if self.may(y) & mask as u128 == 0 => return self.int(0),
                _ => {}
            }
            if self.is_truth(a) && self.is_truth(b) {
                if let Some(inner) = self.negated(y) {
                    if inner == x {
                        return self.int(0);
                    }
                    // `x && !(x && c)`
                    if let Op::BitAnd(p, q) = self.op(inner)
                        && (p == x || q == x)
                    {
                        let rest = self.not(if p == x { q } else { p });
                        return self.and(x, rest);
                    }
                }
                if let Op::BitAnd(p, q) = self.op(y) {
                    if p == x || q == x {
                        return y;
                    }
                    if self.are_opposite(p, x) || self.are_opposite(q, x) {
                        return self.int(0);
                    }
                }
            }
        }
        self.push(Op::BitAnd(a, b))
    }

    pub fn or(&mut self, a: Id, b: Id) -> Id {
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return a;
        }
        for (x, y) in [(a, b), (b, a)] {
            match self.known_int(x) {
                Some(0) => return y,
                Some(-1) => return x,
                Some(1) if self.is_truth(y) => return x,
                _ => {}
            }
            if self.is_truth(a) && self.is_truth(b) {
                if self.are_opposite(x, y) {
                    return self.int(1);
                }
                match self.op(y) {
                    Op::BitOr(p, q) if p == x || q == x => return y,
                    Op::BitAnd(p, q) if p == x || q == x => return x,
                    // `x || !x && c`
                    Op::BitAnd(p, q) if self.are_opposite(p, x) => return self.or(x, q),
                    Op::BitAnd(p, q) if self.are_opposite(q, x) => return self.or(x, p),
                    _ => {}
                }
            }
        }
        self.push(Op::BitOr(a, b))
    }

    pub fn xor(&mut self, a: Id, b: Id) -> Id {
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return self.int(0);
        }
        for (x, y) in [(a, b), (b, a)] {
            if self.known_int(x) == Some(0) {
                return y;
            }
            if let (Some(p), Op::BitXor(q, r)) = (self.known_int(x), self.op(y)) {
                for (q, r) in [(q, r), (r, q)] {
                    if let Some(q) = self.known_int(q) {
                        let both = self.int(p ^ q);
                        return self.xor(both, r);
                    }
                }
            }
        }
        self.push(Op::BitXor(a, b))
    }

    /// `!a` for a condition.
    pub fn not(&mut self, a: Id) -> Id {
        debug_assert!(self.is_truth(a));
        let one = self.int(1);
        self.xor(a, one)
    }

    /// `!c`, if that is what this is.
    fn negated(&self, a: Id) -> Option<Id> {
        match self.op(a) {
            Op::BitXor(p, q) if self.is_true(p) && self.is_truth(q) => Some(q),
            Op::BitXor(p, q) if self.is_true(q) && self.is_truth(p) => Some(p),
            _ => None,
        }
    }

    fn are_opposite(&self, a: Id, b: Id) -> bool {
        self.negated(a) == Some(b) || self.negated(b) == Some(a)
    }

    pub fn is_truth(&self, a: Id) -> bool {
        matches!(self.range(a), Range::Int(least, most) if least >= 0 && most <= 1)
    }

    pub fn wrap(&mut self, a: Id, bits: Bits) -> Id {
        let ((least, most), (a_least, a_most)) = (bits.range(), self.bounds(a));
        if a_least >= least && a_most <= most {
            return a;
        }
        match self.op(a) {
            Op::Wrap(inner, first) if first.count >= bits.count => self.wrap(inner, bits),
            _ => self.push(Op::Wrap(a, bits)),
        }
    }

    pub fn shl(&mut self, a: Id, by: Id, bits: Bits) -> Id {
        match (self.known_int(a), self.known_int(by)) {
            (Some(0), _) => a,
            (_, Some(by)) if amount(by) == 0 => self.wrap(a, bits),
            _ => self.push(Op::Shl(a, by, bits)),
        }
    }

    pub fn shr(&mut self, a: Id, by: Id) -> Id {
        match (self.bounds(a), self.known_int(by)) {
            ((0, 0) | (-1, -1), _) => a,
            (_, Some(by)) if amount(by) == 0 => a,
            ((least, most), Some(by)) if least >= 0 && most >> amount(by) == 0 => self.int(0),
            _ => self.push(Op::Shr(a, by)),
        }
    }

    pub fn div(&mut self, a: Id, b: Id) -> Id {
        match self.known_int(b) {
            Some(1) => a,
            Some(value) if self.bounds(a).0 >= 0 && is_power(value) => {
                let by = self.int(value.trailing_zeros().into());
                self.shr(a, by)
            }
            _ => self.push(Op::Div(a, b)),
        }
    }

    pub fn rem(&mut self, a: Id, b: Id) -> Id {
        match self.known_int(b) {
            Some(value) if self.bounds(a).0 >= 0 && is_power(value) => {
                let mask = self.int(value - 1);
                self.and(a, mask)
            }
            _ => self.push(Op::Rem(a, b)),
        }
    }

    pub fn min(&mut self, a: Id, b: Id) -> Id {
        let ((a_least, a_most), (b_least, b_most)) = (self.bounds(a), self.bounds(b));
        if a == b || a_most <= b_least {
            a
        } else if b_most <= a_least {
            b
        } else {
            if let Some((inner, both)) = self.nested(a, b, |op| match op {
                Op::Min(p, q) => Some((p, q)),
                _ => None,
            }) {
                let limit = self.int(both.0.min(both.1));
                return self.min(inner, limit);
            }
            self.push(Op::Min(a.min(b), a.max(b)))
        }
    }

    /// `op(x, c)` and `d`, in either order, as `x` and the two constants.
    fn nested(
        &self,
        a: Id,
        b: Id,
        parts: impl Fn(Op) -> Option<(Id, Id)>,
    ) -> Option<(Id, (i128, i128))> {
        let (outer, inner) = match (self.known_int(a), self.known_int(b)) {
            (Some(value), None) => (value, b),
            (None, Some(value)) => (value, a),
            _ => return None,
        };
        let (p, q) = parts(self.op(inner))?;
        match (self.known_int(p), self.known_int(q)) {
            (Some(value), None) => Some((q, (value, outer))),
            (None, Some(value)) => Some((p, (value, outer))),
            _ => None,
        }
    }

    pub fn max(&mut self, a: Id, b: Id) -> Id {
        let ((a_least, a_most), (b_least, b_most)) = (self.bounds(a), self.bounds(b));
        if a == b || a_least >= b_most {
            a
        } else if b_least >= a_most {
            b
        } else {
            if let Some((inner, both)) = self.nested(a, b, |op| match op {
                Op::Max(p, q) => Some((p, q)),
                _ => None,
            }) {
                let limit = self.int(both.0.max(both.1));
                return self.max(inner, limit);
            }
            // `max(min(x, high), low)` is `min(max(x, low), high)`.
            if let Some((inner, (high, low))) = self.nested(a, b, |op| match op {
                Op::Min(p, q) => Some((p, q)),
                _ => None,
            }) && low <= high
            {
                let (low, high) = (self.int(low), self.int(high));
                let above = self.max(inner, low);
                return self.min(above, high);
            }
            self.push(Op::Max(a.min(b), a.max(b)))
        }
    }

    pub fn clamp(&mut self, a: Id, (least, most): (i128, i128)) -> Id {
        let (least, most) = (self.int(least), self.int(most));
        let above = self.max(a, least);
        self.min(above, most)
    }

    pub fn eq(&mut self, a: Id, b: Id) -> Id {
        let ((a_least, a_most), (b_least, b_most)) = (self.bounds(a), self.bounds(b));
        if a == b {
            return self.int(1);
        }
        if a_most < b_least || b_most < a_least {
            return self.int(0);
        }
        if self.is_truth(a) && self.is_truth(b) {
            let differ = self.xor(a, b);
            return self.not(differ);
        }
        self.push(Op::Eq(a.min(b), a.max(b)))
    }

    pub fn ne(&mut self, a: Id, b: Id) -> Id {
        let same = self.eq(a, b);
        self.not(same)
    }

    pub fn lt(&mut self, a: Id, b: Id) -> Id {
        let ((a_least, a_most), (b_least, b_most)) = (self.bounds(a), self.bounds(b));
        if a_most < b_least {
            self.int(1)
        } else if a == b || a_least >= b_most {
            self.int(0)
        } else {
            self.push(Op::Lt(a, b))
        }
    }

    pub fn le(&mut self, a: Id, b: Id) -> Id {
        let greater = self.lt(b, a);
        self.not(greater)
    }

    /// Whether a number isn't in a range.
    pub fn is_outside(&mut self, a: Id, (least, most): (i128, i128)) -> Id {
        let (least, most) = (self.int(least), self.int(most));
        let (below, above) = (self.lt(a, least), self.lt(most, a));
        self.or(below, above)
    }

    /// `yes` where the condition holds, and otherwise `no`.
    pub fn select(&mut self, when: Id, yes: Id, no: Id) -> Id {
        if yes == no || self.is_true(when) {
            return yes;
        }
        if self.is_false(when) {
            return no;
        }
        if let Some(inner) = self.negated(when) {
            return self.select(inner, no, yes);
        }
        if let Op::If(c, a, _) = self.op(yes)
            && c == when
        {
            return self.select(when, a, no);
        }
        if let Op::If(c, _, b) = self.op(no)
            && c == when
        {
            return self.select(when, yes, b);
        }
        if !self.is_real(yes) && self.is_truth(yes) && self.is_truth(no) {
            match (self.known_int(yes), self.known_int(no)) {
                (Some(1), _) => return self.or(when, no),
                (_, Some(0)) => return self.and(when, yes),
                (Some(_), _) => {
                    let not = self.not(when);
                    return self.and(not, no);
                }
                (_, Some(_)) => {
                    let not = self.not(when);
                    return self.or(not, yes);
                }
                _ => {}
            }
        }
        self.push(Op::If(when, yes, no))
    }

    pub fn arith(&mut self, op: RealOp, a: Id, b: Id) -> Id {
        self.push(Op::Arith(op, a, b))
    }

    /// To the nearest `float32`.
    pub fn single(&mut self, a: Id) -> Id {
        match self.op(a) {
            Op::Single(_) | Op::ToSingle(_) => a,
            // Small integers are the same in both types.
            Op::ToReal(from) if fits_single(self.bounds(from)) => a,
            // It is exact as a `float`, so it is only rounded once.
            Op::ToReal(from) if fits_double(self.bounds(from)) => self.push(Op::ToSingle(from)),
            _ => self.push(Op::Single(a)),
        }
    }

    pub fn int_to_single(&mut self, a: Id) -> Id {
        if fits_single(self.bounds(a)) {
            self.push(Op::ToReal(a))
        } else {
            self.push(Op::ToSingle(a))
        }
    }

    pub fn same(&mut self, a: Id, b: Id) -> Id {
        if a == b {
            return self.int(1);
        }
        self.push(Op::Same(a.min(b), a.max(b)))
    }

    pub fn call(&mut self, func: Func, args: &[Id]) -> Id {
        let last = *args.last().expect("a function has arguments");
        let mut all = [last; 4];
        all[..args.len()].copy_from_slice(args);
        self.push(Op::Call(func, all))
    }

    /// Everything that `roots` need, in order.
    pub fn cone(&self, roots: &[Id]) -> Vec<Id> {
        let mut needed = vec![false; roots.iter().map(|r| r.index() + 1).max().unwrap_or(0)];
        for root in roots {
            needed[root.index()] = true;
        }
        for at in (0..needed.len()).rev() {
            if needed[at] {
                self.ops[at].operands(|id| needed[id.index()] = true);
            }
        }
        (0..needed.len())
            .filter(|at| needed[*at])
            .map(|at| Id(at as u32))
            .collect()
    }

    /// The values of `roots` for known inputs.
    pub fn evaluate(&self, roots: &[Id], inputs: &[Scalar]) -> Vec<Scalar> {
        let cone = self.cone(roots);
        let mut values = vec![Scalar::Int(0); cone.last().map_or(0, |id| id.index() + 1)];
        for id in cone {
            values[id.index()] = self.op(id).apply(
                |input| inputs[input as usize],
                |id| values[id.index()],
                |table, at| self.item_of(table, at),
            );
        }
        roots.iter().map(|id| values[id.index()]).collect()
    }
}

fn is_power(value: i128) -> bool {
    value > 0 && value & (value - 1) == 0
}

/// Bits that numbers of a range can have. All of them, if there are negative ones.
fn ones(range: Range) -> u128 {
    match range {
        Range::Int(least, most) if least >= 0 => filled(most) as u128,
        _ => u128::MAX,
    }
}

/// All bits up to the highest one of a number from 0 up.
pub(crate) fn filled(value: i128) -> i128 {
    debug_assert!(value >= 0);
    let unused = value.leading_zeros();
    if unused == 128 {
        0
    } else {
        (u128::MAX >> unused) as i128
    }
}

/// The range of a product, unless it is too large.
pub(crate) fn product((a, b): (i128, i128), (c, d): (i128, i128)) -> Option<(i128, i128)> {
    // Leaves room for sums of many products.
    let limit = 1i128 << 126;
    let mut all = [a, a, b, b];
    for (x, y) in all.iter_mut().zip([c, d, c, d]) {
        *x = x.checked_mul(y).filter(|p| (-limit..=limit).contains(p))?;
    }
    Some((*all.iter().min()?, *all.iter().max()?))
}

/// Whether all integers in a range are `float`s.
fn fits_double((least, most): (i128, i128)) -> bool {
    least >= -(1 << 53) && most <= 1 << 53
}

/// Whether all integers in a range are `float32`s.
fn fits_single((least, most): (i128, i128)) -> bool {
    least >= -(1 << 24) && most <= 1 << 24
}
