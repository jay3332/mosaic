//! Signed integers of any size.
//!
//! Only used once a number no longer fits 64 bits, so this favors being short and obviously right over speed.

use std::cmp::Ordering;
use std::fmt;

use crate::rational::gcd_u64;

/// Sign and magnitude. The magnitude is little-endian without leading zeros; zero is empty and not negative.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct BigInt {
    negative: bool,
    digits: Vec<u32>,
}

impl BigInt {
    fn new(negative: bool, mut digits: Vec<u32>) -> Self {
        trim(&mut digits);
        Self {
            negative: negative && !digits.is_empty(),
            digits,
        }
    }

    pub(crate) fn one() -> Self {
        Self::from(1)
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    pub(crate) fn is_negative(&self) -> bool {
        self.negative
    }

    pub(crate) fn is_one(&self) -> bool {
        !self.negative && self.digits == [1]
    }

    /// The value when it fits.
    pub(crate) fn to_i64(&self) -> Option<i64> {
        if self.digits.len() > 2 {
            return None;
        }
        let magnitude = i128::from(self.low_u64());
        i64::try_from(if self.negative { -magnitude } else { magnitude }).ok()
    }

    fn low_u64(&self) -> u64 {
        let digit = |i: usize| u64::from(self.digits.get(i).copied().unwrap_or(0));
        digit(0) | digit(1) << 32
    }

    /// Bits needed for the magnitude.
    pub(crate) fn bits(&self) -> usize {
        match self.digits.last() {
            Some(top) => self.digits.len() * 32 - top.leading_zeros() as usize,
            None => 0,
        }
    }

    pub(crate) fn negated(&self) -> Self {
        Self::new(!self.negative, self.digits.clone())
    }

    pub(crate) fn abs(&self) -> Self {
        Self::new(false, self.digits.clone())
    }

    pub(crate) fn add(&self, other: &Self) -> Self {
        if self.negative == other.negative {
            return Self::new(self.negative, add_magnitudes(&self.digits, &other.digits));
        }
        match compare_magnitudes(&self.digits, &other.digits) {
            Ordering::Less => Self::new(
                other.negative,
                subtract_magnitudes(&other.digits, &self.digits),
            ),
            _ => Self::new(
                self.negative,
                subtract_magnitudes(&self.digits, &other.digits),
            ),
        }
    }

    pub(crate) fn mul(&self, other: &Self) -> Self {
        let mut out = vec![0u32; self.digits.len() + other.digits.len()];
        for (i, &a) in self.digits.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.digits.iter().enumerate() {
                let sum = u64::from(a) * u64::from(b) + u64::from(out[i + j]) + carry;
                out[i + j] = sum as u32;
                carry = sum >> 32;
            }
            out[i + other.digits.len()] = carry as u32;
        }
        Self::new(self.negative != other.negative, out)
    }

    /// Quotient rounded toward negative infinity, and a remainder with the sign of the (positive) divisor.
    pub(crate) fn div_floor(&self, divisor: &Self) -> (Self, Self) {
        assert!(
            !divisor.is_zero() && !divisor.negative,
            "divisor must be positive"
        );
        let (quotient, remainder) = divide_magnitudes(&self.digits, &divisor.digits);
        let (quotient, remainder) = (
            Self::new(self.negative, quotient),
            Self::new(self.negative, remainder),
        );
        if remainder.negative {
            (quotient.add(&Self::from(-1)), remainder.add(divisor))
        } else {
            (quotient, remainder)
        }
    }

    /// Quotient by a positive divisor, which must leave no remainder.
    pub(crate) fn divided(&self, divisor: &Self) -> Self {
        if divisor.is_one() {
            return self.clone();
        }
        let (quotient, remainder) = self.div_floor(divisor);
        debug_assert!(remainder.is_zero());
        quotient
    }

    /// Greatest common divisor, never negative.
    pub(crate) fn gcd(&self, other: &Self) -> Self {
        let (mut a, mut b) = (self.abs(), other.abs());
        if a < b {
            std::mem::swap(&mut a, &mut b);
        }
        while b.digits.len() > 2 {
            // Several steps of Euclid's algorithm at once, as far as the highest bits determine them: Lehmer's method.
            let shift = a.bits() - LEADING_BITS;
            (a, b) = match combined_steps(a.leading(shift), b.leading(shift)) {
                Some([[aa, ab], [ba, bb]]) => (a.combine(aa, &b, ab), a.combine(ba, &b, bb)),
                None => {
                    let remainder = a.div_floor(&b).1;
                    (b, remainder)
                }
            };
        }
        if b.is_zero() {
            return a;
        }
        let rest = a.div_floor(&b).1;
        Self::from(i128::from(gcd_u64(b.low_u64(), rest.low_u64())))
    }

    /// The bits of the magnitude from position `shift` on, which must be at most 64.
    fn leading(&self, shift: usize) -> i64 {
        let digit = |i: usize| u128::from(self.digits.get(shift / 32 + i).copied().unwrap_or(0));
        let bits = (digit(0) | digit(1) << 32 | digit(2) << 64) >> (shift % 32);
        bits as i64
    }

    /// `x * self + y * other`, for magnitudes and a result that isn't negative.
    fn combine(&self, x: i64, other: &Self, y: i64) -> Self {
        let mut digits = Vec::with_capacity(self.digits.len());
        let mut carry = 0i128;
        for i in 0..self.digits.len().max(other.digits.len()) {
            let digit = |number: &Self| i128::from(number.digits.get(i).copied().unwrap_or(0));
            carry += i128::from(x) * digit(self) + i128::from(y) * digit(other);
            digits.push(carry as u32);
            carry >>= 32;
        }
        debug_assert_eq!(carry, 0);
        Self::new(false, digits)
    }

    pub(crate) fn shifted_left(&self, bits: usize) -> Self {
        let mut digits = vec![0u32; bits / 32];
        digits.extend(shift_left(&self.digits, (bits % 32) as u32));
        Self::new(self.negative, digits)
    }

    /// The 64 highest bits as a float, and the exponent of two to multiply it with.
    pub(crate) fn to_scaled_f64(&self) -> (f64, i32) {
        let excess = self.bits().saturating_sub(64);
        let top = divide_magnitudes(&self.digits, &Self::one().shifted_left(excess).digits);
        let magnitude = Self::new(false, top.0).low_u64() as f64;
        (
            if self.negative { -magnitude } else { magnitude },
            excess as i32,
        )
    }
}

impl From<i128> for BigInt {
    fn from(value: i128) -> Self {
        let mut rest = value.unsigned_abs();
        let mut digits = Vec::with_capacity(4);
        while rest != 0 {
            digits.push(rest as u32);
            rest >>= 32;
        }
        Self::new(value < 0, digits)
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare_magnitudes(&self.digits, &other.digits),
            (true, true) => compare_magnitudes(&other.digits, &self.digits),
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const CHUNK: u32 = 1_000_000_000;
        let mut chunks = Vec::new();
        let mut rest = self.digits.clone();
        while !rest.is_empty() {
            chunks.push(divide_by_digit(&mut rest, CHUNK));
        }
        let mut text = chunks.pop().unwrap_or(0).to_string();
        for chunk in chunks.iter().rev() {
            text.push_str(&format!("{chunk:09}"));
        }
        f.pad_integral(!self.negative, "", &text)
    }
}

impl fmt::Debug for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// How many bits of a number [`combined_steps`] looks at.
const LEADING_BITS: usize = 62;

/// Steps of Euclid's algorithm that are the same for all numbers starting with the bits of `a` and `b`, as the factors
/// by which the numbers are replaced with sums of their multiples. `None` if not even the first step is certain.
fn combined_steps(mut a: i64, mut b: i64) -> Option<[[i64; 2]; 2]> {
    let [[mut aa, mut ab], [mut ba, mut bb]] = [[1i64, 0i64], [0i64, 1i64]];
    // The next quotient is between these two.
    while b + ba != 0 && b + bb != 0 {
        let quotient = (a + aa) / (b + ba);
        if quotient != (a + ab) / (b + bb) {
            break;
        }
        (aa, ba) = (ba, aa - quotient * ba);
        (ab, bb) = (bb, ab - quotient * bb);
        (a, b) = (b, a - quotient * b);
    }
    (ab != 0).then_some([[aa, ab], [ba, bb]])
}

fn trim(digits: &mut Vec<u32>) {
    while digits.last() == Some(&0) {
        digits.pop();
    }
}

fn compare_magnitudes(a: &[u32], b: &[u32]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut out = Vec::with_capacity(long.len() + 1);
    let mut carry = 0u64;
    for (i, &digit) in long.iter().enumerate() {
        let sum = u64::from(digit) + u64::from(short.get(i).copied().unwrap_or(0)) + carry;
        out.push(sum as u32);
        carry = sum >> 32;
    }
    out.push(carry as u32);
    out
}

/// `a - b`, where `a` is at least `b`.
fn subtract_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, &digit) in a.iter().enumerate() {
        let difference = i64::from(digit) - i64::from(b.get(i).copied().unwrap_or(0)) - borrow;
        out.push(difference as u32);
        borrow = i64::from(difference < 0);
    }
    debug_assert_eq!(borrow, 0);
    out
}

fn shift_left(digits: &[u32], bits: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity(digits.len() + 1);
    let mut carry = 0u64;
    for &digit in digits {
        let wide = u64::from(digit) << bits | carry;
        out.push(wide as u32);
        carry = wide >> 32;
    }
    out.push(carry as u32);
    out
}

/// Divides in place and returns the remainder.
fn divide_by_digit(digits: &mut Vec<u32>, divisor: u32) -> u32 {
    let mut remainder = 0u64;
    for digit in digits.iter_mut().rev() {
        let wide = remainder << 32 | u64::from(*digit);
        *digit = (wide / u64::from(divisor)) as u32;
        remainder = wide % u64::from(divisor);
    }
    trim(digits);
    remainder as u32
}

/// Quotient and remainder of magnitudes: Knuth's algorithm D.
fn divide_magnitudes(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if compare_magnitudes(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if let [divisor] = *b {
        let mut quotient = a.to_vec();
        let mut remainder = vec![divide_by_digit(&mut quotient, divisor)];
        trim(&mut remainder);
        return (quotient, remainder);
    }
    // Shift so that the top bit of the divisor is set, which makes each guess at most two too large.
    let shift = b[b.len() - 1].leading_zeros();
    let mut divisor = shift_left(b, shift);
    trim(&mut divisor);
    let mut rest = shift_left(a, shift);
    let n = divisor.len();
    let (high, next) = (u64::from(divisor[n - 1]), u64::from(divisor[n - 2]));
    let mut quotient = vec![0u32; rest.len() - n];
    for j in (0..quotient.len()).rev() {
        let top = u64::from(rest[j + n]) << 32 | u64::from(rest[j + n - 1]);
        let mut guess = top / high;
        let mut left = top % high;
        while guess > u64::from(u32::MAX)
            || guess * next > (left << 32 | u64::from(rest[j + n - 2]))
        {
            guess -= 1;
            left += high;
            if left > u64::from(u32::MAX) {
                break;
            }
        }
        let mut borrow = 0i64;
        let mut carry = 0u64;
        for i in 0..n {
            let product = guess * u64::from(divisor[i]) + carry;
            carry = product >> 32;
            let difference = i64::from(rest[j + i]) - i64::from(product as u32) - borrow;
            rest[j + i] = difference as u32;
            borrow = i64::from(difference < 0);
        }
        let difference = i64::from(rest[j + n]) - carry as i64 - borrow;
        rest[j + n] = difference as u32;
        if difference < 0 {
            guess -= 1;
            let mut carry = 0u64;
            for i in 0..n {
                let sum = u64::from(rest[j + i]) + u64::from(divisor[i]) + carry;
                rest[j + i] = sum as u32;
                carry = sum >> 32;
            }
            rest[j + n] = rest[j + n].wrapping_add(carry as u32);
        }
        quotient[j] = guess as u32;
    }
    rest.truncate(n);
    // Undo the shift.
    let mut carry = 0u32;
    for digit in rest.iter_mut().rev() {
        let wide = u64::from(carry) << 32 | u64::from(*digit);
        *digit = (wide >> shift) as u32;
        carry = (wide & ((1u64 << shift) - 1)) as u32;
    }
    trim(&mut rest);
    trim(&mut quotient);
    (quotient, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Paper, Random};

    /// All of it on numbers with 32, 64, 96 and 128 bits, one more and one less, against digits on paper.
    #[test]
    fn agrees_with_paper() {
        let mut random = Random::new(11);
        let written = |number: &BigInt| Paper::read(&number.to_string());
        for _ in 0..6_000 {
            let [p, q] = [0; 2].map(|_| Paper::near_a_border(&mut random));
            let [a, b] = [&p, &q].map(|number| {
                let digits = number.to_string();
                let size = digits.trim_start_matches('-').bytes();
                let size = size.fold(BigInt::from(0), |value, digit| {
                    let digit = BigInt::from(i128::from(digit - b'0'));
                    value.mul(&BigInt::from(10)).add(&digit)
                });
                if digits.starts_with('-') {
                    size.negated()
                } else {
                    size
                }
            });
            assert_eq!((written(&a), written(&b)), (p.clone(), q.clone()));
            assert_eq!(a.to_i64(), p.to_string().parse().ok());
            if let Ok(value) = p.to_string().parse::<i128>() {
                assert!(BigInt::from(value) == a);
            }
            assert_eq!(written(&a.negated()), p.negated());
            assert_eq!(written(&a.add(&b)), p.plus(&q), "{p} + {q}");
            assert_eq!(written(&a.add(&b.negated())), p.plus(&q.negated()));
            let product = a.mul(&b);
            assert_eq!(written(&product), p.times(&q), "{p} * {q}");
            assert_eq!(a.cmp(&b), p.cmp(&q), "{p} {q}");
            assert_eq!(a == b, p == q);
            let by = b.abs();
            if !by.is_zero() {
                for dividend in [&a, &product, &product.add(&BigInt::from(-1))] {
                    let (quotient, rest) = dividend.div_floor(&by);
                    let (quotient, rest) = (written(&quotient), written(&rest));
                    let by = written(&by);
                    assert!(rest >= Paper::read("0") && rest < by);
                    assert_eq!(quotient.times(&by).plus(&rest), written(dividend));
                }
            }
            let bits = [0, 1, 31, 32, 33, 64][random.below(6) as usize];
            let shifted = (0..bits).fold(p, |value, _| value.plus(&value));
            assert_eq!(written(&a.shifted_left(bits)), shifted);
        }
    }

    fn random_big(random: &mut Random, digits: usize) -> BigInt {
        let digits = (0..digits)
            .map(|_| match random.below(4) {
                0 => 0,
                1 => u32::MAX,
                2 => 1 << 31,
                _ => random.next() as u32,
            })
            .collect();
        BigInt::new(random.below(2) == 0, digits)
    }

    #[test]
    fn agrees_with_i128() {
        let mut random = Random::new(1);
        for _ in 0..20_000 {
            let mut pick = || {
                let bits = random.below(63);
                (random.next() as i64 >> bits) as i128
            };
            let (a, b) = (pick(), pick());
            let (x, y) = (BigInt::from(a), BigInt::from(b));
            assert_eq!(x.add(&y), BigInt::from(a + b));
            assert_eq!(x.mul(&y), BigInt::from(a * b));
            assert_eq!(x.cmp(&y), a.cmp(&b));
            assert_eq!(x.to_string(), a.to_string());
            if b > 0 {
                let (q, r) = x.div_floor(&y);
                assert_eq!(q, BigInt::from(a.div_euclid(b)));
                assert_eq!(r, BigInt::from(a.rem_euclid(b)));
            }
        }
    }

    #[test]
    fn division_reverses_multiplication() {
        let mut random = Random::new(2);
        for _ in 0..20_000 {
            let (n, m) = (random.below(8) as usize, 1 + random.below(5) as usize);
            let a = random_big(&mut random, n);
            let b = random_big(&mut random, m).abs();
            if b.is_zero() {
                continue;
            }
            let (q, r) = a.div_floor(&b);
            assert!(!r.is_negative() && r < b, "{a} / {b} left {r}");
            assert_eq!(q.mul(&b).add(&r), a);
        }
    }

    #[test]
    fn gcd_divides_and_leaves_coprime_parts() {
        let mut random = Random::new(3);
        for _ in 0..2_000 {
            let common = random_big(&mut random, 2).abs();
            let a = random_big(&mut random, 3).mul(&common);
            let b = random_big(&mut random, 2).mul(&common);
            if a.is_zero() || b.is_zero() {
                continue;
            }
            let g = a.gcd(&b);
            let (qa, ra) = a.div_floor(&g);
            let (qb, rb) = b.div_floor(&g);
            assert!(ra.is_zero() && rb.is_zero());
            assert!(qa.gcd(&qb).is_one());
            assert!(g.div_floor(&common).1.is_zero());
        }
    }

    #[test]
    fn gcd_agrees_with_euclid() {
        let euclid = |a: &BigInt, b: &BigInt| {
            let (mut a, mut b) = (a.abs(), b.abs());
            while !b.is_zero() {
                let rest = a.div_floor(&b).1;
                a = std::mem::replace(&mut b, rest);
            }
            a
        };
        let mut random = Random::new(4);
        for _ in 0..20_000 {
            let sizes = [0; 3].map(|_| random.below(9) as usize);
            let common = random_big(&mut random, sizes[0]);
            let mut a = random_big(&mut random, sizes[1]).mul(&common);
            let mut b = random_big(&mut random, sizes[2]).mul(&common);
            assert_eq!(a.gcd(&b), euclid(&a, &b), "{a} {b}");
            // Undoes steps with chosen quotients, so that the way back needs many steps, or large ones.
            let largest = [1, 2, 1 << 31, 1 << 62][random.below(4) as usize];
            for _ in 0..random.below(200) {
                let next = a
                    .mul(&BigInt::from(1 + i128::from(random.below(largest))))
                    .add(&b);
                b = std::mem::replace(&mut a, next);
            }
            if a.bits() < 4000 {
                assert_eq!(a.gcd(&b), euclid(&a, &b), "{a} {b}");
                assert_eq!(b.gcd(&a), euclid(&a, &b), "{b} {a}");
            }
        }
    }

    #[test]
    fn prints_long_numbers() {
        let ten = BigInt::from(10);
        let mut value = BigInt::from(-7);
        for _ in 0..50 {
            value = value.mul(&ten);
        }
        assert_eq!(value.to_string(), format!("-7{}", "0".repeat(50)));
        assert_eq!(BigInt::from(0).to_string(), "0");
        assert_eq!(BigInt::from(i128::MIN).to_string(), i128::MIN.to_string());
    }

    #[test]
    fn shifts() {
        assert_eq!(BigInt::from(-5).shifted_left(70).bits(), 73);
        assert_eq!(
            BigInt::from(3).shifted_left(100).to_scaled_f64().0,
            3.0 * 2f64.powi(62)
        );
        assert_eq!(BigInt::from(3).shifted_left(100).to_scaled_f64().1, 38);
    }
}
