//! The values that an input takes.

use std::ops::Range as Lanes;
use std::sync::Arc;

use super::op::{Bits, Scalar};

/// Numbers.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Values {
    /// Integers from one to another, several times. Each entry also says how many come before it.
    Spans(Arc<[(i128, i128, u64)]>),
    /// Every number in which only these bits are ones.
    Bits(u64, Bits),
    /// Every `float32`, with one NaN.
    Singles,
    /// These, in any order.
    List(Arc<[Scalar]>),
}

/// How many `float32`s there are with one sign, infinity included.
const ONE_SIGN: u32 = 0x7f80_0001;

/// Every `float32`, counting NaN once.
pub(crate) const SINGLES: u64 = 2 * ONE_SIGN as u64 + 1;

const _: () = assert!(SINGLES == (1 << 32) - (1 << 24) + 3);

impl Values {
    pub fn span(least: i128, most: i128) -> Self {
        Self::Spans([(least, most, 0)].into())
    }

    /// Spans in ascending order. `None` if there are 2^64 or more values.
    pub fn spans(spans: impl IntoIterator<Item = (i128, i128)>) -> Option<Self> {
        let mut before = 0u64;
        let mut all = Vec::new();
        for (least, most) in spans {
            all.push((least, most, before));
            before = before.checked_add(u64::try_from(most - least + 1).ok()?)?;
        }
        Some(Self::Spans(all.into()))
    }

    /// How many there are, if there are fewer than 2^64.
    pub fn count(&self) -> u64 {
        match self {
            Self::Spans(spans) => spans.last().map_or(0, |(least, most, before)| {
                before.saturating_add(u64::try_from(most - least + 1).unwrap_or(u64::MAX))
            }),
            Self::Bits(mask, _) => 1u64.checked_shl(mask.count_ones()).unwrap_or(u64::MAX),
            Self::Singles => SINGLES,
            Self::List(all) => all.len() as u64,
        }
    }

    /// How many there are.
    pub fn exact_count(&self) -> u128 {
        match self {
            Self::Spans(spans) => spans.iter().map(|(a, b, _)| (b - a + 1) as u128).sum(),
            Self::Bits(mask, _) => 1 << mask.count_ones(),
            Self::Singles => SINGLES.into(),
            Self::List(all) => all.len() as u128,
        }
    }

    pub fn get(&self, at: u64) -> Scalar {
        match self {
            Self::Spans(spans) => {
                let next = spans.partition_point(|(_, _, before)| *before <= at);
                let (least, _, before) = spans[next - 1];
                Scalar::Int(least + i128::from(at - before))
            }
            Self::Bits(mask, bits) => {
                // The bits of the position go to the places of the ones, from the lowest up.
                let (mut value, mut left, mut at) = (0u64, *mask, at);
                while left != 0 {
                    let lowest = left & left.wrapping_neg();
                    if at & 1 != 0 {
                        value |= lowest;
                    }
                    at >>= 1;
                    left ^= lowest;
                }
                Scalar::Int(bits.wrap(value.into()))
            }
            Self::Singles => {
                let at = at as u32;
                Scalar::Real(f64::from(if at < ONE_SIGN {
                    f32::from_bits(at)
                } else if at < 2 * ONE_SIGN {
                    -f32::from_bits(at - ONE_SIGN)
                } else {
                    f32::NAN
                }))
            }
            Self::List(all) => all[at as usize],
        }
    }

    /// Calls `set` with every lane and its value, where each value is repeated `stride` times.
    pub fn fill(&self, lanes: Lanes<u64>, stride: u64, set: &mut dyn FnMut(usize, Scalar)) {
        let count = self.count();
        let mut last = None;
        for (lane, at) in lanes.enumerate() {
            let at = at / stride % count;
            let value = match last {
                Some((known, value)) if known == at => value,
                _ => self.get(at),
            };
            last = Some((at, value));
            set(lane, value);
        }
    }

    /// Least and greatest value of integers.
    pub fn bounds(&self) -> Option<(i128, i128)> {
        match self {
            Self::Spans(spans) => Some((spans.first()?.0, spans.last()?.1)),
            _ => None,
        }
    }

    pub fn contains(&self, value: Scalar) -> bool {
        match (self, value) {
            (Self::Spans(spans), Scalar::Int(value)) => {
                let next = spans.partition_point(|(least, _, _)| *least <= value);
                next > 0 && value <= spans[next - 1].1
            }
            (Self::Bits(mask, bits), Scalar::Int(value)) => {
                let (least, most) = bits.range();
                (least..=most).contains(&value)
                    && Bits::unsigned(bits.count).wrap(value) & !i128::from(*mask) == 0
            }
            (Self::List(all), value) => all.iter().any(|one| one.is_same(value)),
            (Self::Singles, Scalar::Real(value)) => {
                value.is_nan() || f64::from(value as f32).to_bits() == value.to_bits()
            }
            _ => false,
        }
    }
}
