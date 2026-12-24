//! From conditions about unknown values to formulas for the solver.

use std::collections::HashMap;

use mosaic_solver::{Formula, Rational, Solver, Sort, Term as Sum, Var};

use super::constant::Number;
use super::term::{Arith, Compare, Kind, Node, Term, Terms};

/// Formulas that are nested deeper than this get a name, so that no recursion goes deeper than a few times this.
const DEPTH: u32 = 32;

/// What an expression means to the solver.
#[derive(Clone)]
enum Meaning {
    Number(Sum),
    Truth(Formula),
    Nothing,
}

#[derive(Clone)]
struct Encoded {
    meaning: Meaning,
    /// When the expression is evaluated without stopping.
    fine: Formula,
    depth: u32,
}

/// Floats on the number line of the solver.
///
/// The only questions about floats are comparisons with constants, so only the order counts. The infinities are put just
/// outside of everything finite that occurs, and NaN above those, which is where `min` and `max` want it.
struct Scale {
    infinity: Rational,
    nan: Rational,
}

impl Scale {
    fn new(terms: &Terms, parts: &[Term]) -> Self {
        // Converted whole numbers are finite too.
        let mut most = whole(1 << 64);
        for part in parts {
            if let Some(Number::Float(value)) = terms.number(*part)
                && let Some(value) = Rational::from_f64(value.abs())
                && value > most
            {
                most = value;
            }
        }
        let infinity = most + Rational::ONE;
        let nan = infinity.clone() + Rational::ONE;
        Self { infinity, nan }
    }

    fn place(&self, value: f64) -> Rational {
        match Rational::from_f64(value) {
            Some(value) => value,
            None if value.is_nan() => self.nan.clone(),
            None if value > 0.0 => self.infinity.clone(),
            None => -&self.infinity,
        }
    }

    fn value(&self, place: &Rational) -> f64 {
        if *place > self.infinity {
            f64::NAN
        } else if *place == self.infinity {
            f64::INFINITY
        } else if *place == -&self.infinity {
            f64::NEG_INFINITY
        } else {
            place.to_f64()
        }
    }
}

/// Conditions of one question, given to a solver.
pub(super) struct Encoder<'a> {
    terms: &'a Terms,
    pub solver: Solver,
    scale: Scale,
    done: HashMap<Term, Encoded>,
    /// Names, unknown values, and operations that aren't linear, with their variables, in order.
    unknowns: Vec<(Term, Var)>,
}

impl<'a> Encoder<'a> {
    /// Reads everything in `roots`. `steps` limits the work for each question.
    pub fn new(terms: &'a Terms, roots: impl IntoIterator<Item = Term>, steps: u64) -> Self {
        let parts = terms.within(roots);
        let mut solver = Solver::new();
        solver.set_step_limit(steps);
        // The verifier of the solver is there for proofs of specs. Its tests cover what is needed here.
        solver.set_checks_proofs(false);
        let mut encoder = Self {
            terms,
            solver,
            scale: Scale::new(terms, &parts),
            done: HashMap::with_capacity(parts.len()),
            unknowns: Vec::new(),
        };
        for part in parts {
            let encoded = encoder.encode(part);
            let encoded = encoder.shorten(encoded);
            encoder.done.insert(part, encoded);
        }
        encoder
    }

    /// Adds that a condition was evaluated and is true.
    pub fn assume(&mut self, condition: Term) {
        let holds = self.holds(condition);
        self.solver.assert(holds);
    }

    /// Adds that an expression was evaluated without stopping.
    pub fn assume_evaluated(&mut self, term: Term) {
        let fine = self.done[&term].fine.clone();
        self.solver.assert(fine);
    }

    /// That a condition doesn't stop and is true.
    pub fn holds(&self, condition: Term) -> Formula {
        let Encoded { meaning, fine, .. } = &self.done[&condition];
        match meaning {
            Meaning::Truth(truth) => fine & truth.clone(),
            _ => Formula::FALSE,
        }
    }

    /// The number that an expression is.
    pub fn number(&self, term: Term) -> Option<&Sum> {
        match &self.done[&term].meaning {
            Meaning::Number(sum) => Some(sum),
            _ => None,
        }
    }

    /// Unknown numbers in the order in which the program mentions them.
    pub fn unknown_numbers(&self) -> &[(Term, Var)] {
        &self.unknowns
    }

    /// A value from the solver as one of the program.
    pub fn to_number(&self, value: &Rational, kind: Kind) -> Number {
        if kind.is_float() {
            Number::Float(self.scale.value(value))
        } else {
            Number::Whole(value.to_string().parse().unwrap_or(0))
        }
    }

    /// The place of a number for the solver.
    pub fn place(&self, number: Number) -> Rational {
        match number {
            Number::Whole(value) => whole(value),
            Number::Float(value) => self.scale.place(value),
        }
    }

    /// That a float is a number, or an infinity.
    pub fn is_not_nan(&self, value: &Sum) -> Formula {
        value.le(&self.scale.infinity)
    }

    fn encode(&mut self, term: Term) -> Encoded {
        let kind = self.terms.kind(term);
        let operands = self.terms.operands(term);
        let depth = operands.iter().map(|part| self.done[part].depth).max();
        let depth = depth.map_or(0, |depth| depth + 1);
        let encoded = |meaning, fine| Encoded {
            meaning,
            fine,
            depth,
        };
        let fine = |encoder: &Self, term: &Term| encoder.done[term].fine.clone();
        match self.terms.node(term) {
            Node::Bool(value) => encoded(Meaning::Truth((*value).into()), Formula::TRUE),
            Node::Whole(value) => encoded(Meaning::Number(whole(*value).into()), Formula::TRUE),
            Node::Float(bits) => {
                let place = self.scale.place(f64::from_bits(*bits));
                encoded(Meaning::Number(place.into()), Formula::TRUE)
            }
            Node::Name(_) | Node::Unknown(..) | Node::Count(_) => {
                encoded(self.unknown(term), Formula::TRUE)
            }
            Node::Convert(of) => self.done[of].clone(),
            Node::Neg(a) if self.terms.is_linear(term) => {
                let value = -self.sum(*a);
                let fine = fine(self, a) & in_range(&value, kind);
                encoded(Meaning::Number(value), fine)
            }
            Node::Neg(a) | Node::Abs(a) => {
                let fine = fine(self, a);
                encoded(self.unknown(term), fine)
            }
            Node::Arith(op, [a, b]) => {
                let evaluated = fine(self, a) & fine(self, b);
                if !self.terms.is_linear(term) {
                    return encoded(self.unknown(term), evaluated);
                }
                let value = self.arith(*op, *a, *b);
                let fine = evaluated & in_range(&value, kind);
                encoded(Meaning::Number(value), fine)
            }
            Node::Min([a, b]) => {
                let fine = fine(self, a) & fine(self, b);
                let value = self.solver.min([self.sum(*a), self.sum(*b)]);
                encoded(Meaning::Number(value), fine)
            }
            Node::Max([a, b]) => {
                let fine = fine(self, a) & fine(self, b);
                let value = self.solver.max([self.sum(*a), self.sum(*b)]);
                encoded(Meaning::Number(value), fine)
            }
            Node::Compare(how, [a, b]) => {
                let fine = fine(self, a) & fine(self, b);
                let meaning = if !self.terms.is_linear(term) {
                    self.unknown(term)
                } else if self.terms.kind(*a) == Kind::Bool {
                    Meaning::Truth(compare_truths(*how, self.truth(*a), self.truth(*b)))
                } else {
                    Meaning::Truth(self.compare(*how, *a, *b))
                };
                encoded(meaning, fine)
            }
            Node::Not(a) => encoded(Meaning::Truth(!self.truth(*a)), fine(self, a)),
            Node::And([a, b]) => {
                let (left, right) = (self.truth(*a), self.truth(*b));
                let fine = fine(self, a) & left.clone().implies(fine(self, b));
                encoded(Meaning::Truth(left & right), fine)
            }
            Node::Or([a, b]) => {
                let (left, right) = (self.truth(*a), self.truth(*b));
                let fine = fine(self, a) & (left.clone() | fine(self, b));
                encoded(Meaning::Truth(left | right), fine)
            }
            Node::If([condition, then, other]) => {
                let test = self.truth(*condition);
                let branch = test.clone().ite(fine(self, then), fine(self, other));
                let fine = fine(self, condition) & branch;
                let meaning = if kind == Kind::Bool {
                    Meaning::Truth(test.ite(self.truth(*then), self.truth(*other)))
                } else {
                    let (then, other) = (self.sum(*then), self.sum(*other));
                    Meaning::Number(self.solver.ite(test, then, other))
                };
                encoded(meaning, fine)
            }
        }
    }

    fn sum(&self, term: Term) -> Sum {
        self.number(term).cloned().unwrap_or_default()
    }

    fn truth(&self, term: Term) -> Formula {
        match &self.done[&term].meaning {
            Meaning::Truth(truth) => truth.clone(),
            _ => Formula::FALSE,
        }
    }

    /// Gives formulas that have become deep a name.
    fn shorten(&mut self, encoded: Encoded) -> Encoded {
        if encoded.depth < DEPTH {
            return encoded;
        }
        let meaning = match encoded.meaning {
            Meaning::Truth(truth) => Meaning::Truth(self.name(truth)),
            other => other,
        };
        Encoded {
            meaning,
            fine: self.name(encoded.fine),
            depth: 0,
        }
    }

    fn name(&mut self, formula: Formula) -> Formula {
        if matches!(formula, Formula::Const(_) | Formula::Bool(_)) {
            return formula;
        }
        let name: Formula = self.solver.boolean("").into();
        self.solver.assert(name.clone().iff(formula));
        name
    }

    /// A value that isn't looked into.
    fn unknown(&mut self, term: Term) -> Meaning {
        let kind = self.terms.kind(term);
        let var = match kind {
            Kind::Other => return Meaning::Nothing,
            Kind::Bool => return Meaning::Truth(self.solver.boolean("").into()),
            Kind::Float | Kind::Float32 => {
                let (infinity, nan) = (self.scale.infinity.clone(), self.scale.nan.clone());
                let low = Some(-&infinity);
                let var = self.solver.declare(Sort::Real, "", low, Some(nan.clone()));
                self.solver.assert(var.le(infinity) | var.eq(nan));
                var
            }
            Kind::Bytes => {
                let (low, high) = (whole(i64::MIN.into()), whole(i64::MAX.into()));
                self.solver.declare(Sort::Real, "", Some(low), Some(high))
            }
            Kind::Int(_) | Kind::Char => {
                let (low, high) = match self.terms.node(term) {
                    Node::Count(_) => (0, i32::MAX.into()),
                    _ => kind.whole_range().unwrap_or_default(),
                };
                let (low, high) = (whole(low), whole(high));
                let var = self.solver.declare(Sort::Int, "", Some(low), Some(high));
                if kind == Kind::Char {
                    // The numbers of surrogates belong to no character.
                    self.solver.assert(var.lt(0xd800) | var.gt(0xdfff));
                }
                var
            }
        };
        self.unknowns.push((term, var));
        Meaning::Number(var.into())
    }

    /// The exact result of a linear operation on whole numbers.
    fn arith(&mut self, op: Arith, a: Term, b: Term) -> Sum {
        let (left, right) = (self.sum(a), self.sum(b));
        match op {
            Arith::Add => left + right,
            Arith::Sub => left - right,
            Arith::Mul => match (left.as_constant(), right.as_constant()) {
                (_, Some(factor)) => left.clone() * factor,
                (Some(factor), _) => right.clone() * factor,
                _ => Sum::zero(),
            },
            Arith::Div => self.divide(left, &right).0,
            Arith::Rem => self.divide(left, &right).1,
        }
    }

    /// The quotient without its fraction, and the remainder, which has the sign of the dividend.
    fn divide(&mut self, dividend: Sum, divisor: &Sum) -> (Sum, Sum) {
        let divisor = divisor.constant().clone();
        let most = divisor.abs() - Rational::ONE;
        if let Some(dividend) = dividend.as_constant() {
            let exact = dividend.clone() / &divisor;
            let quotient = if exact.is_negative() {
                exact.ceil()
            } else {
                exact.floor()
            };
            let rest = dividend.clone() - &quotient * &divisor;
            return (quotient.into(), rest.into());
        }
        if most.is_zero() {
            return (dividend * divisor, Sum::zero());
        }
        let quotient = self.solver.int("");
        let rest = &dividend - quotient * divisor;
        let up = dividend.ge(0) & rest.ge(0) & rest.le(&most);
        let down = dividend.le(0) & rest.le(0) & rest.ge(-&most);
        self.solver.assert(up | down);
        (quotient.into(), rest)
    }

    fn compare(&mut self, how: Compare, a: Term, b: Term) -> Formula {
        let (left, right) = (self.sum(a), self.sum(b));
        if self.terms.kind(a).is_float() {
            // One side is a constant.
            let is_nan =
                |term| matches!(self.terms.number(term), Some(Number::Float(n)) if n.is_nan());
            if is_nan(a) || is_nan(b) {
                return Formula::FALSE;
            }
            // NaN is above everything, so it has to be left out only on the greater side.
            let number = match how {
                Compare::Gt | Compare::Ge => self.is_not_nan(&left),
                Compare::Lt | Compare::Le => self.is_not_nan(&right),
                Compare::Eq | Compare::Ne => Formula::TRUE,
            };
            return compare_sums(how, &left, right) & number;
        }
        compare_sums(how, &left, right)
    }
}

fn compare_sums(how: Compare, left: &Sum, right: Sum) -> Formula {
    match how {
        Compare::Eq => left.eq(right),
        Compare::Ne => left.ne(right),
        Compare::Lt => left.lt(right),
        Compare::Le => left.le(right),
        Compare::Gt => left.gt(right),
        Compare::Ge => left.ge(right),
    }
}

/// `false` is less than `true`.
fn compare_truths(how: Compare, left: Formula, right: Formula) -> Formula {
    match how {
        Compare::Eq => left.iff(right),
        Compare::Ne => !left.iff(right),
        Compare::Lt => !left & right,
        Compare::Le => !left | right,
        Compare::Gt => left & !right,
        Compare::Ge => left | !right,
    }
}

/// That a result is a value of its type.
fn in_range(value: &Sum, kind: Kind) -> Formula {
    match kind.whole_range() {
        Some((low, high)) => value.ge(whole(low)) & value.le(whole(high)),
        None => Formula::TRUE,
    }
}

/// A whole number, exactly.
fn whole(value: i128) -> Rational {
    match i64::try_from(value) {
        Ok(value) => value.into(),
        Err(_) => value.to_string().parse().expect("digits are a number"),
    }
}
