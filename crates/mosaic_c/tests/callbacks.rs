//! Function values that libraries keep: they are called later, in turns of their own, and from other threads.

mod common;

use common::foreign::{attach, cases, checked, compare, folder, stop};
use common::{End, Ran};
use mosaic_base::SourceMap;
use mosaic_c::File;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize, Program};

/// The bodies of the functions without `case` in their name are never used.
const PROGRAM: &str = r#"
async func wait(n: int) -> int needs { } { return n }
func keep(f: (string, List<int>) -> void) needs { } {}
func call(text: string) needs { } {}
func forget() needs { } {}
func now(f: (int) -> int) -> int needs { } { return 0 }
async func each(n: int, f: (int) -> void) needs { } {}
async func ask(f: (int) -> string) needs { } {}

async func case_kept() -> int needs { } {
  let more = "!".repeated(2)
  keep((text, ns) => print("$text$more ${ns.count}"))
  call("late")
  call("later")
  print("first")
  let n = await wait(3)
  call("last")
  forget()
  print("$n")
  return await wait(4)
}
async func case_never_called() -> int needs { } {
  let more = "!".repeated(2)
  keep((text, ns) => print("$text$more"))
  forget()
  return await wait(1)
}
async func case_from_another_thread() -> int needs { } {
  let more = "!".repeated(2)
  await each(3, i => print("$i$more"))
  return 1
}
async func case_without_waiting() -> int needs { } {
  let by = "ab".count
  let n = now(x => x * by) + now(x => x + by)
  return await wait(n)
}
async func case_too_late() -> int needs { } {
  await ask(i => "$i")
  return 1
}
"#;

/// What the cases do. The library calls what it keeps with `[1, 2]` as the list.
fn right() -> Vec<Ran> {
    let done = |printed: &[&str], value: &str| Ran {
        printed: printed.iter().map(|line| (*line).to_owned()).collect(),
        end: End::Value(value.into()),
    };
    let message = "foreign code called a function that gives a result after the call that it was given to, or on another thread";
    vec![
        done(&["first", "late!! 2", "later!! 2", "3", "last!! 2"], "4"),
        done(&[], "1"),
        done(&["0!!", "1!!", "2!!"], "1"),
        done(&[], "19"),
        Ran {
            printed: Vec::new(),
            end: stop("extern.callback", message),
        },
    ]
}

fn program(lang: &str, source: &str, functions: &[(&str, &str)]) -> (Program, Vec<FuncId>) {
    let mut program = checked(PROGRAM);
    attach(&mut program, lang, source, functions);
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Speed)
    };
    let program = opt(program, &options);
    let cases = cases(&program);
    (program, cases)
}

const LISTENERS: &str = r#"
use std::sync::Mutex;
type Listener = Box<dyn Fn(&str, &[i32]) + Send>;
static KEPT: Mutex<Vec<Listener>> = Mutex::new(Vec::new());
pub fn keep(f: impl Fn(&str, &[i32]) + Send + 'static) { KEPT.lock().unwrap().push(Box::new(f)); }
pub fn call(text: &str) { KEPT.lock().unwrap().iter().for_each(|f| f(text, &[1, 2])); }
pub fn forget() { KEPT.lock().unwrap().clear(); }
/// One thread of its own for each number, one after the other.
pub fn each(n: i32, f: impl Fn(i32) + Send + Sync) {
    for i in 0..n { std::thread::scope(|all| { all.spawn(|| f(i)); }); }
}
pub fn ask(f: impl Fn(i32) -> String) { f(1); }
"#;

#[test]
fn rust_calls_functions_of_the_program() {
    let (_, sources) = folder("callbacks", "listeners.rs", LISTENERS);
    let functions = [
        ("wait", "|n| n"),
        ("keep", ""),
        ("call", ""),
        ("forget", ""),
        ("now", "|f| f(f(3))"),
        ("each", ""),
        ("ask", ""),
    ];
    let (program, cases) = program("rust", "./listeners.rs", &functions);
    compare(&program, &sources, &cases, &right(), &[], 8);
}

/// Stands in for an engine, which has one thread: that of the program.
const ENGINE: &str = r#"
#include "mosaic/program.h"
#include <stdlib.h>
#include <string.h>
#include <assert.h>
static mos_callback *kept;
static void free_answer(mos_answer *answer) { free((void *)(uintptr_t)answer->at); }
static void give(mos_answer *to, const void *at, size_t count) {
  uint8_t *copy = malloc(count + 1);
  if (count) memcpy(copy, at, count);
  *to = (mos_answer){copy, count, 0, free_answer, MOS_GIVEN};
}
static int ask(mos_callback *f, int n) {
  mos_answer answer = {0};
  mos_callback_call(f, true, (const uint8_t *)&n, sizeof n, &answer);
  if (answer.count == sizeof n) memcpy(&n, answer.at, sizeof n);
  if (answer.free) answer.free(&answer);
  return n;
}
void mos_js_release(void *handle) { (void)handle; }
void mos_js_call(const mos_js_function *f, const uint8_t *args, size_t count, mos_answer *to) {
  const char *run = f->expression;
  mos_callback *callback = NULL;
  int n = 0;
  if (*f->signature == '&') memcpy(&callback, args, sizeof callback);
  if (*f->signature == 'i') memcpy(&n, args, sizeof n);
  if (!strcmp(run, "keep")) {
    assert(!strcmp(f->signature, "&(t[i)v=v"));
    kept = callback;
    give(to, NULL, 0);
  } else if (!strcmp(run, "call")) {
    uint8_t packed[64];
    int32_t list[3] = {2, 1, 2};
    mos_answer answer = {0};
    memcpy(packed, args, count), memcpy(packed + count, list, sizeof list);
    if (kept) mos_callback_call(kept, true, packed, count + sizeof list, &answer);
    assert(!answer.at && answer.state == MOS_GIVEN);
    give(to, NULL, 0);
  } else if (!strcmp(run, "forget")) {
    mos_callback_end(kept, true), kept = NULL;
    give(to, NULL, 0);
  } else if (!strcmp(run, "now")) {
    assert(!strcmp(f->signature, "&(i)i=i"));
    n = ask(callback, ask(callback, 3));
    mos_callback_end(callback, true);
    give(to, &n, sizeof n);
  } else {
    assert(!strcmp(run, "wait"));
    give(to, &n, sizeof n);
  }
}
// The promise of a function has its value later; what it does before that may already be later than the call.
typedef struct { mos_work own, *work; const mos_js_function *function; mos_answer *answer; mos_callback *callback; int n; } promise;
static void nothing(mos_work *own) { (void)own; }
static void goes_on(mos_work *own, mos_op *op) {
  promise *p = (promise *)own;
  if (p->callback && !strcmp(p->function->expression, "each"))
    for (int i = 0; i < p->n; i++) ask(p->callback, i);
  else if (p->callback)
    ask(p->callback, 1);
  if (p->callback) {
    mos_callback_end(p->callback, true), p->callback = NULL;
    give(p->answer, NULL, 0);
    mos_work_start(op, own);
    return;
  }
  mos_work *work = p->work;
  free(p);
  work->done(work, op);
}
void mos_js_start(const mos_js_function *f, const uint8_t *args, size_t count, mos_op *op, mos_work *work, mos_answer *answer) {
  promise *p = calloc(1, sizeof *p);
  *p = (promise){{nothing, goes_on, NULL, 0, NULL}, work, f, answer, NULL, 0};
  bool has_n = *f->signature == 'i';
  if (has_n) memcpy(&p->n, args, sizeof p->n);
  if (strchr(f->signature, '&')) memcpy(&p->callback, args + (has_n ? sizeof p->n : 0), sizeof p->callback);
  else mos_js_call(f, args, count, answer);
  mos_work_start(op, &p->own);
}
"#;

#[test]
fn javascript_calls_functions_of_the_program() {
    let names = ["wait", "keep", "call", "forget", "now", "each", "ask"];
    let (program, cases) = program("js", "listeners", &names.map(|name| (name, "")));
    let engine = [File {
        name: "engine.c".into(),
        text: ENGINE.into(),
    }];
    compare(
        &program,
        &SourceMap::default(),
        &cases,
        &right(),
        &engine,
        8,
    );
}
