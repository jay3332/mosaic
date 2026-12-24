//! Running code on values that aren't known contains what the program does, for random programs.

#![allow(missing_docs)]

#[path = "../../mosaic_ir/tests/common/mod.rs"]
#[allow(unused_imports)]
mod common;

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::Idx;
use mosaic_ir::{BlockId, CellId, CellKind, CompId, FuncId, Program, TyId};
use mosaic_prove::{
    boxes::Geometry,
    exec::{IssueKind, Machine},
    math::Cx,
    scope::{Instance, Scope},
    value::Value,
};
use mosaic_solver::{Formula, Outcome as Answer, Rational};

use common::{
    generate,
    reference::{self, Outcome, V},
};

fn seeds(default: u64) -> std::ops::Range<u64> {
    let count = std::env::var("MOSAIC_PROVE_SEEDS").ok();
    let count = count.and_then(|s| s.parse().ok()).unwrap_or(default);
    let from = std::env::var("MOSAIC_PROVE_FROM").ok();
    let from = from.and_then(|s| s.parse().ok()).unwrap_or(0);
    from..from + count
}

/// The value in the form of the prover. `None` for numbers that aren't finite.
fn known(v: &V) -> Option<Value> {
    let all = |vs: &[V]| vs.iter().map(known).collect::<Option<Vec<_>>>();
    Some(match v {
        V::Void => Value::Void,
        V::Bool(b) => Value::truth(*b),
        V::Int(i) => Value::Num((*i).into()),
        V::Float(f) => Value::Num(Rational::from_f64(*f)?.into()),
        V::Str(s) => Value::string(s),
        V::Parts(parts) => Value::parts(all(parts)?),
        V::Variant(tag, parts) => Value::case(*tag, all(parts)?),
        V::None => Value::none(),
        V::Some(value) => Value::some(known(value)?),
        V::List(items) => Value::list(all(items)?),
        V::Func(..) => return None,
    })
}

fn scope(comp: CompId) -> Scope {
    let instance = Instance::new(comp, "", Rc::default());
    Scope::root(Rc::new(instance), BlockId(0))
}

fn states(program: &Program, comp: CompId) -> Vec<CellId> {
    let cells = program.comps[comp].cells.iter_enumerated();
    cells
        .filter(|(_, cell)| matches!(cell.kind, CellKind::State(_)))
        .map(|(id, _)| id)
        .collect()
}

fn params(program: &Program, func: FuncId) -> Vec<TyId> {
    let func = &program.funcs[func];
    let locals = func.locals.iter().skip(func.captures as usize);
    locals.take(func.params as usize).map(|l| l.ty).collect()
}

fn any(issues: &[mosaic_prove::exec::Issue], stops: bool) -> Formula {
    Formula::or(
        issues
            .iter()
            .filter(|i| matches!(i.kind, IssueKind::Stop(_)) == stops)
            .map(|i| i.when.clone()),
    )
}

/// What the program did is one of the things that the model allows.
fn allowed(
    m: &mut Machine<'_>,
    given: Formula,
    result: &Value,
    written: &HashMap<CellId, Value>,
    outcome: &Outcome,
    cells: &[(CellId, Option<Value>)],
) -> Option<Formula> {
    let (stops, outside) = (any(&m.issues, true), any(&m.issues, false));
    let happened = match outcome {
        Outcome::Value(v) => {
            let same = match known(v) {
                Some(v) => m.equal(result, &v),
                None if matches!(v, V::Func(..)) => Formula::TRUE,
                // The program got a number that isn't finite.
                None => Formula::FALSE,
            };
            let mut all = vec![same];
            for (cell, value) in cells {
                if let Some(ours) = written.get(cell) {
                    all.push(match value {
                        Some(value) => m.equal(ours, value),
                        None => Formula::FALSE,
                    });
                }
            }
            !stops & Formula::and(all)
        }
        Outcome::Trap(_) => stops,
        Outcome::TooLong => return None,
    };
    Some(given & (happened | outside))
}

#[test]
fn constants_give_what_the_program_gives() {
    let (mut exact, mut loose) = (0, 0);
    for seed in seeds(400) {
        let random = generate::random(seed);
        let program = &random.program;
        for (i, func) in random.funcs.iter().enumerate() {
            let args = generate::arguments(seed * 100 + i as u64, program, &params(program, *func));
            let mut reference = reference::Machine::new(program, Some(random.comp));
            let args: Vec<V> = args
                .iter()
                .map(|e| match reference.expr(e, &mut Vec::new()) {
                    Ok(v) => v,
                    Err(_) => panic!("constants"),
                })
                .collect();
            let Some(ours) = args.iter().map(known).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let states = states(program, random.comp);
            let scope = scope(random.comp);
            for cell in &states {
                let value = reference.cells[cell.index()].as_ref().and_then(known);
                scope.set(*cell, value.expect("finite"));
            }
            let outcome = reference.run(*func, args.clone());
            let after: Vec<_> = states
                .iter()
                .map(|c| (*c, reference.cells[c.index()].as_ref().and_then(known)))
                .collect();
            let mut m = Machine::new(program, Geometry::new(Cx::new()));
            let result = m.call(*func, ours, Some(&scope));
            let written = m.written().map(|(_, id, v)| (id, v.clone())).collect();
            let Some(formula) = allowed(&mut m, Formula::TRUE, &result, &written, &outcome, &after)
            else {
                continue;
            };
            match formula {
                Formula::Const(true) => exact += 1,
                Formula::Const(false) => panic!(
                    "seed {seed}, {}: {args:?} gives {outcome:?}, not {result:?} with {:?}",
                    program.funcs[*func].name, m.issues
                ),
                other => {
                    loose += 1;
                    m.g.cx.solver.assert(other);
                    let answer = m.g.cx.solver.check();
                    assert!(!matches!(answer, Answer::Unsat(_)), "seed {seed}");
                }
            }
        }
    }
    println!("{exact} exact, {loose} loose");
    assert!(exact > 8 * loose, "{exact} exact, {loose} loose");
}

#[test]
fn unknown_arguments_contain_every_run() {
    let (mut sat, mut unknown) = (0, 0);
    for seed in seeds(300) {
        let random = generate::random(seed);
        let program = &random.program;
        for (i, func) in random.funcs.iter().enumerate() {
            let types = params(program, *func);
            let states = states(program, random.comp);
            let scope = scope(random.comp);
            let mut m = Machine::new(program, Geometry::new(Cx::new()));
            let ours: Vec<Value> = types
                .iter()
                .enumerate()
                .map(|(i, ty)| m.outside_value(&format!("arg{i}"), *ty))
                .collect();
            let before: Vec<Value> = states.iter().map(|cell| m.cell(&scope, *cell)).collect();
            let start = std::time::Instant::now();
            let result = m.call(*func, ours.clone(), Some(&scope));
            let written: HashMap<_, _> = m.written().map(|(_, id, v)| (id, v.clone())).collect();
            for run in 0..6 {
                let mut reference = reference::Machine::new(program, Some(random.comp));
                let args =
                    generate::arguments(seed * 1000 + i as u64 * 10 + run, program, &types);
                let args: Vec<V> = args
                    .iter()
                    .map(|e| match reference.expr(e, &mut Vec::new()) {
                        Ok(v) => v,
                        Err(_) => panic!("constants"),
                    })
                    .collect();
                let Some(fixed) = args.iter().map(known).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                let mut given = Vec::new();
                for (ours, fixed) in ours.iter().zip(&fixed) {
                    given.push(m.equal(ours, fixed));
                }
                for (cell, ours) in states.iter().zip(&before) {
                    let value = reference.cells[cell.index()].as_ref().and_then(known);
                    given.push(m.equal(ours, &value.expect("finite")));
                }
                let outcome = reference.run(*func, args.clone());
                let after: Vec<_> = states
                    .iter()
                    .map(|c| (*c, reference.cells[c.index()].as_ref().and_then(known)))
                    .collect();
                let given = Formula::and(given);
                let Some(formula) = allowed(&mut m, given, &result, &written, &outcome, &after)
                else {
                    continue;
                };
                m.g.cx.solver.push();
                m.g.cx.solver.assert(formula);
                let answer = m.g.cx.solver.check();
                m.g.cx.solver.pop();
                if let (Answer::Unsat(_), Ok(_)) = (&answer, std::env::var("MOSAIC_PROVE_SHOW")) {
                    println!("{}", mosaic_ir::print::program(program));
                    for fact in m.g.cx.solver.facts() { println!("FACT {}", short(fact)); }
                    println!("RESULT {result:?}\nWRITTEN {written:?}\nBEFORE {before:?}\nOUTCOME {outcome:?} {after:?}\nLOOSE {:?}", m.g.cx.loose);
                    for i in &m.issues { println!("ISSUE {:?} {}", i.kind, short(&i.when)); }
                }
                match answer {
                    Answer::Sat(_) => sat += 1,
                    Answer::Unknown(_) => unknown += 1,
                    Answer::Unsat(_) => panic!(
                        "seed {seed}, {}: {args:?} gives {outcome:?}, which isn't in {result:?} with {:?}\n{}",
                        program.funcs[*func].name,
                        m.issues,
                        mosaic_ir::print::func(program, *func)
                    ),
                }
            }
            if std::env::var("MOSAIC_PROVE_SLOW").is_ok() && start.elapsed().as_secs() > 2 {
                let (name, facts) = (program.funcs[*func].name, m.g.cx.solver.facts().len());
                println!("seed {seed}, {name}: {:?}, {facts} facts", start.elapsed());
            }
        }
    }
    println!("{sat} contained, {unknown} unknown");
    assert!(sat > 20 * unknown, "{sat} contained, {unknown} unknown");
}

fn term(t: &mosaic_solver::Term) -> String {
    let mut s = String::new();
    for (v, f) in t.parts() { s += &format!("{f}*v{} + ", v.index()); }
    s + &format!("{}", t.constant())
}
fn short(f: &Formula) -> String {
    match f {
        Formula::Const(b) => b.to_string(),
        Formula::Bool(b) => format!("b{}", b.index()),
        Formula::Linear(l) => format!("({} {:?} 0)", term(&l.term), l.relation),
        Formula::Not(f) => format!("!{}", short(f)),
        Formula::And(p) => format!("({})", p.iter().map(short).collect::<Vec<_>>().join(" & ")),
        Formula::Or(p) => format!("({})", p.iter().map(short).collect::<Vec<_>>().join(" | ")),
        Formula::Iff(p) => format!("({})", p.iter().map(short).collect::<Vec<_>>().join(" <=> ")),
        Formula::Ite(p) => format!("ite({})", p.iter().map(short).collect::<Vec<_>>().join(", ")),
    }
}
