//! Lists with a fixed count that lie in their struct: how the C looks. That programs still do the same is asked by `blocks.rs`, with
//! `inline_lists.mos` of the interpreter.

use mosaic_c::{Options, Target};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize};

const SOURCE: &str = r#"
struct Matrix { at: float32[4], turns: int[3][2], name: string }
struct Large { many: int[300] }
struct Table { at: int[64] }
struct Texts { all: string[2] }

func make(x: float32) -> Matrix = Matrix(at: [x, 1, 2, x], turns: [[1, 2], [3, 4], [5, 6]], name: "m")
func sum(m: Matrix) -> float32 {
  var all: float32 = 0
  for x in m.at { all += x }
  return all
}
func pick(m: Matrix, i: int) -> int = m.turns[i][1] + m.at.count
func change(mutating m: Matrix, i: int) {
  m.at[i] *= 2
  m.turns[i][0] = 7
}
func as_list(m: Matrix) -> List<float32> = m.at
func large(l: Large, i: int) -> int = l.many[i]
func table(mutating f: Table, by: int) -> int {
  var all = 0
  for i in 0..<by {
    f.at[i] += i
    all += f.at[i + 1]
  }
  return all
}
func texts(t: Texts, i: int) -> string = t.all[i]
func in_some_rounds(mutating f: Table, by: int) -> int {
  var all = 0
  for i in 0..<by {
    f.at[i] += 1
    if i % 2 == 0 { all += f.at[i + 1] }
  }
  return all
}
func until_it_goes_on(mutating f: Table, by: int) -> int {
  var all = 0
  for i in 0..<by {
    f.at[i] += 1
    if i > 2 { continue }
    all += f.at[i + 1]
  }
  return all
}
func from_anywhere(mutating f: Table, from: int, by: int) -> int {
  var all = 0
  for i in from..<by {
    f.at[i] += 1
    all += f.at[i + 1]
  }
  return all
}
"#;

/// The body of a function in C, whatever number is behind its name.
fn body<'a>(text: &'a str, name: &str) -> &'a str {
    let (_, body) = text
        .rsplit_once(&format!("f_{name}"))
        .unwrap_or_else(|| panic!("no `{name}` in {text}"));
    body.split("\n}\n").next().expect("its end")
}

/// The C of every function of a file.
fn made(source: &str) -> String {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "lists.mos", source);
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:#?}", checked.diagnostics);
    let all = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &all).expect("no endless types");
    let options = OptOptions {
        keep_unused: true,
        stay: &mosaic_c::STAY,
        ..OptOptions::release(Optimize::Balanced)
    };
    let program = opt(program, &options);
    let exports: Vec<FuncId> = (program.funcs.iter_enumerated())
        .filter(|(_, f)| f.span.file == file && f.captures == 0 && !f.name.as_str().contains('.'))
        .map(|(id, _)| id)
        .collect();
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let mut options = Options::release(target, Optimize::Balanced);
    options.exports = exports;
    let output = mosaic_c::generate(&program, project.sources(), &options);
    assert!(output.problems.is_empty(), "{:?}", output.problems);
    output.files.iter().map(|file| file.text.as_str()).collect()
}

#[test]
fn numbers_lie_in_the_struct() {
    let text = made(SOURCE);
    assert!(text.contains("float at[4];"), "{text}");
    // Only `as_list` makes a list, and nothing is made of one: the other place is where the function stands.
    assert_eq!(text.matches("Fixed_float32_4_list(").count(), 2, "{text}");
    assert_eq!(text.matches("Fixed_float32_4_take(").count(), 1, "{text}");
}

#[test]
fn a_loop_checks_its_indexes_once() {
    let text = made(SOURCE);
    let table = body(&text, "table");
    // Once in front of the loop for both, and in the loop that runs if they don't fit. There, each round has checked the index of the next one.
    assert!(table.contains("if (mos_span_within("), "{table}");
    let (fast, slow) = table.split_once("else").expect("two loops");
    assert_eq!(fast.matches("mos_sure_index(").count(), 1, "{table}");
    assert!(!slow.contains("mos_sure_"), "{table}");
    assert!(slow.contains("mos_index(i + 1, 64"), "{table}");
}

#[test]
fn a_round_that_checks_nothing_proves_nothing() {
    let text = made(SOURCE);
    for name in ["in_some_rounds", "until_it_goes_on", "from_anywhere"] {
        let body = body(&text, name);
        let slow = body.split_once("else {").map_or(body, |(_, slow)| slow);
        assert!(slow.contains("mos_index(i, 64"), "{name}: {body}");
    }
}

#[test]
fn large_ones_and_those_with_owners_stay_lists() {
    let text = made(SOURCE);
    assert!(!text.contains("[300]"), "{text}");
    assert!(!text.contains("mos_str at[2]"), "{text}");
}
