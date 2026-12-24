//! Takes the numbers of a [`Graph`] apart into the bits of a [`Circuit`].
//!
//! A number is a list of bits from the lowest up. The last one is the sign and stands for all bits above, so every number has as many bits as its
//! range needs. What `float` computes isn't taken apart: such a result can be any number, as long as equal operands give equal results.

use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};
use std::rc::Rc;

use super::circuit::{Circuit, Lit, NO, YES};
use super::graph::{Graph, Range};
use super::op::{Bits, Func, Id, Op, RealOp};

type Word = Rc<Vec<Lit>>;

/// Larger circuits aren't made.
const GATES: usize = 1_500_000;

/// Tables with more items aren't turned into gates.
const ITEMS: usize = 4096;

/// So many results of the same operation are compared with each other.
const COMPARED: usize = 24;

/// A graph as gates.
pub(crate) struct Blasted {
    pub circuit: Circuit,
    /// The wanted condition.
    pub root: Lit,
    /// The bits of the inputs of the graph.
    pub inputs: Vec<(u32, Word)>,
    /// Whether something stands for any number where the program computes a certain one.
    pub is_loose: bool,
}

struct Blaster<'g> {
    g: &'g Graph,
    c: Circuit,
    words: Vec<Option<Word>>,
    inputs: Vec<(u32, Word)>,
    /// Operations that aren't taken apart: operands and result.
    opaque: HashMap<Key, Vec<(Vec<Id>, Word)>>,
    /// What always holds.
    facts: Vec<Lit>,
}

type Key = (Discriminant<Op>, Option<RealOp>, Option<Func>);

/// The condition as gates, unless that would be too large.
pub(crate) fn blast(g: &Graph, root: Id) -> Option<Blasted> {
    let cone = g.cone(&[root]);
    let mut b = Blaster {
        g,
        c: Circuit::default(),
        words: vec![None; root.index() + 1],
        inputs: Vec::new(),
        opaque: HashMap::new(),
        facts: Vec::new(),
    };
    for id in cone {
        let word = b.node(id)?;
        b.words[id.index()] = Some(Rc::new(word));
        if b.c.gates.len() > GATES {
            return None;
        }
    }
    let mut root = b.word(root)[0];
    for fact in b.facts {
        root = b.c.and(root, fact);
    }
    Some(Blasted {
        circuit: b.c,
        root,
        inputs: b.inputs,
        is_loose: !b.opaque.is_empty(),
    })
}

/// How many bits a number of a range needs, with the sign.
fn width((least, most): (i128, i128)) -> usize {
    let bits = |v: i128| 128 - if v < 0 { !v } else { v }.leading_zeros() as usize;
    bits(least).max(bits(most)) + 1
}

fn bit(word: &[Lit], at: usize) -> Lit {
    word.get(at).or(word.last()).copied().unwrap_or(NO)
}

fn constant(value: i128, width: usize) -> Vec<Lit> {
    let bit = |at: usize| {
        if value >> at.min(127) & 1 != 0 {
            YES
        } else {
            NO
        }
    };
    (0..width).map(bit).collect()
}

impl Blaster<'_> {
    fn word(&self, id: Id) -> Word {
        self.words[id.index()].clone().expect("operands come first")
    }

    fn node(&mut self, id: Id) -> Option<Vec<Lit>> {
        let g = self.g;
        let op = g.op(id);
        let w = match g.range(id) {
            Range::Real => 64,
            Range::Int(least, most) => width((least, most)),
        };
        Some(match op {
            Op::Input(input) => {
                let (least, most) = match g.range(id) {
                    Range::Real => (0, 0),
                    Range::Int(least, most) => (least, most),
                };
                let mut word: Vec<Lit> = (0..w - 1).map(|_| self.c.input()).collect();
                word.push(if g.is_real(id) || least < 0 {
                    self.c.input()
                } else {
                    NO
                });
                if !g.is_real(id) {
                    // Not every combination of bits is in the range.
                    let (low, high) = (constant(least, w), constant(most, w));
                    let (below, above) = (self.less(&word, &low), self.less(&high, &word));
                    self.facts.extend([!below, !above]);
                }
                self.inputs.push((input, Rc::new(word.clone())));
                word
            }
            Op::Int(value) => constant(value, w),
            Op::Real(bits) => constant(bits.into(), 64),
            Op::Add(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                self.add(&a, &b, NO, w)
            }
            Op::Sub(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                self.subtract(&a, &b, w)
            }
            Op::Mul(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                self.multiply(&a, &b, w)
            }
            Op::MulLow(a, b, bits) => {
                let (a, b) = (self.word(a), self.word(b));
                let low = self.multiply(&a, &b, bits.count.into());
                kept(&low, bits, w)
            }
            Op::MulOver(a, b, bits) => {
                let (a, b) = (self.word(a), self.word(b));
                let full = self.multiply(&a, &b, a.len() + b.len());
                let wrapped = kept(&full, bits, full.len());
                let same = self.equal(&full, &wrapped);
                vec![!same, NO]
            }
            Op::Div(a, b) | Op::Rem(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                let (quotient, rest) = self.divide(&a, &b);
                let result = if matches!(op, Op::Div(..)) {
                    quotient
                } else {
                    rest
                };
                (0..w).map(|at| bit(&result, at)).collect()
            }
            Op::BitAnd(a, b) => self.each(a, b, w, Circuit::and),
            Op::BitOr(a, b) => self.each(a, b, w, Circuit::or),
            Op::BitXor(a, b) => self.each(a, b, w, Circuit::xor),
            Op::Shl(a, by, bits) => {
                let a = self.word(a);
                let count: usize = bits.count.into();
                let mut word: Vec<Lit> = (0..count).map(|at| bit(&a, at)).collect();
                for (stage, when) in self.amount(by).into_iter().enumerate() {
                    let step = 1 << stage;
                    let moved = |at: usize| if at < step { NO } else { word[at - step] };
                    let moved: Vec<Lit> = (0..count).map(moved).collect();
                    word = self.choose(when, &moved, &word, count);
                }
                kept(&word, bits, w)
            }
            Op::Shr(a, by) => {
                let a = self.word(a);
                let count = a.len();
                let mut word = a.to_vec();
                for (stage, when) in self.amount(by).into_iter().enumerate() {
                    let step = 1 << stage;
                    let moved: Vec<Lit> = (0..count).map(|at| bit(&word, at + step)).collect();
                    word = self.choose(when, &moved, &word, count);
                }
                (0..w).map(|at| bit(&word, at)).collect()
            }
            Op::Wrap(a, bits) => kept(&self.word(a), bits, w),
            Op::Min(a, b) | Op::Max(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                let is_less = self.less(&a, &b);
                let when = is_less.flipped_if(matches!(op, Op::Max(..)));
                self.choose(when, &a, &b, w)
            }
            Op::Eq(a, b) | Op::Same(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                vec![self.equal(&a, &b), NO]
            }
            Op::Lt(a, b) => {
                let (a, b) = (self.word(a), self.word(b));
                vec![self.less(&a, &b), NO]
            }
            Op::If(when, a, b) => {
                let (when, a, b) = (self.word(when)[0], self.word(a), self.word(b));
                self.choose(when, &a, &b, w)
            }
            Op::Item(table, at) => {
                let items = g.tables[table as usize].clone();
                if items.len() > ITEMS {
                    return None;
                }
                let at = self.word(at);
                self.pick(&items, &at, w)
            }
            Op::Arith(..)
            | Op::Neg(_)
            | Op::Sqrt(_)
            | Op::Floored(_)
            | Op::Single(_)
            | Op::ToReal(_)
            | Op::ToSingle(_)
            | Op::RealEq(..)
            | Op::RealLt(..)
            | Op::RealLe(..)
            | Op::Call(..) => self.opaque(id, op, w),
        })
    }

    fn each(
        &mut self,
        a: Id,
        b: Id,
        width: usize,
        f: fn(&mut Circuit, Lit, Lit) -> Lit,
    ) -> Vec<Lit> {
        let (a, b) = (self.word(a), self.word(b));
        (0..width)
            .map(|at| f(&mut self.c, bit(&a, at), bit(&b, at)))
            .collect()
    }

    fn choose(&mut self, when: Lit, yes: &[Lit], no: &[Lit], width: usize) -> Vec<Lit> {
        (0..width)
            .map(|at| self.c.select(when, bit(yes, at), bit(no, at)))
            .collect()
    }

    fn add(&mut self, a: &[Lit], b: &[Lit], mut carry: Lit, width: usize) -> Vec<Lit> {
        let mut sum = Vec::with_capacity(width);
        for at in 0..width {
            let (digit, next) = self.c.sum(bit(a, at), bit(b, at), carry);
            sum.push(digit);
            carry = next;
        }
        sum
    }

    fn subtract(&mut self, a: &[Lit], b: &[Lit], width: usize) -> Vec<Lit> {
        let opposite: Vec<Lit> = b.iter().map(|bit| !*bit).collect();
        self.add(a, &opposite, YES, width)
    }

    /// The low bits of a product.
    fn multiply(&mut self, a: &[Lit], b: &[Lit], width: usize) -> Vec<Lit> {
        // Goes through the bits of the one with fewer that aren't known to be zero.
        let ones = |word: &[Lit]| word.iter().filter(|bit| **bit != NO).count();
        let (a, b) = if ones(b) < ones(a) { (b, a) } else { (a, b) };
        let mut result = vec![NO; width];
        for (at, digit) in a.iter().enumerate().take(width) {
            if *digit == NO {
                continue;
            }
            let row: Vec<Lit> = (at..width)
                .map(|place| self.c.and(*digit, bit(b, place - at)))
                .collect();
            let high = result[at..].to_vec();
            // The sign counts as minus its place.
            let sum = if at + 1 == a.len() {
                self.subtract(&high, &row, width - at)
            } else {
                self.add(&high, &row, NO, width - at)
            };
            result.splice(at.., sum);
        }
        result
    }

    fn equal(&mut self, a: &[Lit], b: &[Lit]) -> Lit {
        (0..a.len().max(b.len())).fold(YES, |same, at| {
            let differ = self.c.xor(bit(a, at), bit(b, at));
            self.c.and(same, !differ)
        })
    }

    fn less(&mut self, a: &[Lit], b: &[Lit]) -> Lit {
        let sign = a.len().max(b.len()) - 1;
        let mut less = NO;
        for at in 0..sign {
            let (a, b) = (bit(a, at), bit(b, at));
            let differ = self.c.xor(a, b);
            less = self.c.select(differ, b, less);
        }
        let (a, b) = (bit(a, sign), bit(b, sign));
        let differ = self.c.xor(a, b);
        self.c.select(differ, a, less)
    }

    /// The number without its sign.
    fn size(&mut self, a: &[Lit]) -> (Lit, Vec<Lit>) {
        let sign = bit(a, a.len());
        let zero = [NO];
        let minus = self.subtract(&zero, a, a.len() + 1);
        (sign, self.choose(sign, &minus, a, a.len() + 1))
    }

    /// Quotient and rest, both 0 where `b` is.
    fn divide(&mut self, a: &[Lit], b: &[Lit]) -> (Vec<Lit>, Vec<Lit>) {
        let (a_sign, a_size) = self.size(a);
        let (b_sign, b_size) = self.size(b);
        let width = b_size.len() + 1;
        let mut rest = vec![NO; width];
        let mut quotient = vec![NO; a_size.len() + 1];
        for at in (0..a_size.len()).rev() {
            rest.insert(0, a_size[at]);
            let is_less = self.less(&rest, &b_size);
            quotient[at] = !is_less;
            let less = self.subtract(&rest, &b_size, width);
            rest = self.choose(is_less, &rest, &less, width);
        }
        let is_zero = self.equal(b, &[NO]);
        let zero = [NO];
        let minus = self.subtract(&zero, &quotient, quotient.len());
        let flips = self.c.xor(a_sign, b_sign);
        let quotient = self.choose(flips, &minus, &quotient, minus.len());
        let quotient = self.choose(is_zero, &zero, &quotient, quotient.len());
        let minus = self.subtract(&zero, &rest, rest.len());
        let rest = self.choose(a_sign, &minus, &rest, minus.len());
        let rest = self.choose(is_zero, &zero, &rest, rest.len());
        (quotient, rest)
    }

    /// The bits of how far to shift. An amount outside of 0 to 63 counts as 0.
    fn amount(&mut self, by: Id) -> Vec<Lit> {
        let by = self.word(by);
        let sign = by.len() - 1;
        let is_large = (6..sign).fold(by[sign], |any, at| self.c.or(any, by[at]));
        (0..sign.min(6))
            .map(|at| self.c.and(by[at], !is_large))
            .collect()
    }

    /// An item of a table, or 0.
    fn pick(&mut self, items: &[i128], at: &[Lit], width: usize) -> Vec<Lit> {
        let sign = at.len() - 1;
        let levels = sign.min(items.len().next_power_of_two().trailing_zeros() as usize);
        let is_outside = (levels..sign).fold(at[sign], |any, i| self.c.or(any, at[i]));
        let item = |i: usize| constant(items.get(i).copied().unwrap_or(0), width);
        let mut level: Vec<Vec<Lit>> = (0..1 << levels).map(item).collect();
        for when in &at[..levels] {
            level = level
                .chunks(2)
                .map(|pair| self.choose(*when, &pair[1], &pair[0], width))
                .collect();
        }
        self.choose(is_outside, &[NO], &level[0], width)
    }

    /// The result of an operation that isn't taken apart.
    fn opaque(&mut self, id: Id, op: Op, width: usize) -> Vec<Lit> {
        let mut args = Vec::new();
        op.operands(|id| args.push(id));
        let word: Vec<Lit> = if self.g.is_real(id) {
            (0..width).map(|_| self.c.input()).collect()
        } else {
            let mut word: Vec<Lit> = (0..width - 1).map(|_| self.c.input()).collect();
            let is_signed = self.g.bounds(id).0 < 0;
            word.push(if is_signed { self.c.input() } else { NO });
            word
        };
        let key = match op {
            Op::Arith(real, ..) => (discriminant(&op), Some(real), None),
            Op::Call(func, _) => (discriminant(&op), None, Some(func)),
            _ => (discriminant(&op), None, None),
        };
        let known = self.opaque.entry(key).or_default().clone();
        for (others, other) in known.iter().rev().take(COMPARED) {
            let mut same = YES;
            for (a, b) in args.iter().zip(others) {
                let (a, b) = (self.word(*a), self.word(*b));
                let equal = self.equal(&a, &b);
                same = self.c.and(same, equal);
            }
            let equal = self.equal(&word, other);
            let fact = self.c.or(!same, equal);
            self.facts.push(fact);
        }
        let entry = self.opaque.entry(key).or_default();
        entry.push((args, Rc::new(word.clone())));
        word
    }
}

/// The low bits of a word as a number of another width.
fn kept(word: &[Lit], bits: Bits, width: usize) -> Vec<Lit> {
    let count: usize = bits.count.into();
    let mut low: Vec<Lit> = (0..count).map(|at| bit(word, at)).collect();
    if !bits.is_signed {
        low.push(NO);
    }
    (0..width).map(|at| bit(&low, at)).collect()
}
