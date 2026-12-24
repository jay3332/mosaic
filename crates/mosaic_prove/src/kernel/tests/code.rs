//! Running code: against the evaluator of `mosaic_ir`'s tests, and for all inputs at once against one by one.

#[path = "../../../../mosaic_ir/tests/common/mod.rs"]
#[allow(dead_code, unused_imports, missing_docs, clippy::all)]
mod common;

use mosaic_ir::visit::each_expr_mut;
use mosaic_ir::{Expr, FuncBody, FuncId, Program, TyId, Verify};

use super::super::domain::Domain;
use super::super::graph::Graph;
use super::super::op::Scalar;
use super::super::sample::{self, Random};
use super::super::trace::{Limits, Traced, Tracer};
use super::super::value::Value;
use super::super::{Outcome as Answer, Ran};
use crate::prove::Prover;
use common::generate;
use common::reference::{Machine, Outcome, V};

/// For one input, with less patience for long loops.
const SHORT: Limits = Limits {
    steps: 50_000,
    ..Limits::ONE
};

/// A value of the evaluator as one of these. `None` for functions.
fn value(g: &mut Graph, program: &Program, ty: TyId, v: &V) -> Option<Value> {
    use mosaic_ir::Ty;
    Some(match (v, program.types.get(ty)) {
        (V::Void, _) => Value::Void,
        (V::Bool(v), _) => Value::Num(g.truth(*v)),
        (V::Int(v), _) => Value::Num(g.int(i128::from(*v))),
        (V::Float(v), _) => Value::Num(g.real(*v)),
        (V::Str(v), _) => Value::text(v),
        (V::Parts(parts), Ty::Struct(id, _)) => {
            let fields = program.structs[*id].fields.iter().zip(parts);
            let parts: Option<Vec<_>> = fields.map(|(f, v)| value(g, program, f.ty, v)).collect();
            Value::parts(parts?)
        }
        (V::Parts(parts), Ty::Tuple(types)) => {
            let parts = types.iter().zip(parts);
            let parts: Option<Vec<_>> = parts.map(|(ty, v)| value(g, program, *ty, v)).collect();
            Value::parts(parts?)
        }
        (V::Variant(case, parts), Ty::Enum(id, _)) => {
            let cases = &program.enums[*id].cases;
            let types = cases[*case as usize].payload.iter().zip(parts);
            let parts: Option<Vec<_>> = types
                .map(|((_, ty), v)| value(g, program, *ty, v))
                .collect();
            Value::case(g, cases.len(), *case, parts?)
        }
        (V::None, _) => Value::none(g),
        (V::Some(v), Ty::Optional(ty)) => {
            let inner = value(g, program, *ty, v)?;
            Value::some(g, inner)
        }
        (V::List(items), Ty::List(ty)) => {
            let items: Option<Vec<_>> = items.iter().map(|v| value(g, program, *ty, v)).collect();
            Value::list(items?)
        }
        _ => return None,
    })
}

fn params(program: &Program, func: FuncId) -> Vec<TyId> {
    let func = &program.funcs[func];
    let params = func.locals.iter().take(func.params as usize);
    params.map(|p| p.ty).collect()
}

fn pure(random: &generate::Random) -> Vec<FuncId> {
    let is_pure = |id: &&FuncId| {
        let func = &random.program.funcs[**id];
        func.is_pure && func.reads.iter().next().is_none()
    };
    random.funcs.iter().filter(is_pure).copied().collect()
}

/// Whether a run ended as another evaluator says. `None` if this one gave up.
fn is_right(
    tracer: &mut Tracer<'_>,
    traced: &Traced,
    ret: TyId,
    expected: &Outcome,
) -> Option<bool> {
    let program = tracer.program;
    let g = &mut tracer.g;
    if !g.is_false(traced.open) {
        return None;
    }
    let is_stopped = g.is_true(traced.stopped);
    Some(match expected {
        Outcome::TooLong => return None,
        Outcome::Trap(span) => is_stopped && traced.stops.iter().any(|stop| stop.span == *span),
        Outcome::Value(expected) => {
            let Some(expected) = value(g, program, ret, expected) else {
                return None;
            };
            let same = traced
                .value
                .as_ref()
                .and_then(|v| v.is_same(g, &expected).ok());
            !is_stopped && same.is_some_and(|same| g.is_true(same))
        }
    })
}

#[test]
fn single_runs_are_like_those_of_another_evaluator() {
    let (mut same, mut stopped, mut unknown) = (0, 0, 0);
    let mut gaps = std::collections::BTreeMap::new();
    for seed in 0..super::seeds(400) {
        let random = generate::random(seed);
        let program = &random.program;
        for func in pure(&random) {
            let types = params(program, func);
            for n in 0..6 {
                let args: Vec<Expr> = generate::arguments(seed * 1000 + n, program, &types);
                let mut machine = Machine::new(program, None);
                let args: Vec<V> = args
                    .iter()
                    .map(|e| machine.expr(e, &mut Vec::new()).expect("constants"))
                    .collect();
                let expected = Machine::new(program, None).run(func, args.clone());
                let mut tracer = Tracer::new(program, Graph::default(), SHORT);
                let known: Option<Vec<Value>> = types
                    .iter()
                    .zip(&args)
                    .map(|(ty, v)| value(&mut tracer.g, program, *ty, v))
                    .collect();
                let Some(known) = known else { continue };
                let traced = tracer.run(func, known);
                match is_right(&mut tracer, &traced, program.funcs[func].ret, &expected) {
                    Some(true) if matches!(expected, Outcome::Trap(_)) => stopped += 1,
                    Some(true) => same += 1,
                    Some(false) => panic!(
                        "seed {seed}, {} for {args:?}: {expected:?}, not {:?} {:?}\n{}",
                        program.funcs[func].name,
                        traced.value,
                        traced.stops,
                        mosaic_ir::print::func(program, func)
                    ),
                    None => {
                        unknown += 1;
                        for gap in traced.gaps {
                            *gaps.entry(gap.what.to_string()).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }
    println!("{same} the same, {stopped} stopped, {unknown} not followed: {gaps:?}");
    assert!(same > 0 && stopped > 0);
}

/// What the graph of all inputs says about some of them is what a run for each gives.
#[test]
fn all_inputs_at_once_are_like_one_by_one() {
    let (mut checked, mut open_count, mut stops) = (0, 0, 0);
    for seed in 0..super::seeds(400) {
        let random = generate::random(seed);
        let program = &random.program;
        for func in pure(&random) {
            let Ok(shapes) = Domain::new(program, params(program, func)).shapes() else {
                continue;
            };
            for mut shape in shapes {
                let traced = shape.tracer.run(func, shape.args.clone());
                let mut numbers = Random::new(seed);
                let columns = sample::inputs(&shape.leaves, 40, &mut numbers);
                let rows = columns.first().map_or(1, Vec::len);
                for row in 0..rows {
                    let input: Vec<Scalar> = columns.iter().map(|c| c[row]).collect();
                    let known = shape
                        .tracer
                        .g
                        .evaluate(&[traced.open, traced.stopped], &input);
                    if known[0].int() != 0 {
                        open_count += 1;
                        continue;
                    }
                    let mut tracer = Tracer::new(program, Graph::default(), SHORT);
                    let args = shape.args(&mut tracer.g, &input);
                    let one = tracer.run(func, args);
                    if !tracer.g.is_false(one.open) {
                        continue;
                    }
                    let name = program.funcs[func].name;
                    let is_stopped = known[1].int() != 0;
                    assert_eq!(
                        is_stopped,
                        tracer.g.is_true(one.stopped),
                        "seed {seed}, {name} for {input:?}"
                    );
                    checked += 1;
                    if is_stopped {
                        stops += 1;
                        // The first of the ways to stop that hold is where it stops.
                        let whens: Vec<_> = traced.stops.iter().map(|stop| stop.when).collect();
                        let whens = shape.tracer.g.evaluate(&whens, &input);
                        let at = whens.iter().position(|when| when.int() != 0);
                        let span = at.map(|at| traced.stops[at].span);
                        assert_eq!(
                            span,
                            one.stops.first().map(|s| s.span),
                            "seed {seed}, {name} for {input:?}"
                        );
                        continue;
                    }
                    let (Some(all), Some(one)) = (&traced.value, &one.value) else {
                        panic!("seed {seed}, {name}: no value")
                    };
                    compare(
                        &shape.tracer.g,
                        all,
                        &tracer.g,
                        one,
                        &input,
                        &format!("seed {seed}, {name} for {input:?}"),
                    );
                }
            }
        }
    }
    println!("{checked} checked, {open_count} open, {stops} stopped");
    assert!(checked > 0 && stops > 0);
}

fn compare(g: &Graph, all: &Value, one_g: &Graph, one: &Value, input: &[Scalar], what: &str) {
    match (all, one) {
        (Value::Num(a), Value::Num(b)) => {
            let a = g.evaluate(&[*a], input)[0];
            let b = one_g
                .constant(*b)
                .expect("a run on constants gives constants");
            assert!(a.is_same(b), "{what}: {a:?}, not {b:?}");
        }
        (Value::Parts(a), Value::Parts(b)) | (Value::List(a), Value::List(b)) => {
            assert_eq!(a.len(), b.len(), "{what}");
            for (a, b) in a.iter().zip(b.iter()) {
                compare(g, a, one_g, b, input, what);
            }
        }
        (Value::Str(a), Value::Str(b)) => assert_eq!(a, b, "{what}"),
        (Value::Option(a, x), Value::Option(b, y)) => {
            let a = g.evaluate(&[*a], input)[0].int() != 0;
            assert_eq!(a, one_g.is_true(*b), "{what}");
            if a {
                let (Some(x), Some(y)) = (x, y) else {
                    panic!("{what}: nothing inside")
                };
                compare(g, x, one_g, y, input, what);
            }
        }
        (Value::Case(a, x), Value::Case(b, y)) => {
            let a = g.evaluate(&[*a], input)[0].int();
            assert_eq!(Some(a), one_g.known_int(*b), "{what}");
            let parts = x[a as usize]
                .iter()
                .flatten()
                .zip(y[a as usize].iter().flatten());
            for (x, y) in parts {
                compare(g, x, one_g, y, input, what);
            }
        }
        (Value::Void, Value::Void) | (Value::Func(..), Value::Func(..)) => {}
        _ => panic!("{what}: {all:?} and {one:?}"),
    }
}

/// Changes one constant or operator, if there is one that can be.
fn mutate(expr: &mut Expr, random: &mut Random) -> bool {
    use mosaic_ir::BinaryOp::{Add, BitAnd, BitOr, BitXor, Eq, Ge, Gt, Le, Lt, Ne, Sub};
    use mosaic_ir::{Const, ExprKind};
    let change = |e: &mut Expr| match &mut e.kind {
        ExprKind::Const(Const::Int(value)) if *value > 0 => {
            *value -= 1;
            true
        }
        ExprKind::Const(Const::Bool(value)) => {
            *value = !*value;
            true
        }
        ExprKind::Binary(op, ..) => {
            let other = match *op {
                Add => Sub,
                Sub => Add,
                Lt => Le,
                Le => Lt,
                Gt => Ge,
                Ge => Gt,
                Eq => Ne,
                Ne => Eq,
                BitAnd => BitOr,
                BitOr => BitXor,
                BitXor => BitAnd,
                _ => return false,
            };
            *op = other;
            true
        }
        _ => false,
    };
    let mut places = 0;
    each_expr_mut(&mut expr.clone(), &mut |e| places += u64::from(change(e)));
    if places == 0 {
        return false;
    }
    let (chosen, mut at) = (random.below(places), 0);
    each_expr_mut(expr, &mut |e| {
        let before = e.clone();
        if change(e) {
            if at != chosen {
                *e = before;
            }
            at += 1;
        }
    });
    true
}

/// Answers about random functions and ones with a small change, against runs of the other evaluator.
#[test]
fn answers_about_random_functions_agree() {
    let (mut proved, mut refuted, mut tested, mut other) = (0, 0, 0, 0);
    for seed in 0..super::seeds(120) {
        let random = generate::random(seed);
        let mut program = random.program.clone();
        let mut numbers = Random::new(seed);
        let mut pairs = Vec::new();
        for func in pure(&random) {
            pairs.push((func, func));
            for _ in 0..4 {
                let mut changed = program.funcs[func].clone();
                if let FuncBody::Expr(body) = &mut changed.body
                    && mutate(body, &mut numbers)
                {
                    pairs.push((func, program.funcs.push(changed)));
                }
            }
        }
        let program = &program;
        let prover = Prover::new(program);
        for (n, (a, b)) in pairs.into_iter().enumerate() {
            let types = params(program, a);
            let verify = [Verify::Solver, Verify::Exhaustive, Verify::Sampled(500)];
            let answer = prover.matches(a, b, verify[n % 3]);
            match &answer {
                Answer::Proved { .. } => proved += 1,
                Answer::Tested { .. } => tested += 1,
                Answer::Refuted(difference) => {
                    refuted += 1;
                    assert_ne!(
                        a, b,
                        "seed {seed}: a function differs from itself: {answer}"
                    );
                    assert_ne!(difference.expected, difference.found, "seed {seed}");
                    let is_stop = |ran: &Ran| matches!(ran, Ran::Stops { .. });
                    let (x, y) = (&difference.expected, &difference.found);
                    assert!(!(is_stop(x) && is_stop(y)), "seed {seed}: {answer}");
                }
                other_answer => {
                    other += 1;
                    if std::env::var("MOSAIC_PROVE_SHOW").is_ok() {
                        println!("{other_answer}");
                    }
                }
            }
            if !matches!(answer, Answer::Proved { .. }) {
                continue;
            }
            for n in 0..40 {
                let args = generate::arguments(seed * 1000 + n, program, &types);
                let mut machine = Machine::new(program, None);
                let args: Vec<V> = args
                    .iter()
                    .map(|e| machine.expr(e, &mut Vec::new()).expect("constants"))
                    .collect();
                let [x, y] = [a, b].map(|f| Machine::new(program, None).run(f, args.clone()));
                let is_same = match (&x, &y) {
                    (Outcome::Value(x), Outcome::Value(y)) => x.same(y),
                    (Outcome::Trap(_), Outcome::Trap(_)) => true,
                    (Outcome::TooLong, _) | (_, Outcome::TooLong) => true,
                    _ => false,
                };
                assert!(
                    is_same,
                    "seed {seed}: {answer}, but {x:?} and {y:?} for {args:?}"
                );
            }
        }
    }
    println!("{proved} proved, {refuted} refuted, {tested} tested, {other} other");
    assert!(proved > 0 && refuted > 0);
}
