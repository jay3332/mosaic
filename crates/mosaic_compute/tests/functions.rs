//! Runs every function of `mosaic_shader`'s tests for lists on graphics cards, and compares with the interpreter.
//!
//! Every piece of work is short, because the graphics card also draws the screen.

mod common;

use common::orders::{cards, compare};
use common::shader::random::{random_cases, seeds};
use common::shader::rounds::random_loops;
use common::shader::{Judge, cases};

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = cases();
    for (name, strict, mut compute) in cards() {
        let mut judge = Judge::new(name, strict);
        compare(&mut compute, &mut judge, &program, &cases);
        let (runs, stops) = (judge.runs, judge.stops);
        let is_all = ["MOSAIC_ONLY", "MOSAIC_SOURCE"]
            .iter()
            .all(|name| std::env::var_os(name).is_none());
        assert!(!is_all || runs > 20_000 && stops > 100, "{runs} {stops}");
        judge.finish();
    }
}

#[test]
fn random_functions_do_the_same() {
    let mut cards = cards();
    for seed in seeds() {
        println!("seed {seed}");
        for (name, strict, compute) in &mut cards {
            // Without arithmetic of floating-point numbers where a language leaves open how it rounds.
            let (program, cases) = random_cases(seed, 60, *strict);
            let mut judge = Judge::new(name, *strict);
            compare(compute, &mut judge, &program, &cases);
            judge.finish();
        }
    }
}

#[test]
fn loops_stop_after_so_many_rounds() {
    let mut cards = cards();
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_loops(seed, 60);
        for (name, strict, compute) in &mut cards {
            let mut judge = Judge::new(name, *strict);
            compare(compute, &mut judge, &program, &cases);
            judge.finish();
        }
    }
}
