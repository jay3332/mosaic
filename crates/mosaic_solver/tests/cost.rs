//! What checking proofs costs. Only for the review, and removed after it.

mod support;

use std::io::Write;
use std::time::{Duration, Instant};

use mosaic_solver::{Formula, Outcome, Solver, Sort, Var, verify};
use support::{Random, STYLES};

fn say(text: String) {
    writeln!(std::io::stderr(), "COST {text}").unwrap();
}

fn whole(solver: &mut Solver, low: i64, high: i64) -> Var {
    solver.declare(Sort::Int, "", Some(low.into()), Some(high.into()))
}

/// Facts and a goal like those of an index into a list.
fn question(kind: usize, solver: &mut Solver) -> Formula {
    let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
    let i = whole(solver, low, high);
    let count = whole(solver, 0, high);
    match kind {
        0 => {
            solver.assert(i.ge(0) & i.lt(count));
            i.ge(0) & i.lt(count)
        }
        1 => {
            // The middle of two places.
            let j = whole(solver, low, high);
            solver.assert(i.ge(0) & i.lt(j) & j.le(count));
            let (half, sum) = (solver.int(""), i + j);
            solver.assert(sum.ge(low) & sum.le(high));
            let rest = &sum - half * 2;
            let up = sum.ge(0) & rest.ge(0) & rest.le(1);
            let down = sum.le(0) & rest.le(0) & rest.ge(-1);
            solver.assert(up | down);
            half.ge(0) & half.lt(count)
        }
        2 => {
            // A pixel with four parts in rows of 640.
            let (x, y) = (whole(solver, low, high), whole(solver, low, high));
            solver.assert(x.ge(0) & x.lt(640) & y.ge(0) & y.lt(480));
            solver.assert(count.eq(640 * 480 * 4));
            solver.assert(i.ge(0) & i.lt(4));
            let at = (y * 640 + x) * 4 + i;
            at.ge(0) & at.lt(count)
        }
        _ => {
            // Within limits that were chosen with conditions.
            let j = whole(solver, low, high);
            let least = solver.max([i.into(), mosaic_solver::Term::from(0)]);
            let most = solver.min([least, count - 1]);
            let at = solver.ite(j.gt(0), most, 0);
            solver.assert(count.gt(0));
            at.ge(0) & at.lt(count)
        }
    }
}

#[test]
fn cost_of_checking() {
    let (mut all, mut checks) = (Duration::ZERO, Duration::ZERO);
    let mut add = |name: &str, whole: Duration, check: Duration| {
        say(format!(
            "{name}: {whole:?} with the check, which takes {check:?}"
        ));
        all += whole;
        checks += check;
    };
    for kind in 0..4 {
        let (mut whole, mut check, mut steps) = (Duration::ZERO, Duration::ZERO, 0);
        for _ in 0..200 {
            let start = Instant::now();
            let mut solver = Solver::new();
            let goal = question(kind, &mut solver);
            let Outcome::Unsat(proof) = solver.prove(&goal) else {
                panic!("it follows")
            };
            whole += start.elapsed();
            steps = proof.len();
            let mut facts = solver.facts().to_vec();
            facts.push(!&goal);
            let start = Instant::now();
            assert!(verify(solver.vars(), &facts, &proof));
            check += start.elapsed();
        }
        add(
            &format!("index {kind}, {steps} steps"),
            whole / 200,
            check / 200,
        );
    }
    let mut random = Random::new(5);
    for style in STYLES {
        let (mut whole, mut check, mut count) = (Duration::ZERO, Duration::ZERO, 0);
        for _ in 0..100 {
            let problem = style.problem(&mut random);
            let start = Instant::now();
            let mut solver = Solver::new();
            let names = problem.declare(&mut solver);
            for fact in &problem.facts {
                let fact = names.prop(&mut solver, fact);
                solver.assert(fact);
            }
            let outcome = solver.check();
            let time = start.elapsed();
            if let Outcome::Unsat(proof) = outcome {
                whole += time;
                count += 1;
                let start = Instant::now();
                assert!(verify(solver.vars(), solver.facts(), &proof));
                check += start.elapsed();
            }
        }
        add(&format!("{}, {count} proofs", style.shape), whole, check);
    }
    say(format!("together {all:?}, of which {checks:?}"));
    // One large fact, whose clauses are each checked against all of it.
    for size in [250, 500, 1000, 2000, 4000] {
        let mut solver = Solver::new();
        let vars: Vec<Var> = (0..=size).map(|_| solver.real("")).collect();
        let line = vars.windows(2).map(|two| two[0].le(two[1]));
        solver.assert(Formula::and(line.collect::<Vec<_>>()));
        let goal = vars[0].le(vars[size]);
        let start = Instant::now();
        let Outcome::Unsat(proof) = solver.prove(&goal) else {
            panic!("it follows")
        };
        let whole = start.elapsed();
        let mut facts = solver.facts().to_vec();
        facts.push(!&goal);
        let start = Instant::now();
        assert!(verify(solver.vars(), &facts, &proof));
        let check = start.elapsed();
        say(format!(
            "a fact with {size} parts: {whole:?} with the check, which takes {check:?}"
        ));
    }
}

/// `!(!(f | a) & !(f | b))` again and again: each has four new parts, but how many literals?
#[test]
fn cost_of_nesting() {
    for depth in [8, 10, 12, 14, 16, 18] {
        let mut solver = Solver::new();
        let mut formula = Formula::from(solver.boolean(""));
        for _ in 0..depth {
            let (a, b) = (solver.boolean(""), solver.boolean(""));
            formula = !(!(&formula | a) & !(&formula | b));
        }
        solver.assert(formula);
        let start = Instant::now();
        assert!(solver.check().is_sat());
        say(format!("nested {depth} deep: {:?}", start.elapsed()));
    }
}
