//! Runs small programs given as source and gives what they print.
//!
//! [`lower`] knows only as much of the language as these tests need, and trusts them to be right: it finds no mistakes, only what the
//! validator of the IR finds.
#![allow(dead_code)]

mod calls;
mod expr;
mod lower;
mod program;
pub mod shown;
mod view;

use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Trap};
use mosaic_ir::Program;
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};

pub use lower::lower;

/// What every program can use without declaring it.
const PRELUDE: &str = r#"
service clock {
  intrinsic func now() -> Instant
  async intrinsic func sleep(time: Duration)
  async intrinsic func frame() -> Duration
}
service TestClock for clock {
  property at: Instant = Instant(0.0)
  property work: Duration = 0s
  intrinsic func advance(time: Duration)
  intrinsic func now() -> Instant
  async intrinsic func sleep(time: Duration)
  async intrinsic func frame() -> Duration
}
"#;

/// The declarations of input and style in the standard library itself.
const LIBRARY: [&str; 9] = [
    include_str!("../../../../std/core/types.mos"),
    include_str!("../../../../std/core/numbers.mos"),
    include_str!("../../../../std/core/math.mos"),
    include_str!("../../../../std/core/text.mos"),
    include_str!("../../../../std/core/drawing.mos"),
    include_str!("../../../../std/core/test.mos"),
    include_str!("../../../../std/core/services.mos"),
    include_str!("../../../../std/core/input.mos"),
    include_str!("../../../../std/core/style.mos"),
];

/// Runs the first test of a program, and gives what it prints. If it stops, the last line says so with the code.
pub fn run(program: &Program) -> (Vec<String>, Result<(), Trap>) {
    let mut runtime = Runtime::new(
        Rc::new(program.clone()),
        Box::new(Memory::default()),
        options(),
    );
    let result = runtime.run_test(0);
    if result.is_ok() {
        let left = runtime.remains();
        assert!(left.is_empty(), "still there after the end: {left:?}");
    }
    (printed(&mut runtime), result)
}

/// What has been printed since the last time.
pub fn printed(runtime: &mut Runtime) -> Vec<String> {
    std::mem::take(&mut memory(runtime).printed)
}

/// The platform of a runtime.
pub fn memory(runtime: &mut Runtime) -> &mut Memory {
    let platform: &mut dyn std::any::Any = runtime.platform();
    platform.downcast_mut().expect("tests use this one")
}

/// Never runs for ever.
pub fn options() -> Options {
    Options {
        step_limit: Some(200_000_000),
        // Code that isn't optimized takes far more of the stack there. CI gives the threads of tests 16 MB.
        stack_limit: if cfg!(windows) { 8 << 20 } else { 1 << 20 },
        ..Options::default()
    }
}

/// What a program prints, as the comment at its end says.
pub fn expected(source: &str) -> Vec<String> {
    let start = source.find("/* log\n").expect("a log") + 7;
    let end = start + source[start..].find("*/").expect("the end of the log");
    source[start..end].lines().map(str::to_owned).collect()
}

/// Services of the library, as they are there.
pub fn services(names: &[&str]) -> String {
    let all = include_str!("../../../../std/core/services.mos");
    let find = |name: &&str| {
        let start = all.find(&format!("export service {name} "));
        let text = &all[start.expect("the library has it")..];
        &text[..text.find("\n}\n").expect("its end") + 3]
    };
    names.iter().map(find).collect()
}

/// Runs a program as it is and optimized, and compares what it prints with the comment at its end.
#[track_caller]
pub fn check(name: &str, source: &str) {
    check_program(name, source, &lower(source));
}

/// The same with a program that somebody else has made from its source.
#[track_caller]
pub fn check_program(name: &str, source: &str, program: &Program) {
    let wanted = expected(source);
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let program = optimized(program, level);
        let (mut lines, result) = run(&program);
        if let Err(trap) = &result {
            lines.push(format!("stops: {}", trap.code().name()));
        }
        let lines = lines.join("\n").replace('\n', "\n  ");
        let wanted = wanted.join("\n  ");
        assert!(
            lines == wanted,
            "{name}, optimized for {level:?}, prints\n  {lines}\ninstead of\n  {wanted}\n{result:?}"
        );
    }
}

/// The same program after the optimizer, which the validator checks again.
pub fn optimized(program: &Program, level: OptLevel) -> Program {
    let program = opt(
        program.clone(),
        &OptOptions {
            level,
            ..OptOptions::default()
        },
    );
    let errors = validate(&program, Stage::Mono);
    assert!(
        errors.is_empty(),
        "after optimizing for {level:?}: {errors:#?}"
    );
    program
}
