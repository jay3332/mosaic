//! Runs every function of `mosaic_shader`'s tests for lists on graphics cards, and compares with the interpreter.
//!
//! Every piece of work is short, because the graphics card also draws the screen.

mod common;

use common::orders::{cards, compare};
use common::shader::random::{random_cases, seeds};
use common::shader::{Case, cases};

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = cases();
    for mut way in cards() {
        let mut judge = way.judge();
        let works = |case: &&Case| !way.ends_loops || case.name != "too_many_rounds";
        let cases = cases.iter().filter(works);
        compare(&mut way.compute, &mut judge, &program, cases);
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
        for way in &mut cards {
            // Without arithmetic of floating-point numbers where a language leaves open how it rounds.
            let (program, cases) = random_cases(seed, 60, way.strict);
            let mut judge = way.judge();
            compare(&mut way.compute, &mut judge, &program, &cases);
            judge.finish();
        }
    }
}
