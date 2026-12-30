//! Exact fractions.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZero;
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

use crate::bigint::BigInt;

/// An exact fraction in lowest terms.
///
/// Sixteen bytes while numerator and denominator fit 64 bits. Anything larger moves to the heap, so arithmetic
/// never overflows and never rounds.
#[derive(Clone, PartialEq, Eq)]
pub struct Rational(Repr);

/// A value that fits `Small` is never `Big`, which makes equality and hashing structural.
#[derive(Clone, PartialEq, Eq)]
enum Repr {
    /// Numerator and positive denominator.
    Small(i64, NonZero<i64>),
    Big(Box<Fraction>),
}

#[derive(Clone, PartialEq, Eq)]
struct Fraction {
    num: BigInt,
    den: BigInt,
}

use Repr::{Big, Small};

const UNIT: NonZero<i64> = NonZero::new(1).unwrap();

pub(crate) fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    if a == 0 || b == 0 {
        return a | b;
    }
    let shift = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    loop {
        b >>= b.trailing_zeros();
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        b -= a;
        if b == 0 {
            return a << shift;
        }
    }
}

/// The float that is nearest to a fraction with a positive denominator.
fn nearest(num: &BigInt, den: &BigInt) -> f64 {
    if num.is_zero() {
        return 0.0;
    }
    // Makes the quotient 63 or 64 bits long.
    let shift = 63 + den.bits() as i64 - num.bits() as i64;
    let by = shift.unsigned_abs() as usize;
    let (quotient, rest) = match shift >= 0 {
        true => num.abs().shifted_left(by).div_floor(den),
        false => num.abs().div_floor(&den.shifted_left(by)),
    };
    let quotient = quotient.low_u64();
    // What the last bit of the float is worth, as a power of two. The smallest floats have fewer bits.
    let last = (i64::from(quotient.ilog2()) - 52 - shift).max(-1074);
    let dropped = last + shift;
    let size = if last > 971 {
        f64::INFINITY
    } else if dropped > 64 {
        0.0
    } else {
        let quotient = u128::from(quotient);
        let half = 1_u128 << (dropped - 1);
        let (whole, left) = (quotient >> dropped, quotient & (2 * half - 1));
        let is_up = left > half || left == half && (!rest.is_zero() || whole % 2 == 1);
        // `powi` goes over the inverse, which is too large for the smallest.
        let unit = match last {
            -1022.. => f64::from_bits(((last + 1023) as u64) << 52),
            _ => f64::from_bits(1 << (last + 1074)),
        };
        (whole + u128::from(is_up)) as f64 * unit
    };
    if num.is_negative() { -size } else { size }
}

/// From a fraction already in lowest terms with a positive denominator.
#[inline]
fn from_reduced(num: i128, den: i128) -> Rational {
    debug_assert!(den > 0);
    if let (Ok(num), Ok(den)) = (i64::try_from(num), i64::try_from(den))
        && let Some(den) = NonZero::new(den)
    {
        return Rational(Small(num, den));
    }
    Rational(Big(Box::new(Fraction {
        num: BigInt::from(num),
        den: BigInt::from(den),
    })))
}

impl Fraction {
    /// Lowest terms, and back to `Small` when it fits. The denominator must be positive.
    fn normalized(self) -> Rational {
        let gcd = self.num.gcd(&self.den);
        let (num, den) = if gcd.is_one() {
            (self.num, self.den)
        } else {
            (self.num.div_floor(&gcd).0, self.den.div_floor(&gcd).0)
        };
        Self { num, den }.into_rational()
    }

    /// Must be in lowest terms. Becomes `Small` when it fits.
    fn into_rational(self) -> Rational {
        if let (Some(num), Some(den)) =
            (self.num.to_i64(), self.den.to_i64().and_then(NonZero::new))
        {
            return Rational(Small(num, den));
        }
        Rational(Big(Box::new(self)))
    }
}

impl Rational {
    /// 0
    pub const ZERO: Self = Self(Small(0, UNIT));
    /// 1
    pub const ONE: Self = Self(Small(1, UNIT));
    /// -1
    pub const MINUS_ONE: Self = Self(Small(-1, UNIT));

    /// `num / den`. Panics if `den` is 0.
    pub fn new(num: i64, den: i64) -> Self {
        assert!(den != 0, "a fraction can't have the denominator 0");
        let gcd = i128::from(gcd_u64(num.unsigned_abs(), den.unsigned_abs()));
        let sign = if den < 0 { -1 } else { 1 };
        from_reduced(sign * i128::from(num) / gcd, sign * i128::from(den) / gcd)
    }

    /// Exactly the value of a finite float.
    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        let bits = value.to_bits();
        let exponent = (bits >> 52 & 0x7ff) as i32;
        let fraction = (bits & ((1 << 52) - 1)) as i128;
        let (mantissa, exponent) = if exponent == 0 {
            (fraction, -1074)
        } else {
            (fraction | 1 << 52, exponent - 1075)
        };
        let num = BigInt::from(if value < 0.0 { -mantissa } else { mantissa });
        let shift = exponent.unsigned_abs() as usize;
        let fraction = if exponent < 0 {
            Fraction {
                num,
                den: BigInt::one().shifted_left(shift),
            }
        } else {
            Fraction {
                num: num.shifted_left(shift),
                den: BigInt::one(),
            }
        };
        Some(fraction.normalized())
    }

    /// The nearest float, and of two the even one, as IEEE 754 rounds. So what is nearer to 2¹⁰²⁴ than to `f64::MAX` gives an infinity.
    pub fn to_f64(&self) -> f64 {
        const EXACT: u64 = 1 << f64::MANTISSA_DIGITS;
        match &self.0 {
            // One division of exact numbers rounds once.
            Small(num, den) if num.unsigned_abs() <= EXACT && den.get() as u64 <= EXACT => {
                *num as f64 / den.get() as f64
            }
            Small(num, den) => nearest(
                &BigInt::from(i128::from(*num)),
                &BigInt::from(i128::from(den.get())),
            ),
            Big(fraction) => nearest(&fraction.num, &fraction.den),
        }
    }

    /// Numerator and denominator when both fit 64 bits.
    pub fn to_parts(&self) -> Option<(i64, i64)> {
        match &self.0 {
            Small(num, den) => Some((*num, den.get())),
            Big(_) => None,
        }
    }

    /// The value if it is an integer of at most 64 bits.
    pub fn to_i64(&self) -> Option<i64> {
        match &self.0 {
            Small(num, UNIT) => Some(*num),
            _ => None,
        }
    }

    /// Whether this is 0.
    #[inline]
    pub fn is_zero(&self) -> bool {
        matches!(self.0, Small(0, _))
    }

    /// Whether this is 1.
    #[inline]
    pub fn is_one(&self) -> bool {
        matches!(self.0, Small(1, UNIT))
    }

    /// Whether this is above 0.
    #[inline]
    pub fn is_positive(&self) -> bool {
        match &self.0 {
            Small(num, _) => *num > 0,
            Big(fraction) => !fraction.num.is_negative(),
        }
    }

    /// Whether this is below 0.
    #[inline]
    pub fn is_negative(&self) -> bool {
        match &self.0 {
            Small(num, _) => *num < 0,
            Big(fraction) => fraction.num.is_negative(),
        }
    }

    /// Whether this is a whole number.
    #[inline]
    pub fn is_integer(&self) -> bool {
        match &self.0 {
            Small(_, den) => *den == UNIT,
            Big(fraction) => fraction.den.is_one(),
        }
    }

    /// The largest integer that isn't above this.
    pub fn floor(&self) -> Self {
        match &self.0 {
            Small(_, UNIT) => self.clone(),
            Small(num, den) => Self(Small(num.div_euclid(den.get()), UNIT)),
            Big(fraction) => Fraction {
                num: fraction.num.div_floor(&fraction.den).0,
                den: BigInt::one(),
            }
            .normalized(),
        }
    }

    /// The smallest integer that isn't below this.
    pub fn ceil(&self) -> Self {
        -(-self).floor()
    }

    /// The distance to 0.
    pub fn abs(&self) -> Self {
        if self.is_negative() {
            -self
        } else {
            self.clone()
        }
    }

    /// `1 / self`. Panics on 0.
    pub fn recip(&self) -> Self {
        match &self.0 {
            Small(num, den) => {
                assert!(*num != 0, "division by 0");
                let sign = i128::from(num.signum());
                from_reduced(sign * i128::from(den.get()), sign * i128::from(*num))
            }
            Big(fraction) => {
                let den = fraction.num.abs();
                let num = if fraction.num.is_negative() {
                    fraction.den.negated()
                } else {
                    fraction.den.clone()
                };
                Fraction { num, den }.normalized()
            }
        }
    }

    /// The largest fraction that both are whole multiples of. Never negative; `gcd(0, x)` is `|x|`.
    pub fn gcd(&self, other: &Self) -> Self {
        if let (Small(a, b), Small(c, d)) = (&self.0, &other.0) {
            let num = gcd_u64(a.unsigned_abs(), c.unsigned_abs());
            if *b == UNIT && *d == UNIT {
                return from_reduced(i128::from(num), 1);
            }
            // Coprime, because each numerator is coprime to its own denominator.
            let shared = gcd_u64(b.get().unsigned_abs(), d.get().unsigned_abs()) as i128;
            let den = i128::from(b.get()) / shared * i128::from(d.get());
            return from_reduced(i128::from(num), if num == 0 { 1 } else { den });
        }
        let (a, b) = (self.to_fraction(), other.to_fraction());
        let shared = a.den.gcd(&b.den);
        Fraction {
            num: a.num.gcd(&b.num),
            den: a.den.div_floor(&shared).0.mul(&b.den),
        }
        .normalized()
    }

    /// `self += a * b`, the inner step of elimination.
    #[inline]
    pub fn add_product(&mut self, a: &Self, b: &Self) {
        if let (Small(s, UNIT), Small(a, UNIT), Small(b, UNIT)) = (&self.0, &a.0, &b.0)
            && let Some(sum) = a.checked_mul(*b).and_then(|product| s.checked_add(product))
        {
            self.0 = Small(sum, UNIT);
            return;
        }
        *self = &*self + &(a * b);
    }

    /// About how many times as long it takes to calculate this as a number that fits 64 bits, minus 1.
    #[inline]
    pub(crate) fn extra_work(&self) -> u64 {
        match &self.0 {
            Small(..) => 0,
            Big(fraction) => 50 + ((fraction.num.bits() + fraction.den.bits()) / 4) as u64,
        }
    }

    fn to_fraction(&self) -> Fraction {
        match &self.0 {
            Small(num, den) => Fraction {
                num: BigInt::from(i128::from(*num)),
                den: BigInt::from(i128::from(den.get())),
            },
            Big(fraction) => (**fraction).clone(),
        }
    }

    #[inline(never)]
    fn sum_slow(&self, other: &Self, negate: bool) -> Self {
        let sign = if negate { -1 } else { 1 };
        if let (Small(a, b), Small(c, d)) = (&self.0, &other.0) {
            // With 64-bit parts, `a * d + c * b` stays below 2^127.
            let (a, c) = (i128::from(*a), sign * i128::from(*c));
            let shared = gcd_u64(b.get().unsigned_abs(), d.get().unsigned_abs());
            let (b, d) = (i128::from(b.get()), i128::from(d.get()));
            if shared == 1 {
                return from_reduced(a * d + c * b, b * d);
            }
            let wide = i128::from(shared);
            let num = a * (d / wide) + c * (b / wide);
            // Any factor the sum still shares with the denominator divides `shared`.
            let rest = i128::from(gcd_u64((num % wide).unsigned_abs() as u64, shared));
            return from_reduced(num / rest, b / wide * (d / rest));
        }
        if other.is_zero() {
            return self.clone();
        }
        if self.is_zero() {
            return if negate { -other } else { other.clone() };
        }
        let (a, b) = (self.to_fraction(), other.to_fraction());
        let add = |a_factor: &BigInt, b_factor: &BigInt| {
            let right = b.num.mul(b_factor);
            a.num
                .mul(a_factor)
                .add(&if negate { right.negated() } else { right })
        };
        let shared = a.den.gcd(&b.den);
        if shared.is_one() {
            return Fraction {
                num: add(&b.den, &a.den),
                den: a.den.mul(&b.den),
            }
            .into_rational();
        }
        let (a_rest, b_rest) = (a.den.divided(&shared), b.den.divided(&shared));
        let num = add(&b_rest, &a_rest);
        // Any factor the sum still shares with the denominator divides `shared`.
        let rest = num.gcd(&shared);
        Fraction {
            num: num.divided(&rest),
            den: a_rest.mul(&b.den.divided(&rest)),
        }
        .into_rational()
    }

    #[inline(never)]
    fn cmp_slow(&self, other: &Self) -> Ordering {
        let sign = |value: &Self| i32::from(value.is_positive()) - i32::from(value.is_negative());
        let order = sign(self).cmp(&sign(other));
        if order.is_ne() || self.is_zero() {
            return order;
        }
        // Most numbers have different sizes.
        let (a, b) = (self.magnitude(), other.magnitude());
        if (a - b).abs() >= 2 {
            return if self.is_negative() {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            };
        }
        let (a, b) = (self.to_fraction(), other.to_fraction());
        a.num.mul(&b.den).cmp(&b.num.mul(&a.den))
    }

    #[inline(never)]
    fn product_slow(&self, other: &Self) -> Self {
        if let (Small(a, b), Small(c, d)) = (&self.0, &other.0) {
            let left = i128::from(gcd_u64(a.unsigned_abs(), d.get().unsigned_abs()));
            let right = i128::from(gcd_u64(c.unsigned_abs(), b.get().unsigned_abs()));
            return from_reduced(
                i128::from(*a) / left * (i128::from(*c) / right),
                i128::from(b.get()) / right * (i128::from(d.get()) / left),
            );
        }
        if self.is_zero() || other.is_zero() {
            return Self::ZERO;
        }
        let (a, b) = (self.to_fraction(), other.to_fraction());
        let (left, right) = (a.num.gcd(&b.den), b.num.gcd(&a.den));
        Fraction {
            num: a.num.divided(&left).mul(&b.num.divided(&right)),
            den: a.den.divided(&right).mul(&b.den.divided(&left)),
        }
        .into_rational()
    }

    /// The magnitude is at least 2 to the power of this minus 1, and less than 2 to the power of this plus 1.
    fn magnitude(&self) -> i64 {
        let small = |value: u64| i64::from(u64::BITS - value.leading_zeros());
        match &self.0 {
            Small(num, den) => small(num.unsigned_abs()) - small(den.get().unsigned_abs()),
            Big(fraction) => fraction.num.bits() as i64 - fraction.den.bits() as i64,
        }
    }
}

impl Default for Rational {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Ord for Rational {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        match (&self.0, &other.0) {
            (Small(a, b), Small(c, d)) if b == d => a.cmp(c),
            (Small(a, b), Small(c, d)) => {
                (i128::from(*a) * i128::from(d.get())).cmp(&(i128::from(*c) * i128::from(b.get())))
            }
            _ => self.cmp_slow(other),
        }
    }
}

impl PartialOrd for Rational {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Hash for Rational {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match &self.0 {
            Small(num, den) => {
                state.write_u64(*num as u64);
                state.write_u64(den.get() as u64);
            }
            Big(fraction) => {
                fraction.num.hash(state);
                fraction.den.hash(state);
            }
        }
    }
}

impl Neg for &Rational {
    type Output = Rational;
    #[inline]
    fn neg(self) -> Rational {
        match &self.0 {
            Small(num, den) => match num.checked_neg() {
                Some(num) => Rational(Small(num, *den)),
                None => from_reduced(-i128::from(*num), i128::from(den.get())),
            },
            // The most negative 64-bit number fits, its opposite doesn't.
            Big(fraction) => Fraction {
                num: fraction.num.negated(),
                den: fraction.den.clone(),
            }
            .normalized(),
        }
    }
}

impl Neg for Rational {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        -&self
    }
}

impl Add for &Rational {
    type Output = Rational;
    #[inline]
    fn add(self, other: Self) -> Rational {
        if let (Small(a, UNIT), Small(b, UNIT)) = (&self.0, &other.0)
            && let Some(sum) = a.checked_add(*b)
        {
            return Rational(Small(sum, UNIT));
        }
        self.sum_slow(other, false)
    }
}

impl Sub for &Rational {
    type Output = Rational;
    #[inline]
    fn sub(self, other: Self) -> Rational {
        if let (Small(a, UNIT), Small(b, UNIT)) = (&self.0, &other.0)
            && let Some(difference) = a.checked_sub(*b)
        {
            return Rational(Small(difference, UNIT));
        }
        self.sum_slow(other, true)
    }
}

impl Mul for &Rational {
    type Output = Rational;
    #[inline]
    fn mul(self, other: Self) -> Rational {
        if let (Small(a, UNIT), Small(b, UNIT)) = (&self.0, &other.0)
            && let Some(product) = a.checked_mul(*b)
        {
            return Rational(Small(product, UNIT));
        }
        self.product_slow(other)
    }
}

impl Div for &Rational {
    type Output = Rational;
    #[inline]
    // Dividing is multiplying with the reciprocal.
    #[allow(clippy::suspicious_arithmetic_impl)]
    fn div(self, other: Self) -> Rational {
        if other.is_one() {
            return self.clone();
        }
        self * &other.recip()
    }
}

/// The same operators for every mix of owned and borrowed numbers.
macro_rules! forward {
    ($($trait:ident $method:ident)*) => {$(
        impl $trait for Rational {
            type Output = Rational;
            #[inline]
            fn $method(self, other: Rational) -> Rational {
                $trait::$method(&self, &other)
            }
        }
        impl $trait<&Rational> for Rational {
            type Output = Rational;
            #[inline]
            fn $method(self, other: &Rational) -> Rational {
                $trait::$method(&self, other)
            }
        }
        impl $trait<Rational> for &Rational {
            type Output = Rational;
            #[inline]
            fn $method(self, other: Rational) -> Rational {
                $trait::$method(self, &other)
            }
        }
    )*};
}
forward!(Add add Sub sub Mul mul Div div);

impl AddAssign<&Rational> for Rational {
    #[inline]
    fn add_assign(&mut self, other: &Rational) {
        *self = &*self + other;
    }
}

impl SubAssign<&Rational> for Rational {
    #[inline]
    fn sub_assign(&mut self, other: &Rational) {
        *self = &*self - other;
    }
}

impl MulAssign<&Rational> for Rational {
    #[inline]
    fn mul_assign(&mut self, other: &Rational) {
        *self = &*self * other;
    }
}

macro_rules! from_integers {
    ($($int:ty)*) => {$(
        impl From<$int> for Rational {
            #[inline]
            fn from(value: $int) -> Self {
                from_reduced(value as i128, 1)
            }
        }
    )*};
}
from_integers!(i8 i16 i32 i64 u8 u16 u32 u64 usize isize);

impl From<&Rational> for Rational {
    fn from(value: &Rational) -> Self {
        value.clone()
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Small(num, UNIT) => write!(f, "{num}"),
            Small(num, den) => write!(f, "{num}/{den}"),
            Big(fraction) if fraction.den.is_one() => write!(f, "{}", fraction.num),
            Big(fraction) => write!(f, "{}/{}", fraction.num, fraction.den),
        }
    }
}

impl fmt::Debug for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The text isn't a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseRationalError;

impl fmt::Display for ParseRationalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a number such as `12`, `-0.25` or `3/4`")
    }
}

impl std::error::Error for ParseRationalError {}

impl FromStr for Rational {
    type Err = ParseRationalError;

    /// Reads `12`, `-0.25` and `3/4`, exactly.
    fn from_str(text: &str) -> Result<Self, ParseRationalError> {
        if let Some((num, den)) = text.split_once('/') {
            if den.contains('/') {
                return Err(ParseRationalError);
            }
            let (num, den) = (Self::from_str(num)?, Self::from_str(den)?);
            return if den.is_zero() {
                Err(ParseRationalError)
            } else {
                Ok(num / den)
            };
        }
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, decimals) = digits.split_once('.').unwrap_or((digits, "0"));
        if whole.is_empty() || decimals.is_empty() {
            return Err(ParseRationalError);
        }
        let ten = Self::from(10);
        let mut value = Self::ZERO;
        let mut scale = Self::ONE;
        for (part, fractional) in [(whole, false), (decimals, true)] {
            for c in part.chars() {
                let digit = c.to_digit(10).ok_or(ParseRationalError)?;
                value = value * &ten + Self::from(digit);
                if fractional {
                    scale *= &ten;
                }
            }
        }
        let value = value / scale;
        Ok(if negative { -value } else { value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::hash_of;
    use crate::testing::{Paper, Random};

    fn written(value: &Rational) -> (Paper, Paper) {
        let text = value.to_string();
        let (num, den) = text.split_once('/').unwrap_or((&text, "1"));
        (Paper::read(num), Paper::read(den))
    }

    /// Fractions of numbers with about 32, 64, 96 and 128 bits, against digits on paper.
    #[test]
    fn agrees_with_paper() {
        let (zero, one) = (Paper::read("0"), Paper::read("1"));
        let mut random = Random::new(12);
        let mut both = [0; 2];
        for _ in 0..4_000 {
            let mut pick = || {
                let num = Paper::near_a_border(&mut random);
                let den = match random.below(3) {
                    0 => one.clone(),
                    _ => Paper::near_a_border(&mut random),
                };
                let den = if den == zero { one.clone() } else { den };
                let value: Rational = format!("{num}/{den}").parse().unwrap();
                // Of the same value, with a positive denominator.
                if den < zero {
                    (value, num.negated(), den.negated())
                } else {
                    (value, num, den)
                }
            };
            let check = |value: &Rational, num: &Paper, den: &Paper| {
                let (n, d) = written(value);
                assert!(d > zero && n.times(den) == num.times(&d), "{num}/{den}");
                assert!(is_canonical(value), "{value}");
                // However it was calculated, it is the same.
                let same: Rational = value.to_string().parse().unwrap();
                assert!(*value == same && hash_of(value) == hash_of(&same));
            };
            let ((a, p, q), (b, r, s)) = (pick(), pick());
            both[usize::from(a.to_parts().is_some())] += 1;
            check(&a, &p, &q);
            check(&-&a, &p.negated(), &q);
            let den = q.times(&s);
            let (left, right) = (p.times(&s), r.times(&q));
            check(&(&a + &b), &left.plus(&right), &den);
            check(&(&a - &b), &left.plus(&right.negated()), &den);
            let product = p.times(&r);
            check(&(&a * &b), &product, &den);
            let mut sum = a.clone();
            sum.add_product(&a, &b);
            check(&sum, &p.times(&s).plus(&product), &den);
            if r > zero {
                check(&(&a / &b), &left, &right);
            } else if r < zero {
                check(&(&a / &b), &left.negated(), &right.negated());
            }
            assert_eq!(a.cmp(&b), left.cmp(&right), "{a} {b}");
            assert_eq!(a == b, left == right);
            assert_eq!(a.is_positive(), p > zero);
            assert_eq!(a.is_negative(), p < zero);
            assert_eq!(a.is_zero(), p == zero);
            let (floor, floor_den) = written(&a.floor());
            let (ceil, ceil_den) = written(&a.ceil());
            assert!(floor_den == one && ceil_den == one);
            assert!(floor.times(&q) <= p && p < floor.plus(&one).times(&q));
            assert!(ceil.times(&q) >= p && p > ceil.plus(&Paper::read("-1")).times(&q));
            if a.is_integer() {
                let exact: f64 = a.to_string().parse().unwrap();
                assert_eq!(a.to_f64(), exact);
            }
        }
        assert!(both[0] > 500 && both[1] > 500, "{both:?}");
    }

    #[test]
    fn every_float_comes_back() {
        let mut random = Random::new(13);
        for _ in 0..20_000 {
            let value = f64::from_bits(random.next());
            if let Some(exact) = Rational::from_f64(value) {
                assert_eq!(exact.to_f64(), value);
            }
        }
    }

    fn extreme(random: &mut Random) -> Rational {
        let mut pick = || match random.below(8) {
            0 => i64::MIN,
            1 => i64::MAX,
            2 => 0,
            3 => random.next() as i64,
            4 => 1 << random.below(63),
            _ => random.between(-12, 12),
        };
        let (num, den) = (pick(), pick());
        Rational::new(num, if den == 0 { 1 } else { den })
    }

    fn is_canonical(value: &Rational) -> bool {
        match &value.0 {
            Small(num, den) => den.get() > 0 && gcd_u64(num.unsigned_abs(), den.get() as u64) == 1,
            Big(fraction) => {
                fraction.num.gcd(&fraction.den).is_one()
                    && !fraction.den.is_negative()
                    && !fraction.den.is_zero()
                    && (fraction.num.to_i64().is_none() || fraction.den.to_i64().is_none())
            }
        }
    }

    #[test]
    fn stays_small() {
        assert_eq!(size_of::<Rational>(), 16);
    }

    #[test]
    fn field_laws_hold_at_the_edges() {
        let mut random = Random::new(4);
        for _ in 0..50_000 {
            let (a, b, c) = (
                extreme(&mut random),
                extreme(&mut random),
                extreme(&mut random),
            );
            assert_eq!(&a + &b, &b + &a);
            assert_eq!((&a + &b) + &c, &a + (&b + &c));
            assert_eq!((&a * &b) * &c, &a * (&b * &c));
            assert_eq!(&a * (&b + &c), &a * &b + &a * &c);
            assert_eq!((&a - &b) + &b, a);
            assert_eq!(-(-&a), a);
            if !b.is_zero() {
                assert_eq!((&a / &b) * &b, a);
            }
            let mut sum = a.clone();
            sum.add_product(&b, &c);
            assert_eq!(sum, &a + &b * &c);
            for value in [&a + &b, &a * &b, &a - &b, -&a, sum] {
                assert!(is_canonical(&value), "{value}");
            }
            assert_eq!(a.cmp(&b), (&a - &b).cmp(&Rational::ZERO));
            assert_eq!(a < b, (&a - &b).is_negative());
        }
    }

    #[test]
    fn rounds_toward_the_right_side() {
        let mut random = Random::new(5);
        for _ in 0..20_000 {
            let value = extreme(&mut random) * extreme(&mut random);
            let (floor, ceil) = (value.floor(), value.ceil());
            assert!(floor.is_integer() && ceil.is_integer());
            assert!(floor <= value && &value - &floor < Rational::ONE);
            assert!(ceil >= value && &ceil - &value < Rational::ONE);
        }
    }

    #[test]
    fn gcd_makes_coefficients_coprime_integers() {
        let mut random = Random::new(6);
        for _ in 0..20_000 {
            let (a, b) = (extreme(&mut random), extreme(&mut random));
            let gcd = a.gcd(&b);
            assert!(is_canonical(&gcd));
            if gcd.is_zero() {
                assert!(a.is_zero() && b.is_zero());
                continue;
            }
            let (x, y) = (&a / &gcd, &b / &gcd);
            assert!(x.is_integer() && y.is_integer());
            assert!(x.gcd(&y).is_one());
        }
    }

    #[test]
    fn floats_convert_exactly() {
        assert_eq!(Rational::from_f64(0.75), Some(Rational::new(3, 4)));
        assert_eq!(Rational::from_f64(-1e3), Some(Rational::from(-1000)));
        assert_eq!(Rational::from_f64(f64::NAN), None);
        assert_ne!(Rational::from_f64(0.1), Some(Rational::new(1, 10)));
        for value in [
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
            1.0 / 3.0,
            -123456.789e100,
        ] {
            let exact = Rational::from_f64(value).unwrap();
            assert_eq!(exact.to_f64(), value);
            assert_eq!(exact.is_negative(), value < 0.0);
        }
    }

    #[test]
    fn the_nearest_float_is_the_right_one() {
        let two = |n: i32| {
            let power = Fraction {
                num: BigInt::one().shifted_left(n.unsigned_abs() as usize),
                den: BigInt::one(),
            };
            let power = power.normalized();
            if n < 0 {
                &Rational::ONE / &power
            } else {
                power
            }
        };
        let max = Rational::from_f64(f64::MAX).unwrap();
        // Half of the distance to 2¹⁰²⁴, where an even float would come next.
        let half = two(970);
        let tiny = Rational::new(1, 3);
        for (value, expected) in [
            (max.clone(), f64::MAX),
            (&max + &tiny, f64::MAX),
            (&(&max + &half) - &tiny, f64::MAX),
            (&max + &half, f64::INFINITY),
            (&(&max + &half) + &tiny, f64::INFINITY),
            (two(1024), f64::INFINITY),
            (two(3000), f64::INFINITY),
            (two(1023), 2f64.powi(1023)),
            (&two(1023) + &tiny, 2f64.powi(1023)),
            (two(-1022), f64::MIN_POSITIVE),
            (two(-1074), f64::from_bits(1)),
            // Between two floats, the even one, and otherwise the nearer one.
            (two(-1075), 0.0),
            (&two(-1075) * &Rational::new(1001, 1000), f64::from_bits(1)),
            (&two(-1075) * &Rational::from(3), f64::from_bits(2)),
            (two(-1076), 0.0),
            (two(-3000), 0.0),
            (Rational::from((1_i64 << 53) + 1), 2f64.powi(53)),
            (
                &Rational::from((1_i64 << 53) + 1) + &two(-200),
                2f64.powi(53) + 2.0,
            ),
            (Rational::from((1_i64 << 53) + 3), 2f64.powi(53) + 4.0),
        ] {
            assert_eq!(value.to_f64(), expected, "{value}");
            assert_eq!((-&value).to_f64(), -expected, "-{value}");
        }
        // It gave an infinity before.
        let large: Rational = format!("17{}", "0".repeat(307)).parse().unwrap();
        let den = (0..50).fold(Rational::ONE, |power, _| &power * &Rational::from(3));
        let fraction = &(&(&large * &den) + &Rational::ONE) / &den;
        assert_eq!(fraction.to_f64(), 1.7e308);
    }

    /// Sums of random fractions, compared with the nearest float that two comparisons find.
    #[test]
    fn no_float_is_nearer() {
        let mut random = Random::new(21);
        for _ in 0..10_000 {
            let value = extreme(&mut random) * extreme(&mut random) + extreme(&mut random);
            let found = value.to_f64();
            let exact = Rational::from_f64(found).unwrap();
            let distance = |other: &Rational| match &value - other {
                far if far.is_negative() => -&far,
                far => far,
            };
            for next in [found.next_up(), found.next_down()] {
                let next = Rational::from_f64(next).unwrap();
                assert!(distance(&exact) <= distance(&next), "{value}: {found}");
            }
        }
    }

    #[test]
    fn reads_and_prints() {
        for (text, expected) in [
            ("12", "12"),
            ("-0.25", "-1/4"),
            ("3/4", "3/4"),
            ("1.50", "3/2"),
            ("-0.5/2", "-1/4"),
        ] {
            assert_eq!(text.parse::<Rational>().unwrap().to_string(), expected);
        }
        for text in ["", "-", "1.", ".5", "1/0", "1e3", "x", "1.-5", "1/2/3"] {
            assert_eq!(text.parse::<Rational>(), Err(ParseRationalError), "{text}");
        }
        let long = "123456789012345678901234567890";
        assert_eq!(long.parse::<Rational>().unwrap().to_string(), long);
    }
}
