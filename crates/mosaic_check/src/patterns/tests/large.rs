//! Matches with thousands of arms.

use std::time::Instant;

use super::random::Random;
use super::*;

fn at() -> Span {
    Span::new(FileId(0), 0, 0)
}

fn timed(name: &str, types: &mut Types, ty: Ty, arms: &[Arm]) -> Coverage {
    let start = Instant::now();
    let coverage = check(types, ty, arms);
    let time = start.elapsed();
    println!("{name}: {} arms in {time:?}", arms.len());
    assert!(time.as_secs() < 30, "{name} took {time:?}");
    coverage
}

fn arm(kind: PatKind) -> Arm {
    Arm {
        pattern: Pat::new(at(), kind),
        guarded: false,
    }
}

#[test]
fn thousands_of_literals() {
    let mut types = types();
    let mut arms: Vec<Arm> = (0..5000).map(|i| arm(PatKind::Whole(i * 2))).collect();
    let coverage = timed("whole numbers", &mut types, INT, &arms);
    assert_eq!(coverage.missing[0].example, "1");
    arms.push(arm(PatKind::Any));
    assert_eq!(
        timed("with a rest", &mut types, INT, &arms),
        Coverage::default()
    );
    let arms: Vec<Arm> = (0..5000)
        .map(|i| arm(PatKind::Literal(format!("\"{i}\"").as_str().into())))
        .collect();
    let coverage = timed("texts", &mut types, TEXT, &arms);
    assert_eq!(coverage.missing.len(), 1);
    let all = (0..3000)
        .map(|i| Pat::new(at(), PatKind::Whole(i)))
        .collect();
    let coverage = timed("alternatives", &mut types, INT, &[arm(PatKind::Or(all))]);
    assert!(coverage.unreachable.is_empty());
}

#[test]
fn tuples_with_many_parts() {
    // One arm for each part that is true, or false, and everything else.
    for parts in [8, 16, 40] {
        let mut types = Types(vec![Def::Bool, Def::Tuple(vec![0; parts])]);
        let mut arms = Vec::new();
        for value in [true, false] {
            for i in 0..parts {
                let pattern = (0..parts).map(|j| {
                    let kind = if i == j {
                        PatKind::Bool(value)
                    } else {
                        PatKind::Any
                    };
                    Pat::new(at(), kind)
                });
                arms.push(arm(PatKind::Tuple(pattern.collect())));
            }
        }
        let coverage = timed("one at a time", &mut types, 1, &arms);
        assert_eq!(coverage.missing, []);
        assert_eq!(coverage.unreachable.len(), parts - 1);
    }
}

#[test]
fn every_pair_of_a_large_enum() {
    let names: Vec<&'static str> = (0..60).map(|i| &*format!("c{i}").leak()).collect();
    let cases = names.iter().map(|name| (*name, vec![])).collect();
    let mut types = Types(vec![Def::Enum(cases), Def::Tuple(vec![0, 0])]);
    let mut arms = Vec::new();
    for a in 0..60 {
        for b in 0..60 {
            if (a, b) != (31, 7) {
                let parts = [a, b].map(|case| Pat::new(at(), PatKind::Case(case, None)));
                arms.push(arm(PatKind::Tuple(parts.to_vec())));
            }
        }
    }
    let coverage = timed("a table", &mut types, 1, &arms);
    let missing: Vec<&str> = coverage.missing.iter().map(|one| &*one.pattern).collect();
    assert_eq!(missing, ["(.c31, .c7)"]);
}

#[test]
fn what_would_take_forever_is_cut_off() {
    // Random clauses with three parts out of 60: the question is whether a formula can be satisfied.
    let mut types = Types(vec![Def::Bool, Def::Tuple(vec![0; 60])]);
    let mut random = Random(7);
    let arms: Vec<Arm> = (0..400)
        .map(|_| {
            let mut parts = vec![Pat::new(at(), PatKind::Any); 60];
            for _ in 0..3 {
                let part = random.below(60);
                parts[part].kind = PatKind::Bool(random.below(2) == 0);
            }
            arm(PatKind::Tuple(parts))
        })
        .collect();
    let coverage = timed("clauses", &mut types, 1, &arms);
    assert!(!coverage.missing.is_empty());
}
