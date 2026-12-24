//! Questions about code alone, by hand and for random functions.

#![allow(missing_docs)]

#[path = "../../mosaic_ir/tests/common/mod.rs"]
#[allow(unused_imports)]
mod common;
mod small;

use std::time::{Duration, Instant};

use mosaic_ir::{ExprKind, FuncBody, FuncId, Program, StmtKind, Ty, TyId, TypeTable};
use mosaic_prove::answer::{Refutation, Shown, Verdict};
use mosaic_prove::prove::{Prover, Question};

use common::{
    generate,
    reference::{self, Outcome, V},
};

const SOURCE: &str = include_str!("cases/questions.mos");

/// Behind the first line of a function: the answer, and the values of an example.
fn expected(name: &str) -> (String, Vec<String>) {
    let start = format!("func {name}(");
    let line = SOURCE.lines().find(|line| line.starts_with(&start));
    let line = line.unwrap_or_else(|| panic!("no {name}"));
    let mut words = line.split("  // ").nth(1).expect("an answer").split(' ');
    let answer = words.next().expect("an answer").to_string();
    (answer, words.map(String::from).collect())
}

fn check(name: &str, verdict: &Verdict) {
    let (answer, values) = expected(name);
    assert_eq!(verdict.name(), answer, "{name}: {verdict}");
    if let Some(refutation) = verdict.refutation() {
        let inputs = refutation.inputs.iter();
        let inputs: Vec<_> = inputs.map(|i| format!("{}={}", i.path, i.value)).collect();
        assert_eq!(inputs, values, "{name}");
    }
}

#[test]
fn questions_get_the_expected_answers() {
    let program = small::compile(SOURCE);
    let prover = Prover::new(&program);
    let func = |name: &str| small::func(&program, name);
    let mut slowest = (Duration::ZERO, "");
    let mut timed = |name: &'static str, ask: &dyn Fn() -> Verdict| {
        let start = Instant::now();
        let verdict = ask();
        slowest = slowest.max((start.elapsed(), name));
        check(name, &verdict);
    };
    for name in [
        "in_range",
        "even",
        "small_square",
        "square_is_large",
        "every_item",
        "finds_only_negative",
        "says_no_only_once",
        "sum_is_positive",
        "counts",
        "share",
    ] {
        timed(name, &|| prover.always(func(name)));
    }
    for (reference, name) in [
        ("average", "average_of_positive"),
        ("largest", "largest_by_steps"),
        ("lift", "lift_by_loop"),
    ] {
        timed(name, &|| prover.same(func(reference), func(name)));
    }
    println!("slowest: {slowest:?}");
}

/// The function's own statements stand for the place in a program where a value of a refined type is made: conditions around it are the
/// `bool`s that stand alone, and the rest runs before.
#[test]
fn a_question_inside_of_a_function() {
    let source = "
        func at_most(x: int, limit: int) -> bool { x > 0; limit <= 100; x <= limit; let twice = x * 2; return twice <= 200 }
        func too_strict(x: int, limit: int) -> bool { x > 0; limit <= 100; x <= limit; let twice = x * 2; return twice <= 150 }
        func stops(x: int) -> bool { x > 0; let next = x + 1; return next > 1 }
    ";
    let program = small::compile(source);
    let prover = Prover::new(&program);
    let ask = |name: &str| {
        let func = &program.funcs[small::func(&program, name)];
        let FuncBody::Expr(body) = &func.body else {
            panic!("a body")
        };
        let ExprKind::Block(stmts, end) = &body.kind else {
            panic!("a block")
        };
        let (mut given, mut before, mut goal) = (Vec::new(), Vec::new(), end.as_deref().cloned());
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Expr(e) if e.ty == TypeTable::BOOL => given.push(e.clone()),
                StmtKind::Expr(e) => goal = Some(e.clone()),
                StmtKind::Return(e) => goal.clone_from(e),
                _ => before.push(stmt.clone()),
            }
        }
        prover.question(&Question {
            locals: &func.locals,
            given: &given,
            before: &before,
            goal: &goal.expect("a goal"),
        })
    };
    assert!(ask("at_most").is_proved(), "{}", ask("at_most"));
    assert!(ask("stops").is_proved(), "{}", ask("stops"));
    let strict = ask("too_strict");
    let example = strict.refutation().unwrap_or_else(|| panic!("{strict}"));
    let x = example.inputs.iter().find(|i| i.path == "x");
    assert_eq!(x.expect("x matters").value, Shown::Number(76.0, None));
}

/// `while { left -= 1; left > 0 } {}`: the last round changes something too, although its body doesn't run.
#[test]
fn a_condition_that_changes_something() {
    use mosaic_ir::builder::*;
    let ask = |limit: i32| {
        let mut b = Builder::new();
        let asks = b.func("asks", &[("n", TypeTable::INT)], TypeTable::BOOL, |b| {
            let start = if_else(lt(b.param(0), int(0)), int(0), b.param(0));
            let (left, first) = b.var("left", start);
            let next = assign(left, sub(b.get(left), int(1)));
            let goes_on = block(vec![next], lt(int(0), b.get(left)));
            let rounds = while_loop(goes_on, Vec::new());
            block(vec![first, rounds], lt(b.get(left), int(limit)))
        });
        Prover::new(&b.finish()).always(asks)
    };
    let at_most_zero = ask(1);
    assert!(at_most_zero.is_proved(), "{at_most_zero}");
    let not_zero = ask(0);
    let example = not_zero.refutation();
    let example = example.unwrap_or_else(|| panic!("{not_zero}"));
    assert_eq!(example.inputs[0].value, Shown::Number(1.0, None));
}

/// The arguments of an example, for the evaluator that isn't the prover's. `None` for types that aren't simple.
fn arguments(program: &Program, func: FuncId, example: Option<&Refutation>) -> Option<Vec<V>> {
    let func = &program.funcs[func];
    let params = func.locals.iter_enumerated().skip(func.captures as usize);
    let params = params.take(func.params as usize);
    params
        .map(|(id, local)| {
            let path = format!("{}.{}", local.name, id.0);
            let inputs = example.iter().flat_map(|e| &e.inputs);
            let input = inputs
                .into_iter()
                .find(|i| i.path == path || i.path == local.name.as_str());
            value(program, local.ty, input.map(|i| &i.value))
        })
        .collect()
}

fn value(program: &Program, ty: TyId, shown: Option<&Shown>) -> Option<V> {
    Some(match (program.types.get(ty), shown) {
        (Ty::Bool, Some(Shown::Truth(v))) => V::Bool(*v),
        (Ty::Bool, None) => V::Bool(false),
        (Ty::Int(_), Some(Shown::Number(v, _))) => V::Int(*v as i64),
        (Ty::Int(_), None) => V::Int(0),
        (Ty::Float, Some(Shown::Number(v, _))) => V::Float(*v),
        (Ty::Float, None) => V::Float(0.0),
        (Ty::Str, Some(Shown::Text(v))) => V::Str(v.clone()),
        (Ty::Str, None) => V::Str(String::new()),
        (Ty::List(item), Some(Shown::List(items))) => {
            let items = items.iter().map(|v| value(program, *item, Some(v)));
            V::List(items.collect::<Option<_>>()?)
        }
        (Ty::List(_), None) => V::List(Vec::new()),
        _ => return None,
    })
}

fn run(program: &Program, func: FuncId, args: &[V]) -> Outcome {
    reference::Machine::new(program, None).run(func, args.to_vec())
}

/// Answers about random functions agree with what another evaluator does.
#[test]
fn random_functions_agree() {
    let seeds = std::env::var("MOSAIC_PROVE_SEEDS").ok();
    let seeds: u64 = seeds.and_then(|s| s.parse().ok()).unwrap_or(400);
    let (mut proved, mut refuted, mut unknown, mut tried) = (0, 0, 0, 0);
    for seed in 0..seeds {
        let random = generate::random(seed);
        let program = &random.program;
        let mut prover = Prover::new(program);
        prover.options.steps = 50_000;
        let pure = |id: &&FuncId| {
            let func = &program.funcs[**id];
            func.is_pure && func.reads.iter().next().is_none()
        };
        let funcs: Vec<FuncId> = random.funcs.iter().filter(pure).copied().collect();
        let signature = |id: FuncId| {
            let func = &program.funcs[id];
            let params = func.locals.iter().take(func.params as usize);
            (params.map(|l| l.ty).collect::<Vec<_>>(), func.ret)
        };
        for (i, a) in funcs.iter().enumerate() {
            let types = signature(*a).0;
            let runs = |n: u64| -> Vec<V> {
                let args = generate::arguments(seed * 1000 + n, program, &types);
                let mut machine = reference::Machine::new(program, None);
                let args = args.iter().map(|e| machine.expr(e, &mut Vec::new()));
                args.map(|v| v.unwrap_or_else(|_| panic!("constants")))
                    .collect()
            };
            if signature(*a).1 == TypeTable::BOOL {
                let verdict = prover.always(*a);
                let is_right = |args: &[V]| match run(program, *a, args) {
                    Outcome::Value(V::Bool(v)) => Some(v),
                    Outcome::TooLong => None,
                    _ => Some(false),
                };
                match &verdict {
                    Verdict::Proved(_) => {
                        proved += 1;
                        for n in 0..20 {
                            let args = runs(n);
                            assert_ne!(is_right(&args), Some(false), "seed {seed}: {args:?}");
                            tried += 1;
                        }
                    }
                    Verdict::Refuted(example) => {
                        refuted += 1;
                        if let Some(args) = arguments(program, *a, Some(example)) {
                            assert_ne!(is_right(&args), Some(true), "seed {seed}: {args:?}");
                            tried += 1;
                        }
                    }
                    Verdict::Unknown(_) => unknown += 1,
                }
            }
            for b in &funcs[i..] {
                if signature(*a) != signature(*b) {
                    continue;
                }
                let verdict = prover.same(*a, *b);
                let is_right = |args: &[V]| {
                    let (x, y) = (run(program, *a, args), run(program, *b, args));
                    match (x, y) {
                        (Outcome::Value(x), Outcome::Value(y)) => {
                            Some(x.same(&y) || is_zero(&x, &y))
                        }
                        (Outcome::TooLong, _) | (_, Outcome::TooLong) => None,
                        (Outcome::Trap(_), _) => Some(true),
                        (Outcome::Value(_), Outcome::Trap(_)) => Some(false),
                    }
                };
                match &verdict {
                    Verdict::Proved(_) => {
                        proved += 1;
                        for n in 0..20 {
                            let args = runs(n);
                            assert_ne!(is_right(&args), Some(false), "seed {seed}: {args:?}");
                            tried += 1;
                        }
                    }
                    Verdict::Refuted(example) => {
                        refuted += 1;
                        assert_ne!(a, b, "seed {seed}: a function differs from itself");
                        if let Some(args) = arguments(program, *a, Some(example)) {
                            assert_eq!(is_right(&args), Some(false), "seed {seed}: {args:?}");
                            tried += 1;
                        }
                    }
                    Verdict::Unknown(_) => unknown += 1,
                }
            }
        }
    }
    println!("{proved} proved, {refuted} refuted, {unknown} unknown, {tried} runs tried");
    assert!(proved > 0 && refuted > 0 && tried > 0);
}

/// 0.0 and -0.0 are the same number.
fn is_zero(x: &V, y: &V) -> bool {
    matches!((x, y), (V::Float(x), V::Float(y)) if x == y)
}
