//! Problems known to be hard for solvers of this kind, and the edges of the interface.

use mosaic_solver::{
    Best, Fact, Formula, Outcome, Rational, Reason, Solver, Sort, Term, Var, verify,
};

fn r(num: i64, den: i64) -> Rational {
    Rational::new(num, den)
}

fn assert_unsat(solver: &mut Solver) {
    match solver.check() {
        Outcome::Unsat(proof) => assert!(verify(solver.vars(), solver.facts(), &proof)),
        other => panic!("expected a contradiction, got {other:?}"),
    }
}

fn assert_sat(solver: &mut Solver) {
    match solver.check() {
        Outcome::Sat(model) => {
            assert!(model.respects(solver.vars()));
            assert!(solver.facts().iter().all(|fact| model.holds(fact)));
        }
        other => panic!("expected a solution, got {other:?}"),
    }
}

fn nonnegative(solver: &mut Solver, sort: Sort, count: usize) -> Vec<Var> {
    (0..count)
        .map(|_| solver.declare(sort, "", Some(0.into()), None))
        .collect()
}

#[test]
fn strictness_decides() {
    let mut solver = Solver::new();
    let (x, y, z) = (solver.real("x"), solver.real("y"), solver.real("z"));
    solver.assert(x.le(y));
    solver.assert(y.le(z));
    solver.push();
    solver.assert(z.le(x));
    assert_sat(&mut solver);
    solver.push();
    solver.assert(x.ne(y));
    assert_unsat(&mut solver);
    solver.pop();
    solver.pop();
    solver.push();
    solver.assert(z.lt(x));
    assert_unsat(&mut solver);
    solver.pop();
    // An open interval has values, but not whole ones.
    solver.assert(x.gt(1) & x.lt(2));
    assert_sat(&mut solver);
    let n = solver.int("n");
    solver.assert(n.gt(1) & n.lt(2));
    assert_unsat(&mut solver);
}

#[test]
fn half_open_ranges_meet_only_when_closed() {
    for (closed_left, closed_right) in [(false, false), (false, true), (true, false), (true, true)]
    {
        let mut solver = Solver::new();
        let x = solver.real("x");
        solver.assert(if closed_left {
            x.ge(r(1, 3))
        } else {
            x.gt(r(1, 3))
        });
        solver.assert(if closed_right {
            (x * 3).le(1)
        } else {
            (x * 3).lt(1)
        });
        assert_eq!(solver.check().is_sat(), closed_left && closed_right);
    }
}

/// The Klee–Minty cube, whose corners the simplex method may all visit.
#[test]
fn klee_minty() {
    let n = 10;
    let mut solver = Solver::new();
    let x = nonnegative(&mut solver, Sort::Real, n);
    for i in 0..n {
        let earlier: Term = (0..i).map(|j| x[j] * (1i64 << (i - j + 1))).sum();
        solver.assert((earlier + x[i]).le(5i64.pow(i as u32 + 1)));
    }
    let objective: Term = (0..n).map(|j| x[j] * -(1i64 << (n - 1 - j))).sum();
    match solver.minimize(&[objective]) {
        Outcome::Sat(minimum) => {
            assert_eq!(minimum.best, [Best::Reached((-5i64.pow(n as u32)).into())])
        }
        other => panic!("{other:?}"),
    }
}

/// All constraints meet in one point, so no pivot makes progress.
#[test]
fn degenerate_corner() {
    let mut solver = Solver::new();
    let x: Vec<Var> = (0..6).map(|_| solver.real("")).collect();
    for i in 0..6 {
        for j in 0..6 {
            if i != j {
                solver.assert((x[i] * 2 - x[j] - x[(j + 1) % 6]).le(0));
            }
        }
    }
    assert_sat(&mut solver);
    solver.assert(x.iter().sum::<Term>().gt(0));
    solver.assert(x[0].le(0));
    solver.assert(x[3].le(0));
    solver.assert((x[1] + x[2] + x[4] + x[5]).le(0));
    assert_unsat(&mut solver);
}

#[test]
fn numbers_outgrow_64_bits() {
    let big = i64::MAX;
    let mut solver = Solver::new();
    let (x, y, z) = (solver.real("x"), solver.real("y"), solver.real("z"));
    solver.assert((x * big).eq(y * (big - 1) + 1));
    solver.assert((y * big).eq(z * (big - 2) + 1));
    solver.assert((z * big).eq(x * (big - 4) + 1));
    assert_sat(&mut solver);
    // The solution is unique, so a value slightly off is impossible.
    let Outcome::Sat(model) = solver.check() else {
        unreachable!()
    };
    let exact = model.number(x).clone();
    assert!(
        exact.to_parts().is_none(),
        "the test should need large numbers"
    );
    solver.push();
    solver.assert(x.eq(&exact));
    assert_sat(&mut solver);
    solver.pop();
    let nearly = exact + r(1, big);
    solver.assert(x.ge(nearly));
    assert_unsat(&mut solver);
}

#[test]
fn whole_numbers_without_bounds() {
    let mut solver = Solver::new();
    let v: Vec<Var> = (0..6).map(|i| solver.int(&format!("n{i}"))).collect();
    let mut contradictory = |facts: &[Formula]| {
        solver.push();
        facts.iter().for_each(|fact| {
            solver.assert(fact);
        });
        assert_unsat(&mut solver);
        solver.pop();
    };
    // Even is not odd.
    contradictory(&[(v[0] * 2).eq(v[1] * 2 + 1)]);
    contradictory(&[(v[0] * 3 + v[1] * 6 - v[2] * 9).eq(4)]);
    // Strictly between neighbors.
    contradictory(&[v[0].gt(v[1]), v[0].lt(v[1] + 1)]);
    contradictory(&[(v[0] * 3).gt(v[1] * 3), (v[0] * 3).lt(v[1] * 3 + 3)]);
    // Each equation has solutions, but not together: a sum and a difference have the same parity.
    contradictory(&[(v[0] + v[1]).eq(v[2] * 2), (v[0] - v[1]).eq(v[3] * 2 + 1)]);
    // The same modulo 3, with one more step.
    contradictory(&[
        (v[0] + v[1] * 2).eq(v[2] * 3),
        (v[0] - v[1]).eq(v[3] * 3 + v[4] - v[5]),
        v[4].eq(v[5] + 1),
    ]);
    // `v2` cancels out when the equations are combined.
    contradictory(&[
        (v[0] * 6 - v[2] - v[4]).eq(-2),
        (v[1] * 5 - v[3] * 5 - v[2]).eq(11),
        v[2].eq(2),
        (v[2] * 5 - v[4] - v[0] + v[5] * 4).eq(13),
    ]);
}

/// Branching on one variable after the other never gets anywhere here, in either direction.
#[test]
fn equations_without_bounds_have_solutions() {
    let mut solver = Solver::new();
    let v: Vec<Var> = (0..5).map(|_| solver.int("")).collect();
    solver.assert((v[0] * 12 + v[1] * 30 - v[2] * 20).eq(v[3] * 45 + 17));
    solver.assert((v[1] * 7 - v[4] * 9).eq(4));
    solver.assert((v[0] + v[2] * 5 - v[4]).ne(3));
    solver.assert(v[0].gt(1_000_000) | v[1].lt(-1_000_000));
    assert_sat(&mut solver);
}

/// Here the whole solution closest to one with fractions is out of bounds, but there is plenty of room further away.
#[test]
fn unbounded_regions_have_solutions_inside() {
    let mut solver = Solver::new();
    let (x, y, z) = (solver.int("x"), solver.int("y"), solver.int("z"));
    solver.assert((x * 7 + y * 2 + 4).ne(0));
    solver.assert(z.le(6));
    solver.assert((x * 8 + y * 4 + 2).ne(0));
    solver.assert((y * 4 - z * 5 - x * 4).eq(6));
    assert_sat(&mut solver);
    // A wedge that is narrow at its tip.
    let (a, b) = (solver.int("a"), solver.int("b"));
    solver.assert((a * 101 - b * 100).gt(0));
    solver.assert((a * 102 - b * 101).lt(-1));
    assert_sat(&mut solver);
}

#[test]
fn whole_numbers_with_solutions_far_away() {
    let mut solver = Solver::new();
    let (x, y) = (solver.int("x"), solver.int("y"));
    // Smallest solutions of this kind of equation are about as large as its coefficients.
    solver.assert((x * 1009 - y * 9973).eq(1));
    solver.assert(x.ge(0) & y.ge(0));
    assert_sat(&mut solver);
    match solver.minimize(&[x.into()]) {
        Outcome::Sat(minimum) => {
            let value = minimum.model.number(x).to_i64().unwrap();
            assert!((0..9973).contains(&value) && value * 1009 % 9973 == 1);
        }
        other => panic!("{other:?}"),
    }
}

/// With packs of 6, 10 and 15, every number above 29 can be bought, but 29 can't.
#[test]
fn coin_problem() {
    let mut solver = Solver::new();
    let n = nonnegative(&mut solver, Sort::Int, 3);
    let total = n[0] * 6 + n[1] * 10 + n[2] * 15;
    for (amount, possible) in [(29, false), (30, true), (31, true), (59, true), (23, false)] {
        solver.push();
        solver.assert(total.eq(amount));
        assert_eq!(solver.check().is_sat(), possible, "{amount}");
        solver.pop();
    }
}

/// One more pigeon than holes, as a boolean problem.
#[test]
fn pigeons() {
    let holes = 5;
    let mut solver = Solver::new();
    let sits: Vec<Vec<_>> = (0..=holes)
        .map(|_| (0..holes).map(|_| solver.boolean("")).collect())
        .collect();
    for pigeon in &sits {
        solver.assert(Formula::or(pigeon.iter().map(|var| (*var).into())));
    }
    #[allow(clippy::needless_range_loop)]
    for hole in 0..holes {
        for a in 0..=holes {
            for b in 0..a {
                solver.assert(!sits[a][hole] | !sits[b][hole]);
            }
        }
    }
    assert_unsat(&mut solver);
}

/// The same with numbers: more different whole numbers than fit in a range.
#[test]
fn all_different() {
    for (count, possible) in [(4, true), (5, false)] {
        let mut solver = Solver::new();
        let n: Vec<Var> = (0..count)
            .map(|_| solver.declare(Sort::Int, "", Some(1.into()), Some(4.into())))
            .collect();
        for i in 0..count {
            for j in 0..i {
                solver.assert(n[i].ne(n[j]));
            }
        }
        assert_eq!(solver.check().is_sat(), possible);
    }
}

#[test]
fn extremes_and_conditionals() {
    let mut solver = Solver::new();
    let (a, b, c) = (solver.real("a"), solver.real("b"), solver.real("c"));
    let largest = solver.max([a, b, c]);
    let smallest = solver.min([a, b, c]);
    let middle = a + b + c - &largest - &smallest;
    for goal in [
        smallest.le(&middle),
        middle.le(&largest),
        a.le(&largest) & b.ge(&smallest),
        largest.eq(a) | largest.eq(b) | largest.eq(c),
    ] {
        assert!(solver.prove(&goal).is_unsat());
    }
    assert!(solver.prove(&largest.gt(&smallest)).is_sat());
    // |a - b| <= |a - c| + |c - b|
    let distance = [a - b, a - c, c - b].map(|difference| solver.abs(difference));
    assert!(
        solver
            .prove(&distance[0].le(&distance[1] + &distance[2]))
            .is_unsat()
    );
    assert!(
        solver
            .prove(&distance[0].lt(&distance[1] + &distance[2]))
            .is_sat()
    );
    // A minimum beats a maximum.
    let clamped = solver.clamp(a, b, c);
    assert!(solver.prove(&clamped.ge(b)).is_unsat());
    assert!(solver.prove(&clamped.le(c)).is_sat());
    assert!(solver.prove(&b.le(c).implies(clamped.le(c))).is_unsat());
    // Conditionals agree with implications.
    let flag = solver.boolean("flag");
    let chosen = solver.ite(flag, a, b + 1);
    let expected = Formula::from(flag).ite(chosen.eq(a), (&chosen - 1).eq(b));
    assert!(solver.prove(&expected).is_unsat());
}

#[test]
fn constants_need_no_variables() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    assert_eq!(solver.max([x + 1, x + 3, x + 2]), x + 3);
    assert_eq!(solver.min([x + 1, x + 3]), x + 1);
    assert_eq!(solver.max([2, 7, 5]), Term::from(7));
    assert_eq!(solver.clamp(5, 0, 3), Term::from(3));
    assert_eq!(solver.abs(-4), Term::from(4));
    assert_eq!(solver.ite(true, x, 0), x.into());
    let first = solver.max([x.into(), Term::zero()]);
    let count = solver.vars().numbers().len();
    assert_eq!(solver.max([x.into(), Term::zero()]), first);
    assert_eq!(solver.vars().numbers().len(), count);
}

#[test]
fn declared_bounds_count() {
    let mut solver = Solver::new();
    let n = solver.declare(Sort::Int, "n", Some(r(1, 2)), Some(r(5, 2)));
    assert!(solver.prove(&(n.eq(1) | n.eq(2))).is_unsat());
    assert_sat(&mut solver);
    // Impossible even though nothing mentions it.
    solver.declare(Sort::Int, "never", Some(r(1, 3)), Some(r(2, 3)));
    assert_unsat(&mut solver);
}

#[test]
fn variables_that_nothing_mentions_have_values() {
    let mut solver = Solver::new();
    let low = solver.declare(Sort::Int, "low", Some(r(5, 2)), None);
    let high = solver.declare(Sort::Real, "high", None, Some((-3).into()));
    let free = solver.real("free");
    let largest = solver.max([Term::from(low), high + 10]);
    let flag = solver.boolean("flag");
    let Outcome::Sat(model) = solver.check() else {
        panic!("no facts, no contradiction")
    };
    assert_eq!(model.number(low), &3.into());
    assert_eq!(model.number(high), &(-3).into());
    assert_eq!(model.number(free), &0.into());
    assert_eq!(model.eval(&largest), 7.into());
    assert!(!model.truth(flag));
}

#[test]
fn cores_name_the_facts_that_matter() {
    let mut solver = Solver::new();
    let (x, y, z) = (solver.real("x"), solver.real("y"), solver.real("z"));
    let irrelevant = solver.assert_named("z is small", z.le(3));
    let low = solver.assert_named("x is large", x.ge(10));
    solver.assert_named("one of them", x.ge(1) | z.ge(1));
    let less = solver.assert_named("y is above x", y.ge(x + 1));
    let bound = solver.assert_named("y is small", y.le(5));
    solver.assert_named("y is smaller", y.le(10));
    let Outcome::Unsat(proof) = solver.check() else {
        panic!("they contradict each other")
    };
    let names = solver.unsat_core(&proof);
    assert!(
        names.contains(&"x is large")
            && names.contains(&"y is above x")
            && !names.contains(&"z is small")
    );
    let core = solver.minimal_core(&proof);
    assert_eq!(core.len(), 3);
    assert!(core.contains(&low) && core.contains(&less) && !core.contains(&irrelevant));
    assert!(core.contains(&bound) || core.iter().any(|fact| solver.name(*fact) == "y is smaller"));
    assert_eq!(solver.name(low), "x is large");
}

#[test]
fn minima() {
    let mut solver = Solver::new();
    let (x, y) = (solver.real("x"), solver.real("y"));
    let n = solver.int("n");
    solver.assert(x.gt(2) | x.ge(7));
    solver.assert(y.ge(10 - x));
    solver.assert((n * 2).ge(7));
    let Outcome::Sat(minimum) = solver.minimize(&[n.into(), x.into(), y.into(), 5.into()]) else {
        panic!("there are solutions")
    };
    let model = &minimum.model;
    assert_eq!(minimum.best[0], Best::Reached(4.into()));
    assert_eq!(minimum.best[1], Best::Approached(2.into()));
    assert_eq!(minimum.best[3], Best::Reached(5.into()));
    assert!(*model.number(x) > 2.into() && *model.number(x) <= 3.into());
    // The best `y` for the `x` that was chosen.
    assert_eq!(model.eval(&(x + y)), 10.into());

    let unbounded = solver.minimize(&[-x, y.into()]);
    let Outcome::Sat(unbounded) = unbounded else {
        panic!("there are solutions")
    };
    assert_eq!(unbounded.best[0], Best::Unbounded);

    solver.assert(n.le(3));
    assert!(solver.minimize(&[x.into()]).is_unsat());
}

/// The smallest solution isn't in the part of the search space that is found first.
#[test]
fn minima_across_cases() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    let n = solver.int("n");
    solver.assert(Formula::or((1..20).map(|i| x.ge(100 - i * 3) & n.eq(i))));
    solver.assert(x.ge(n * 2 + 10));
    let Outcome::Sat(minimum) = solver.minimize(&[x + n]) else {
        panic!("there are solutions")
    };
    // x >= max(100 - 3n, 2n + 10), so the best is n = 18, x = 46.
    assert_eq!(minimum.best, [Best::Reached(64.into())]);
}

/// The best real value for some whole numbers isn't the best one, but steps towards that must not get ever smaller.
#[test]
fn minima_with_strict_limits_and_whole_numbers() {
    let mut solver = Solver::new();
    let (x, n) = (solver.real("x"), solver.int("n"));
    solver.assert(n.ge(-5) & n.le(5));
    solver.assert((x * 3 - n * 2).gt(1));
    solver.assert((x * 7 + n * 5).gt(2));
    let Outcome::Sat(minimum) = solver.minimize(&[x.into()]) else {
        panic!("there are solutions")
    };
    // For n = 0 the limits are 1/3 and 2/7, for n = -1 they are -1/3 and 1.
    assert_eq!(minimum.best, [Best::Approached(r(1, 3))]);
    assert_eq!(minimum.model.number(n), &0.into());
}

#[test]
fn minima_far_from_the_first_solution() {
    let mut solver = Solver::new();
    let bounded =
        |solver: &mut Solver| solver.declare(Sort::Int, "", Some(0.into()), Some(1_000_000.into()));
    let (n, m, k) = (
        bounded(&mut solver),
        bounded(&mut solver),
        bounded(&mut solver),
    );
    solver.assert((n * 7 + m * 3).eq(k * 11 + 5));
    solver.assert((n + m + k).ge(1000));
    solver.assert((n * 5 - m * 2).ge(777));
    let Outcome::Sat(minimum) = solver.minimize(&[n * 3 + m * 2 + k * 4]) else {
        panic!("there are solutions")
    };
    assert!(
        matches!(minimum.best[0], Best::Reached(_)),
        "{:?}",
        minimum.best
    );
}

#[test]
fn counterexamples_are_small() {
    let mut solver = Solver::new();
    let width = solver.declare(Sort::Real, "width", Some(320.into()), Some(7680.into()));
    let count = solver.declare(Sort::Int, "count", Some(0.into()), None);
    let label = solver.declare(Sort::Real, "label", Some(0.into()), None);
    // Rows of 40 with a label in front stay inside only if there are few of them.
    let goal = (label + count * 40).le(width - 32);
    let Outcome::Sat(smallest) =
        solver.prove_or_minimize(&goal, &[width.into(), count.into(), label.into()])
    else {
        panic!("too many rows don't fit")
    };
    assert_eq!(smallest.best[0], Best::Reached(320.into()));
    assert_eq!(smallest.best[1], Best::Reached(0.into()));
    assert_eq!(smallest.best[2], Best::Approached(288.into()));
    assert!(solver.facts().is_empty());
}

/// The table has a cell for each pair of a number and a condition. This one would need 640 MB for each scope.
#[test]
fn a_problem_that_is_too_large_is_given_up() {
    let mut solver = Solver::new();
    solver.set_step_limit(u64::MAX);
    let n = nonnegative(&mut solver, Sort::Real, 5000);
    for two in n.windows(2) {
        solver.assert((two[0] * 1 + two[1] * 1).ge(1));
    }
    let answer = solver.check();
    assert!(matches!(answer, Outcome::Unknown(Reason::StepLimit)));
    // One that is small enough has an answer.
    let mut solver = Solver::new();
    let n = nonnegative(&mut solver, Sort::Real, 500);
    for two in n.windows(2) {
        solver.assert((two[0] * 1 + two[1] * 1).ge(1));
    }
    assert!(solver.check().is_sat());
}

#[test]
fn the_step_limit_is_respected() {
    let build = |limit: u64| {
        let mut solver = Solver::new();
        solver.set_step_limit(limit);
        // Has no solution, but only far more branches than this would show it.
        let n = nonnegative(&mut solver, Sort::Int, 6);
        let factors = [12228, 36679, 36682, 48908, 61139, 73365];
        let sum: Term = n
            .iter()
            .zip(factors)
            .map(|(var, factor)| *var * factor)
            .sum();
        solver.assert(sum.eq(89_716_838));
        solver.check()
    };
    for limit in [1, 1000, 100_000] {
        assert!(matches!(build(limit), Outcome::Unknown(Reason::StepLimit)));
    }
}

/// Without bounds, branching could go on forever.
#[test]
fn the_fact_limit_is_respected() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    let y = solver.real("y");
    solver.assert(x.ge(0));
    solver.assert(y.ge(x));
    let goal = y.ge(0);
    // With its negation, that makes three.
    solver.set_fact_limit(2);
    assert!(matches!(
        solver.prove(&goal),
        Outcome::Unknown(Reason::FactLimit)
    ));
    assert!(solver.check().is_sat());
    solver.set_fact_limit(1);
    assert!(solver.prove_near(&goal, 1000).is_none());
    assert!(solver.prove_beside(&goal, 1000).is_none());
    solver.set_fact_limit(3);
    assert!(solver.prove(&goal).is_unsat());
    assert!(solver.prove_near(&goal, 1000).is_some());
}

#[test]
fn unbounded_searches_end() {
    let mut solver = Solver::new();
    solver.set_step_limit(200_000);
    let (x, y, z) = (solver.int("x"), solver.int("y"), solver.int("z"));
    // A thin slanted strip, with and without whole points.
    solver.assert((x * 3 - y * 3 + z * 3).gt(1));
    solver.assert((x * 3 - y * 3 + z * 3).lt(3));
    assert!(!solver.check().is_sat());
}

#[test]
fn scopes_nest() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    solver.assert(x.ge(0));
    solver.push();
    let second: Fact = solver.assert(x.le(-1));
    assert_eq!(second.index(), 1);
    assert_unsat(&mut solver);
    solver.push();
    // Still contradictory further in.
    assert_unsat(&mut solver);
    solver.pop();
    solver.pop();
    assert_eq!(solver.facts().len(), 1);
    assert_sat(&mut solver);
    solver.push();
    solver.assert(x.le(5));
    solver.push();
    solver.assert(x.ge(5));
    assert_sat(&mut solver);
    solver.assert(x.ne(5));
    assert_unsat(&mut solver);
    solver.pop();
    assert!(solver.prove(&x.le(5)).is_unsat());
    solver.pop();
    assert!(solver.prove(&x.le(5)).is_sat());
}

/// Shared parts are encoded once, so formulas that would be huge when written out are no problem.
#[test]
fn shared_parts_stay_shared() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    let mut formula = x.ge(1);
    for i in 0..60 {
        let flag = solver.boolean("");
        let same = formula.clone();
        formula = (&formula & Formula::from(flag) | formula.iff(x.ge(i))) & same;
    }
    solver.assert(&formula);
    solver.assert(x.lt(1));
    assert_unsat(&mut solver);
}

/// The same where conditions flow into the one around them: each part is there once, and says all that it said.
#[test]
fn parts_are_joined_once() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    let (mut all, mut one, mut under) = (x.ge(1), x.ge(1), x.ge(1));
    for i in 2..64 {
        let [a, b] = [(); 2].map(|()| Formula::from(solver.boolean("")));
        all = (&all & x.ge(i)) & (&all & &a);
        one = (&one | x.ge(i)) | (&one | &b);
        // Nothing is joined here, because the `and` is inside of a `not`.
        under = !(!(&under | &a) & !(&under | &b));
    }
    let Formula::And(parts) = &all else {
        panic!("{all:?}")
    };
    assert_eq!(parts.len(), 1 + 2 * 62);
    let Formula::Or(parts) = &one else {
        panic!("{one:?}")
    };
    assert_eq!(parts.len(), 1 + 2 * 62);
    assert!(solver.prove(&all.clone().implies(x.ge(63))).is_unsat());
    assert!(solver.prove(&all.implies(x.ge(64))).is_sat());
    solver.assert(&one);
    solver.assert(&under);
    assert!(solver.prove(&x.ge(1)).is_sat());
    solver.assert(x.lt(1));
    assert!(solver.check().is_sat());
}

/// An `And` and an `Or` can be made from the same list.
#[test]
fn the_same_parts_can_mean_two_things() {
    let mut solver = Solver::new();
    let (a, b) = (solver.boolean("a"), solver.boolean("b"));
    let parts: std::sync::Arc<[Formula]> = [a.into(), b.into()].into();
    let (all, any) = (Formula::And(parts.clone()), Formula::Or(parts));
    let first = solver.ite(all.clone(), 1, 2);
    let second = solver.ite(any.clone(), 1, 2);
    solver.assert(a);
    solver.assert(!b);
    assert!(solver.prove(&first.eq(&second)).is_sat());
    assert!(solver.prove(&(first.eq(2) & second.eq(1))).is_unsat());
    let Outcome::Sat(model) = solver.check() else {
        panic!("`a` without `b`")
    };
    assert!(!model.holds(&all.iff(any)));
}

/// The largest limit is as good as none, also for the second question.
#[test]
fn steps_can_be_without_a_limit() {
    let mut solver = Solver::new();
    solver.set_step_limit(u64::MAX);
    // `prove_near` goes from newer variables to older ones.
    let (y, x) = (solver.real("y"), solver.real("x"));
    solver.assert(x.ge(y));
    solver.assert(y.ge(1));
    for _ in 0..3 {
        assert_sat(&mut solver);
        assert!(solver.prove(&x.ge(1)).is_unsat());
        for steps in [1_000, u64::MAX] {
            assert!(solver.prove_near(&x.ge(1), steps).is_some());
        }
        assert!(solver.prove_or_minimize(&x.ge(2), &[x.into()]).is_sat());
    }
}

#[test]
fn facts_that_are_constant() {
    let mut solver = Solver::new();
    solver.assert(true);
    assert_sat(&mut solver);
    solver.assert_named("no", false);
    let Outcome::Unsat(proof) = solver.check() else {
        panic!("false doesn't hold")
    };
    assert_eq!(solver.unsat_core(&proof), ["no"]);
}

/// A model has no values for what is made afterwards, and says so.
#[test]
fn models_know_what_they_are_about() {
    let mut solver = Solver::new();
    let (x, flag) = (
        Term::from(solver.real("x")),
        Formula::from(solver.boolean("flag")),
    );
    solver.assert(x.ge(1) & &flag);
    let Outcome::Sat(model) = solver.check() else {
        panic!("a case")
    };
    let before = !(x.lt(2) | flag.clone().iff(x.ge(5)));
    assert!(model.knows(&(&x + 1)) && model.knows_all_of(&before));
    let (later, other) = (
        Term::from(solver.real("y")),
        Formula::from(solver.boolean("other")),
    );
    assert!(!model.knows(&(&x + &later)) && model.knows(&3.into()));
    for formula in [&before & &other, !later.ge(1), before.iff(other)] {
        assert!(!model.knows_all_of(&formula), "{formula:?}");
    }
}

/// Each has the one before it twice, which would be too many parts for any memory.
#[test]
fn parts_that_come_twice_are_there_once() {
    let mut solver = Solver::new();
    let x = solver.real("x");
    let (mut all, mut any) = (Formula::TRUE, Formula::FALSE);
    for i in 0..60 {
        all = all.clone() & all & x.ge(i);
        any = any.clone() | any | x.lt(-i);
    }
    solver.assert(all);
    assert!(solver.prove(&x.ge(59)).is_unsat());
    assert!(solver.prove(&any).is_sat());
}

/// Goals can be decided on several threads.
#[test]
fn solvers_can_be_sent() {
    fn assert_send<T: Send + Sync>() {}
    assert_send::<Solver>();
    assert_send::<Outcome>();
}
