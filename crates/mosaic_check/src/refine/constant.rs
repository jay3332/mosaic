//! Arithmetic on constants while questions are built.

use std::cmp::Ordering;

use super::term::{Arith, Kind};

/// A constant number.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Number {
    /// Of an integer type, a character, or a number of bytes.
    Whole(i128),
    /// Of a `float` or a dimension.
    Float(f64),
}

impl Number {
    /// The order of two constants, `None` if one is NaN.
    pub(super) fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Whole(a), Self::Whole(b)) => Some(a.cmp(b)),
            (Self::Float(a), Self::Float(b)) => a.partial_cmp(b),
            // Whole numbers become floats where they are compared with one, and by a conversion that loses nothing.
            (Self::Whole(a), Self::Float(b)) => (*a as f64).partial_cmp(b),
            (Self::Float(a), Self::Whole(b)) => a.partial_cmp(&(*b as f64)),
        }
    }

    /// As a `float`.
    pub fn to_float(self) -> f64 {
        match self {
            Self::Whole(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    /// Whether `max` prefers `self`: like [`Self::compare`], but NaN is above everything.
    pub(super) fn is_above(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Float(a), other) if a.is_nan() => !matches!(other, Self::Float(b) if b.is_nan()),
            _ => self.compare(other) == Some(Ordering::Greater),
        }
    }
}

/// The result of an operation on constants. `None` if it would stop, or isn't one that has a meaning here.
pub(super) fn fold(op: Arith, a: Number, b: Number, kind: Kind) -> Option<Number> {
    if kind.is_float() {
        let (a, b) = (a.to_float(), b.to_float());
        let value = match op {
            Arith::Add => a + b,
            Arith::Sub => a - b,
            Arith::Mul => a * b,
            Arith::Div => a / b,
            Arith::Rem => a % b,
        };
        return Some(Number::Float(if kind == Kind::Float32 {
            f64::from(value as f32)
        } else {
            value
        }));
    }
    let value = match (a, b) {
        (Number::Whole(a), Number::Whole(b)) => match op {
            Arith::Add => a.checked_add(b),
            Arith::Sub => a.checked_sub(b),
            Arith::Mul => a.checked_mul(b),
            Arith::Div => a.checked_div(b),
            Arith::Rem => a.checked_rem(b),
        }?,
        // A number of bytes and a factor: computed as floats, then rounded with halves away from zero.
        _ => {
            let (a, b) = (a.to_float(), b.to_float());
            let value = match op {
                Arith::Mul => a * b,
                Arith::Div => a / b,
                _ => return None,
            };
            let value = value.round();
            if value.abs() >= 1e19 || value.is_nan() {
                return None;
            }
            value as i128
        }
    };
    kind.contains(value).then_some(Number::Whole(value))
}
