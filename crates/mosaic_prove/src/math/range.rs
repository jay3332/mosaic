//! Limits of numbers.

use mosaic_solver::Rational;

/// The most items of a list, and characters of a string, that comes from outside. A window doesn't show more, and code that adds a few to
/// such a count stays within `int`.
pub const LONGEST_INPUT: i64 = 1 << 24;

/// The least and the greatest value of something; `None` when there is no limit.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Range {
    /// Never below this.
    pub lo: Option<Rational>,
    /// Never above this.
    pub hi: Option<Rational>,
}

impl Range {
    /// Any number.
    pub const ANY: Self = Self { lo: None, hi: None };

    /// Limits on both sides.
    pub fn new(lo: impl Into<Rational>, hi: impl Into<Rational>) -> Self {
        Self {
            lo: Some(lo.into()),
            hi: Some(hi.into()),
        }
    }

    /// Only a lower limit.
    pub fn from(lo: impl Into<Rational>) -> Self {
        Self {
            lo: Some(lo.into()),
            hi: None,
        }
    }

    pub(super) fn join(&self, other: &Self) -> Self {
        Self {
            lo: lesser(&self.lo, &other.lo),
            hi: greater(&self.hi, &other.hi),
        }
    }

    pub(super) fn scaled(&self, factor: &Rational) -> Self {
        let scale = |v: &Option<Rational>| v.as_ref().map(|v| v * factor);
        if factor.is_negative() {
            Self {
                lo: scale(&self.hi),
                hi: scale(&self.lo),
            }
        } else {
            Self {
                lo: scale(&self.lo),
                hi: scale(&self.hi),
            }
        }
    }

    /// True when 0 or more.
    pub fn is_never_negative(&self) -> bool {
        self.lo.as_ref().is_some_and(|lo| !lo.is_negative())
    }

    /// True when more than 0.
    pub fn is_positive(&self) -> bool {
        self.lo.as_ref().is_some_and(Rational::is_positive)
    }

    /// True when every value is in `lo..=hi`.
    pub fn is_within(&self, lo: &Rational, hi: &Rational) -> bool {
        self.lo.as_ref().is_some_and(|v| v >= lo) && self.hi.as_ref().is_some_and(|v| v <= hi)
    }
}

/// The lower one of two lower limits, where `None` is below everything.
fn lesser(a: &Option<Rational>, b: &Option<Rational>) -> Option<Rational> {
    Some(a.as_ref()?.min(b.as_ref()?).clone())
}

fn greater(a: &Option<Rational>, b: &Option<Rational>) -> Option<Rational> {
    Some(a.as_ref()?.max(b.as_ref()?).clone())
}
