//! Following the bounds of numbers through expressions, which answers most questions at once.
//!
//! Everything here errs on one side: a bound may be too wide, never too narrow, and `None` stands for a truth value that
//! isn't known. So an answer is right when there is one, and without one the solver decides.

use std::collections::{HashMap, HashSet};

use super::term::{Arith, Compare, Kind, Node, Term, Terms};

/// What is known about a value.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Known {
    Truth(Option<bool>),
    /// A whole number between two ends. Impossible if they are the wrong way round.
    Whole(i128, i128),
    /// A float between two ends, or perhaps NaN.
    Float {
        low: f64,
        high: f64,
        nan: bool,
    },
    Nothing,
}

impl Known {
    const ANY_FLOAT: Self = Self::Float {
        low: f64::NEG_INFINITY,
        high: f64::INFINITY,
        nan: true,
    };
    const ANY_BYTES: Self = Self::Float {
        low: f64::NEG_INFINITY,
        high: f64::INFINITY,
        nan: false,
    };

    fn of(kind: Kind) -> Self {
        match kind {
            Kind::Bool => Self::Truth(None),
            Kind::Int(int) => {
                let (low, high) = int.range();
                Self::Whole(low, high)
            }
            Kind::Char => Self::Whole(0, 0x10_ffff),
            Kind::Float | Kind::Float32 => Self::ANY_FLOAT,
            Kind::Bytes => Self::ANY_BYTES,
            Kind::Other => Self::Nothing,
        }
    }

    /// No value is like this, so the place is never reached.
    fn is_impossible(self) -> bool {
        match self {
            Self::Whole(low, high) => low > high,
            Self::Float { low, high, nan } => low > high && !nan,
            Self::Truth(_) | Self::Nothing => false,
        }
    }

    /// What both say.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Whole(a, b), Self::Whole(c, d)) => Self::Whole(a.max(c), b.min(d)),
            (
                Self::Float { low, high, nan },
                Self::Float {
                    low: other_low,
                    high: other_high,
                    nan: other_nan,
                },
            ) => Self::Float {
                low: low.max(other_low),
                high: high.min(other_high),
                nan: nan && other_nan,
            },
            (Self::Truth(None), known) | (known, _) => known,
        }
    }

    /// What holds for a value that is like one of them.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Truth(a), Self::Truth(b)) => Self::Truth(if a == b { a } else { None }),
            (Self::Whole(a, b), Self::Whole(c, d)) => Self::Whole(a.min(c), b.max(d)),
            (
                Self::Float { low, high, nan },
                Self::Float {
                    low: other_low,
                    high: other_high,
                    nan: other_nan,
                },
            ) => Self::Float {
                low: low.min(other_low),
                high: high.max(other_high),
                nan: nan || other_nan,
            },
            _ => Self::Nothing,
        }
    }
}

/// What is known about the values that arithmetic can't look into, and what follows for the others.
pub(super) struct Bounds<'a> {
    terms: &'a Terms,
    /// For names and unknown values, more than their type says.
    known: HashMap<Term, Known>,
    /// Two facts contradict each other.
    impossible: bool,
}

impl<'a> Bounds<'a> {
    /// From some conditions that hold.
    pub fn new(terms: &'a Terms, facts: &[Term]) -> Self {
        let mut bounds = Self {
            terms,
            known: HashMap::new(),
            impossible: false,
        };
        // Bounds of one name can give some for another. Going on until nothing changes could take very long.
        for _ in 0..2 {
            for fact in facts {
                bounds.learn(*fact, true, 0);
            }
        }
        bounds
    }

    /// The facts contradict each other, so the place is never reached, and everything is true there.
    pub fn is_impossible(&self) -> bool {
        self.impossible
    }

    /// Whether `goal` is known to be true and not to stop. `evaluated` has been evaluated before without stopping.
    pub fn proves(&self, goal: Term, evaluated: Option<Term>) -> bool {
        let fine = evaluated.map_or_else(HashSet::new, |value| self.always_evaluated(value));
        let parts = self.terms.within([goal]);
        // An operation whose result can be out of range might stop. Where it stands behind an `&&` that saves it, the
        // solver finds out.
        let mut values = HashMap::with_capacity(parts.len());
        for part in parts {
            let exact = self.compute(part, &values);
            let mut value = exact;
            if let (Known::Whole(low, high), Some((least, greatest))) =
                (exact, self.terms.kind(part).whole_range())
                && matches!(self.terms.node(part), Node::Arith(..) | Node::Neg(_))
                && (low < least || high > greatest)
            {
                if !fine.contains(&part) {
                    return false;
                }
                value = Known::Whole(low.max(least), high.min(greatest));
            }
            values.insert(part, value);
        }
        values[&goal] == Known::Truth(Some(true))
    }

    /// Parts of an expression that are evaluated whenever it is.
    fn always_evaluated(&self, term: Term) -> HashSet<Term> {
        let mut found = HashSet::new();
        let mut open = vec![term];
        while let Some(term) = open.pop() {
            if !found.insert(term) {
                continue;
            }
            match self.terms.node(term) {
                Node::If([first, ..]) | Node::And([first, _]) | Node::Or([first, _]) => {
                    open.push(*first);
                }
                Node::Unknown(..) => {}
                _ => open.extend(self.terms.operands(term)),
            }
        }
        found
    }

    /// The value of a part from those of its operands. Whole numbers can be out of the range of their type.
    fn compute(&self, term: Term, values: &HashMap<Term, Known>) -> Known {
        let value = |term: &Term| values[term];
        let kind = self.terms.kind(term);
        match self.terms.node(term) {
            Node::Bool(value) => Known::Truth(Some(*value)),
            Node::Whole(n) if kind == Kind::Bytes => {
                let (low, high) = around(*n);
                Known::Float {
                    low,
                    high,
                    nan: false,
                }
            }
            Node::Whole(n) => Known::Whole(*n, *n),
            Node::Float(bits) => {
                let n = f64::from_bits(*bits);
                if n.is_nan() {
                    Known::Float {
                        low: f64::INFINITY,
                        high: f64::NEG_INFINITY,
                        nan: true,
                    }
                } else {
                    Known::Float {
                        low: n,
                        high: n,
                        nan: false,
                    }
                }
            }
            Node::Name(_) | Node::Unknown(..) | Node::Count(_) => self.leaf(term),
            Node::Convert(of) => match (value(of), kind.is_float() || kind == Kind::Bytes) {
                (Known::Whole(low, high), true) => Known::Float {
                    low: around(low).0,
                    high: around(high).1,
                    nan: false,
                },
                (known, _) => known,
            },
            Node::Neg(a) => match value(a) {
                Known::Whole(low, high) => Known::Whole(-high, -low),
                _ => self.leaf(term),
            },
            Node::Abs(_) => self.leaf(term),
            Node::Arith(op, [a, b]) => match (value(a), value(b)) {
                (Known::Whole(low, high), Known::Whole(other_low, other_high))
                    if kind.is_whole() && self.terms.is_linear(term) =>
                {
                    let (low, high) = arith(*op, (low, high), (other_low, other_high));
                    Known::Whole(low, high)
                }
                _ => self.leaf(term),
            },
            Node::Min([a, b]) => match (value(a), value(b)) {
                (Known::Whole(a, b), Known::Whole(c, d)) => Known::Whole(a.min(c), b.min(d)),
                (Known::Float { .. }, Known::Float { .. }) => smaller(value(a), value(b)),
                _ => Known::Nothing,
            },
            Node::Max([a, b]) => match (value(a), value(b)) {
                (Known::Whole(a, b), Known::Whole(c, d)) => Known::Whole(a.max(c), b.max(d)),
                (Known::Float { .. }, Known::Float { .. }) => larger(value(a), value(b)),
                _ => Known::Nothing,
            },
            Node::Compare(how, [a, b]) if self.terms.is_linear(term) => {
                Known::Truth(compare(*how, value(a), value(b)))
            }
            Node::Compare(..) => self.leaf(term),
            Node::Not(a) => match value(a) {
                Known::Truth(truth) => Known::Truth(truth.map(|truth| !truth)),
                _ => Known::Truth(None),
            },
            Node::And([a, b]) => Known::Truth(match (value(a), value(b)) {
                (Known::Truth(Some(false)), _) | (_, Known::Truth(Some(false))) => Some(false),
                (Known::Truth(Some(true)), Known::Truth(Some(true))) => Some(true),
                _ => None,
            }),
            Node::Or([a, b]) => Known::Truth(match (value(a), value(b)) {
                (Known::Truth(Some(true)), _) | (_, Known::Truth(Some(true))) => Some(true),
                (Known::Truth(Some(false)), Known::Truth(Some(false))) => Some(false),
                _ => None,
            }),
            Node::If([condition, then, other]) => match value(condition) {
                Known::Truth(Some(true)) => value(then),
                Known::Truth(Some(false)) => value(other),
                _ => value(then).or(value(other)),
            },
        }
    }

    fn leaf(&self, term: Term) -> Known {
        if let Some(known) = self.known.get(&term) {
            return *known;
        }
        match self.terms.node(term) {
            Node::Count(_) => Known::Whole(0, i32::MAX.into()),
            _ => Known::of(self.terms.kind(term)),
        }
    }

    /// Takes in that `condition` is `holds`.
    fn learn(&mut self, condition: Term, holds: bool, depth: u32) {
        if depth > 64 {
            return;
        }
        match self.terms.node(condition) {
            Node::Bool(value) => self.impossible |= *value != holds,
            Node::Not(a) => self.learn(*a, !holds, depth + 1),
            Node::And([a, b]) if holds => {
                self.learn(*a, true, depth + 1);
                self.learn(*b, true, depth + 1);
            }
            Node::Or([a, b]) if !holds => {
                self.learn(*a, false, depth + 1);
                self.learn(*b, false, depth + 1);
            }
            Node::Compare(how, [a, b]) if self.terms.kind(*a).is_number() => {
                self.narrow(*how, *a, *b, holds);
                self.narrow(how.flipped(), *b, *a, holds);
            }
            Node::Name(_) | Node::Unknown(..) => self.keep(condition, Known::Truth(Some(holds))),
            _ => {}
        }
    }

    /// Takes in that `value how than` is `holds`, if `value` is a name or unknown value and `than` one of these or a
    /// constant.
    fn narrow(&mut self, how: Compare, value: Term, than: Term, holds: bool) {
        // The number is the same before a conversion.
        let mut value = value;
        while let Node::Convert(of) = self.terms.node(value) {
            value = *of;
        }
        if !matches!(
            self.terms.node(value),
            Node::Name(_) | Node::Unknown(..) | Node::Count(_)
        ) {
            return;
        }
        let limit = match self.terms.node(than) {
            Node::Whole(_) | Node::Float(_) => self.compute(than, &HashMap::new()),
            Node::Name(_) | Node::Unknown(..) | Node::Count(_)
                if self.terms.kind(than).is_whole() =>
            {
                self.leaf(than)
            }
            _ => return,
        };
        let how = if holds { how } else { how.negated() };
        let learned = match (self.leaf(value), limit) {
            (Known::Whole(..), Known::Whole(low, high)) => match how {
                Compare::Eq => Known::Whole(low, high),
                Compare::Lt => Known::Whole(i128::MIN, high - 1),
                Compare::Le => Known::Whole(i128::MIN, high),
                Compare::Gt => Known::Whole(low + 1, i128::MAX),
                Compare::Ge => Known::Whole(low, i128::MAX),
                Compare::Ne => return,
            },
            // A whole number that is compared as a float: only bounds that are exact.
            (Known::Whole(..), Known::Float { low, high, nan }) => {
                if nan || low != high || !low.is_finite() || low.abs() > 1e15 {
                    return;
                }
                match how {
                    Compare::Eq => Known::Whole(low.ceil() as i128, low.floor() as i128),
                    Compare::Lt => Known::Whole(i128::MIN, low.ceil() as i128 - 1),
                    Compare::Le => Known::Whole(i128::MIN, low.floor() as i128),
                    Compare::Gt => Known::Whole(low.floor() as i128 + 1, i128::MAX),
                    Compare::Ge => Known::Whole(low.ceil() as i128, i128::MAX),
                    Compare::Ne => return,
                }
            }
            (Known::Float { .. }, Known::Float { low, high, nan }) => {
                if nan {
                    return;
                }
                // A comparison that is false is so for NaN too, and `!=` is true for it. Ends that aren't included are
                // left to the solver.
                let nan = !holds;
                match how {
                    Compare::Eq => Known::Float { low, high, nan },
                    Compare::Lt | Compare::Le => Known::Float {
                        low: f64::NEG_INFINITY,
                        high,
                        nan,
                    },
                    Compare::Gt | Compare::Ge => Known::Float {
                        low,
                        high: f64::INFINITY,
                        nan,
                    },
                    Compare::Ne => return,
                }
            }
            _ => return,
        };
        self.keep(value, learned);
    }

    fn keep(&mut self, term: Term, learned: Known) {
        let old = self.leaf(term);
        if let (Known::Truth(Some(a)), Known::Truth(Some(b))) = (old, learned)
            && a != b
        {
            self.impossible = true;
        }
        let new = old.and(learned);
        self.impossible |= new.is_impossible();
        if new != old {
            self.known.insert(term, new);
        }
    }
}

/// The nearest floats on both sides of a whole number.
fn around(n: i128) -> (f64, f64) {
    let near = n as f64;
    if near.abs() < 9e15 {
        (near, near)
    } else {
        (near.next_down(), near.next_up())
    }
}

type Ends = (i128, i128);

/// The exact results of a linear operation, some of which can be out of range.
fn arith(op: Arith, (a, b): Ends, (c, d): Ends) -> Ends {
    match op {
        Arith::Add => (a.saturating_add(c), b.saturating_add(d)),
        Arith::Sub => (a.saturating_sub(d), b.saturating_sub(c)),
        // One side is a constant, but it doesn't matter which.
        Arith::Mul => {
            let corners = [
                a.saturating_mul(c),
                a.saturating_mul(d),
                b.saturating_mul(c),
                b.saturating_mul(d),
            ];
            let least = corners.iter().fold(i128::MAX, |least, n| least.min(*n));
            (
                least,
                corners.iter().fold(i128::MIN, |most, n| most.max(*n)),
            )
        }
        // The rounded quotient grows, or shrinks, with the dividend.
        Arith::Div => ((a / c).min(b / c), (a / c).max(b / c)),
        Arith::Rem => {
            let most = c.abs() - 1;
            if -most <= a && b <= most {
                return (a, b);
            }
            (
                if a < 0 { a.max(-most) } else { 0 },
                if b > 0 { b.min(most) } else { 0 },
            )
        }
    }
}

fn smaller(a: Known, b: Known) -> Known {
    let (
        Known::Float { low, high, nan },
        Known::Float {
            low: other_low,
            high: other_high,
            nan: other_nan,
        },
    ) = (a, b)
    else {
        return Known::Nothing;
    };
    // NaN counts as the largest: a side that can be NaN puts no upper limit on the result.
    let limit = |high: f64, nan: bool| if nan { f64::INFINITY } else { high };
    Known::Float {
        low: low.min(other_low),
        high: limit(high, nan).min(limit(other_high, other_nan)),
        nan: nan && other_nan,
    }
}

fn larger(a: Known, b: Known) -> Known {
    let (
        Known::Float { low, high, nan },
        Known::Float {
            low: other_low,
            high: other_high,
            nan: other_nan,
        },
    ) = (a, b)
    else {
        return Known::Nothing;
    };
    let result = Known::Float {
        low: low.max(other_low),
        high: high.max(other_high),
        nan: nan || other_nan,
    };
    // If one side is always NaN, so is the result, and the ends say nothing.
    if low > high || other_low > other_high {
        return Known::ANY_FLOAT;
    }
    result
}

/// Whether the comparison is the same for all values.
fn compare(how: Compare, a: Known, b: Known) -> Option<bool> {
    match (a, b) {
        (Known::Truth(Some(a)), Known::Truth(Some(b))) => Some(how.holds(Some(a.cmp(&b)))),
        (Known::Whole(a, b), Known::Whole(c, d)) => {
            ordered(how, a < d, b < c, a > d, b > c, a == b && c == d && a == c)
        }
        (
            Known::Float { low, high, nan },
            Known::Float {
                low: other_low,
                high: other_high,
                nan: other_nan,
            },
        ) => {
            // Ends that are the wrong way round belong to NaN.
            if low > high || other_low > other_high {
                return None;
            }
            let result = ordered(
                how,
                low < other_high,
                high < other_low,
                low > other_high,
                high > other_low,
                low == high && other_low == other_high && low == other_low,
            );
            // With NaN every comparison is false.
            if (nan || other_nan) && result == Some(true) {
                None
            } else {
                result
            }
        }
        _ => None,
    }
}

/// `may_less`: some pair is in this order; `less`: all are.
fn ordered(
    how: Compare,
    may_less: bool,
    less: bool,
    greater: bool,
    may_greater: bool,
    equal: bool,
) -> Option<bool> {
    let decide = |yes: bool, no: bool| {
        if yes {
            Some(true)
        } else if no {
            Some(false)
        } else {
            None
        }
    };
    match how {
        Compare::Eq => decide(equal, less || greater),
        Compare::Ne => decide(less || greater, equal),
        Compare::Lt => decide(less, !may_less),
        Compare::Le => decide(!may_greater, greater),
        Compare::Gt => decide(greater, !may_greater),
        Compare::Ge => decide(!may_less, less),
    }
}
