//! The examples of the specification, then random questions against evaluation and against Z3.

mod random;
mod z3;

use mosaic_ir::types::IntTy;

use super::term::LONG;
use super::*;

const INT: Kind = Kind::Int(IntTy::I32);

/// Writing questions shortly.
struct Place {
    terms: Terms,
    facts: Facts,
}

impl Place {
    fn new() -> Self {
        Self {
            terms: Terms::new(),
            facts: Facts::new(),
        }
    }

    fn name(&mut self, name: &str, kind: Kind) -> Term {
        self.terms.declare(name, kind, Stability::Fixed, None)
    }

    fn refined(&mut self, name: &str, of: Refinement) -> Term {
        let kind = self.terms.refinement_kind(of);
        self.terms.declare(name, kind, Stability::Fixed, Some(of))
    }

    fn compare(&mut self, a: Term, how: Compare, value: i128) -> Term {
        let value = self.terms.int(value);
        self.terms.compare(how, a, value)
    }

    fn assume(&mut self, a: Term, how: Compare, value: i128) {
        let condition = self.compare(a, how, value);
        self.facts.assume(&mut self.terms, condition);
    }

    fn follows(&mut self, a: Term, how: Compare, value: i128) -> bool {
        let condition = self.compare(a, how, value);
        follows(&mut self.terms, &self.facts, condition)
    }

    fn between(&mut self, kind: Kind, low: Option<f64>, high: Option<f64>) -> Refinement {
        let subject = self.terms.subject(kind);
        let mut condition = self.terms.bool(true);
        for (how, end) in [(Compare::Ge, low), (Compare::Le, high)] {
            if let Some(end) = end {
                let end = match kind {
                    Kind::Float => self.terms.float(end),
                    _ => self.terms.whole(end as i128, kind),
                };
                let part = self.terms.compare(how, subject, end);
                condition = self.terms.and(condition, part);
            }
        }
        self.terms.refinement(None, subject, condition)
    }

    fn fits(&mut self, value: Term, into: Refinement) -> Result<(), Box<Misfit>> {
        fits(&mut self.terms, &self.facts, value, into)
    }
}

#[test]
fn bounds_come_from_the_path() {
    let mut at = Place::new();
    let percent = at.between(INT, Some(0.0), Some(100.0));
    let n = at.name("n", INT);
    let misfit = at.fits(n, percent).unwrap_err();
    assert_eq!(misfit.verdict, Verdict::Sometimes);
    assert_eq!(misfit.known.unwrap().to_string(), "any number");
    assert_eq!(misfit.allowed.unwrap().to_string(), "0 to 100");
    assert_eq!(misfit.value, Some(Number::Whole(101)));
    assert_eq!(misfit.example, []);
    assert!(misfit.can_fit);

    at.assume(n, Compare::Ge, 0);
    let misfit = at.fits(n, percent).unwrap_err();
    assert_eq!(misfit.known.unwrap().to_string(), "at least 0");
    at.assume(n, Compare::Lt, 101);
    at.fits(n, percent).unwrap();
}

#[test]
fn a_misfit_shows_a_telling_case() {
    let mut at = Place::new();
    let percent = at.between(INT, Some(0.0), Some(100.0));
    let (a, b) = (at.refined("a", percent), at.refined("b", percent));
    let sum = at.terms.plus(a, b, INT);
    let misfit = at.fits(sum, percent).unwrap_err();
    assert_eq!(misfit.known.unwrap().to_string(), "0 to 200");
    assert_eq!(misfit.value, Some(Number::Whole(101)));
    let names: Vec<_> = misfit
        .example
        .iter()
        .map(|(term, _)| at.terms.show(*term))
        .collect();
    assert_eq!(names, ["a", "b"]);
    let total: i128 = misfit
        .example
        .iter()
        .map(|(_, number)| match number {
            Number::Whole(value) => *value,
            Number::Float(_) => unreachable!(),
        })
        .sum();
    assert_eq!(total, 101);
    assert_eq!(at.terms.show(sum), "a + b");

    let two = at.terms.int(2);
    let half = at.terms.over(sum, two, INT);
    at.fits(half, percent).unwrap();
}

#[test]
fn what_can_never_fit() {
    let mut at = Place::new();
    let percent = at.between(INT, Some(0.0), Some(100.0));
    let n = at.name("n", INT);
    at.assume(n, Compare::Gt, 100);
    let misfit = at.fits(n, percent).unwrap_err();
    assert_eq!(misfit.verdict, Verdict::Never);
    assert_eq!(misfit.known.unwrap().to_string(), "at least 101");
    // Nothing makes a constant fit.
    let constant = at.terms.int(120);
    let misfit = at.fits(constant, percent).unwrap_err();
    assert_eq!(misfit.known.unwrap().to_string(), "120");
    assert!(!misfit.can_fit);
}

#[test]
fn arithmetic_is_exact() {
    let mut at = Place::new();
    let n = at.name("n", INT);
    // The least int has no positive counterpart, so `n.abs()` can stop, but never gives a negative number.
    let abs = at.terms.abs(n);
    assert!(!at.follows(abs, Compare::Ge, 0));
    let natural = at.between(INT, Some(0.0), None);
    at.fits(abs, natural).unwrap();

    let ten = at.terms.int(10);
    let rem = at.terms.rem(n, ten, INT);
    assert!(at.follows(rem, Compare::Lt, 10));
    assert!(at.follows(rem, Compare::Gt, -10));
    assert!(!at.follows(rem, Compare::Ge, 0));
    at.assume(n, Compare::Ge, 0);
    assert!(at.follows(rem, Compare::Ge, 0));
    let tenth = at.terms.over(n, ten, INT);
    assert!(at.follows(tenth, Compare::Le, 214_748_364));
    assert!(!at.follows(tenth, Compare::Lt, 214_748_364));
}

#[test]
fn multiplication_of_names_is_not_looked_into() {
    let mut at = Place::new();
    let n = at.name("n", INT);
    let square = at.terms.times(n, n, INT);
    assert!(!at.follows(square, Compare::Ge, 0));
    at.assume(square, Compare::Lt, 50);
    // The same expression is the same value.
    assert!(at.follows(square, Compare::Lt, 51));
    // With a name that stands for a constant it is linear.
    let three = at.name("three", INT);
    let constant = at.terms.int(3);
    at.facts.set(&mut at.terms, three, constant);
    let product = at.terms.times(three, n, INT);
    at.assume(n, Compare::Lt, 5);
    // It would stop for a very negative `n`.
    assert!(!at.follows(product, Compare::Le, 12));
    at.assume(n, Compare::Ge, -5);
    assert!(at.follows(product, Compare::Le, 12));
}

#[test]
fn lengths_and_indexes() {
    let mut at = Place::new();
    let list = at.name("items", Kind::Other);
    let i = at.name("i", INT);
    let count = at.terms.count(list);
    assert!(at.follows(count, Compare::Ge, 0));
    assert!(!at.follows(count, Compare::Gt, 0));
    // for i in 0..items.count
    at.assume(i, Compare::Ge, 0);
    let below = at.terms.compare(Compare::Lt, i, count);
    at.facts.assume(&mut at.terms, below);
    assert!(at.follows(count, Compare::Gt, 0));
    let one = at.terms.int(1);
    let next = at.terms.plus(i, one, INT);
    let fits = at.terms.compare(Compare::Le, next, count);
    assert!(follows(&mut at.terms, &at.facts, fits));
    let last = at.terms.compare(Compare::Lt, next, count);
    assert!(!follows(&mut at.terms, &at.facts, last));
    assert_eq!(at.terms.show(fits), "i + 1 <= items.count");
}

#[test]
fn counts_follow_from_how_a_list_is_made() {
    let mut at = Place::new();
    let (list, n) = (at.name("items", Kind::Other), at.name("n", INT));
    let own = at.terms.count(list);
    at.assume(own, Compare::Eq, 4);
    let mut of = |name: &str, operands: &[Term]| {
        let made = at.terms.unknown(name, operands, Kind::Other, None);
        at.terms.count(made)
    };
    let both = of("List.concat", &[list, list]);
    let some = of("List.take", &[list, n]);
    let rest = of("List.drop", &[list, n]);
    let pairs = of("List.zip", &[list, list]);
    let numbers = of("[..]", &[n, n]);
    assert!(at.follows(both, Compare::Eq, 8));
    assert!(at.follows(some, Compare::Le, 4));
    assert!(!at.follows(some, Compare::Ge, 1));
    assert!(at.follows(pairs, Compare::Eq, 4));
    assert!(at.follows(numbers, Compare::Eq, 1));
    let sum = at.terms.plus(some, rest, LONG);
    assert!(at.follows(sum, Compare::Eq, 4));
    at.assume(n, Compare::Eq, 3);
    assert!(at.follows(some, Compare::Eq, 3));
    assert!(at.follows(rest, Compare::Eq, 1));
}

/// Each list has the one before it twice, so the last one has too many items for any number, and too many ways to it to go them all.
#[test]
fn counts_of_lists_that_double() {
    let mut at = Place::new();
    let mut list = at.name("items", Kind::Other);
    for _ in 0..100 {
        let operands = [list, list];
        list = at
            .terms
            .unknown("List.concat", &operands, Kind::Other, None);
    }
    let count = at.terms.count(list);
    assert!(!at.follows(count, Compare::Ge, 0));
}

#[test]
fn a_list_that_changes_keeps_what_is_known_about_its_count() {
    let mut at = Place::new();
    let list = at.name("items", Kind::Other);
    let part = at.terms.part(list).unwrap();
    let mut count = at.terms.count(list);
    let grow = |at: &mut Place, more: i128| {
        let (terms, facts) = (&mut at.terms, &mut at.facts);
        let grown = facts.resize(terms, list, &part, more != 0, |terms, count| {
            Some(terms.count_and(count, more))
        });
        if let Some(grown) = grown {
            facts.assume(terms, grown);
        }
    };
    // Nothing is known, and an item that changes says nothing new.
    grow(&mut at, 0);
    assert!(at.facts.is_empty());
    grow(&mut at, 1);
    assert!(at.follows(count, Compare::Ge, 1));
    assert!(!at.follows(count, Compare::Ge, 2));
    at.assume(count, Compare::Le, 5);
    for _ in 0..50 {
        grow(&mut at, 1);
    }
    count = at.terms.count(list);
    assert!(at.follows(count, Compare::Ge, 51));
    at.facts.forget(&at.terms, &part);
    at.assume(count, Compare::Ge, 2);
    grow(&mut at, 0);
    grow(&mut at, -1);
    assert!(at.follows(count, Compare::Ge, 1));
    assert!(!at.follows(count, Compare::Ge, 2));
}

#[test]
fn floats_know_their_order_and_nan() {
    let mut at = Place::new();
    let unit = at.between(Kind::Float, Some(0.0), Some(1.0));
    let x = at.name("x", Kind::Float);
    let (zero, one) = (at.terms.float(0.0), at.terms.float(1.0));
    let misfit = at.fits(x, unit).unwrap_err();
    assert_eq!(misfit.allowed.unwrap().to_string(), "0 to 1");
    // clamp(NaN, 0, 1) is 1.
    let clamped = at.terms.clamp(x, zero, one);
    at.fits(clamped, unit).unwrap();
    // max(NaN, 0) is NaN, which isn't at least 0.
    let positive = at.between(Kind::Float, Some(0.0), None);
    let raised = at.terms.max(x, zero);
    let misfit = at.fits(raised, positive).unwrap_err();
    assert!(matches!(misfit.value, Some(Number::Float(value)) if value.is_nan()));
    assert!(at.fits(x, positive).unwrap_err().can_fit);
    // `!(x < 0)` is true for NaN, `x >= 0` isn't.
    let below = at.terms.compare(Compare::Lt, x, zero);
    let before = at.facts.clone();
    at.facts.assume_not(&mut at.terms, below);
    assert!(at.fits(x, positive).is_err());
    at.facts = before;
    let above = at.terms.compare(Compare::Ge, x, zero);
    at.facts.assume(&mut at.terms, above);
    at.fits(x, positive).unwrap();
    // Sums of floats aren't looked into: rounding would have to be.
    let sum = at.terms.plus(x, one, Kind::Float);
    assert!(at.fits(sum, positive).is_err());
}

#[test]
fn open_ends() {
    let mut at = Place::new();
    let x = at.name("x", Kind::Float);
    let zero = at.terms.float(0.0);
    let ten = at.terms.float(10.0);
    let above = at.terms.compare(Compare::Gt, x, zero);
    let below = at.terms.compare(Compare::Le, x, ten);
    at.facts.assume(&mut at.terms, above);
    at.facts.assume(&mut at.terms, below);
    let unit = at.between(Kind::Float, Some(0.0), Some(1.0));
    let misfit = at.fits(x, unit).unwrap_err();
    assert_eq!(
        misfit.known.unwrap().to_string(),
        "more than 0 and at most 10"
    );
}

#[test]
fn whole_numbers_as_floats() {
    let mut at = Place::new();
    let n = at.name("n", INT);
    at.assume(n, Compare::Ge, 1);
    let float = at.terms.convert(n, Kind::Float);
    let positive = at.between(Kind::Float, Some(0.0), None);
    at.fits(float, positive).unwrap();
    // An int64 doesn't always survive that, so nothing is known about the result.
    let long = at.name("m", Kind::Int(IntTy::I64));
    at.assume(long, Compare::Ge, 1);
    let float = at.terms.convert(long, Kind::Float);
    assert!(at.fits(float, positive).is_err());
    assert_eq!(at.terms.show(float), "float(m)");
}

#[test]
fn facts_end_when_their_names_change() {
    let mut at = Place::new();
    let x = at.terms.declare("x", INT, Stability::Variable, None);
    let y = at.name("y", INT);
    let one = at.terms.int(1);
    at.assume(x, Compare::Ge, 0);
    at.assume(x, Compare::Lt, 10);
    let next = at.terms.plus(x, one, INT);
    at.facts.set(&mut at.terms, y, next);
    assert!(at.follows(y, Compare::Le, 10));
    assert!(at.follows(y, Compare::Ge, 1));
    // x = x + 1
    at.facts.set(&mut at.terms, x, next);
    assert!(!at.follows(x, Compare::Ge, 0));
    assert!(!at.follows(y, Compare::Ge, 1));
    // x = 5
    let five = at.terms.int(5);
    at.facts.set(&mut at.terms, x, five);
    assert!(at.follows(x, Compare::Eq, 5));
}

#[test]
fn effects_end_what_is_known_about_states() {
    let mut at = Place::new();
    let state = at.terms.declare("count", INT, Stability::State, None);
    let computed = at.terms.declare("double", INT, Stability::Derived, None);
    let variable = at.terms.declare("n", INT, Stability::Variable, None);
    for name in [state, computed, variable] {
        at.assume(name, Compare::Eq, 3);
    }
    let before = at.facts.clone();
    at.facts.effect(&at.terms);
    assert!(!at.follows(state, Compare::Eq, 3));
    assert!(!at.follows(computed, Compare::Eq, 3));
    assert!(at.follows(variable, Compare::Eq, 3));
    // Writing a state changes what is computed from it, too.
    at.facts = before;
    let four = at.terms.int(4);
    at.facts.set(&mut at.terms, state, four);
    assert!(at.follows(state, Compare::Eq, 4));
    assert!(!at.follows(computed, Compare::Eq, 3));
}

#[test]
fn paths_are_places() {
    let mut at = Place::new();
    let player = at
        .terms
        .declare("player", Kind::Other, Stability::Variable, None);
    let volume = at.terms.unknown(".volume", &[player], INT, None);
    let speed = at.terms.unknown(".speed", &[player], INT, None);
    let seven = at.terms.int(7);
    at.assume(speed, Compare::Eq, 1);
    at.facts.set(&mut at.terms, volume, seven);
    assert!(at.follows(volume, Compare::Eq, 7));
    // Another field keeps its value.
    assert!(at.follows(speed, Compare::Eq, 1));
    // But nothing is known about a value that was made of both.
    let sum = at.terms.unknown("sum", &[player], INT, None);
    at.assume(sum, Compare::Eq, 8);
    at.facts.set(&mut at.terms, volume, seven);
    assert!(!at.follows(sum, Compare::Eq, 8));
    // Nor about what a function of it gives, which is written like a field.
    let level = at.terms.unknown(".level\0Func(7)", &[player], INT, None);
    at.assume(level, Compare::Eq, 2);
    at.facts.set(&mut at.terms, volume, seven);
    assert!(!at.follows(level, Compare::Eq, 2));
    // player = other changes all fields.
    let other = at
        .terms
        .declare("other", Kind::Other, Stability::Fixed, None);
    at.facts.set(&mut at.terms, player, other);
    assert!(!at.follows(speed, Compare::Eq, 1));
    // let i = 2; rows[i] = 7 is about rows[2] too.
    let rows = at
        .terms
        .declare("rows", Kind::Other, Stability::Variable, None);
    let i = at.name("i", INT);
    let two = at.terms.int(2);
    at.facts.set(&mut at.terms, i, two);
    let item = at.terms.unknown("[]", &[rows, i], INT, None);
    at.facts.set(&mut at.terms, item, seven);
    let same = at.terms.unknown("[]", &[rows, two], INT, None);
    assert!(at.follows(same, Compare::Eq, 7));
    assert_eq!(at.terms.show(item), "rows[i]");
}

#[test]
fn branches_join() {
    let mut at = Place::new();
    let x = at.terms.declare("x", INT, Stability::Variable, None);
    let y = at.name("y", INT);
    at.assume(x, Compare::Gt, 0);
    at.assume(y, Compare::Gt, 0);
    let before = at.facts.clone();
    let mut then = before.clone();
    let five = at.terms.int(5);
    then.set(&mut at.terms, x, five);
    let other = before.clone();
    at.facts = before.clone().join(&[then, other.clone()]);
    assert!(!at.follows(x, Compare::Gt, 0));
    assert!(at.follows(y, Compare::Gt, 0));
    // The branch that leaves doesn't count.
    at.facts = before.join(&[other]);
    assert!(at.follows(x, Compare::Gt, 0));
}

#[test]
fn conditions_of_types_are_facts() {
    let mut at = Place::new();
    let percent = at.between(INT, Some(0.0), Some(100.0));
    let small = {
        let subject = at.terms.subject(INT);
        let condition = at.compare(subject, Compare::Lt, 10);
        at.terms.refinement(Some(percent), subject, condition)
    };
    let digit = at.refined("d", small);
    assert!(at.follows(digit, Compare::Ge, 0));
    assert!(at.follows(digit, Compare::Lt, 10));
    // Also for values that are only reached through others.
    let settings = at.name("settings", Kind::Other);
    let volume = at.terms.unknown(".volume", &[settings], INT, Some(percent));
    at.fits(volume, percent).unwrap();
    assert!(at.fits(volume, small).is_err());
}

#[test]
fn a_type_without_values_proves_nothing_where_it_is_not_evaluated() {
    let mut at = Place::new();
    let empty = {
        let subject = at.terms.subject(INT);
        let above = at.compare(subject, Compare::Gt, 3);
        let below = at.compare(subject, Compare::Lt, 2);
        let condition = at.terms.and(above, below);
        at.terms.refinement(None, subject, condition)
    };
    // if a && f() > 3 { … } else { here }
    let a = at.name("a", Kind::Bool);
    let call = at.terms.unknown("f", &[], INT, Some(empty));
    let above = at.compare(call, Compare::Gt, 3);
    let both = at.terms.and(a, above);
    at.facts.assume_not(&mut at.terms, both);
    let n = at.name("n", INT);
    assert!(!at.follows(n, Compare::Eq, 0));
}

#[test]
fn a_condition_that_would_stop_is_not_true() {
    let mut at = Place::new();
    // type T = int where self * 1000000 < 5
    let subject = at.terms.subject(INT);
    let million = at.terms.int(1_000_000);
    let product = at.terms.times(subject, million, INT);
    let condition = at.compare(product, Compare::Lt, 5);
    let scaled = at.terms.refinement(None, subject, condition);
    let n = at.name("n", INT);
    at.assume(n, Compare::Le, 0);
    assert!(at.fits(n, scaled).is_err());
    at.assume(n, Compare::Ge, -2147);
    at.fits(n, scaled).unwrap();
}

#[test]
fn unreachable_places_accept_everything() {
    let mut at = Place::new();
    let (n, m) = (at.name("n", INT), at.name("m", INT));
    let two = at.terms.int(2);
    let half = at.terms.rem(m, two, INT);
    // Contradicts itself only for the solver, and has nothing to do with `n`.
    let double = at.terms.times(m, two, INT);
    at.assume(half, Compare::Eq, 1);
    let one = at.terms.int(1);
    let odd = at.terms.minus(double, one, INT);
    let twice = at.terms.rem(odd, two, INT);
    at.assume(twice, Compare::Eq, 0);
    assert!(at.follows(n, Compare::Eq, 0));
}

#[test]
fn deep_expressions_are_fine() {
    let mut at = Place::new();
    let n = at.name("n", INT);
    at.assume(n, Compare::Eq, 0);
    let one = at.terms.int(1);
    let mut sum = n;
    let mut all = at.compare(n, Compare::Ge, 0);
    for _ in 0..3000 {
        sum = at.terms.plus(sum, one, INT);
        let part = at.compare(sum, Compare::Gt, 0);
        all = at.terms.and(all, part);
    }
    assert!(follows(&mut at.terms, &at.facts, all));
    assert!(at.terms.show(sum).starts_with('…'));
    // The same again where bounds aren't enough.
    let m = at.name("m", INT);
    let mut nested = at.name("b", Kind::Bool);
    for i in 0..2000 {
        let part = at.compare(m, Compare::Ne, i);
        nested = if i % 2 == 0 {
            at.terms.and(nested, part)
        } else {
            at.terms.or(nested, part)
        };
    }
    follows(&mut at.terms, &at.facts, nested);
}

#[test]
fn many_facts_are_no_problem() {
    let mut at = Place::new();
    let percent = at.between(INT, Some(0.0), Some(100.0));
    let mut names = Vec::new();
    for i in 0..2000 {
        let name = at.name(&format!("x{i}"), INT);
        at.assume(name, Compare::Ge, 0);
        at.assume(name, Compare::Le, 50);
        names.push(name);
    }
    let start = std::time::Instant::now();
    for pair in names.windows(2) {
        let sum = at.terms.plus(pair[0], pair[1], INT);
        at.fits(sum, percent).unwrap();
    }
    println!("a question among 4000 facts: {:?}", start.elapsed() / 2000);
}

#[test]
fn ranges_in_words() {
    let whole = |low: Option<i128>, high: Option<i128>| Range {
        low: low.map(Number::Whole),
        high: high.map(Number::Whole),
        ..Range::default()
    };
    assert_eq!(whole(Some(1), Some(5)).to_string(), "1 to 5");
    assert_eq!(whole(Some(5), Some(5)).to_string(), "5");
    assert_eq!(whole(Some(5), None).to_string(), "at least 5");
    assert_eq!(whole(None, Some(5)).to_string(), "at most 5");
    assert_eq!(whole(None, None).to_string(), "any number");
    let open = Range {
        low: Some(Number::Float(0.0)),
        high: Some(Number::Float(1.5)),
        above_low: true,
        below_high: true,
    };
    assert_eq!(open.to_string(), "more than 0 and less than 1.5");
}
