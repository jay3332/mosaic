//! Compares this with the small and slow evaluator that the tests of `mosaic_ir` have.

#[path = "../../../mosaic_ir/tests/common/mod.rs"]
mod common;
mod items;

use std::rc::Rc;

use mosaic_base::Idx;
use mosaic_ir::{BlockId, Program, TyId, print};

use self::common::generate::{Random, arguments, random};
use self::common::reference::{Machine, Outcome, V};
use crate::context::Outside;
use crate::platform::Memory;
use crate::runtime::Options;
use crate::value::Fields;
use crate::{Code, Runtime, Trap, Value};

/// A value of the reference as one of the runtime. Functions don't occur.
fn value(from: &V) -> Value {
    let all = |parts: &[V]| Fields::from(parts.iter().map(value).collect::<Vec<_>>());
    match from {
        V::Void => Value::Void,
        V::Bool(v) => Value::Bool(*v),
        V::Int(v) => Value::Int(*v),
        V::Float(v) => Value::Float(*v),
        V::Str(v) => Value::str(v),
        V::Parts(parts) => Value::Struct(all(parts)),
        V::Variant(case, parts) => Value::Enum(*case, all(parts)),
        V::None => Value::None,
        V::Some(v) => Value::some(value(v)),
        V::List(items) => Value::list(items.iter().map(value).collect()),
        V::Func(..) => panic!("a function"),
    }
}

fn runtime(program: &Program) -> Runtime {
    let options = Options {
        step_limit: Some(50_000_000),
        ..Options::default()
    };
    let mut rt = Runtime::new(
        Rc::new(program.clone()),
        Box::new(Memory::default()),
        options,
    );
    rt.enter();
    rt
}

fn printed(rt: &mut Runtime) -> Vec<String> {
    let platform: &mut dyn std::any::Any = rt.platform();
    std::mem::take(
        &mut platform
            .downcast_mut::<Memory>()
            .expect("it was given")
            .printed,
    )
}

/// Whether both ended in the same way.
fn compare(what: &str, wanted: &Outcome, got: &Result<Value, Trap>) -> Result<(), String> {
    let same = match (wanted, got) {
        (Outcome::TooLong, _) => true,
        (Outcome::Value(V::Func(..)), Ok(Value::Func(_))) => true,
        (Outcome::Value(wanted), Ok(got)) => crate::value::identical(&value(wanted), got),
        (Outcome::Trap(at), Err(trap)) => {
            trap.span() == Some(*at) && trap.code() != Code::Unsupported
        }
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(format!("{what} gives {got:?} instead of {wanted:?}"))
    }
}

fn check(seed: u64) -> Result<(), String> {
    let Random {
        program,
        comp,
        funcs,
        starts,
    } = random(seed);
    let params = |func: mosaic_ir::FuncId| -> Vec<TyId> {
        let func = &program.funcs[func];
        func.locals.raw[..func.params as usize]
            .iter()
            .map(|local| local.ty)
            .collect()
    };
    let mut rt = runtime(&program);
    let plan = rt.plan(comp).map_err(|trap| trap.to_string())?;
    let instance = |rt: &mut Runtime| {
        let cells = rt.facts.sizes[comp].0;
        let inst = Box::new(crate::instance::Inst::new(0));
        let scope = crate::instance::Scope::new(
            plan.clone(),
            BlockId(0),
            cells,
            None,
            rt.top_level(),
            Some(inst),
        );
        for (index, code) in &plan.states {
            let value = rt.evaluate(code, &scope).unwrap();
            scope.cells[*index as usize].value.replace(value);
        }
        scope
    };
    let all = funcs
        .iter()
        .flat_map(|func| (0..4).map(move |n| (*func, Some(seed * 1000 + n))));
    for (func, seed) in all.chain(starts.iter().map(|func| (*func, None))) {
        let mut machine = Machine::new(&program, Some(comp));
        let args = arguments(seed.unwrap_or(0), &program, &params(func));
        let args: Vec<V> = args
            .iter()
            .map(|arg| machine.expr(arg, &mut Vec::new()).unwrap())
            .collect();
        let scope = instance(&mut rt);
        let mut own: Vec<Value> = args.iter().map(value).collect();
        let wanted = machine.run(func, args);
        let what = format!("{} with {seed:?}", program.funcs[func].name);
        let chunk = rt.compiled(func).map_err(|trap| trap.to_string())?;
        if std::env::var("SHOW").is_ok() {
            println!("{what}\n{:#?}\n{}", chunk.ops, print::program(&program));
        }
        let got = if chunk.is_async {
            rt.start_task(chunk, Some(scope.clone()), &[], &mut own, None)
                .map(|task| task.value.borrow().clone())
        } else {
            rt.call_chunk(
                chunk,
                Some(scope.clone()),
                &[],
                &mut own,
                &mut Outside::Nothing,
            )
        };
        rt.stack = crate::stack::Stack::default();
        let lines = printed(&mut rt);
        compare(&what, &wanted, &got)?;
        if matches!(wanted, Outcome::TooLong) {
            continue;
        }
        if lines != machine.trace {
            return Err(format!(
                "{what} prints {lines:?} instead of {:?}",
                machine.trace
            ));
        }
        if got.is_ok() {
            for (id, cell) in program.comps[comp].cells.iter_enumerated() {
                if let (mosaic_ir::CellKind::State(_), Some(wanted)) =
                    (&cell.kind, &machine.cells[id.index()])
                {
                    let place = rt.facts.places[comp][id];
                    let is = scope.cells[place.index as usize].value.borrow().clone();
                    if !crate::value::identical(&is, &value(wanted)) {
                        return Err(format!(
                            "{what} leaves {} as {is:?} instead of {wanted:?}",
                            cell.name
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// More with `SEEDS=100000 cargo test --release`.
#[test]
fn same_as_the_reference() {
    let number = |name, default| {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let (first, count): (u64, u64) = (number("FIRST_SEED", 1), number("SEEDS", 300));
    let mut failed = 0;
    for seed in first..first + count {
        let result =
            std::panic::catch_unwind(|| check(seed)).unwrap_or_else(|_| Err("panicked".to_owned()));
        if let Err(message) = result {
            failed += 1;
            println!("seed {seed}: {message}");
            if failed == 1 && std::env::var("SHOW").is_ok() {
                println!("{}", print::program(&random(seed).program));
            }
        }
    }
    assert_eq!(failed, 0, "of {count} programs");
}

/// Integers are joined without a text of their own.
#[test]
fn integers_in_texts() {
    let numbers = [0, 7, -7, 10, -10, 99, 100, -100, i64::MAX, i64::MIN];
    let mut work = String::new();
    for number in numbers {
        let mut parts = [Value::str("a"), Value::Int(number), Value::Int(-1)];
        let text = super::parts::concat(&mut parts, &mut work).expect("it is short");
        assert_eq!(text.as_str().as_str(), format!("a{number}-1"));
    }
    let long = "x".repeat(10_000);
    let mut parts = [Value::str(&long), Value::Int(1)];
    let text = super::parts::concat(&mut parts, &mut work).expect("it is short");
    assert_eq!(text.as_str().as_str(), format!("{long}1"));
    assert_eq!(work.capacity(), 0, "nothing holds on to much memory");
}
