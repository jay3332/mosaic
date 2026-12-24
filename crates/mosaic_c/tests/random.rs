//! Random programs do the same in C as in the interpreter.

mod common;
#[path = "../../mosaic_ir/tests/common/mod.rs"]
#[allow(dead_code, reason = "made for the tests of mosaic_ir")]
mod ir;

use std::rc::Rc;

use common::interp::expected;
use common::{Ran, run, setting, ways};
use mosaic_base::{IndexVec, SourceMap};
use mosaic_fuzz::compare::check::Checker;
use mosaic_fuzz::compare::Job;
use mosaic_fuzz::make::{self, Settings};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Optimize, Program, TyId};

/// Compares functions without parameters in every way of building, and says how many there were.
fn compare(program: &Rc<Program>, funcs: &[FuncId], describe: impl Fn(usize) -> String) -> usize {
    // What takes too long isn't compared.
    let finished: Vec<(usize, FuncId, Ran)> = expected(program, funcs).into_iter().enumerate().filter_map(|(i, right)| Some((i, funcs[i], right?))).collect();
    let funcs: Vec<FuncId> = finished.iter().map(|f| f.1).collect();
    for way in ways(2) {
        let ran = run(program, &SourceMap::default(), &funcs, &way).unwrap_or_else(|error| panic!("{}: {error}\n{}", way.name, describe(0)));
        for (ran, (i, _, right)) in ran.into_iter().zip(&finished) {
            let ran = ran.comparable();
            assert!(ran == *right, "{}: program {i}\n{}\ngives {ran:?}\nnot   {right:?}", way.name, describe(*i));
        }
    }
    finished.len()
}

/// Programs in source, from the fuzzer. Each prints what it computes.
#[test]
fn programs_of_the_fuzzer() {
    let count = setting("MOSAIC_PROGRAMS", 40);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut checker = Checker::default();
    let mut done = 0;
    for part in 0..count.div_ceil(40) {
        let jobs: Vec<Job> = (0..40).map(|i| Job::new(&make::pure(start + (part * 40 + i) as u64, Settings::default()))).collect();
        let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
        let accepted = checker.accepts(&sources);
        let Some(whole) = accepted.iter().find_map(|a| a.as_ref().ok()) else { continue };
        let mains: Vec<(usize, FuncId)> = accepted
            .iter()
            .enumerate()
            .filter_map(|(i, accepted)| {
                let file = accepted.as_ref().ok()?.file;
                let main = jobs[i].main.as_ref()?;
                let func = whole.fast.funcs.iter_enumerated().find(|(_, f)| f.span.file == file && f.name.as_str() == main)?;
                Some((i, func.0))
            })
            .collect();
        let funcs: Vec<FuncId> = mains.iter().map(|(_, func)| *func).collect();
        done += compare(&whole.fast, &funcs, |i| format!("seed {}\n{}", start + (part * 40 + mains[i].0) as u64, jobs[mains[i].0].source));
    }
    println!("{done} programs");
    assert!(done * 2 >= count, "only {done} of {count} programs could be compared");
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
            let params: Vec<TyId> = f.locals.raw[..f.params as usize].iter().map(|l| l.ty).collect();
            for turn in 0..8 {
                let args = ir::generate::arguments(seed * 100 + turn, &program, &params);
                let body = Expr::new(ExprKind::Call(func, Vec::new(), args), f.ret, f.span);
                let name = format!("case{}", cases.len());
                let case = Func { name: name.as_str().into(), params: 0, locals: IndexVec::new(), defaults: Vec::new(), body: FuncBody::Expr(body), ..f.clone() };
                cases.push(program.funcs.push(case));
            }
        }
        // Every second one as it is, because that has more of what `opt` takes away.
        let program = if seed % 2 == 0 { program } else { opt(program, &OptOptions { keep_unused: true, ..OptOptions::release(Optimize::Speed) }) };
        done += compare(&Rc::new(program), &cases, |i| format!("seed {seed}, call {i}"));
    }
    println!("{done} calls");
}
