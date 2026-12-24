//! Whether any input gets to a place in the code.

use super::Tracer;
use crate::kernel::blast::blast;
use crate::kernel::columns::{self, Digit};
use crate::kernel::graph::Range;
use crate::kernel::op::{Op, Scalar};
use crate::kernel::sample::Random;
use crate::kernel::sweep::{Effort, Swept, sweep};
use crate::kernel::values::Values;

/// What is known about a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Reached {
    Yes,
    Never,
    Unknown,
}

/// Inputs that are tried first.
const SOME: usize = 64;

/// If there are only this many, all of them are tried.
const FEW: u128 = 1 << 20;

/// This is asked between rounds of loops, so it has to be fast.
const EFFORT: Effort = Effort {
    pair: 100,
    pairs: 20_000,
    root: 5_000,
    work: 50_000_000,
};

impl Tracer<'_> {
    /// Whether what runs now is ever reached. Conditions of refinement types on the input aren't looked at.
    pub(super) fn reached(&mut self) -> Reached {
        let here = self.g.and(self.scope.entered, self.scope.path);
        let g = &self.g;
        let mut random = Random::new(1);
        for at in 0..SOME {
            let inputs = g.inputs.iter();
            let input: Vec<Scalar> = inputs.map(|range| any(*range, at, &mut random)).collect();
            if g.evaluate(&[here], &input)[0].int() != 0 {
                return Reached::Yes;
            }
        }
        let digits: Option<Vec<Digit>> = (g.cone(&[here]).into_iter())
            .filter_map(|id| match g.op(id) {
                Op::Input(input) => Some(match g.inputs[input as usize] {
                    Range::Int(least, most) => Some(Digit {
                        input,
                        values: Values::span(least, most),
                    }),
                    Range::Real => None,
                }),
                _ => None,
            })
            .collect();
        if let Some(digits) = digits {
            let counts = digits.iter().map(|digit| digit.values.exact_count());
            if counts.fold(1, u128::saturating_mul) <= FEW {
                return match columns::find(g, &digits, here, here).first {
                    Some(_) => Reached::Yes,
                    None => Reached::Never,
                };
            }
        }
        let Some(blasted) = blast(g, here) else {
            return Reached::Unknown;
        };
        match sweep(blasted.circuit, blasted.root, EFFORT) {
            Swept::Never => Reached::Never,
            Swept::Holds(_) if !blasted.is_loose => Reached::Yes,
            _ => Reached::Unknown,
        }
    }
}

/// The ends of a range, and then numbers from inside.
fn any(range: Range, at: usize, random: &mut Random) -> Scalar {
    let any = u128::from(random.next()) << 64 | u128::from(random.next());
    match range {
        Range::Int(least, most) => Scalar::Int(match at {
            0 => least,
            1 => most,
            2 => 0.clamp(least, most),
            _ => least.wrapping_add((any % ((most - least) as u128 + 1)) as i128),
        }),
        Range::Real => Scalar::Real(match at % 4 {
            0 => 0.0,
            1 => 1.0,
            2 => -1.0,
            _ => (any % 2_000_000) as f64 / 1000.0 - 1000.0,
        }),
    }
}
