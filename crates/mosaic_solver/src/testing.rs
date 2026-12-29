//! Deterministic random numbers for tests, and slow ones to compare with.

use std::cmp::Ordering;
use std::fmt;

/// SplitMix64: tiny, and good enough to pick test cases.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    pub(crate) fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }

    pub(crate) fn between(&mut self, low: i64, high: i64) -> i64 {
        low + self.below((high - low + 1) as u64) as i64
    }
}

/// Whole numbers as on paper: decimal digits, the last one first. Slow, and shares nothing with the numbers it checks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Paper {
    negative: bool,
    digits: Vec<u8>,
}

impl Paper {
    fn new(negative: bool, mut digits: Vec<u8>) -> Self {
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Self {
            negative: negative && !digits.is_empty(),
            digits,
        }
    }

    pub(crate) fn read(text: &str) -> Self {
        let size = text.strip_prefix('-').unwrap_or(text);
        assert!(!size.is_empty() && size.bytes().all(|digit| digit.is_ascii_digit()));
        let digits = size.bytes().rev().map(|digit| digit - b'0').collect();
        Self::new(size.len() < text.len(), digits)
    }

    /// A number close to a power of two, where numbers start to need more bits, or a random one.
    pub(crate) fn near_a_border(random: &mut Random) -> Self {
        const BITS: [u64; 14] = [0, 1, 31, 32, 33, 62, 63, 64, 65, 95, 96, 126, 127, 128];
        let sign = if random.below(2) == 0 { "" } else { "-" };
        if random.below(4) == 0 {
            return Self::read(&format!("{sign}{}", random.next() >> random.below(64)));
        }
        let mut power = Self::read(&format!("{sign}1"));
        for _ in 0..BITS[random.below(BITS.len() as u64) as usize] {
            power = power.plus(&power);
        }
        power.plus(&Self::read(&random.between(-2, 2).to_string()))
    }

    pub(crate) fn negated(&self) -> Self {
        Self::new(!self.negative, self.digits.clone())
    }

    pub(crate) fn plus(&self, other: &Self) -> Self {
        let digit = |number: &Self, at: usize| {
            let digit = i32::from(number.digits.get(at).copied().unwrap_or(0));
            if number.negative { -digit } else { digit }
        };
        let count = self.digits.len().max(other.digits.len()) + 1;
        let sums = (0..count).map(|at| digit(self, at) + digit(other, at));
        let sums: Vec<i32> = sums.collect();
        // The first digit that isn't 0 decides the sign, because those after it are at most 9 if it isn't theirs.
        let negative = sums
            .iter()
            .rev()
            .find(|sum| **sum != 0)
            .is_some_and(|sum| *sum < 0);
        Self::carried(negative, sums.into_iter())
    }

    pub(crate) fn times(&self, other: &Self) -> Self {
        let mut sums = vec![0; self.digits.len() + other.digits.len()];
        for (i, a) in self.digits.iter().enumerate() {
            for (j, b) in other.digits.iter().enumerate() {
                sums[i + j] += i32::from(*a) * i32::from(*b);
            }
        }
        let negative = self.negative != other.negative;
        let signed = |sum: i32| if negative { -sum } else { sum };
        Self::carried(negative, sums.into_iter().map(signed))
    }

    /// From sums for each digit, of which the highest have the sign of the number.
    fn carried(negative: bool, sums: impl Iterator<Item = i32>) -> Self {
        let mut carry = 0;
        let mut digits = Vec::new();
        for sum in sums {
            let sum = if negative { -sum } else { sum } + carry;
            digits.push(sum.rem_euclid(10) as u8);
            carry = sum.div_euclid(10);
        }
        assert_eq!(carry, 0);
        Self::new(negative, digits)
    }
}

impl Ord for Paper {
    fn cmp(&self, other: &Self) -> Ordering {
        let difference = self.plus(&other.negated());
        match (difference.negative, difference.digits.is_empty()) {
            (true, _) => Ordering::Less,
            (false, true) => Ordering::Equal,
            (false, false) => Ordering::Greater,
        }
    }
}

impl PartialOrd for Paper {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Paper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self
            .digits
            .iter()
            .rev()
            .map(|digit| char::from(b'0' + digit));
        let digits: String = digits.collect();
        let sign = if self.negative { "-" } else { "" };
        write!(f, "{sign}{}", if digits.is_empty() { "0" } else { &digits })
    }
}
