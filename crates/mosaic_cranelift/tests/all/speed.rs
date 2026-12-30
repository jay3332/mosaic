//! How fast machine code is, and how long it takes to make it. Only on Linux, whose clock for this it reads. Nothing else may run in this
//! process at the same time.
//!
//! `cargo test --release -p mosaic_cranelift -- --ignored --nocapture --test-threads 1 speed`

use mosaic_base::{Severity, SourceMap};
use mosaic_c::{Cx, Options, Target};
use mosaic_check::Project;
use mosaic_cranelift::{Code, in_memory};
use mosaic_fuzz::make::{self, Settings};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Const, Expr, ExprKind, FuncId, Program, TypeTable};

use crate::common::{call, quiet, setting, show_low};
use crate::large;
use crate::programs::{case, file, library, plain_functions};
use crate::small::with_imports;

#[repr(C)]
struct Time {
    seconds: i64,
    nanoseconds: i64,
}
unsafe extern "C" {
    fn clock_gettime(clock: i32, time: *mut Time) -> i32;
}

/// How many milliseconds all threads of this process have worked.
fn worked() -> f64 {
    let mut time = Time {
        seconds: 0,
        nanoseconds: 0,
    };
    // SAFETY: there is room for the answer. 2 is `CLOCK_PROCESS_CPUTIME_ID`.
    unsafe { clock_gettime(2, &raw mut time) };
    time.seconds as f64 * 1e3 + time.nanoseconds as f64 / 1e6
}

/// How long `what` works: the least of several times.
fn least<T>(times: usize, mut what: impl FnMut() -> T) -> (f64, T) {
    let mut best: Option<(f64, T)> = None;
    for _ in 0..times {
        let start = worked();
        let result = what();
        let time = worked() - start;
        if best.as_ref().is_none_or(|(least, _)| time < *least) {
            best = Some((time, result));
        }
    }
    best.expect("at least once")
}

/// Makes code for these functions several times, and says how long it took.
fn made(
    program: &Program,
    sources: &SourceMap,
    wanted: &[FuncId],
) -> (mosaic_low::form::Module, Code) {
    let mut options = Options::develop(Target::host());
    options.exports = wanted.to_vec();
    let (before, cx) = least(5, || Cx::new(program, sources, &options));
    let (lowering, (module, _)) = least(5, || mosaic_low::lower(&cx, wanted));
    show_low(&module);
    let (cranelift, code) = least(5, || in_memory(&module).expect("it can be compiled"));
    println!(
        "{} functions, {} KB of code: {before:.1} ms for what `mosaic_c` finds out, {lowering:.1} ms for the lowering, {cranelift:.1} ms for Cranelift",
        module.funcs.len(),
        code.size / 1000,
    );
    (module, code)
}

/// The functions of `bench.rs` in `mosaic_interp`.
#[test]
#[ignore = "it measures"]
fn speed_of_programs() {
    let bench = file("mosaic_interp/examples/bench.rs");
    let source = bench
        .split("r#\"")
        .nth(1)
        .and_then(|s| s.split("\"#").next());
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", source.expect("the source"));
    let (mut program, funcs) = plain_functions(&project, |f| f == file, true).expect("no mistakes");
    let mut calls = Vec::new();
    for (name, size) in [
        ("collatz", 100_000),
        ("mix", 20_000_000),
        ("fib", 32),
        ("waves", 20_000_000),
        ("sieve", 5_000_000),
        ("bodies", 20_000),
        ("words", 500_000),
    ] {
        let is_it = |f: &&FuncId| program.funcs[**f].name.as_str() == name;
        let func = *funcs.iter().find(is_it).expect("the source has it");
        let size = ExprKind::Const(Const::Int(size));
        let size = Expr::new(size, TypeTable::INT, program.funcs[func].span);
        calls.push((name, case(&mut program, func, vec![size])));
    }
    let wanted: Vec<FuncId> = calls.iter().map(|(_, func)| *func).collect();
    let (module, code) = made(&program, project.sources(), &wanted);
    for (name, func) in calls {
        let mut result = 0u64;
        let mut run = || call(&code, &module, func, (&raw mut result).cast());
        assert!(run(), "{name} stops");
        quiet();
        let (time, _) = least(setting("MOSAIC_CASES", 7), run);
        println!("{name:8} {time:8.1} ms  {result}");
    }
}

/// The functions of the library that the other tests call.
#[test]
#[ignore = "it measures"]
fn speed_of_making_code() {
    let project = library();
    let (program, funcs) = plain_functions(&project, |_| true, true).expect("no mistakes");
    made(&program, project.sources(), &funcs);
}

/// From source to machine code, for programs of 1,000 and 10,000 lines: modules that the fuzzer makes. `MOSAIC_LINES` asks for another number.
#[test]
#[ignore = "it measures"]
fn speed_of_lines() {
    for wanted in [1_000, 10_000].map(|lines| setting("MOSAIC_LINES", lines)) {
        let mut settings = Settings::default();
        let allowed = &mut settings.allowed;
        (allowed.counting, allowed.services, allowed.tasks) = (false, false, false);
        let (mut sources, mut lines) = (Vec::new(), 0);
        for seed in 1.. {
            if lines >= wanted {
                break;
            }
            let source = with_imports(&make::pure(seed, settings).source());
            lines += source.lines().count();
            sources.push(source);
        }
        // A few have a mistake.
        let project = project_of(&sources);
        let checked = mosaic_check::check(&project);
        let mistakes = checked.diagnostics.iter();
        let mistakes = mistakes.filter(|d| d.severity == Severity::Error);
        let mistakes: Vec<&str> = mistakes
            .map(|d| &*project.sources().file(d.span.file).text)
            .collect();
        sources.retain(|source| !mistakes.contains(&source.as_str()));
        let lines: usize = sources.iter().map(|source| source.lines().count()).sum();
        let project = project_of(&sources);
        let (checking, checked) = least(3, || mosaic_check::check(&project));
        assert!(checked.is_ok(), "{:#?}", checked.diagnostics);
        let options = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let (mono, program) = least(3, || mono_with(checked.program.clone(), &options));
        let program = program.expect("no endless types");
        let options = OptOptions {
            keep_unused: true,
            ..OptOptions::default()
        };
        let (opt, program) = least(3, || opt(program.clone(), &options));
        println!(
            "{lines} lines in {} modules: {checking:.1} ms for the checker, {mono:.1} ms for `mono`, {opt:.1} ms for `opt`",
            sources.len()
        );
        let funcs = program.funcs.iter_enumerated();
        let is_wanted = |f: &mosaic_ir::Func| !project.is_std(f.span.file) && f.captures == 0;
        let wanted: Vec<FuncId> = funcs.filter(|(_, f)| is_wanted(f)).map(|f| f.0).collect();
        made(&program, project.sources(), &wanted);
    }
}

/// A function with 1,000 statements, and one with 10,000, which should take about ten times as long.
#[test]
#[ignore = "it measures"]
fn speed_of_large_functions() {
    for statements in [1_000, 10_000] {
        let project = project_of(&[large::source(statements)]);
        let is_own = |file| !project.is_std(file);
        let (program, funcs) = plain_functions(&project, is_own, true).expect("no mistakes");
        println!("{statements} statements");
        made(&program, project.sources(), &funcs);
    }
}

/// Each module is a package, because what they add to types would meet in one.
fn project_of(sources: &[String]) -> Project {
    let mut project = Project::new();
    for (i, source) in sources.iter().enumerate() {
        let package = project.add_package(&format!("p{i}"), "");
        project.add_file(package, "main.mos", source.as_str());
    }
    project
}
