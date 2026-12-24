//! Numbers with an infinitesimal part, which turn strict inequalities into plain ones.

use std::cmp::Ordering;

use crate::rational::Rational;

/// `real + tiny * δ`, where δ is positive but smaller than every positive fraction. `x < 3` is `x <= 3 - δ`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Delta {
    pub(crate) real: Rational,
    pub(crate) tiny: Rational,
}

impl Delta {
    pub(crate) fn real(real: Rational) -> Self {
        Self {
            real,
            tiny: Rational::ZERO,
        }
    }

    pub(crate) fn just_below(real: Rational) -> Self {
        Self {
            real,
            tiny: Rational::MINUS_ONE,
        }
    }

    pub(crate) fn just_above(real: Rational) -> Self {
        Self {
            real,
            tiny: Rational::ONE,
        }
    }

    #[inline]
    pub(crate) fn is_integer(&self) -> bool {
        self.tiny.is_zero() && self.real.is_integer()
    }

    /// The largest integer that isn't above this.
    pub(crate) fn floor(&self) -> Rational {
        if self.tiny.is_negative() && self.real.is_integer() {
            &self.real - Rational::ONE
        } else {
            self.real.floor()
        }
    }

    #[inline]
    pub(crate) fn sub(&self, other: &Self) -> Self {
        Self {
            real: &self.real - &other.real,
            tiny: &self.tiny - &other.tiny,
        }
    }

    pub(crate) fn div(&self, by: &Rational) -> Self {
        Self {
            real: &self.real / by,
            tiny: if self.tiny.is_zero() {
                Rational::ZERO
            } else {
                &self.tiny / by
            },
        }
    }

    pub(crate) fn negated(&self) -> Self {
        Self {
            real: -&self.real,
            tiny: -&self.tiny,
        }
    }

    /// `self += factor * other`
    #[inline]
    pub(crate) fn add_product(&mut self, factor: &Rational, other: &Self) {
        self.real.add_product(factor, &other.real);
        if !other.tiny.is_zero() {
            self.tiny.add_product(factor, &other.tiny);
        }
    }

    /// See [`Rational::extra_work`].
    #[inline]
    pub(crate) fn extra_work(&self) -> u64 {
        self.real.extra_work() + self.tiny.extra_work()
    }

    /// The value once δ has been given a size.
    pub(crate) fn with_size(&self, delta: &Rational) -> Rational {
        if self.tiny.is_zero() {
            self.real.clone()
        } else {
            &self.real + &self.tiny * delta
        }
    }
}

impl Ord for Delta {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.real
            .cmp(&other.real)
            .then_with(|| self.tiny.cmp(&other.tiny))
    }
}

impl PartialOrd for Delta {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
