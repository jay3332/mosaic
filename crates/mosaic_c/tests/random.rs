//! Random programs do the same in C as in the interpreter.

mod common;
#[path = "../../mosaic_ir/tests/common/mod.rs"]
mod ir;

use std::rc::Rc;

use common::interp::expected;
use common::{Ran, difference, keep_source, run, setting, ways};
use mosaic_base::{IndexVec, SourceMap};
use mosaic_fuzz::compare::Job;
use mosaic_fuzz::compare::check::Checker;
use mosaic_fuzz::make::{self, Settings};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Const, Expr, ExprKind, Func, FuncBody, FuncId, Optimize, Program, TyId, TypeTable,
};

/// Compares functions without parameters in every way of building, and says how many there were.
fn compare(program: &Rc<Program>, funcs: &[FuncId], describe: impl Fn(usize) -> String) -> usize {
    // What takes too long isn't compared.
    let finished: Vec<(usize, FuncId, Ran)> = expected(program, funcs)
        .into_iter()
        .enumerate()
        .filter_map(|(i, right)| Some((i, funcs[i], right?)))
        .collect();
    let funcs: Vec<FuncId> = finished.iter().map(|f| f.1).collect();
    for way in ways(2) {
        let ran = run(program, &SourceMap::default(), &funcs, &way).unwrap_or_else(|error| {
            panic!(
                "{}: {error}\nThe first is {}",
                way.name,
                describe(0).lines().next().unwrap_or_default()
            )
        });
        let wrong = ran
            .into_iter()
            .map(Ran::comparable)
            .zip(&finished)
            .filter(|(ran, (_, _, right))| ran != right);
        let mut wrong: Vec<(String, String)> = wrong
            .map(|(ran, (i, _, right))| (describe(*i), difference(&ran, right)))
            .collect();
        // The shortest says most.
        wrong.sort_by_key(|w| w.0.len());
        if let Some((source, what)) = wrong.first() {
            let (first, source) = source.split_once('\n').unwrap_or((source, ""));
            panic!(
                "{}: {} of {} are wrong, for example {first}, which is {}\n{what}",
                way.name,
                wrong.len(),
                finished.len(),
                keep_source(source)
            );
        }
    }
    finished.len()
}

/// A function that writes texts in a language has a parameter for it. This one calls it with English.
fn in_english(program: &mut Program, func: FuncId) -> FuncId {
    let f = &program.funcs[func];
    if f.params == 0 {
        return func;
    }
    let (ty, span) = (f.locals.raw[0].ty, f.span);
    let tag = Expr::new(
        ExprKind::Const(Const::Str("en".into())),
        TypeTable::STR,
        span,
    );
    let locale = Expr::new(ExprKind::Struct(vec![tag]), ty, span);
    let call = ExprKind::Call(func, Vec::new(), vec![locale]);
    let around = Func {
        params: 0,
        locals: IndexVec::new(),
        defaults: Vec::new(),
        body: FuncBody::Expr(Expr::new(call, f.ret, span)),
        ..f.clone()
    };
    program.funcs.push(around)
}

/// Programs in source, from the fuzzer. Each prints what it computes.
#[test]
fn programs_of_the_fuzzer() {
    let count = setting("MOSAIC_PROGRAMS", 40);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut checker = Checker::default();
    // Services have cells, which belong to the generator of views.
    let mut settings = Settings::default();
    (
        settings.allowed.counting,
        settings.allowed.services,
        settings.allowed.tasks,
    ) = (false, false, false);
    let mut done = 0;
    for part in 0..count.div_ceil(40) {
        let jobs: Vec<Job> = (0..40)
            .map(|i| {
                let case = make::pure(start + (part * 40 + i) as u64, settings);
                Job::of_main(&case).expect("programs without an interface have one")
            })
            .collect();
        let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
        let accepted = checker.accepts(&sources);
        // Some are checked apart from the others, and are in a program of their own.
        let mut wholes: Vec<Rc<Program>> = Vec::new();
        for accepted in accepted.iter().flatten() {
            if !wholes.iter().any(|p| Rc::ptr_eq(p, &accepted.fast)) {
                wholes.push(Rc::clone(&accepted.fast));
            }
        }
        for whole in wholes {
            let mains: Vec<(usize, FuncId)> = accepted
                .iter()
                .enumerate()
                .filter_map(|(i, accepted)| {
                    let accepted = accepted.as_ref().ok()?;
                    if !Rc::ptr_eq(&accepted.fast, &whole) {
                        return None;
                    }
                    let main = jobs[i].main.as_ref()?;
                    let func = (whole.funcs.iter_enumerated())
                        .find(|(_, f)| f.span.file == accepted.file && f.name.as_str() == main)?;
                    Some((i, func.0))
                })
                .collect();
            let mut program = Program::clone(&whole);
            let funcs: Vec<FuncId> = mains
                .iter()
                .map(|(_, func)| in_english(&mut program, *func))
                .collect();
            done += compare(&Rc::new(program), &funcs, |i| {
                format!(
                    "seed {}\n{}",
                    start + (part * 40 + mains[i].0) as u64,
                    jobs[mains[i].0].source
                )
            });
        }
    }
    println!("{done} programs");
    assert!(
        // Others open a window or write numbers for people.
        done * 3 >= count,
        "only {done} of {count} programs could be compared"
    );
}

/// Programs in IR, which have what source can't say or the fuzzer doesn't.
#[test]
fn programs_of_the_ir() {
    let count = setting("MOSAIC_PROGRAMS", 40).div_ceil(10);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut done = 0;
    for seed in start..start + count as u64 {
        let made = ir::generate::random(seed);
        let mut program = made.program;
        let mut cases = Vec::new();
        for func in made.funcs {
            let f = program.funcs[func].clone();
            if f.owner.is_some() || f.is_async || f.inout_self {
                continue;
            }
            let params: Vec<TyId> = f.locals.raw[..f.params as usize]
                .iter()
                .map(|l| l.ty)
                .collect();
            for turn in 0..8 {
                let args = ir::generate::arguments(seed * 100 + turn, &program, &params);
                let body = Expr::new(ExprKind::Call(func, Vec::new(), args), f.ret, f.span);
                let name = format!("case{}", cases.len());
                let case = Func {
                    name: name.as_str().into(),
                    params: 0,
                    locals: IndexVec::new(),
                    defaults: Vec::new(),
                    body: FuncBody::Expr(body),
                    ..f.clone()
                };
                cases.push(program.funcs.push(case));
            }
        }
        // Every second one as it is, because that has more of what `opt` takes away.
        let program = if seed % 2 == 0 {
            program
        } else {
            opt(
                program,
                &OptOptions {
                    keep_unused: true,
                    stay: &mosaic_c::STAY,
                    ..OptOptions::release(Optimize::Speed)
                },
            )
        };
        done += compare(&Rc::new(program), &cases, |i| {
            format!("seed {seed}, call {i}")
        });
    }
    println!("{done} calls");
}
