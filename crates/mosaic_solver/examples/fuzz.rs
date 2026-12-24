//! Prints random problems with this solver's answers, for `tests/fuzz_z3.py` to compare with Z3.
//!
//! `cargo run --release --example fuzz -- [seed] [problems per shape] [shape]`

#[path = "../tests/support/mod.rs"]
mod support;

use std::io::Write;
use std::time::{Duration, Instant};

use mosaic_solver::{Best, Outcome, Rational, Solver};
use support::{Problem, Prop, Random, STYLES};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let seed: u64 = arguments
        .next()
        .map_or(1, |text| text.parse().expect("a seed"));
    let count: usize = arguments
        .next()
        .map_or(100, |text| text.parse().expect("a count"));
    let only = arguments.next();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for style in STYLES
        .iter()
        .filter(|style| only.as_ref().is_none_or(|only| only == style.shape))
    {
        let mut random = Random::new(
            seed ^ style
                .shape
                .bytes()
                .fold(0u64, |hash, byte| hash.wrapping_mul(257) + u64::from(byte)),
        );
        let mut unknown = 0;
        let mut slowest = Duration::ZERO;
        let mut total = Duration::ZERO;
        for _ in 0..count {
            let problem = style.problem(&mut random);
            let started = Instant::now();
            let answers = ask(&problem, &mut random, style);
            let time = started.elapsed();
            total += time;
            slowest = slowest.max(time);
            for (answer, script) in answers {
                if answer == "unknown" {
                    unknown += 1;
                }
                writeln!(out, "{answer} {}\n{script}(end)", style.shape).unwrap();
            }
        }
        eprintln!(
            "{:20} {count} problems, {unknown} unknown, mean {:?}, slowest {slowest:?}",
            style.shape,
            total / count as u32,
        );
    }
}

fn name<T>(outcome: &Outcome<T>) -> &'static str {
    match outcome {
        Outcome::Sat(_) => "sat",
        Outcome::Unsat(_) => "unsat",
        Outcome::Unknown(_) => "unknown",
    }
}

/// Answers questions about a problem in scopes, and returns each with an equivalent script.
fn ask(
    problem: &Problem,
    random: &mut Random,
    style: &support::Style,
) -> Vec<(&'static str, String)> {
    let mut solver = Solver::new();
    solver.set_step_limit(2_000_000);
    let names = problem.declare(&mut solver);
    let mut answers = Vec::new();
    let script = |facts: &[Prop], extra: &str| {
        let mut script = String::new();
        problem.to_smtlib(facts, &mut script);
        script + extra
    };
    let base = random.below(problem.facts.len() + 1);
    for fact in &problem.facts[..base] {
        let fact = names.prop(&mut solver, fact);
        solver.assert(fact);
    }
    if random.chance(30) {
        answers.push((name(&solver.check()), script(&problem.facts[..base], "")));
    }
    solver.push();
    for fact in &problem.facts[base..] {
        let fact = names.prop(&mut solver, fact);
        solver.assert(fact);
    }
    let outcome = solver.check();
    answers.push((name(&outcome), script(&problem.facts, "")));
    if random.chance(20) {
        // A minimum is right if nothing is below it, and something is at it, or as close as one likes.
        let objective = style.num(random, problem, 1);
        let text = problem.smt_num(&objective);
        let term = names.num(&mut solver, &objective);
        let compare = |operator: &str, value: &Rational| {
            script(
                &problem.facts,
                &format!("(assert ({operator} {text} {}))\n", number(value)),
            )
        };
        match solver.minimize(&[term]) {
            Outcome::Sat(minimum) => match &minimum.best[0] {
                Best::Reached(value) => {
                    answers.push(("unsat", compare("<", value)));
                    answers.push(("sat", compare("=", value)));
                }
                Best::Approached(value) => {
                    answers.push(("unsat", compare("<=", value)));
                    answers.push(("sat", compare("<", &(value + Rational::new(1, 1_000_000)))));
                }
                Best::Unbounded => {
                    answers.push(("sat", compare("<", &Rational::from(-1_000_000_000_000i64))))
                }
                Best::AtMost(value) => answers.push(("sat", compare("=", value))),
            },
            other => answers.push((name(&other), script(&problem.facts, ""))),
        }
    }
    solver.pop();
    if random.chance(20) {
        let goal = style.prop(random, problem, 1);
        let formula = names.prop(&mut solver, &goal);
        let mut facts = problem.facts[..base].to_vec();
        facts.push(Prop::Not(Box::new(goal)));
        answers.push((name(&solver.prove(&formula)), script(&facts, "")));
    }
    answers
}

fn number(value: &Rational) -> String {
    let size = value.abs().to_string();
    let (num, den) = size.split_once('/').unwrap_or((&size, "1"));
    let sign = if value.is_negative() { "-" } else { "+" };
    format!("({sign} (/ {num}.0 {den}.0))")
}
