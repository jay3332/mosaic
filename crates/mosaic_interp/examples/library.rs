//! How long some things of the library and of changes take: `cargo run --release -p mosaic_interp --features check --example library`.
//!
//! With names after it, only those run, for a profiler or for counting instructions. With `-- --plain`, the program is optimized as little as
//! for `mosaic run`, and with `--show`, nothing runs, but the functions are printed as the interpreter gets them.

#[path = "../tests/common/mod.rs"]
mod common;

use std::rc::Rc;
use std::time::Instant;

use common::shown::Shown;
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_scene::PointerAction;

const SOURCE: &str = r#"
struct Note { id: int  tick: int  name: string }

func notes(count: int) -> List<Note> {
  var all: List<Note> = []
  for i in 0..<count { all.push(Note(id: i, tick: i * 7919 % 1000, name: "note")) }
  return all
}

func by_tuple(rounds: int) -> int {
  let all = notes(5000)
  var sum = 0
  for round in 0..<rounds { sum += all.sorted(by: n => (n.tick, n.id))[round].id }
  return sum
}
func by_number(rounds: int) -> int {
  let all = notes(5000)
  var sum = 0
  for round in 0..<rounds { sum += all.sorted(by: n => n.tick)[round].id }
  return sum
}
func with_order(rounds: int) -> int {
  let all = notes(5000)
  var sum = 0
  for round in 0..<rounds {
    let sorted = all.sorted_with((a, b) => if a.tick == b.tick { a.id.compare(b.id) } else { a.tick.compare(b.tick) })
    sum += sorted[round].id
  }
  return sum
}

func same_list(rounds: int) -> int {
  let all = notes(5000)
  let other = all
  var sum = 0
  for _ in 0..<rounds { if all == other { sum += 1 } }
  return sum
}
func other_list(rounds: int) -> int {
  let all = notes(5000)
  let other = notes(5000)
  var sum = 0
  for _ in 0..<rounds { if all == other { sum += 1 } }
  return sum
}

func powers(count: int) -> int {
  var sum: float32 = 0.0
  for i in 0..<count {
    let x = (float(i) * 0.001 + 0.5).to_float32()
    sum += x.pow(0.41666667)
  }
  return float(sum).round()
}
func sines(count: int) -> int {
  var sum: float32 = 0.0
  for i in 0..<count {
    let x = (float(i) * 0.001).to_float32()
    sum += x.sin()
  }
  return float(sum).round()
}
func exponentials(count: int) -> int {
  var sum: float32 = 0.0
  for i in 0..<count {
    let x = (float(i) * 0.0001 - 5.0).to_float32()
    sum += x.exp()
  }
  return float(sum).round()
}
"#;

const CASES: [(&str, i64); 8] = [
    ("by_tuple", 20),
    ("by_number", 20),
    ("with_order", 20),
    ("same_list", 1000),
    ("other_list", 100),
    ("powers", 100_000),
    ("sines", 100_000),
    ("exponentials", 100_000),
];

/// Clicks on the first box write what is in the state already, those on the second another number beside the same list.
const CHANGES: &str = r#"
struct Pair { n: int  list: List<int> }
func slow(list: List<int>) -> int {
  var sum = 0
  for x in list { sum = (sum + x) % 1000003 }
  return sum
}
func numbers() -> List<int> {
  var all: List<int> = []
  for i in 0..<5000 { all.push(i) }
  return all
}
component App {
  state pair = Pair(n: 1, list: numbers())
  computed large: int = slow(pair.list)
  Column {
    Box(width: 20px, height: 20px, on click => pair = pair)
    Box(width: 20px, height: 20px, on click => pair = Pair(n: pair.n + 1, list: pair.list))
    Text("$large")
  }
}
"#;

fn main() {
    let (flags, names): (Vec<String>, Vec<String>) = std::env::args()
        .skip(1)
        .partition(|arg| arg.starts_with("--"));
    let has = |flag: &str| flags.iter().any(|given| given == flag);
    let wanted = |name: &str| names.is_empty() || names.iter().any(|wanted| wanted == name);
    let checked = mosaic_check::check(&Project::single("library.mos", SOURCE));
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let options = OptOptions {
        level: if has("--plain") {
            OptLevel::Dev
        } else {
            OptLevel::Release
        },
        // Nothing in the program calls these functions.
        keep_unused: true,
        ..OptOptions::default()
    };
    let program = Rc::new(opt(program, &options));
    if has("--show") {
        for (id, func) in program.funcs.iter_enumerated() {
            if wanted(func.name.as_str()) {
                println!("{}", mosaic_ir::print::func(&program, id));
            }
        }
        return;
    }
    let platform = Box::new(Memory::default());
    let mut runtime = Runtime::new(program.clone(), platform, Options::default());
    for (name, size) in CASES.into_iter().filter(|(name, _)| wanted(name)) {
        let mut funcs = program.funcs.iter_enumerated();
        let func = funcs.find(|(_, func)| func.name.as_str() == name);
        let (func, _) = func.expect("the source has it");
        let start = Instant::now();
        let result = runtime.call(func, &mut [Value::Int(size)]);
        let time = start.elapsed().as_secs_f64() * 1e3;
        println!("{name:12} {time:8.1} ms  {result:?}");
    }
    for (name, y) in [("no_change", 10.0), ("a_change", 30.0)] {
        if !wanted(name) {
            continue;
        }
        let mut shown = Shown::with(CHANGES, Options::default());
        let start = Instant::now();
        for _ in 0..1000 {
            shown.pointer(0, PointerAction::Down, 0, 10.0, y);
            shown.pointer(0, PointerAction::Up, 0, 10.0, y);
        }
        let time = start.elapsed().as_secs_f64() * 1e3;
        println!("{name:12} {time:8.1} ms");
    }
}
