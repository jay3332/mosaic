//! Compares answers with trying every value. `fuzz_z3.py` covers problems for which that isn't possible.

mod support;

use mosaic_solver::{Best, Outcome, Rational, Reason, Solver, verify};
use support::{Problem, Prop, Random, STYLES, Values};

/// Every way to give values to the variables of a problem whose variables are integers with bounds.
fn assignments(problem: &Problem) -> Vec<(Vec<Rational>, Vec<bool>)> {
    let mut all = vec![(Vec::new(), Vec::new())];
    for decl in &problem.numbers {
        let bound = |bound: &Option<Rational>| bound.as_ref().and_then(Rational::to_i64).unwrap();
        let values = bound(&decl.min)..=bound(&decl.max);
        let extend = |(numbers, bools): &(Vec<Rational>, Vec<bool>)| {
            let (numbers, bools) = (numbers.clone(), bools.clone());
            values.clone().map(move |value| {
                let mut numbers = numbers.clone();
                numbers.push(value.into());
                (numbers, bools.clone())
            })
        };
        all = all.iter().flat_map(extend).collect();
    }
    for _ in 0..problem.bools {
        let extend = |(numbers, bools): &(Vec<Rational>, Vec<bool>)| {
            [false, true].map(|value| {
                let mut bools = bools.clone();
                bools.push(value);
                (numbers.clone(), bools)
            })
        };
        all = all.iter().flat_map(extend).collect();
    }
    all
}

#[test]
fn agrees_with_trying_everything() {
    let mut random = Random::new(1);
    let (mut sat, mut unsat, mut minimized) = (0, 0, 0);
    for style in STYLES {
        for _ in 0..150 {
            let mut problem = style.problem(&mut random);
            problem.numbers.truncate(3);
            let count = problem.numbers.len();
            for decl in &mut problem.numbers {
                decl.int = true;
                let min = random.between(-3, 2);
                decl.min = Some(min.into());
                decl.max = Some((min + random.between(0, 3)).into());
            }
            problem.facts.clear();
            for _ in 0..random.between(1, 5) {
                // Facts can only use the variables that are left.
                let fact = style.prop(&mut random, &problem, style.depth.min(2));
                problem.facts.push(fact);
            }
            assert_eq!(count, problem.numbers.len());

            let holds = |facts: &[Prop], (numbers, bools): &(Vec<Rational>, Vec<bool>)| {
                let values = Values { numbers, bools };
                facts.iter().all(|fact| values.prop(fact))
            };
            let mut solutions = assignments(&problem);
            let mut solver = Solver::new();
            let names = problem.declare(&mut solver);
            for (i, fact) in problem.facts.iter().enumerate() {
                let formula = names.prop(&mut solver, fact);
                solver.assert(formula);
                solutions.retain(|solution| holds(&problem.facts[i..=i], solution));
                match solver.check() {
                    Outcome::Sat(model) => {
                        let numbers: Vec<_> = names
                            .numbers
                            .iter()
                            .map(|var| model.number(*var).clone())
                            .collect();
                        let bools: Vec<_> =
                            names.bools.iter().map(|var| model.truth(*var)).collect();
                        assert!(solutions.contains(&(numbers, bools)), "{problem:?}");
                        sat += 1;
                    }
                    Outcome::Unsat(proof) => {
                        assert!(solutions.is_empty(), "{problem:?}");
                        assert!(verify(solver.vars(), solver.facts(), &proof));
                        unsat += 1;
                    }
                    Outcome::Unknown(reason) => panic!("{reason:?} for {problem:?}"),
                }
            }

            let objectives = [
                style.num(&mut random, &problem, 1),
                style.num(&mut random, &problem, 0),
            ];
            let terms = objectives
                .each_ref()
                .map(|objective| names.num(&mut solver, objective));
            let smallest = solutions
                .iter()
                .map(|(numbers, bools)| {
                    objectives
                        .each_ref()
                        .map(|objective| Values { numbers, bools }.num(objective))
                })
                .min();
            match (solver.minimize(&terms), smallest) {
                (Outcome::Sat(minimum), Some(smallest)) => {
                    assert_eq!(minimum.best, smallest.map(Best::Reached), "{problem:?}");
                    minimized += 1;
                }
                (Outcome::Unsat(_), None) => {}
                (outcome, smallest) => panic!("{outcome:?} but {smallest:?} for {problem:?}"),
            }
        }
    }
    assert!(
        sat > 1000 && unsat > 1000 && minimized > 500,
        "{sat} {unsat} {minimized}"
    );
}

/// Wherever the search has to stop, it says so, and otherwise gives the answer it gives without a limit.
#[test]
fn any_step_limit_is_safe() {
    let mut random = Random::new(3);
    let mut stopped = 0;
    for style in STYLES {
        for _ in 0..12 {
            let problem = style.problem(&mut random);
            let objective = style.num(&mut random, &problem, 1);
            let ask = |limit: u64| {
                let mut solver = Solver::new();
                solver.set_step_limit(limit);
                let names = problem.declare(&mut solver);
                for fact in &problem.facts {
                    let fact = names.prop(&mut solver, fact);
                    solver.assert(fact);
                }
                let objective = names.num(&mut solver, &objective);
                (solver.check(), solver.minimize(&[objective]))
            };
            let (answer, minimum) = ask(Solver::DEFAULT_STEP_LIMIT);
            for i in 0..60 {
                let limit = if i < 20 {
                    i
                } else {
                    random.between(0, 4000) as u64
                };
                let (limited, limited_minimum) = ask(limit);
                match limited {
                    Outcome::Sat(_) => assert!(answer.is_sat()),
                    Outcome::Unsat(_) => assert!(answer.is_unsat()),
                    Outcome::Unknown(reason) => {
                        assert_eq!(reason, Reason::StepLimit);
                        stopped += 1;
                    }
                }
                if let (Outcome::Sat(limited), Outcome::Sat(minimum)) = (&limited_minimum, &minimum)
                {
                    match (&limited.best[0], &minimum.best[0]) {
                        (_, Best::AtMost(_)) | (Best::AtMost(_), Best::Unbounded) => {}
                        (Best::AtMost(value), Best::Reached(best)) => assert!(value >= best),
                        (Best::AtMost(value), Best::Approached(best)) => assert!(value > best),
                        (limited, unlimited) => assert_eq!(limited, unlimited),
                    }
                }
            }
        }
    }
    assert!(stopped > 500, "{stopped}");
}

/// Answers don't depend on what was asked before, nor on how facts are spread over scopes.
#[test]
fn earlier_questions_leave_no_trace() {
    let mut random = Random::new(2);
    let mut near_ones = 0;
    for style in STYLES {
        for _ in 0..40 {
            let problem = style.problem(&mut random);
            let split = random.below(problem.facts.len() + 1);
            let mut solver = Solver::new();
            let names = problem.declare(&mut solver);
            let facts: Vec<_> = problem
                .facts
                .iter()
                .map(|fact| names.prop(&mut solver, fact))
                .collect();
            facts[..split].iter().for_each(|fact| {
                solver.assert(fact);
            });
            let mut answers = Vec::new();
            for _ in 0..2 {
                solver.push();
                facts[split..].iter().for_each(|fact| {
                    solver.assert(fact);
                });
                answers.push(solver.check());
                solver.pop();
                // Something else in between.
                let goal = style.prop(&mut random, &problem, 1);
                let goal = names.prop(&mut solver, &goal);
                let near = solver.prove_near(&goal, 100_000);
                let beside = solver.prove_beside(&goal, 100_000);
                let answer = solver.prove(&goal);
                if beside.is_some() {
                    assert!(!matches!(answer, Outcome::Sat(_)));
                }
                if near.is_some() {
                    near_ones += 1;
                    assert!(!matches!(answer, Outcome::Sat(_)));
                }
            }
            match &answers[..] {
                [Outcome::Sat(first), Outcome::Sat(second)] => {
                    assert!(
                        names
                            .numbers
                            .iter()
                            .all(|var| first.number(*var) == second.number(*var))
                    );
                }
                [Outcome::Unsat(first), Outcome::Unsat(second)] => {
                    assert_eq!((first.len(), first.facts()), (second.len(), second.facts()));
                }
                other => panic!("{other:?}"),
            }
        }
    }
    assert!(near_ones > 20, "{near_ones}");
}
