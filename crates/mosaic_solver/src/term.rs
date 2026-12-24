//! Linear expressions.

use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use crate::formula::{Formula, Relation};
use crate::rational::Rational;

/// A real or integer variable of one [`Solver`](crate::Solver).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Var(pub(crate) u32);

/// A variable that is true or false.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BoolVar(pub(crate) u32);

impl Var {
    /// Its position in the order of declaration.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl BoolVar {
    /// Its position in the order of declaration.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A linear expression: a constant plus variables times coefficients.
///
/// Written with the usual operators: `left + width * 2 - 8`. Minimum, maximum and conditionals are variables made by
/// [`Solver::max`](crate::Solver::max) and its relatives, so they can be used the same way.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Term {
    constant: Rational,
    /// Sorted by variable, without zero coefficients.
    parts: Vec<(Var, Rational)>,
}

impl Term {
    /// 0
    pub fn zero() -> Self {
        Self::default()
    }

    /// Adds up `coefficient * variable` pairs in any order, and a constant.
    pub fn from_parts(
        parts: impl IntoIterator<Item = (Var, Rational)>,
        constant: Rational,
    ) -> Self {
        let mut parts: Vec<_> = parts.into_iter().collect();
        parts.sort_by_key(|(var, _)| *var);
        parts.dedup_by(|(var, coefficient), (kept, sum)| {
            let same = var == kept;
            if same {
                *sum += coefficient;
            }
            same
        });
        parts.retain(|(_, coefficient)| !coefficient.is_zero());
        Self { constant, parts }
    }

    /// The constant part.
    pub fn constant(&self) -> &Rational {
        &self.constant
    }

    /// Variables with their coefficients: sorted, distinct, never 0.
    pub fn parts(&self) -> &[(Var, Rational)] {
        &self.parts
    }

    /// The value, if no variable is left.
    pub fn as_constant(&self) -> Option<&Rational> {
        self.parts.is_empty().then_some(&self.constant)
    }

    fn scale(&mut self, factor: &Rational) {
        if factor.is_zero() {
            *self = Self::zero();
        } else if !factor.is_one() {
            self.constant *= factor;
            for (_, coefficient) in &mut self.parts {
                *coefficient *= factor;
            }
        }
    }

    /// `self += factor * other`, where the factor is 1 or -1.
    fn merge(&mut self, other: &Self, negate: bool) {
        let signed = |value: &Rational| if negate { -value } else { value.clone() };
        if negate {
            self.constant -= &other.constant;
        } else {
            self.constant += &other.constant;
        }
        if other.parts.is_empty() {
            return;
        }
        // Appending is common when a sum is built in order of declaration.
        if self
            .parts
            .last()
            .is_none_or(|last| last.0 < other.parts[0].0)
        {
            self.parts.extend(
                other
                    .parts
                    .iter()
                    .map(|(var, coefficient)| (*var, signed(coefficient))),
            );
            return;
        }
        let room = Vec::with_capacity(self.parts.len() + other.parts.len());
        let old = std::mem::replace(&mut self.parts, room);
        let mut right = other.parts.iter().peekable();
        for (var, mut coefficient) in old {
            while let Some((before, value)) = right.next_if(|(other, _)| *other < var) {
                self.parts.push((*before, signed(value)));
            }
            if let Some((_, value)) = right.next_if(|(other, _)| *other == var) {
                if negate {
                    coefficient -= value;
                } else {
                    coefficient += value;
                }
            }
            if !coefficient.is_zero() {
                self.parts.push((var, coefficient));
            }
        }
        self.parts
            .extend(right.map(|(var, value)| (*var, signed(value))));
    }
}

impl From<Var> for Term {
    fn from(var: Var) -> Self {
        Self {
            constant: Rational::ZERO,
            parts: vec![(var, Rational::ONE)],
        }
    }
}

impl From<Rational> for Term {
    fn from(constant: Rational) -> Self {
        Self {
            constant,
            parts: Vec::new(),
        }
    }
}

macro_rules! from_values {
    ($($source:ty)*) => {$(
        impl From<$source> for Term {
            fn from(value: $source) -> Self {
                Self::from(Rational::from(value))
            }
        }
    )*};
}
from_values!(i32 i64 u32 usize &Rational);

impl From<&Term> for Term {
    fn from(term: &Term) -> Self {
        term.clone()
    }
}

impl From<&Var> for Term {
    fn from(var: &Var) -> Self {
        Self::from(*var)
    }
}

impl Neg for Term {
    type Output = Term;
    fn neg(mut self) -> Term {
        self.scale(&Rational::MINUS_ONE);
        self
    }
}

impl<T: Into<Term>> AddAssign<T> for Term {
    fn add_assign(&mut self, other: T) {
        self.merge(&other.into(), false);
    }
}

impl<T: Into<Term>> SubAssign<T> for Term {
    fn sub_assign(&mut self, other: T) {
        self.merge(&other.into(), true);
    }
}

impl<T: Into<Term>> Add<T> for Term {
    type Output = Term;
    fn add(mut self, other: T) -> Term {
        self += other;
        self
    }
}

impl<T: Into<Term>> Sub<T> for Term {
    type Output = Term;
    fn sub(mut self, other: T) -> Term {
        self -= other;
        self
    }
}

impl<T: Into<Rational>> Mul<T> for Term {
    type Output = Term;
    fn mul(mut self, factor: T) -> Term {
        self.scale(&factor.into());
        self
    }
}

/// Panics on division by 0, like fractions do.
impl<T: Into<Rational>> Div<T> for Term {
    type Output = Term;
    fn div(mut self, divisor: T) -> Term {
        self.scale(&divisor.into().recip());
        self
    }
}

/// Operators and comparisons for everything that is easily turned into a term.
macro_rules! forward {
    ($($source:ty)*) => {$(
        impl Neg for $source {
            type Output = Term;
            fn neg(self) -> Term {
                -Term::from(self)
            }
        }
        impl<T: Into<Term>> Add<T> for $source {
            type Output = Term;
            fn add(self, other: T) -> Term {
                Term::from(self) + other
            }
        }
        impl<T: Into<Term>> Sub<T> for $source {
            type Output = Term;
            fn sub(self, other: T) -> Term {
                Term::from(self) - other
            }
        }
        impl<T: Into<Rational>> Mul<T> for $source {
            type Output = Term;
            fn mul(self, factor: T) -> Term {
                Term::from(self) * factor
            }
        }
        impl<T: Into<Rational>> Div<T> for $source {
            type Output = Term;
            fn div(self, divisor: T) -> Term {
                Term::from(self) / divisor
            }
        }
    )*};
}
forward!(Var & Term);

/// Numbers on the left: `100 - x`.
macro_rules! forward_numbers {
    ($($number:ty, $source:ty;)*) => {$(
        impl Add<$source> for $number {
            type Output = Term;
            fn add(self, other: $source) -> Term {
                Term::from(self) + other
            }
        }
        impl Sub<$source> for $number {
            type Output = Term;
            fn sub(self, other: $source) -> Term {
                Term::from(self) - other
            }
        }
        impl Mul<$source> for $number {
            type Output = Term;
            fn mul(self, other: $source) -> Term {
                Term::from(other) * self
            }
        }
    )*};
}
forward_numbers!(i32, Var; i32, Term; i32, &Term; i64, Var; i64, Term; i64, &Term;);

impl<T: Into<Term>> Sum<T> for Term {
    fn sum<I: Iterator<Item = T>>(terms: I) -> Term {
        let mut constant = Rational::ZERO;
        let mut parts = Vec::new();
        for term in terms {
            let term = term.into();
            constant += &term.constant;
            parts.extend(term.parts);
        }
        Term::from_parts(parts, constant)
    }
}

macro_rules! comparisons {
    ($($source:ty)*) => {$(
        impl $source {
            /// `self <= other`
            pub fn le(&self, other: impl Into<Term>) -> Formula {
                Formula::linear(Term::from(self) - other, Relation::Le)
            }
            /// `self < other`
            pub fn lt(&self, other: impl Into<Term>) -> Formula {
                Formula::linear(Term::from(self) - other, Relation::Lt)
            }
            /// `self >= other`
            pub fn ge(&self, other: impl Into<Term>) -> Formula {
                Formula::linear(other.into() - self, Relation::Le)
            }
            /// `self > other`
            pub fn gt(&self, other: impl Into<Term>) -> Formula {
                Formula::linear(other.into() - self, Relation::Lt)
            }
            /// `self == other`, as a formula
            pub fn eq(&self, other: impl Into<Term>) -> Formula {
                Formula::linear(Term::from(self) - other, Relation::Eq)
            }
            /// `self != other`
            pub fn ne(&self, other: impl Into<Term>) -> Formula {
                !self.eq(other)
            }
        }
    )*};
}
comparisons!(Var Term);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    fn x(i: u32) -> Var {
        Var(i)
    }

    #[test]
    fn collects_like_terms() {
        let term = x(1) * 2 + x(0) - x(1) + 5 - x(2) * 0;
        assert_eq!(term.parts(), [(x(0), Rational::ONE), (x(1), Rational::ONE)]);
        assert_eq!(term.constant(), &Rational::from(5));
        assert_eq!((x(3) - x(3)).as_constant(), Some(&Rational::ZERO));
        assert_eq!(x(0) * 3 / 6, x(0) / 2);
        assert_eq!(7 - x(0), -x(0) + 7);
        assert_eq!(2 * (1 + x(0)), x(0) * 2 + 2);
    }

    #[test]
    fn adding_piecewise_equals_adding_at_once() {
        let mut random = Random::new(7);
        for _ in 0..2_000 {
            let pieces: Vec<(Var, Rational)> = (0..random.below(9))
                .map(|_| {
                    (
                        x(random.below(5) as u32),
                        Rational::from(random.between(-2, 2)),
                    )
                })
                .collect();
            let mut by_steps = Term::zero();
            for (i, (var, factor)) in pieces.iter().enumerate() {
                if i % 2 == 0 {
                    by_steps += *var * factor;
                } else {
                    by_steps -= *var * -factor;
                }
            }
            assert_eq!(by_steps, Term::from_parts(pieces.clone(), Rational::ZERO));
            assert_eq!(
                by_steps,
                pieces.iter().map(|(var, factor)| *var * factor).sum()
            );
            assert!(
                by_steps
                    .parts()
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0)
            );
        }
    }
}
