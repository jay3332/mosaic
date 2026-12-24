//! Random programs do the same before and after optimizing.

mod common;

use common::generate::{Random, arguments, random};
use common::reference::{Machine, Outcome};
use mosaic_ir::{
    opt::{OptLevel, OptOptions, opt},
    print,
    validate::{Stage, validate},
    *,
};

fn same(a: &Outcome, b: &Outcome) -> bool {
    match (a, b) {
        (Outcome::Value(a), Outcome::Value(b)) => a.same(b),
        (Outcome::Trap(a), Outcome::Trap(b)) => a == b,
        // The optimized one may take fewer steps, and never more than a few times as many.
        (Outcome::TooLong, _) => true,
        _ => false,
    }
}

/// Values of the cells that are still there, by name.
fn cells(
    program: &Program,
    comp: CompId,
    machine: &Machine<'_>,
) -> Vec<(String, common::reference::V)> {
    let decls = program.comps[comp].cells.iter();
    let values = decls.zip(&machine.cells);
    values
        .filter_map(|(c, v)| Some((c.name.to_string(), v.clone()?)))
        .collect()
}

struct Run {
    outcome: Outcome,
    trace: Vec<String>,
    cells: Vec<(String, common::reference::V)>,
}

fn run(program: &Program, comp: CompId, func: FuncId, seed: Option<u64>) -> Run {
    let mut machine = Machine::new(program, Some(comp));
    let f = &program.funcs[func];
    let params: Vec<TyId> = f.locals.raw[..f.params as usize]
        .iter()
        .map(|l| l.ty)
        .collect();
    let args = arguments(seed.unwrap_or(0), program, &params);
    let args = args
        .iter()
        .map(|e| machine.expr(e, &mut vec![]).unwrap())
        .collect();
    let outcome = machine.run(func, args);
    let cells = cells(program, comp, &machine);
    Run {
        outcome,
        trace: machine.trace,
        cells,
    }
}

fn compare(what: &str, before: &Run, after: &Run) -> Result<(), String> {
    if matches!(before.outcome, Outcome::TooLong) {
        return Ok(());
    }
    if !same(&before.outcome, &after.outcome) {
        return Err(format!(
            "{what} gives {:?} instead of {:?}",
            after.outcome, before.outcome
        ));
    }
    if before.trace != after.trace {
        return Err(format!(
            "{what} prints {:?} instead of {:?}",
            after.trace, before.trace
        ));
    }
    if matches!(before.outcome, Outcome::Value(_)) {
        for (name, value) in &after.cells {
            let old = before.cells.iter().find(|(n, _)| n == name);
            if !old.is_some_and(|(_, old)| old.same(value)) {
                return Err(format!(
                    "{what} leaves {name} as {value:?} instead of {old:?}"
                ));
            }
        }
    }
    Ok(())
}

fn check(seed: u64, options: &OptOptions) -> Result<(), String> {
    let Random {
        program,
        comp,
        funcs,
        starts,
    } = random(seed);
    let errors = validate(&program, Stage::Mono);
    assert!(
        errors.is_empty(),
        "seed {seed}: the generator is wrong: {errors:#?}\n{}",
        print::program(&program)
    );

    // With everything kept, functions have the same numbers.
    let keep = OptOptions {
        keep_unused: true,
        ..options.clone()
    };
    let kept = opt(program.clone(), &keep);
    let errors = validate(&kept, Stage::Mono);
    if !errors.is_empty() {
        return Err(format!("invalid: {errors:#?}"));
    }
    for (i, func) in funcs.iter().enumerate() {
        for args in 0..4 {
            let seed = Some(seed * 1000 + args);
            let before = run(&program, comp, *func, seed);
            compare(
                &format!("f{i} with {args}"),
                &before,
                &run(&kept, comp, *func, seed),
            )?;
        }
    }

    // The mounts call the functions with constants.
    let small = opt(program.clone(), options);
    let errors = validate(&small, Stage::Mono);
    if !errors.is_empty() {
        return Err(format!("invalid without what is unused: {errors:#?}"));
    }
    let comp_after = small
        .comps
        .iter_enumerated()
        .find(|(_, c)| c.path == "C")
        .unwrap()
        .0;
    for (i, start) in starts.iter().enumerate() {
        let before = run(&program, comp, *start, None);
        let after = run(&small, comp_after, small.comps[comp_after].mounts[i], None);
        compare(&format!("start {i}"), &before, &after)?;
    }

    // What they leave in the cells decides what the views show.
    for hovered in [false, true] {
        let mut before = Machine::new(&program, Some(comp));
        let mut after = Machine::new(&small, Some(comp_after));
        let mut both = starts.iter().zip(&small.comps[comp_after].mounts);
        for i in 0..=starts.len() {
            match (before.render(hovered), after.render(hovered)) {
                (Outcome::TooLong, _) | (Outcome::Trap(_), Outcome::Trap(_)) => {}
                (Outcome::Value(a), Outcome::Value(b)) if a.same(&b) => {}
                (a, b) => {
                    return Err(format!(
                        "after {i} starts, the views give\n{b:?}\ninstead of\n{a:?}"
                    ));
                }
            }
            if let Some((start, start_after)) = both.next() {
                before.run(*start, vec![]);
                after.run(*start_after, vec![]);
            }
        }
    }
    Ok(())
}

fn seeds() -> std::ops::Range<u64> {
    let count = std::env::var("SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let first = std::env::var("FIRST_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    first..first + count
}

/// The code at a place, for looking into failures.
fn at(program: &Program, place: u32) -> String {
    struct Find(u32, String);
    impl visit::Visitor for Find {
        fn expr(&mut self, e: &Expr) {
            if e.span.start == self.0 {
                self.1 = format!("{:?}", e.kind);
            }
            visit::read::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &Stmt) {
            if s.span.start == self.0 {
                self.1 = format!("{:?}", s.kind);
            }
            visit::read::walk_stmt(self, s);
        }
    }
    let mut find = Find(place, String::new());
    visit::read::walk_program(&mut find, program);
    find.1
}

#[track_caller]
fn all(options: &OptOptions) {
    for seed in seeds() {
        let result = std::panic::catch_unwind(|| check(seed, options));
        let message = match result {
            Ok(Ok(())) => continue,
            Ok(Err(message)) => message,
            Err(_) => "panicked".into(),
        };
        let program = random(seed).program;
        // SHOW=123 also prints what is at 0:123.
        if let Ok(place) = std::env::var("SHOW") {
            println!("{}", at(&program, place.parse().unwrap_or(0)));
            println!("{}", print::program(&program));
            println!("-- after --");
            let keep = OptOptions {
                keep_unused: true,
                ..options.clone()
            };
            println!("{}", print::program(&opt(program, &keep)));
        }
        panic!("seed {seed}: {message}");
    }
}

#[test]
fn dev() {
    all(&OptOptions {
        level: OptLevel::Dev,
        ..OptOptions::default()
    });
}

#[test]
fn release() {
    all(&OptOptions::release(Optimize::Balanced));
}

#[test]
fn release_for_speed() {
    all(&OptOptions::release(Optimize::Speed));
}

#[test]
fn release_for_size() {
    all(&OptOptions::release(Optimize::Size));
}

/// Without constant evaluation, more is left to the other passes.
#[test]
fn release_without_evaluation() {
    all(&OptOptions {
        steps: 0,
        ..OptOptions::release(Optimize::Speed)
    });
}

/// The comparisons above are only worth something when the programs do something.
#[test]
fn programs_do_something() {
    let (mut values, mut traps, mut long, mut prints) = (0, 0, 0, 0);
    for seed in 1..200 {
        let Random {
            program,
            comp,
            funcs,
            ..
        } = random(seed);
        for func in funcs {
            let run = run(&program, comp, func, Some(seed));
            prints += usize::from(!run.trace.is_empty());
            match run.outcome {
                Outcome::Value(_) => values += 1,
                Outcome::Trap(_) => traps += 1,
                Outcome::TooLong => long += 1,
            }
        }
    }
    let all = values + traps + long;
    println!("{values} values, {traps} traps, {long} too long, {prints} print");
    assert!(values * 3 > all && traps * 10 > all && long * 10 < all && prints * 10 > all);
}

#[test]
fn deterministic() {
    for seed in 1..50 {
        let text = |_| {
            print::program(&opt(
                random(seed).program,
                &OptOptions::release(Optimize::Speed),
            ))
        };
        assert_eq!(text(0), text(1));
    }
}
