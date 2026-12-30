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

const PAIRS_H: &str = r#"
typedef struct cup cup;
typedef struct jar jar;
cup *cup_open(int n);
void cup_close(cup *c);
int cup_size(cup *c);
jar *jar_open(int n);
void jar_close(jar *j);
int jar_size(jar *j);
int still_open(void);
"#;

const PAIRS_C: &str = r#"
#include "pairs/pairs.h"
#include <stdlib.h>
struct cup { int n; };
struct jar { int n; };
static int left;
cup *cup_open(int n) { cup *c = malloc(sizeof *c); c->n = n; left++; return c; }
void cup_close(cup *c) { left--; free(c); }
int cup_size(cup *c) { return c->n; }
jar *jar_open(int n) { jar *j = malloc(sizeof *j); j->n = n * 10; left++; return j; }
void jar_close(jar *j) { left--; free(j); }
int jar_size(jar *j) { return j->n; }
int still_open(void) { return left; }
"#;

/// All handles have one type in C, so what lists and maps need for them may only be written once.
#[test]
fn collections_of_two_types_of_handles() {
    let source = r#"
extern c "./pairs.h" {
  type Cup = "cup *" close: cup_close
  type Jar = "jar *" close: jar_close
  func cup_open(n: int) -> Cup
  func cup_close(cup: Cup)
  func cup_size(cup: Cup) -> int
  func jar_open(n: int) -> Jar
  func jar_close(jar: Jar)
  func jar_size(jar: Jar) -> int
  func still_open() -> int
}

func case_lists() -> string needs {} {
  var cups: List<Cup> = []
  var jars: List<Jar> = []
  for n in 1..<4 {
    cups.push(cup_open(n))
    jars.push(jar_open(n))
  }
  let more = cups.concat(cups)
  cups.remove(at: 0)
  return "${more.map(c => cup_size(c)).sum()} ${cups.count} ${jars.map(j => jar_size(j)).sum()}"
}

func case_optionals() -> string needs {} {
  let cups: List<Cup?> = [cup_open(1), none]
  let jars: List<Jar?> = [none, jar_open(2), none]
  var sum = 0
  for cup in cups { if let c = cup { sum += cup_size(c) } }
  for jar in jars { if let j = jar { sum += jar_size(j) } }
  return "$sum"
}

func case_maps() -> string needs {} {
  var cups: Map<string, Cup> = [:]
  var jars: Map<string, Jar> = [:]
  var maybe_cups: Map<int, Cup?> = [:]
  var maybe_jars: Map<int, Jar?> = [:]
  for n in 1..<3 {
    cups["$n"] = cup_open(n)
    jars["$n"] = jar_open(n)
    maybe_cups[n] = cups["1"]
    maybe_jars[n] = jars["2"]
  }
  let sizes = cups.values.map(c => cup_size(c)).concat(jars.values.map(j => jar_size(j)))
  return "${sizes.sum()} ${maybe_cups.count + maybe_jars.count}"
}

// When the ones before were closed is up to the program, but now all of them are.
func case_all_are_closed() -> string needs {} = "${still_open()}"
"#;
    let (project, program) = build("pairs", source, ("pairs.h", PAIRS_H));
    let ends = vec![
        value("12 2 60"),
        value("21"),
        value("33 4"),
        value("0"),
    ];
    let library = [File {
        name: "pairs.c".into(),
        text: PAIRS_C.replace(
            "pairs/pairs.h",
            &format!("{}/pairs/pairs.h", env!("CARGO_TARGET_TMPDIR")),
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

const HUBS_H: &str = r#"
#include <stddef.h>
#include <stdint.h>
#define HUB_ON 5
#define HUB_OFF 9
typedef struct hub hub;
typedef void hub_changed(void *with, int mode, const unsigned char *name, long long rows, hub *same);
hub *hub_open(const char *name);
void hub_close(hub *h);
const char *hub_name(const hub *h);
void hub_load(hub *h, const uint8_t *data, int64_t size);
int hub_byte(hub *h, int at);
void *hub_on_change(hub *h, hub_changed *f, void *with);
void hub_change(hub *h, int mode, const char *name);
int hub_each(int n, int (*f)(int i, void *with), void *with);
int hub_pick(hub *(*f)(void *with), void *with);
void hub_bytes(void (*f)(void *with, const void *data, size_t size), void *with);
void hub_save(void (*f)(void *with), void *with);
void hub_call_saved(void);
int hub_slow(int n);
int hub_far(int n, void (*f)(void *with, int i), void *with);
int hub_wait(hub *h);
void hub_stop(hub *h);
int hub_stops(hub *h);
void hub_once(int (*f)(void));
void hub_twice(void (*f)(void *a, void *b), void *with);
"#;

const HUBS_C: &str = r#"
#include "hubs/hubs.h"
#include <stdlib.h>
#include <string.h>
struct hub { const char *name; const uint8_t *data; hub_changed *f; void *with; int stops; };
hub *hub_open(const char *name) {
  hub *h = calloc(1, sizeof *h);
  h->name = name;
  return h;
}
void hub_close(hub *h) { free(h); }
const char *hub_name(const hub *h) { return h->name; }
void hub_load(hub *h, const uint8_t *data, int64_t size) { h->data = size ? data : NULL; }
int hub_byte(hub *h, int at) { return h->data[at]; }
void *hub_on_change(hub *h, hub_changed *f, void *with) {
  h->f = f, h->with = with;
  return NULL;
}
void hub_change(hub *h, int mode, const char *name) {
  if (h->f) h->f(h->with, mode, (const unsigned char *)name, 1LL << 40, h);
}
int hub_each(int n, int (*f)(int i, void *with), void *with) {
  int sum = 0;
  for (int i = 0; i < n; i++) sum += f(i, with);
  return sum;
}
int hub_pick(hub *(*f)(void *with), void *with) {
  hub *h = f(with);
  return h ? (int)strlen(h->name) : -1;
}
void hub_bytes(void (*f)(void *with, const void *data, size_t size), void *with) { f(with, "\1\2\3", 3); }
static void (*saved)(void *with);
static void *saved_with;
void hub_save(void (*f)(void *with), void *with) { saved = f, saved_with = with; }
void hub_call_saved(void) { saved(saved_with); }
int hub_slow(int n) { return n; }
int hub_far(int n, void (*f)(void *with, int i), void *with) {
  for (int i = 0; i < n; i++) f(with, i);
  return n;
}
int hub_wait(hub *h) {
  while (!__atomic_load_n(&h->stops, __ATOMIC_ACQUIRE)) {}
  return -1;
}
void hub_stop(hub *h) { __atomic_fetch_add(&h->stops, 1, __ATOMIC_RELEASE); }
int hub_stops(hub *h) { return h->stops; }
void hub_once(int (*f)(void)) { f(); }
void hub_twice(void (*f)(void *a, void *b), void *with) { f(with, with); }
"#;

/// `keep`, functions for C, and `cancel:`.
#[test]
fn a_block_of_c_that_keeps_and_calls() {
    let source = r#"
import std.tasks.{first}

extern c "./hubs.h" {
  type Hub = "hub *" close: hub_close cancel: hub_stop
  enum Mode = "int" {
    case on = "HUB_ON"
    case off = "HUB_OFF"
  }
  func hub_open(keep name: string) -> Hub
  func hub_close(hub: Hub)
  func hub_name(hub: Hub) -> string
  func hub_load(hub: Hub, keep data: Bytes)
  func hub_byte(hub: Hub, at: int) -> int
  func hub_on_change(hub: Hub, keep changed: (Mode?, string?, int64, Hub) -> void)
  func hub_change(hub: Hub, mode: int, name: string?)
  func hub_each(n: int, f: (int) -> int) -> int
  func hub_pick(f: () -> Hub?) -> int
  func hub_bytes(f: (Bytes) -> void)
  func hub_save(f: () -> void)
  func hub_call_saved()
  async func hub_slow(n: int) -> int
  async func hub_far(n: int, f: (int) -> void) -> int
  async func hub_wait(hub: Hub) -> int
  func hub_stop(hub: Hub)
  func hub_stops(hub: Hub) -> int
}

async func case_kept() -> string needs {} {
  let more = "!".repeated(2)
  let hub = hub_open("hub$more")
  var data: Bytes = [1, 2]
  data.push(3)
  hub_load(hub, data)
  data[2] = 4
  hub_on_change(hub, (mode, name, rows, same) => {
    print("${if (mode ?? .off) == .on { "on" } else { "other" }} ${name ?? "none"} $rows ${hub_name(same)}$more")
  })
  hub_change(hub, 5, "a")
  hub_change(hub, 6, none)
  print("first")
  let n = await hub_slow(3)
  return "$n ${hub_byte(hub, 2)} ${data[2]}"
}

func case_at_once() -> string needs {} {
  let by = "ab".count
  hub_bytes(data => print("${data.count} ${data[2]}"))
  let picked = hub_pick(() => hub_open("a".repeated(by)))
  return "${hub_each(4, i => i * by)} $picked ${hub_pick(() => none)}"
}

func case_too_late() -> string needs {} {
  let more = "!".repeated(2)
  hub_save(() => print(more))
  hub_call_saved()
  return ""
}

async func case_from_another_thread() -> string needs {} {
  let more = "!".repeated(2)
  return "${await hub_far(2, i => print("$i$more"))}"
}

async func case_cancelled() -> string needs {} {
  let hub = hub_open("waits")
  let n = await first(async () => await hub_wait(hub), async () => await hub_slow(2))
  return "$n ${hub_stops(hub)}"
}

async func case_cancelled_while_it_waits() -> string needs {} {
  let hub = hub_open("waits")
  let wait = async () => await hub_wait(hub)
  // The second call has the same handle, so it can't begin before the first one ends.
  let n = await first(wait, wait, async () => await hub_slow(4))
  return "$n ${hub_stops(hub) > 0}"
}
"#;
    let (project, program) = build("hubs", source, ("hubs.h", HUBS_H));
    let ran = |printed: &[&str], end: End| Ran {
        printed: printed.iter().map(|line| (*line).to_owned()).collect(),
        end,
    };
    let right = [
        ran(
            &[
                "first",
                "on a 1099511627776 hub!!!!",
                "other none 1099511627776 hub!!!!",
            ],
            value("3 3 4"),
        ),
        ran(&["3 3"], value("12 2 -1")),
        ran(
            &[],
            stop(
                "extern.callback",
                "`f` was called after `hub_save` had ended",
            ),
        ),
        ran(&["0!!", "1!!"], value("2")),
        ran(&[], value("2 1")),
        ran(&[], value("4 true")),
    ];
    let library = [File {
        name: "hubs.c".into(),
        text: HUBS_C.replace(
            "hubs/hubs.h",
            &format!("{}/hubs/hubs.h", env!("CARGO_TARGET_TMPDIR")),
        ),
    }];
    let funcs = cases(&program);
    compare(&program, project.sources(), &funcs, &right, &library, 4);
}

/// Without the `void *`, or with two, nobody knows which function is meant. The C compiler finds it.
#[test]
fn functions_for_c_need_a_context() {
    let wrong = [
        (
            "func hub_once(f: () -> int)",
            "hub_once(() => 1)",
            "has no `void *` behind the function",
        ),
        (
            "type Any = \"void *\"\n  func hub_twice(f: (Any) -> void)",
            "hub_twice(_ => print(\"a\"))",
            "gets a `void *` as the first and as the last argument",
        ),
        (
            "func hub_each(n: int, f: (string) -> int) -> int",
            "print(\"${hub_each(1, _ => 1)}\")",
            "",
        ),
    ];
    let library = [File {
        name: "hubs.c".into(),
        text: HUBS_C.replace(
            "hubs/hubs.h",
            &format!("{}/wrong_hubs/hubs.h", env!("CARGO_TARGET_TMPDIR")),
        ),
    }];
    for (declared, call, wanted) in wrong {
        let source = format!(
            "extern c \"./hubs.h\" {{\n  {declared}\n}}\nfunc case_wrong() needs {{}} {{\n  {call}\n}}\n"
        );
        let (project, program) = build("wrong_hubs", &source, ("hubs.h", HUBS_H));
        let result = common::run_with(
            &program,
            project.sources(),
            &cases(&program),
            &common::WAYS[0],
            &[f64::INFINITY],
            &library,
            &[],
        );
        let Err(message) = result else {
            panic!("`{declared}` is accepted")
        };
        assert!(
            message.starts_with("the C library") && message.contains(wanted),
            "`{declared}`: {message}"
        );
    }
}

const GATES: &str = r#"
use std::sync::atomic::{AtomicI32, Ordering};
pub struct Gate(AtomicI32);
pub fn gate() -> Gate { Gate(AtomicI32::new(0)) }
pub fn stop(gate: &Gate) { gate.0.fetch_add(1, Ordering::Release); }
pub fn stops(gate: &Gate) -> i32 { gate.0.load(Ordering::Acquire) }
pub fn wait(gate: &Gate) -> i32 {
    while gate.0.load(Ordering::Acquire) == 0 { std::hint::spin_loop(); }
    -1
}
"#;

#[test]
fn a_call_of_rust_is_cancelled() {
    let source = r#"
import std.tasks.{first}

extern rust "./gates.rs" {
  type Gate cancel: stop
  func gate() -> Gate
  func stop(gate: Gate)
  func stops(gate: Gate) -> int
  async func wait(gate: Gate) -> int
  async func slow(n: int) -> int = "|n| n * 3"
}

async func case_cancelled() -> string needs {} {
  let own = gate()
  let n = await first(async () => await wait(own), async () => await slow(2))
  return "$n ${stops(own)}"
}
"#;
    let (project, program) = build("gates", source, ("gates.rs", GATES));
    run(&project, &program, vec![value("6 1")], &[], 2);
}
