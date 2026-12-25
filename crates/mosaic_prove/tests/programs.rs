//! Functions of the library and the examples, compiled by the checker instead of the small compiler of the other tests.

use std::time::{Duration, Instant};

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{FuncBody, FuncId, Program};
use mosaic_prove::prove::Prover;

/// Compiles a file, which must have no mistakes.
fn compile(path: &str, source: &str) -> Program {
    let project = Project::single(path, source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    mono_with(checked.program, &options).expect("a program that ends")
}

fn find(program: &Program, name: &str) -> FuncId {
    let mut funcs = program.funcs.iter_enumerated();
    let found = funcs.find(|(_, func)| func.name.as_str() == name);
    found.unwrap_or_else(|| panic!("no `{name}`")).0
}

/// A function gives the same as itself. The prover says so where it can follow it, and it never says anything else.
#[test]
fn functions_of_the_library_are_followed() {
    let program = compile("empty.mos", "func nothing() {}");
    let prover = Prover::new(&program);
    let mut slowest: Vec<(Duration, String)> = Vec::new();
    let (mut proved, mut all) = (0, 0);
    for (id, func) in program.funcs.iter_enumerated() {
        if !matches!(func.body, FuncBody::Expr(_)) || !func.is_pure || func.captures > 0 {
            continue;
        }
        let shows = std::env::var_os("MOSAIC_PROVE_SHOW").is_some();
        if shows {
            print!("{}: ", func.name);
        }
        let start = Instant::now();
        let answer = prover.same(id, id);
        slowest.push((start.elapsed(), func.name.to_string()));
        let is_refuted = answer.refutation().is_some();
        assert!(!is_refuted, "{}: {answer}", func.name);
        all += 1;
        proved += u32::from(answer.is_proved());
        if shows {
            println!("{answer}");
        }
    }
    slowest.sort();
    println!("{proved} of {all} proved, slowest: {:?}", slowest.last());
}

/// The answer that each function should get is behind its first line.
const SOURCE: &str = "
func stays_inside(x: int, low: int, high: int) -> bool = low > high || (x.clamp(low, high) >= low && x.clamp(low, high) <= high)  // proved
func is_never_large(x: int) -> bool = x.clamp(0, 10) < 10  // refuted
func has_no_sign(x: float) -> bool = x.is_nan() || x.abs() >= 0.0  // proved
func modulo_is_small(x: int, by: int) -> bool = by < 1 || by > 1000000000 || (x.modulo(by) >= 0 && x.modulo(by) < by)  // proved
func reverses(a: int, b: int) -> bool = a.compare(b) != .less || b.compare(a) == .greater  // proved
func rounds_near(x: px) -> bool = x < 0px || x > 1000px || (x.rounded() - x <= 0.51px && x - x.rounded() <= 0.51px)  // proved
func rounds_to_a_step(x: px) -> bool = x < 0px || x > 1000px || (x.rounded(to: 8px) - x <= 4.01px && x - x.rounded(to: 8px) <= 4.01px)  // proved
func steps_down(x: px) -> bool = x < 0px || x > 1000px || (x.floor(to: 8px) <= x + 0.01px && x - x.floor(to: 8px) <= 8.01px)  // proved
func steps_up(x: Duration) -> bool = x < 0s || x > 1h || (x.ceil() >= x - 1ms && x.ceil() - x <= 1001ms)  // proved
func steps_are_small(x: px) -> bool = x < 0px || x > 1000px || x - x.floor(to: 8px) < 7px  // refuted
func has_room(x: int) -> bool = x + 1 > x  // refuted
";

#[test]
fn questions_about_library_functions() {
    let program = compile("questions.mos", SOURCE);
    let prover = Prover::new(&program);
    for line in SOURCE.lines().filter(|line| !line.is_empty()) {
        let (code, expected) = line.split_once("  // ").expect("an answer");
        let name = code["func ".len()..].split('(').next().expect("a name");
        let answer = prover.always(find(&program, name));
        assert_eq!(answer.name(), expected, "{name}: {answer}");
    }
}
