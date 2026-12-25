//! How long a few functions take: `cargo run --release -p mosaic_interp --example bench`.
//!
//! `bench.c` beside this has the same functions in C. With `-- --plain`, the program isn't optimized. With names after it, only those
//! functions run, for a profiler or for counting instructions.

#[path = "../tests/common/mod.rs"]
mod common;

use std::rc::Rc;
use std::time::Instant;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::Program;
use mosaic_ir::opt::{OptLevel, OptOptions, opt};

const SOURCE: &str = r#"
func collatz(most: int) -> int {
  var best = 0
  var at = 0
  for start in 1..<most {
    var n = start
    var steps = 0
    while n != 1 {
      n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 }
      steps += 1
    }
    if steps > best { best = steps; at = start }
  }
  return at
}

func mix(count: int) -> int {
  var x = 1
  var sum = 0
  for i in 0..<count {
    x = (x * 75 + 74) % 65537
    sum = (sum + (x ^ i)) % 1000003
  }
  return sum
}

func fib(n: int) -> int = if n < 2 { n } else { fib(n - 1) + fib(n - 2) }

func waves(count: int) -> int {
  var x = 0.5
  var sum = 0.0
  for i in 0..<count {
    x = 3.7 * x * (1.0 - x)
    sum += x
  }
  return sum.round()
}

func sieve(most: int) -> int {
  var is_prime: List<bool> = []
  for i in 0..<most { is_prime.push(true) }
  var count = 0
  for i in 2..<most {
    if is_prime[i] {
      count += 1
      var j = i + i
      while j < most { is_prime[j] = false; j += i }
    }
  }
  return count
}

struct Body { x: float  v: float }

func bodies(rounds: int) -> int {
  var all: List<Body> = []
  for i in 0..<100 { all.push(Body(1.0, 0.0)) }
  for round in 0..<rounds {
    for i in 0..<100 {
      all[i].v = all[i].v - all[i].x * 0.01
      all[i].x = all[i].x + all[i].v * 0.01
    }
  }
  return (all[99].x * 1000.0).round()
}

func words(count: int) -> int {
  var text = ""
  var found = 0
  for i in 0..<count {
    let word = "word $i,"
    if word.contains("7") { found += 1 }
    text += word
    if text.count > 1000 { text = "" }
  }
  return found
}
"#;

const CASES: [(&str, i64); 7] = [
    ("collatz", 100_000),
    ("mix", 20_000_000),
    ("fib", 32),
    ("waves", 20_000_000),
    ("sieve", 5_000_000),
    ("bodies", 20_000),
    ("words", 500_000),
];

/// The program as it is written, or optimized as for people.
fn program(is_plain: bool) -> Program {
    let program = common::lower(SOURCE);
    if is_plain {
        return program;
    }
    let options = OptOptions {
        level: OptLevel::Release,
        // Nothing in the program calls these functions.
        keep_unused: true,
        ..OptOptions::default()
    };
    opt(program, &options)
}

fn main() {
    let (flags, names): (Vec<String>, Vec<String>) = std::env::args()
        .skip(1)
        .partition(|arg| arg.starts_with("--"));
    let program = Rc::new(program(flags.iter().any(|flag| flag == "--plain")));
    let platform = Box::new(Memory::default());
    let mut runtime = Runtime::new(program.clone(), platform, Options::default());
    for (name, size) in CASES {
        if !names.is_empty() && !names.iter().any(|wanted| wanted == name) {
            continue;
        }
        let mut funcs = program.funcs.iter_enumerated();
        let func = funcs.find(|(_, func)| func.name.as_str() == name);
        let (func, _) = func.expect("the source has it");
        let start = Instant::now();
        let result = runtime.call(func, &mut [Value::Int(size)]);
        let time = start.elapsed().as_secs_f64() * 1e3;
        println!("{name:8} {time:8.1} ms  {result:?}");
    }
}
