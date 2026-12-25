//! `extern` blocks as they stand in a program: what the checker makes of them and what the generator does with that belong together.

mod common;

use std::path::{Path, PathBuf};

use common::foreign::{cases, compare, stop};
use common::{End, Ran};
use mosaic_c::File;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Optimize, Program};

/// Checks a program that lies in a folder with a library next to it.
fn build(name: &str, source: &str, (file, library): (&str, &str)) -> (Project, Program) {
    let folder: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join(file), library).expect("written");
    let mut project = Project::new();
    let app = project.add_package("app", format!("{}/", folder.display()));
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{errors:#?}");
    let keep_all = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &keep_all).expect("no endless types");
    let keep_unused = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Speed)
    };
    (project, opt(program, &keep_unused))
}

fn value(text: &str) -> End {
    End::Value(format!("{text:?}"))
}

fn run(project: &Project, program: &Program, ends: Vec<End>, more: &[File], count: usize) {
    let funcs = cases(program);
    assert_eq!(funcs.len(), ends.len());
    let right: Vec<Ran> = ends
        .into_iter()
        .map(|end| Ran {
            printed: Vec::new(),
            end,
        })
        .collect();
    compare(program, project.sources(), &funcs, &right, more, count);
}

const TAPES_H: &str = r#"
#include <stddef.h>
#include <stdint.h>
#define TAPE_OK 0
#define TAPE_VERSION "2.1"
typedef struct tape tape;
typedef struct Span { int32_t from; float width; _Bool is_open; } Span;
static const double TAPE_SPEED = 4.75;
extern int tape_count;
int tape_open(const char *name, tape **out);
void tape_close(tape *t);
uint32_t tape_read(tape *t, int32_t *rest);
const char *tape_name(const tape *t);
float tape_mean(const float *xs, size_t count);
Span tape_span(Span a, Span b);
int32_t tape_slow(int32_t n);
"#;

const TAPES_C: &str = r#"
#include "tapes/tapes.h"
#include <stdlib.h>
struct tape { char name[16]; int32_t left; };
int tape_count = 0;
int tape_open(const char *name, tape **out) {
  *out = NULL;
  if (!*name) return 7;
  tape *t = calloc(1, sizeof *t);
  for (int i = 0; i < 15 && name[i]; i++) t->name[i] = name[i], t->left++;
  tape_count++;
  *out = t;
  return TAPE_OK;
}
void tape_close(tape *t) { tape_count--; free(t); }
uint32_t tape_read(tape *t, int32_t *rest) { *rest = --t->left; return (uint8_t)t->name[t->left]; }
const char *tape_name(const tape *t) { return t->left > 5 ? NULL : t->name; }
float tape_mean(const float *xs, size_t count) {
  float sum = 0;
  for (size_t i = 0; i < count; i++) sum += xs[i];
  return count ? sum / (float)count : 0;
}
Span tape_span(Span a, Span b) { return (Span){a.from, a.width + b.width, a.is_open || b.is_open}; }
int32_t tape_slow(int32_t n) { return n * 2; }
"#;

#[test]
fn a_block_of_c() {
    let source = r#"
extern c "./tapes.h" {
  type Tape = "tape *" close: tape_close
  struct Span {
    from: int
    width: float32
    is_open: bool
  }
  const TAPE_OK: int
  const TAPE_VERSION: string
  const TAPE_SPEED: float
  const tape_count: int
  func tape_open(name: string, out tape: Tape?) -> int
  func tape_close(tape: Tape)
  func tape_read(tape: Tape, out rest: int) -> char
  func tape_name(tape: Tape) -> string?
  pure func mean(xs: List<float32>) -> float32 = "tape_mean"
  pure func join(a: Span, b: Span) -> Span = "tape_span"
  async func tape_slow(n: int) -> int
}

func case_constants() -> string needs {} = "$TAPE_OK $TAPE_VERSION $TAPE_SPEED $tape_count"

func opened(name: string) -> Result<Tape, int> needs {} {
  let (code, tape) = tape_open(name)
  if code != TAPE_OK {
    return .error(code)
  }
  return .ok(tape ?? panic("no tape"))
}

func case_handles() -> string needs {} {
  var text = "${opened("") is .error(7)} $tape_count"
  // Made here, so that nobody but the border ends it with a zero. Its four bytes fill a block.
  if let .ok(tape) = opened("${tape_count}tab") {
    let (letter, rest) = tape_read(tape)
    text += " $letter $rest ${tape_name(tape) ?? "none"} $tape_count"
  }
  return text
}

func case_no_name() -> string needs {} = match opened("abcdefg") {
  case ok(tape) => tape_name(tape) ?? "none"
  case error(code) => "$code"
}

func case_used_after_the_end() -> string needs {} {
  let (_, tape) = tape_open("x")
  let there = tape else {
    return "not opened"
  }
  tape_close(there)
  return tape_name(there) ?? "none"
}

func case_values() -> string {
  let both = join(Span(from: 3, width: 1.5, is_open: false), Span(from: 9, width: 2, is_open: true))
  return "${both.from} ${both.width} ${both.is_open} ${mean([1, 2, 6])} ${mean([])}"
}

async func case_waits() -> string needs {} {
  let (a, b) = await (tape_slow(4), tape_slow(5))
  // The handles of the cases before are gone.
  return "$a $b $tape_count"
}
"#;
    let (project, program) = build("tapes", source, ("tapes.h", TAPES_H));
    let ends = vec![
        value("0 2.1 4.75 0"),
        value("true 0 b 3 0tab 1"),
        value("none"),
        stop(
            "extern.closed",
            "a closed handle was given to a foreign function",
        ),
        value("3 3.5 true 3 0"),
        value("8 10 0"),
    ];
    let library = [File {
        name: "tapes.c".into(),
        text: TAPES_C.replace(
            "tapes/tapes.h",
            &format!("{}/tapes/tapes.h", env!("CARGO_TARGET_TMPDIR")),
        ),
    }];
    run(&project, &program, ends, &library, 4);
}

const LEDGER: &str = r#"
use std::cell::Cell;
pub const LIMIT: u32 = 40;
pub static NAME: &str = "ledger";
pub struct Ledger { sum: Cell<i32> }
pub struct Entry { pub who: String, pub cents: i32 }
pub fn ledger() -> Ledger { Ledger { sum: Cell::new(0) } }
pub fn add(ledger: &Ledger, entry: Entry) -> Result<i32, String> {
    let sum = ledger.sum.get().checked_add(entry.cents).filter(|n| *n <= 40);
    let sum = sum.ok_or_else(|| format!("{} has too much", entry.who))?;
    ledger.sum.set(sum);
    Ok(sum)
}
pub fn each(words: &[&str], change: impl Fn(&str) -> i32) -> Vec<i32> {
    words.iter().map(|word| change(word)).collect()
}
"#;

#[test]
fn a_block_of_rust() {
    let source = r#"
extern rust "./ledger.rs" {
  type Ledger
  struct Entry {
    who: string
    cents: int
  }
  const LIMIT: uint32
  const NAME: string
  func ledger() -> Ledger
  func add(ledger: Ledger, entry: Entry) -> Result<int, string>
  func each(words: List<string>, change: (string) -> int) -> List<int>
  async func slow(n: int) -> int = "|n| n * 3"
}

func case_constants() -> string needs {} = "$LIMIT $NAME"

func case_results() -> string needs {} {
  let book = ledger()
  var text = ""
  for cents in [15, 25, 1] {
    text += match add(book, Entry(who: "Ana", cents: cents)) {
      case ok(sum) => "$sum "
      case error(reason) => reason
    }
  }
  return text
}

func case_functions() -> string needs {} {
  let more = if LIMIT == 40 { 40 } else { 0 }
  return each(["a", "bcd"], word => word.count + more).map(n => "$n").join(" ")
}

async func case_waits() -> string needs {} = "${await slow(14)}"
"#;
    let (project, program) = build("ledgers", source, ("ledger.rs", LEDGER));
    let ends = vec![
        value("40 ledger"),
        value("15 40 Ana has too much"),
        value("41 43"),
        value("42"),
    ];
    run(&project, &program, ends, &[], 2);
}
