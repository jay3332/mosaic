//! What a `given` says that a value is, the prover takes for that value.
//!
//! For more pairs than there are here: `cargo run --profile quick -p mosaic_fuzz -- run givens --count 1000`, and `show givens 42` for one.
#![cfg(feature = "prove")]

use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::givens::judge::{Count, judge};
use mosaic_fuzz::givens::pair;

#[test]
fn a_condition_says_as_much_as_a_constant() {
    on_large_stack(|| {
        let mut count = Count::default();
        let mut wrong = Vec::new();
        for seed in 0..48 {
            for finding in judge(&pair(seed), &mut count) {
                wrong.push(format!("{seed}: {}\n{}", finding.kind, finding.detail));
            }
        }
        print!("{count}");
        assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
        assert!(count.answered * 2 > count.statements, "{count}");
    });
}
