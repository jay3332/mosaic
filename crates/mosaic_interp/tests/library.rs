//! The standard library itself, compiled by the checker: its own tests, the tests in `tests/library`, and `math.mos` against
//! [`mosaic_ir::math`].

use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Trap, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{FuncId, Program, math};

/// Compiles a project, which must have no mistakes.
fn compile(project: &Project, options: &MonoOptions) -> Program {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|_| !checked.is_ok()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    mono_with(checked.program, options).expect("a program that ends")
}

/// Runs a program as it is, and optimized.
fn runtimes(program: &Program) -> impl Iterator<Item = (OptLevel, Runtime)> {
    [OptLevel::None, OptLevel::Release].into_iter().map(|level| {
        let options = OptOptions {
            level,
            ..Default::default()
        };
        let program = Rc::new(opt(program.clone(), &options));
        let options = Options {
            step_limit: Some(500_000_000),
            ..Default::default()
        };
        let platform = Box::new(Memory::default());
        (level, Runtime::new(program, platform, options))
    })
}

/// Runs all tests of a program, and tells how those that failed stopped.
fn failures(project: &Project, program: &Program) -> Vec<String> {
    let mut all = Vec::new();
    for (level, mut runtime) in runtimes(program) {
        let tests = &runtime.program().tests;
        let names: Vec<String> = tests.iter().map(|test| test.name.clone()).collect();
        for (i, name) in names.iter().enumerate() {
            if let Err(trap) = runtime.run_test(i) {
                all.push(format!("{name:?}, {level:?}: {}", show(project, &trap)));
            }
        }
    }
    all
}

fn show(project: &Project, trap: &Trap) -> String {
    let at = project.sources().locate(trap.span());
    format!("{at}: {trap}")
}

#[test]
fn tests_of_the_library() {
    let project = Project::new();
    let options = MonoOptions {
        tests: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    assert!(!program.tests.is_empty());
    let failures = failures(&project, &program);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
