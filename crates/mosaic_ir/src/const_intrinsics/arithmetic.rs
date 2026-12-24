//! Operators on numbers.

use std::cmp::Ordering;

use crate::{BinaryOp, IntTy};

/// Why arithmetic stops the program.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Stop {
    /// The result doesn't fit the type.
    Overflow,
    /// An integer was divided by zero.
    DivisionByZero,
    /// A shift by a negative amount, or by at least the number of bits.
    ShiftAmount,
}

impl Stop {
    /// For people.
    pub const fn message(self) -> &'static str {
        match self {
            Self::Overflow => "the result is too large for its type",
            Self::DivisionByZero => "division by zero",
            Self::ShiftAmount => "shift by a negative amount or by more bits than there are",
        }
    }
}

fn fits(ty: IntTy, value: i128) -> Result<i128, Stop> {
    let (least, greatest) = ty.range();
    if (least..=greatest).contains(&value) {
        Ok(value)
    } else {
        Err(Stop::Overflow)
    }
}

/// `a op b` for the operators that give an integer. Values are those of `ty`; the right side of a shift is an `int`.
///
/// Division truncates toward zero and the remainder has the sign of `a`, so the least value `% -1` is 0 while the least value `/ -1`
/// stops. `<<` drops the bits shifted out; `>>` keeps the sign of signed types.
///
/// # Panics
///
/// Panics when `op` is a comparison; see [`int_compare`].
pub fn int_op(op: BinaryOp, ty: IntTy, a: i128, b: i128) -> Result<i128, Stop> {
    match op {
        BinaryOp::Add => fits(ty, a + b),
        BinaryOp::Sub => fits(ty, a - b),
        // Two `uint64` can have a product that doesn't even fit an `i128`.
        BinaryOp::Mul => fits(ty, a.checked_mul(b).ok_or(Stop::Overflow)?),
        BinaryOp::Div if b == 0 => Err(Stop::DivisionByZero),
        BinaryOp::Div => fits(ty, a / b),
        BinaryOp::Rem if b == 0 => Err(Stop::DivisionByZero),
        BinaryOp::Rem => Ok(a % b),
        BinaryOp::BitAnd => Ok(a & b),
        BinaryOp::BitOr => Ok(a | b),
        BinaryOp::BitXor => Ok(a ^ b),
        BinaryOp::Shl | BinaryOp::Shr if b < 0 || b >= i128::from(ty.bits()) => {
            Err(Stop::ShiftAmount)
        }
        BinaryOp::Shl => Ok(wrap(ty, a << b)),
        BinaryOp::Shr => Ok(a >> b),
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            panic!("{op:?} gives a bool")
        }
    }
}

/// Keeps the low bits of `value` that fit `ty`.
pub const fn wrap(ty: IntTy, value: i128) -> i128 {
    let unused = 128 - ty.bits();
    if ty.signed() {
        value << unused >> unused
    } else {
        ((value as u128) << unused >> unused) as i128
    }
}

/// `-a`. Stops for the least value of signed types, and for everything but 0 of unsigned ones.
pub fn int_negate(ty: IntTy, a: i128) -> Result<i128, Stop> {
    fits(ty, -a)
}

/// `!a`: every bit flipped.
pub const fn int_not(ty: IntTy, a: i128) -> i128 {
    wrap(ty, !a)
}

/// Whether `op` holds for two values whose order is `order`, or `None` when they aren't ordered (one is NaN).
///
/// # Panics
///
/// Panics when `op` isn't a comparison.
pub fn int_compare(op: BinaryOp, order: Option<Ordering>) -> bool {
    match op {
        BinaryOp::Eq => order == Some(Ordering::Equal),
        BinaryOp::Ne => order != Some(Ordering::Equal),
        BinaryOp::Lt => order == Some(Ordering::Less),
        BinaryOp::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        BinaryOp::Gt => order == Some(Ordering::Greater),
        BinaryOp::Ge => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
        _ => panic!("{op:?} doesn't compare"),
    }
}

/// `a op b` on `float`, also used for dimensions stored as `f64`. Follows IEEE 754; `%` is C's `fmod`: exact, with the sign of
/// `a`. For `float32`, round the result to `f32`: that gives the same as computing in `f32`, because `f64` has more than twice the
/// digits.
///
/// # Panics
///
/// Panics when `op` isn't arithmetic.
pub fn float_op(op: BinaryOp, a: f64, b: f64) -> f64 {
    match op {
        BinaryOp::Add => a + b,
        BinaryOp::Sub => a - b,
        BinaryOp::Mul => a * b,
        BinaryOp::Div => a / b,
        BinaryOp::Rem => a % b,
        _ => panic!("{op:?} isn't float arithmetic"),
    }
}

/// `a op b` on `ByteSize`, for `+ - %`. The same as on `int64`.
pub fn bytes_op(op: BinaryOp, a: i128, b: i128) -> Result<i128, Stop> {
    int_op(op, IntTy::I64, a, b)
}

/// `ByteSize * float` or `ByteSize / float`: the count is converted to `float`, and the result rounded to the nearest whole byte,
/// halves away from zero. Stops when that doesn't fit, or isn't a number.
///
/// # Panics
///
/// Panics when `op` is neither `Mul` nor `Div`.
pub fn bytes_scale(op: BinaryOp, a: i128, b: f64) -> Result<i128, Stop> {
    let result = match op {
        BinaryOp::Mul => a as f64 * b,
        BinaryOp::Div => a as f64 / b,
        _ => panic!("{op:?} doesn't scale"),
    }
    .round();
    // 2^63 itself is a float but not an int64.
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&result) {
        Ok(result as i128)
    } else {
        Err(Stop::Overflow)
    }
}

/// `ByteSize / ByteSize`: both converted to `float`, then divided.
pub fn bytes_ratio(a: i128, b: i128) -> f64 {
    a as f64 / b as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_against_native_arithmetic() {
        // Every pair of 8-bit values, against Rust's checked operators.
        for a in i8::MIN..=i8::MAX {
            for b in i8::MIN..=i8::MAX {
                let (x, y) = (i128::from(a), i128::from(b));
                let same = |op, native: Option<i8>| {
                    assert_eq!(
                        int_op(op, IntTy::I8, x, y).ok(),
                        native.map(i128::from),
                        "{a} {op:?} {b}"
                    );
                };
                same(BinaryOp::Add, a.checked_add(b));
                same(BinaryOp::Sub, a.checked_sub(b));
                same(BinaryOp::Mul, a.checked_mul(b));
                same(BinaryOp::Div, a.checked_div(b));
                same(BinaryOp::Rem, (b != 0).then(|| a.wrapping_rem(b)));
                same(BinaryOp::BitXor, Some(a ^ b));
                let amount = u32::try_from(b).ok();
                same(BinaryOp::Shl, amount.and_then(|n| a.checked_shl(n)));
                same(BinaryOp::Shr, amount.and_then(|n| a.checked_shr(n)));
                let (a, b) = (a as u8, b as u8);
                let (x, y) = (i128::from(a), i128::from(b));
                assert_eq!(
                    int_op(BinaryOp::Sub, IntTy::U8, x, y).ok(),
                    a.checked_sub(b).map(i128::from)
                );
                assert_eq!(
                    int_op(BinaryOp::Shl, IntTy::U8, x, y).ok(),
                    a.checked_shl(b.into()).map(i128::from)
                );
            }
            assert_eq!(
                int_negate(IntTy::I8, a.into()).ok(),
                a.checked_neg().map(i128::from)
            );
            assert_eq!(int_not(IntTy::I8, a.into()), i128::from(!a));
            assert_eq!(
                int_not(IntTy::U8, i128::from(a as u8)),
                i128::from(!(a as u8))
            );
        }
        let least = i128::from(i64::MIN);
        assert_eq!(
            int_op(BinaryOp::Mul, IntTy::I64, least, least),
            Err(Stop::Overflow)
        );
        assert_eq!(int_op(BinaryOp::Rem, IntTy::I64, least, -1), Ok(0));
        let greatest = i128::from(u64::MAX);
        assert_eq!(
            int_op(BinaryOp::Mul, IntTy::U64, greatest, greatest),
            Err(Stop::Overflow)
        );
    }

    #[test]
    fn bytes() {
        assert_eq!(bytes_scale(BinaryOp::Mul, 5, 0.5), Ok(3));
        assert_eq!(bytes_scale(BinaryOp::Mul, -5, 0.5), Ok(-3));
        assert_eq!(bytes_scale(BinaryOp::Div, 5, 0.0), Err(Stop::Overflow));
        assert_eq!(
            bytes_scale(BinaryOp::Mul, 0, f64::INFINITY),
            Err(Stop::Overflow)
        );
        assert_eq!(
            bytes_scale(BinaryOp::Mul, i64::MAX.into(), 1.0),
            Err(Stop::Overflow)
        );
        assert_eq!(
            bytes_scale(BinaryOp::Mul, i64::MIN.into(), 1.0),
            Ok(i64::MIN.into())
        );
    }

    #[test]
    fn float32_through_float() {
        let values = [
            0.1f32,
            3.7,
            -1e-38,
            1.5e38,
            7.0,
            f32::MIN_POSITIVE,
            1.000_000_1,
        ];
        for a in values {
            for b in values {
                let op = |op| float_op(op, a.into(), b.into()) as f32;
                assert_eq!(op(BinaryOp::Add), a + b);
                assert_eq!(op(BinaryOp::Mul), a * b);
                assert_eq!(op(BinaryOp::Div), a / b);
                assert_eq!(op(BinaryOp::Rem), a % b);
            }
        }
    }
}
