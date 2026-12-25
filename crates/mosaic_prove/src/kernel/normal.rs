//! Writes equal computations in the same way.
//!
//! Sums and products become polynomials with their terms in order, so `a * (256 - t) + b * t` is the same node as `a * 256 + (b - a) * t`. In
//! numbers that keep only some low bits, everything is computed with that many. Comparisons have what depends on the input on one side.
//!
//! This is what makes multiplication work: for circuits, two ways to multiply are hard to compare.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use super::graph::{Graph, Range};
use super::op::{Bits, Id, Op, amount};

/// Products of nodes, in ascending order, and how often each is added. The constant part is the product of nothing.
type Sum = BTreeMap<Vec<Id>, i128>;

/// Longer sums are taken as one number.
const TERMS: usize = 48;

/// Factors of one product.
const FACTORS: usize = 6;

/// Larger numbers in sums aren't followed.
const LARGEST: i128 = 1 << 100;

struct Normal<'g> {
    from: &'g Graph,
    to: Graph,
    ids: Vec<Option<Id>>,
    sums: HashMap<Id, Rc<Sum>>,
}

/// The nodes for `roots` in a new graph with the same inputs.
pub(crate) fn normalize(from: &Graph, roots: &[Id]) -> (Graph, Vec<Id>) {
    let mut to = Graph::default();
    to.inputs.clone_from(&from.inputs);
    let cone = from.cone(roots);
    let mut normal = Normal {
        from,
        to,
        ids: vec![None; cone.last().map_or(0, |id| id.index() + 1)],
        sums: HashMap::new(),
    };
    for id in cone {
        let new = normal.node(from.op(id));
        // The same number, so both ranges hold.
        if let Range::Int(least, most) = from.range(id) {
            normal.to.narrow(new, (least, most));
        }
        normal.ids[id.index()] = Some(new);
    }
    let roots = roots.iter().map(|id| normal.id(*id)).collect();
    (normal.to, roots)
}

impl Normal<'_> {
    fn id(&self, id: Id) -> Id {
        self.ids[id.index()].expect("operands come first")
    }

    fn node(&mut self, op: Op) -> Id {
        let id = |id: Id| self.ids[id.index()].expect("operands come first");
        match op {
            Op::Input(_) | Op::Int(_) | Op::Real(_) => self.to.push(op),
            Op::Add(a, b) => {
                let (a, b) = (id(a), id(b));
                self.combined(Op::Add(a, b), |n| add(&n.sum(a), &n.sum(b), 1))
            }
            Op::Sub(a, b) => {
                let (a, b) = (id(a), id(b));
                self.combined(Op::Sub(a, b), |n| add(&n.sum(a), &n.sum(b), -1))
            }
            Op::Mul(a, b) => {
                let (a, b) = (id(a), id(b));
                self.combined(Op::Mul(a, b), |n| times(&n.sum(a), &n.sum(b)))
            }
            Op::MulLow(a, b, bits) => {
                let (a, b) = (id(a), id(b));
                let product = times(&self.low_sum(a, bits), &self.low_sum(b, bits));
                match product.and_then(|sum| self.wrapped(&sum, bits)) {
                    Some(id) => id,
                    None => self.to.push(Op::MulLow(a.min(b), a.max(b), bits)),
                }
            }
            Op::MulOver(a, b, bits) => {
                let (a, b) = (id(a), id(b));
                self.to.push(Op::MulOver(a.min(b), a.max(b), bits))
            }
            Op::Shl(a, by, bits) => {
                let (a, by) = (id(a), id(by));
                let known = self.to.known_int(by).map(amount);
                let sum = known.and_then(|by| scaled(&self.low_sum(a, bits), 1 << by));
                match sum.and_then(|sum| self.wrapped(&sum, bits)) {
                    Some(id) => id,
                    None => self.to.shl(a, by, bits),
                }
            }
            Op::Wrap(a, bits) => {
                let a = id(a);
                self.wrap(a, bits)
            }
            Op::Shr(a, by) => {
                let (a, by) = (id(a), id(by));
                match self.to.known_int(by) {
                    Some(value) if amount(value) > 0 => self.shifted(a, amount(value)),
                    _ => self.to.shr(a, by),
                }
            }
            Op::Div(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.div(a, b)
            }
            Op::Rem(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.rem(a, b)
            }
            Op::BitAnd(a, b) => {
                let (a, b) = (id(a), id(b));
                let mask = self.to.known_int(a).or(self.to.known_int(b));
                let other = if self.to.known_int(a).is_some() { b } else { a };
                match mask {
                    // Keeps low bits.
                    Some(mask) if mask > 1 && mask & (mask + 1) == 0 && mask < 1 << 64 => {
                        self.wrap(other, Bits::unsigned(mask.count_ones() as u8))
                    }
                    _ => self.to.and(a, b),
                }
            }
            Op::BitOr(a, b) | Op::BitXor(a, b) => {
                let (a, b) = (id(a), id(b));
                let is_truth = self.to.is_truth(a) && self.to.is_truth(b);
                if !is_truth && self.to.may(a) & self.to.may(b) == 0 {
                    return self.combined(Op::Add(a, b), |n| add(&n.sum(a), &n.sum(b), 1));
                }
                if matches!(op, Op::BitOr(..)) {
                    return self.to.or(a, b);
                }
                // `!x` is `-1 - x`.
                match (self.to.known_int(a), self.to.known_int(b)) {
                    (Some(-1), _) => {
                        self.combined(Op::BitXor(a, b), |n| add(&n.sum(a), &n.sum(b), -1))
                    }
                    (_, Some(-1)) => {
                        self.combined(Op::BitXor(a, b), |n| add(&n.sum(b), &n.sum(a), -1))
                    }
                    _ => self.to.xor(a, b),
                }
            }
            Op::Min(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.min(a, b)
            }
            Op::Max(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.max(a, b)
            }
            Op::Eq(a, b) => {
                let (a, b) = (id(a), id(b));
                self.equal(a, b)
            }
            Op::Lt(a, b) => {
                let (a, b) = (id(a), id(b));
                self.less(a, b)
            }
            Op::If(when, a, b) => {
                let (when, a, b) = (id(when), id(a), id(b));
                self.choice(when, a, b)
            }
            Op::Item(table, at) => {
                let at = id(at);
                let table = self.to.table(self.from.tables[table as usize].to_vec());
                self.to.push(Op::Item(table, at))
            }
            Op::Arith(op, a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.arith(op, a, b)
            }
            Op::Neg(a) => self.to.push(Op::Neg(id(a))),
            Op::Sqrt(a) => self.to.push(Op::Sqrt(id(a))),
            Op::Floored(a) => self.to.push(Op::Floored(id(a))),
            Op::Single(a) => {
                let a = id(a);
                self.to.single(a)
            }
            Op::ToReal(a) => self.to.push(Op::ToReal(id(a))),
            Op::ToSingle(a) => {
                let a = id(a);
                self.to.int_to_single(a)
            }
            Op::RealEq(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.push(Op::RealEq(a.min(b), a.max(b)))
            }
            Op::RealLt(a, b) => self.to.push(Op::RealLt(id(a), id(b))),
            Op::RealLe(a, b) => self.to.push(Op::RealLe(id(a), id(b))),
            Op::Same(a, b) => {
                let (a, b) = (id(a), id(b));
                self.to.same(a, b)
            }
            Op::Call(func, args) => {
                let args = args.map(id);
                self.to.call(func, &args[..func.count()])
            }
        }
    }

    fn sum(&self, id: Id) -> Rc<Sum> {
        if let Some(sum) = self.sums.get(&id) {
            return sum.clone();
        }
        Rc::new(match self.to.known_int(id) {
            Some(0) => Sum::new(),
            Some(value) => Sum::from([(Vec::new(), value)]),
            None => Sum::from([(vec![id], 1)]),
        })
    }

    /// A sum with the same low bits.
    fn low_sum(&self, id: Id, bits: Bits) -> Rc<Sum> {
        match self.to.op(id) {
            Op::Wrap(inner, kept) if kept.count >= bits.count => self.sum(inner),
            _ => self.sum(id),
        }
    }

    /// The node of a sum, or `op` if the sum gets too long.
    fn combined(&mut self, op: Op, sum: impl FnOnce(&Self) -> Option<Sum>) -> Id {
        match sum(self).and_then(|sum| self.build(&sum)) {
            Some(id) => id,
            None => match op {
                Op::Add(a, b) => self.to.add(a, b),
                Op::Sub(a, b) => self.to.sub(a, b),
                Op::Mul(a, b) => self.to.mul(a, b),
                Op::BitXor(a, b) => self.to.xor(a, b),
                other => self.to.push(other),
            },
        }
    }

    /// The node of a sum.
    fn build(&mut self, sum: &Sum) -> Option<Id> {
        let total = self.build_range(sum)?;
        let mut result = self.to.int(0);
        for (factors, times) in sum {
            let mut product = self.to.int(1);
            for factor in factors {
                product = self.to.mul(product, *factor);
            }
            let is_minus = *times < 0 && !factors.is_empty();
            let times = self.to.int(if is_minus { -times } else { *times });
            let product = self.to.mul(product, times);
            result = if is_minus {
                self.to.sub(result, product)
            } else {
                self.to.add(result, product)
            };
        }
        self.to.narrow(result, total);
        if self.to.known_int(result).is_none() {
            self.sums.insert(result, Rc::new(sum.clone()));
        }
        Some(result)
    }

    /// The range of a sum, unless parts of it are too large for the graph.
    fn build_range(&self, sum: &Sum) -> Option<(i128, i128)> {
        let (mut least, mut most) = (0i128, 0i128);
        for (factors, times) in sum {
            let mut range = (1, 1);
            for factor in factors {
                range = super::graph::product(range, self.to.bounds(*factor))?;
            }
            let part = super::graph::product(range, (*times, *times))?;
            if part.0.min(-part.1) < -LARGEST {
                return None;
            }
            (least, most) = (least + part.0, most + part.1);
        }
        Some((least, most))
    }

    fn wrap(&mut self, a: Id, bits: Bits) -> Id {
        let ((least, most), (a_least, a_most)) = (bits.range(), self.to.bounds(a));
        if a_least >= least && a_most <= most {
            return a;
        }
        let sum = self.low_sum(a, bits);
        match self.wrapped(&sum, bits) {
            Some(id) => id,
            None => self.to.wrap(a, bits),
        }
    }

    /// The low bits of a sum.
    fn wrapped(&mut self, sum: &Sum, bits: Bits) -> Option<Id> {
        let kept = Bits {
            count: bits.count,
            is_signed: true,
        };
        let sum = self.lowered(sum, bits)?;
        let mut small = Sum::new();
        for (factors, times) in sum {
            // `x * 2^(n - 1)` and `-x * 2^(n - 1)` have the same low bits; this always gives the one with the minus.
            put(&mut small, factors, kept.wrap(times));
        }
        let id = self.build(&small)?;
        Some(self.to.wrap(id, bits))
    }

    /// A sum with the same low bits, without parts that keep more bits than that.
    fn lowered(&self, sum: &Sum, bits: Bits) -> Option<Sum> {
        let mut sum = sum.clone();
        // Each step replaces a node by older ones, so this ends.
        loop {
            let found = sum.keys().find_map(|factors| {
                let inside = |id: &Id| match self.to.op(*id) {
                    Op::Wrap(inner, kept) if kept.count >= bits.count => Some(inner),
                    _ => None,
                };
                let at = factors.iter().position(|id| inside(id).is_some())?;
                Some((factors.clone(), at, inside(&factors[at])?))
            });
            let Some((factors, at, inner)) = found else {
                return Some(sum);
            };
            let times = sum.remove(&factors)?;
            let mut others = factors;
            others.remove(at);
            let part = times_term(&self.sum(inner), &others, times)?;
            sum = add(&sum, &part, 1)?;
        }
    }

    /// `a >> by`
    fn shifted(&mut self, a: Id, by: u32) -> Id {
        let sum = self.sum(a);
        let whole = 1i128 << by;
        let kept = Bits {
            count: by as u8,
            is_signed: true,
        };
        // What is a multiple of 2^by can be taken out.
        let (mut outside, mut inside) = (Sum::new(), Sum::new());
        for (factors, times) in sum.iter() {
            let rest = if factors.is_empty() {
                times.rem_euclid(whole)
            } else {
                kept.wrap(*times)
            };
            put(&mut outside, factors.clone(), (times - rest) / whole);
            put(&mut inside, factors.clone(), rest);
        }
        // Zeros at the end don't matter, and neither do bits of the constant below them.
        let zeros = inside
            .iter()
            .filter(|(factors, _)| !factors.is_empty())
            .map(|(_, times)| times.trailing_zeros())
            .min();
        let zeros = zeros.unwrap_or(by).min(by);
        let inside: Sum = inside
            .into_iter()
            .map(|(factors, times)| (factors, times >> zeros))
            .filter(|(_, times)| *times != 0)
            .collect();
        let result = self.build(&inside).and_then(|inside| {
            let left = self.to.int((by - zeros).into());
            let shifted = self.to.shr(inside, left);
            let sum = add(&outside, &self.sum(shifted), 1)?;
            self.build(&sum)
        });
        match result {
            Some(id) => id,
            None => {
                let by = self.to.int(by.into());
                self.to.shr(a, by)
            }
        }
    }

    /// A difference without its constant part, divided by what all its parts are multiples of, and that number with its sign so that the
    /// first part isn't negative; then the constant part.
    fn difference(&mut self, a: Id, b: Id) -> Option<(Sum, i128, i128)> {
        let mut sum = add(&self.sum(a), &self.sum(b), -1)?;
        let constant = sum.remove(&Vec::new()).unwrap_or(0);
        let Some(first) = sum.values().next().copied() else {
            return Some((sum, 1, constant));
        };
        let mut common = sum.values().fold(0, |all, times| gcd(all, times.abs()));
        if first < 0 {
            common = -common;
        }
        for times in sum.values_mut() {
            *times /= common;
        }
        Some((sum, common, constant))
    }

    fn equal(&mut self, a: Id, b: Id) -> Id {
        if self.to.is_truth(a) && self.to.is_truth(b) {
            return self.to.eq(a, b);
        }
        let Some((sum, common, constant)) = self.difference(a, b) else {
            return self.to.eq(a, b);
        };
        if constant % common != 0 {
            return self.to.truth(false);
        }
        if sum.is_empty() {
            return self.to.truth(constant == 0);
        }
        match self.build(&sum) {
            Some(sum) => {
                let value = self.to.int(-constant / common);
                self.to.eq(sum, value)
            }
            None => self.to.eq(a, b),
        }
    }

    fn less(&mut self, a: Id, b: Id) -> Id {
        let Some((sum, common, constant)) = self.difference(a, b) else {
            return self.to.lt(a, b);
        };
        if sum.is_empty() {
            return self.to.truth(constant < 0);
        }
        let Some(sum) = self.build(&sum) else {
            return self.to.lt(a, b);
        };
        // `common * sum < -constant`
        if common > 0 {
            let limit = self.to.int((-constant - 1).div_euclid(common) + 1);
            self.to.lt(sum, limit)
        } else {
            // `sum > constant / -common`
            let limit = self.to.int(constant.div_euclid(-common) + 1);
            let is_below = self.to.lt(sum, limit);
            self.to.not(is_below)
        }
    }

    /// The smaller or larger one of two numbers in one way, however it is chosen.
    fn choice(&mut self, when: Id, a: Id, b: Id) -> Id {
        let is_known = self.to.known_int(when).is_some();
        if is_known || a == b || self.to.is_real(a) || self.to.is_truth(a) && self.to.is_truth(b) {
            return self.to.select(when, a, b);
        }
        let (below, above) = (self.less(a, b), self.less(b, a));
        let not_above = self.to.not(above);
        let not_below = self.to.not(below);
        if when == below || when == not_above {
            self.to.min(a, b)
        } else if when == above || when == not_below {
            self.to.max(a, b)
        } else {
            self.to.select(when, a, b)
        }
    }
}

fn put(sum: &mut Sum, factors: Vec<Id>, times: i128) {
    if times != 0 {
        sum.insert(factors, times);
    }
}

fn fits(sum: Sum) -> Option<Sum> {
    let is_fine = |(factors, times): (&Vec<Id>, &i128)| {
        factors.len() <= FACTORS && times.unsigned_abs() <= LARGEST as u128
    };
    (sum.len() <= TERMS && sum.iter().all(is_fine)).then_some(sum)
}

/// `a + times * b`, for a small `times`.
fn add(a: &Sum, b: &Sum, times: i128) -> Option<Sum> {
    let mut sum = a.clone();
    for (factors, count) in b {
        let entry = sum.entry(factors.clone()).or_insert(0);
        *entry += count * times;
        if *entry == 0 {
            sum.remove(factors);
        }
    }
    fits(sum)
}

fn scaled(a: &Sum, times: i128) -> Option<Sum> {
    times_term(a, &[], times)
}

/// `a * times * factors`
fn times_term(a: &Sum, factors: &[Id], times: i128) -> Option<Sum> {
    let mut sum = Sum::new();
    for (own, count) in a {
        let mut all = own.clone();
        all.extend(factors);
        all.sort_unstable();
        put(&mut sum, all, count.checked_mul(times)?);
    }
    fits(sum)
}

fn times(a: &Sum, b: &Sum) -> Option<Sum> {
    let mut sum = Sum::new();
    for (factors, count) in b {
        sum = add(&sum, &times_term(a, factors, *count)?, 1)?;
    }
    Some(sum)
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
