//! Runs every function of `mosaic_shader`'s tests for lists on this computer's graphics card, and compares with the interpreter.
//!
//! Every piece of work is short, because the graphics card also draws the screen.

mod common;

use common::shader::random::{random_cases, seeds};
use common::shader::{Judge, cases};
use mosaic_compute::Compute;

fn compute() -> Option<Compute> {
    let mut compute = Compute::new();
    if compute.card_name().is_none() {
        println!("skipped: {:?}", compute.reports());
        return None;
    }
    Some(compute)
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let Some(mut compute) = compute() else { return };
    let (program, cases) = cases();
    let mut judge = Judge::new("kernels", true);
    common::compare(&mut compute, &mut judge, &program, &cases);
    assert!(
        judge.runs > 20_000 && judge.stops > 100,
        "{} {}",
        judge.runs,
        judge.stops
    );
    judge.finish();
}

#[test]
fn random_functions_do_the_same() {
    let Some(mut compute) = compute() else { return };
    for seed in seeds() {
        let (program, cases) = random_cases(seed, 60, true);
        let mut judge = Judge::new("random kernels", true);
        common::compare(&mut compute, &mut judge, &program, &cases);
        println!("seed {seed}");
        judge.finish();
    }
}
