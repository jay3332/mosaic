//! Pairs of components with a value that a condition says and with the same constant.

use std::time::Instant;

use super::run::Tally;
use super::{Options, chosen};
use crate::caught::quietly;
use crate::givens::judge::{Count, judge, source};
use crate::givens::pair;

/// Asks the prover about many pairs. Says whether all is well.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let mut tally = Tally::default();
    let mut count = Count::default();
    quietly(|| {
        for seed in o.from..o.from + o.count {
            for finding in judge(&pair(seed), &mut count) {
                tally.add(seed, finding);
            }
        }
    });
    println!("{count}in {:.1?}\n", start.elapsed());
    tally.show(o, |_, _| {});
    Ok(tally.is_empty())
}

/// Shows one pair and what is wrong about it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (_, seed) = chosen(o)?;
    let pair = pair(seed);
    println!("{}", source(&pair));
    for finding in judge(&pair, &mut Count::default()) {
        println!("// {}", finding.kind);
    }
    Ok(())
}
