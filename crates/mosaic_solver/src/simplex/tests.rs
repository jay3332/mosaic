use super::*;
use crate::testing::Random;

fn unlimited() -> Simplex {
    Simplex {
        limit: u64::MAX,
        ..Simplex::default()
    }
}

fn lit(i: u32) -> Lit {
    Lit::new(i, true)
}

fn int(value: i64) -> Delta {
    Delta::real(Rational::from(value))
}

/// Rows agree with the sums they stand for, nonbasic quantities are in bounds, and column sizes are right.
fn assert_consistent(simplex: &Simplex) {
    for (basic, parts) in simplex.definitions() {
        let mut value = Delta::default();
        for (quantity, coefficient) in parts {
            value.add_product(coefficient, &simplex.value(quantity));
        }
        assert_eq!(value, *simplex.value(basic));
    }
    for (column, quantity) in simplex.columns.iter().enumerate() {
        let value = simplex.value(*quantity);
        assert!(
            simplex
                .bound(*quantity, Side::Lower)
                .is_none_or(|bound| bound.value <= *value)
        );
        assert!(
            simplex
                .bound(*quantity, Side::Upper)
                .is_none_or(|bound| bound.value >= *value)
        );
        let cells = (0..simplex.rows.len())
            .filter(|row| !simplex.cells[row * simplex.stride + column].is_zero());
        assert_eq!(cells.count(), simplex.column_sizes[column] as usize);
    }
}

fn assert_feasible(simplex: &Simplex) {
    assert_consistent(simplex);
    for quantity in simplex.quantities() {
        let value = simplex.value(quantity);
        assert!(
            simplex
                .bound(quantity, Side::Lower)
                .is_none_or(|bound| bound.value <= *value)
        );
        assert!(
            simplex
                .bound(quantity, Side::Upper)
                .is_none_or(|bound| bound.value >= *value)
        );
    }
}

#[test]
fn explains_a_contradiction() {
    // x + y >= 4, x - y >= 0, x <= 1
    let mut simplex = unlimited();
    let (x, y) = (simplex.add_variable(), simplex.add_variable());
    let sum = simplex.add_sum(&[(x, Rational::ONE), (y, Rational::ONE)]);
    let difference = simplex.add_sum(&[(x, Rational::ONE), (y, Rational::MINUS_ONE)]);
    simplex.set_bound(sum, Side::Lower, int(4), lit(0)).unwrap();
    simplex.check().unwrap();
    simplex
        .set_bound(difference, Side::Lower, int(0), lit(1))
        .unwrap();
    simplex.check().unwrap();
    assert_feasible(&simplex);
    let mark = simplex.mark();
    assert_eq!(
        simplex
            .set_bound(x, Side::Upper, int(1), lit(2))
            .and_then(|()| simplex.check()),
        Err(Stop::Infeasible)
    );
    let mut reasons: Vec<_> = simplex.explanation.iter().map(|(lit, _)| *lit).collect();
    reasons.sort();
    assert_eq!(reasons, [lit(0), lit(1), lit(2)]);
    simplex.undo_to(mark);
    simplex.check().unwrap();
    assert_feasible(&simplex);
}

#[test]
fn a_full_table_gives_up() {
    // x + y >= 8 and x - y = 6 need a row each, of 8 cells.
    let limited = |cells| {
        let mut simplex = Simplex {
            most_cells: Some(cells),
            ..unlimited()
        };
        let (x, y) = (simplex.add_variable(), simplex.add_variable());
        let sum = simplex.add_sum(&[(x, Rational::ONE), (y, Rational::ONE)]);
        let difference = simplex.add_sum(&[(x, Rational::ONE), (y, Rational::MINUS_ONE)]);
        simplex.set_bound(sum, Side::Lower, int(8), lit(0)).unwrap();
        for side in [Side::Lower, Side::Upper] {
            simplex.set_bound(difference, side, int(6), lit(1)).unwrap();
        }
        (simplex, sum)
    };
    for cells in [0, 8, 15] {
        let (mut simplex, _) = limited(cells);
        assert_eq!(simplex.check(), Err(Stop::Limit));
        // It stays so, and nothing is forgotten.
        assert_eq!(simplex.check(), Err(Stop::Limit));
        simplex.most_cells = None;
        simplex.check().unwrap();
        assert_feasible(&simplex);
    }
    let (mut simplex, sum) = limited(16);
    simplex.check().unwrap();
    assert_feasible(&simplex);
    assert_eq!(simplex.minimize(sum, u64::MAX), Some(Lowest::Reached));
}

#[test]
fn strict_bounds_exclude_their_limit() {
    let mut simplex = unlimited();
    let x = simplex.add_variable();
    let three = Rational::from(3);
    simplex
        .set_bound(x, Side::Lower, Delta::real(three.clone()), lit(0))
        .unwrap();
    assert!(
        simplex
            .set_bound(x, Side::Upper, Delta::just_below(three.clone()), lit(1))
            .is_err()
    );
    simplex
        .set_bound(x, Side::Upper, Delta::real(three), lit(2))
        .unwrap();
    assert!(simplex.is_fixed(x));
}

/// Beale's example, on which the textbook rule cycles.
#[test]
fn minimizes_a_cycling_example() {
    let mut simplex = unlimited();
    let x: Vec<_> = (0..4).map(|_| simplex.add_variable()).collect();
    let r = Rational::new;
    let row = |simplex: &mut Simplex, c: [Rational; 4]| {
        let parts: Vec<_> = x.iter().copied().zip(c).collect();
        simplex.add_sum(&parts)
    };
    let a = row(&mut simplex, [r(1, 4), r(-60, 1), r(-1, 25), r(9, 1)]);
    let b = row(&mut simplex, [r(1, 2), r(-90, 1), r(-1, 50), r(3, 1)]);
    let goal = row(&mut simplex, [r(-3, 4), r(150, 1), r(-1, 50), r(6, 1)]);
    for x in &x {
        simplex.set_bound(*x, Side::Lower, int(0), lit(0)).unwrap();
    }
    simplex.set_bound(a, Side::Upper, int(0), lit(1)).unwrap();
    simplex.set_bound(b, Side::Upper, int(0), lit(2)).unwrap();
    simplex
        .set_bound(x[2], Side::Upper, int(1), lit(3))
        .unwrap();
    simplex.check().unwrap();
    assert_eq!(simplex.minimize(goal, u64::MAX), Some(Lowest::Reached));
    assert_eq!(*simplex.value(goal), Delta::real(r(-1, 20)));
    assert_feasible(&simplex);
    assert_eq!(simplex.minimize(goal, 0), None);
}

#[test]
fn random_walks_keep_the_tableau_consistent() {
    let mut random = Random::new(8);
    let (mut feasible, mut infeasible) = (0, 0);
    for _ in 0..300 {
        let mut simplex = unlimited();
        let mut all: Vec<Quantity> = (0..5).map(|_| simplex.add_variable()).collect();
        let mut marks = Vec::new();
        for i in 0..60 {
            let pick = |random: &mut Random, all: &[Quantity]| {
                all[random.below(all.len() as u64) as usize]
            };
            match random.below(8) {
                0 if all.len() < 20 => {
                    let parts: Vec<_> = (0..3)
                        .map(|_| {
                            (
                                pick(&mut random, &all[..5]),
                                Rational::new(random.between(-3, 3), 2),
                            )
                        })
                        .collect();
                    all.push(simplex.add_sum(&parts));
                }
                1 => marks.push(simplex.mark()),
                2 => {
                    if let Some(mark) = marks.pop() {
                        simplex.undo_to(mark);
                    }
                }
                3 if simplex.check().is_ok() => {
                    let goal = pick(&mut random, &all);
                    let before = simplex.value(goal).into_owned();
                    simplex.minimize(goal, u64::MAX);
                    assert!(*simplex.value(goal) <= before);
                    assert_feasible(&simplex);
                }
                _ => {
                    let mark = simplex.mark();
                    let side = if random.below(2) == 0 {
                        Side::Lower
                    } else {
                        Side::Upper
                    };
                    let quantity = pick(&mut random, &all);
                    let value = int(random.between(-4, 4));
                    let result = simplex
                        .set_bound(quantity, side, value, lit(i))
                        .and_then(|()| simplex.check());
                    if result.is_ok() {
                        assert_feasible(&simplex);
                        feasible += 1;
                    } else {
                        infeasible += 1;
                        simplex.undo_to(mark);
                    }
                }
            }
            assert_consistent(&simplex);
        }
    }
    assert!(
        feasible > 1000 && infeasible > 1000,
        "{feasible} {infeasible}"
    );
}
