//! Which bits of the inputs a value depends on.
//!
//! One channel of a color doesn't depend on the others. Whoever tries all inputs can find that out here, and try only the bits that matter.

use super::graph::{Graph, filled};
use super::op::{Bits, Id, Op, amount};

/// For every input that `root` depends on, the bits that matter. All other bits can have any value without a change of `root`.
///
/// Bits are those of a number with endless bits: for a negative one, all those above it are ones.
pub(crate) fn demand(g: &Graph, root: Id) -> Vec<(u32, u128)> {
    let cone = g.cone(&[root]);
    let mut wanted = vec![0u128; root.index() + 1];
    wanted[root.index()] = u128::MAX;
    let mut inputs = Vec::new();
    for id in cone.into_iter().rev() {
        // Bits that are always zero don't depend on anything.
        let bits = wanted[id.index()] & g.may(id);
        if bits == 0 {
            continue;
        }
        let op = g.op(id);
        if let Op::Input(input) = op {
            inputs.push((input, bits));
            continue;
        }
        let known = |id: Id| g.known_int(id);
        let mut want = |id: Id, bits: u128| wanted[id.index()] |= bits;
        match op {
            Op::Add(a, b) if g.may(a) & g.may(b) == 0 => {
                want(a, bits);
                want(b, bits);
            }
            // Carries only go up.
            Op::Add(a, b) | Op::Sub(a, b) => {
                want(a, below(bits));
                want(b, below(bits));
            }
            Op::Mul(a, b) => {
                for (a, b) in [(a, b), (b, a)] {
                    let zeros = known(b).map_or(0, |b| if b == 0 { 0 } else { b.trailing_zeros() });
                    want(a, below(bits) >> zeros);
                }
            }
            Op::MulLow(a, b, kept) => {
                let bits = below(fold(bits, kept));
                want(a, bits);
                want(b, bits);
            }
            Op::BitAnd(a, b) => {
                want(a, bits & g.may(b));
                want(b, bits & g.may(a));
            }
            Op::BitOr(a, b) => {
                want(a, bits & !known(b).unwrap_or(0) as u128);
                want(b, bits & !known(a).unwrap_or(0) as u128);
            }
            Op::BitXor(a, b) => {
                want(a, bits);
                want(b, bits);
            }
            Op::Wrap(a, kept) => want(a, fold(bits, kept)),
            Op::Shl(a, by, kept) => match known(by) {
                Some(by) => want(a, fold(bits, kept) >> amount(by)),
                None => {
                    want(a, below(fold(bits, kept)));
                    want(by, u128::MAX);
                }
            },
            Op::Shr(a, by) => match known(by).map(amount) {
                Some(by) => {
                    let sign = if by > 0 && bits >> (128 - by) != 0 {
                        1 << 127
                    } else {
                        0
                    };
                    want(a, bits << by | sign);
                }
                None => {
                    want(a, u128::MAX);
                    want(by, u128::MAX);
                }
            },
            Op::If(when, a, b) => {
                want(when, 1);
                want(a, bits);
                want(b, bits);
            }
            other => other.operands(|id| want(id, u128::MAX)),
        }
    }
    inputs.sort_unstable();
    inputs
}

/// All bits up to the highest of these.
fn below(bits: u128) -> u128 {
    match i128::try_from(bits) {
        Ok(bits) => filled(bits) as u128,
        Err(_) => u128::MAX,
    }
}

/// The bits of a number that bits of the wrapped number come from.
fn fold(bits: u128, kept: Bits) -> u128 {
    let mask = Bits::unsigned(kept.count).range().1 as u128;
    let sign = if kept.is_signed && bits & !mask != 0 {
        1 << (kept.count - 1)
    } else {
        0
    };
    bits & mask | sign
}
