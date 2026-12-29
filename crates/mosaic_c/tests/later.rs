//! Async functions of foreign libraries: they run on other threads, and those with the same handle one after the other.

mod common;

use common::foreign::{attach, compare, folder, stop};
use common::{End, Ran, Way, difference, run_with, setting, ways};
use mosaic_base::SourceMap;
use mosaic_c::File;
use mosaic_ir::builder::*;
use mosaic_ir::{
    Count, Expr, ExprKind, FuncId, IntTy, Memory, Opaque, Optimize, Program, Ty, TyId,
    TypeTable as T,
};

const HEADER: &str = r#"
#include <stdint.h>
typedef struct store Store;
typedef struct Note { int32_t n; const char *text; } Note;
typedef struct Held { Store *store; int32_t n; } Held;
Store *open_store(int32_t n);
void close_store(Store *s);
typedef struct page Page;
Page *open_page(Store *s);
void close_page(Page *p);
int32_t open_stores(void);
int32_t take(Store *s);
int32_t slow_take(Store *s);
int32_t slow_add(int32_t a, int32_t b);
const char *slow_text(const char *name);
Store *slow_open(int32_t n);
double slow_mean(const double *xs, int count);
Note slow_note(Note note);
Held slow_held(Held held);
int slow_two(Store **a, Store **b);
void slow_nothing(int32_t n);
uint8_t *slow_bytes(int32_t n, int32_t *size);
void free_bytes(uint8_t *bytes);
typedef struct cursor Cursor; // which needs its store
Cursor *open_cursor(Store *s);
Cursor *slow_cursor(Store *s);
int32_t slow_next(Cursor *c);
void close_cursor(Cursor *c);
"#;

/// A `Store` isn't made for several threads: when two use it at once, numbers get lost, and a sanitizer sees it.
const LIBRARY: &str = r#"
#define _DEFAULT_SOURCE // usleep
#include "store.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
struct store { int32_t left, cursors; };
static int opened;
static void nap(void) { usleep(2000); }
Store *open_store(int32_t n) {
  Store *s = malloc(sizeof *s);
  *s = (Store){n, 0};
  __atomic_add_fetch(&opened, 1, __ATOMIC_SEQ_CST);
  return s;
}
void close_store(Store *s) {
  if (s->cursors) abort();
  __atomic_sub_fetch(&opened, 1, __ATOMIC_SEQ_CST);
  free(s);
}
struct page { Store *of; };
Page *open_page(Store *s) { Page *p = malloc(sizeof *p); p->of = s; return p; }
void close_page(Page *p) { p->of->left += 1000; free(p); } // in the middle of `slow_take`, this gets lost
int32_t open_stores(void) { return __atomic_load_n(&opened, __ATOMIC_SEQ_CST); }
int32_t take(Store *s) { return s->left--; }
int32_t slow_take(Store *s) { int32_t n = s->left; nap(); s->left = n - 1; return n; }
int32_t slow_add(int32_t a, int32_t b) { nap(); return a + b; }
const char *slow_text(const char *name) { // which is gone with the thread
  static _Thread_local char text[64];
  nap();
  if (!strcmp(name, "nobody")) return NULL;
  if (!strcmp(name, "broken")) return "\xC3(";
  snprintf(text, sizeof text, "Hi %s", name);
  return text;
}
Store *slow_open(int32_t n) { nap(); return n < 0 ? NULL : open_store(n); }
double slow_mean(const double *xs, int count) {
  double sum = 0;
  nap();
  for (int i = 0; i < count; i++) sum += xs[i];
  return count ? sum / count : 0;
}
Note slow_note(Note note) { note.text = slow_text(note.text); note.n++; return note; }
Held slow_held(Held held) { return (Held){open_store(slow_take(held.store)), held.n + 1}; }
int slow_two(Store **a, Store **b) { nap(); *a = open_store(1); *b = NULL; return 2; }
void slow_nothing(int32_t n) { nap(); if (n != 7) abort(); }
uint8_t *slow_bytes(int32_t n, int32_t *size) {
  uint8_t *bytes = malloc(2);
  nap();
  memset(bytes, n, 2);
  *size = n < 0 ? n : 2;
  return bytes;
}
void free_bytes(uint8_t *bytes) { bytes[0] = 'x'; free(bytes); }
struct cursor { Store *store; };
Cursor *open_cursor(Store *s) {
  Cursor *c = malloc(sizeof *c);
  c->store = s;
  s->cursors++;
  __atomic_add_fetch(&opened, 1, __ATOMIC_SEQ_CST);
  return c;
}
Cursor *slow_cursor(Store *s) { nap(); return open_cursor(s); }
int32_t slow_next(Cursor *c) { return slow_take(c->store); }
void close_cursor(Cursor *c) {
  c->store->cursors--;
  __atomic_sub_fetch(&opened, 1, __ATOMIC_SEQ_CST);
  free(c);
}
"#;

/// Makes async functions of a program, and calls of them.
struct Later {
    b: Builder,
    funcs: Vec<FuncId>,
    ends: Vec<Ran>,
}

/// An async function.
#[derive(Clone, Copy)]
struct Async {
    func: FuncId,
    ret: TyId,
    /// What a call of it is.
    task: TyId,
}

/// `f(…)`, which is a task.
fn started(f: Async, args: Vec<Expr>) -> Expr {
    make(ExprKind::Call(f.func, Vec::new(), args), f.task)
}

/// `await f(…)`
fn wait(f: Async, args: Vec<Expr>) -> Expr {
    make(ExprKind::Await(Box::new(started(f, args))), f.ret)
}

/// The types of several calls together, and of what they give.
#[derive(Clone, Copy)]
struct All {
    tasks: TyId,
    results: TyId,
}

/// `await (a(…), b(…))`
fn wait_all(all: All, calls: Vec<Expr>) -> Expr {
    let calls = make(ExprKind::Tuple(calls), all.tasks);
    make(ExprKind::Await(Box::new(calls)), all.results)
}

impl Later {
    /// Declares a foreign function.
    fn declare(&mut self, name: &str, params: &[TyId], ret: TyId) -> FuncId {
        let params: Vec<_> = params.iter().map(|ty| ("x", *ty)).collect();
        self.b.declare(name, &params, ret)
    }

    /// Declares an async one.
    fn slow(&mut self, name: &str, params: &[TyId], ret: TyId) -> Async {
        let func = self.declare(name, params, ret);
        self.async_func(func)
    }

    fn async_func(&mut self, func: FuncId) -> Async {
        let f = &mut self.b.program.funcs[func];
        f.is_async = true;
        f.is_pure = false;
        let ret = f.ret;
        let task = self.b.ty(Ty::Task(ret));
        Async { func, ret, task }
    }

    fn func(
        &mut self,
        name: &str,
        params: &[(&str, TyId)],
        ret: TyId,
        body: impl FnOnce(&mut Body<'_>) -> Expr,
    ) -> Async {
        let func = self.b.func(name, params, ret, body);
        self.async_func(func)
    }

    fn all(&mut self, funcs: &[Async]) -> All {
        let [tasks, results] = [|f: &Async| f.task, |f: &Async| f.ret]
            .map(|part| self.b.tuple(&funcs.iter().map(part).collect::<Vec<_>>()));
        All { tasks, results }
    }

    /// An async function without parameters, and how it ends.
    fn case(&mut self, ret: TyId, end: End, body: impl FnOnce(&mut Body<'_>) -> Expr) {
        let case = self.func(&format!("case{}", self.funcs.len()), &[], ret, body);
        self.funcs.push(case.func);
        self.ends.push(Ran {
            printed: Vec::new(),
            end,
        });
    }
}

fn value(text: &str) -> End {
    End::Value(text.into())
}

fn no_result(name: &str, what: &str, ty: &str) -> End {
    let message = format!("the foreign function `{name}` gave {what}, which isn't a `{ty}`");
    stop("extern.result", &message)
}

/// What handles of all languages do: `left` says how often something can be taken from a new one.
fn handles(
    l: &mut Later,
    handle: TyId,
    open: FuncId,
    close: Option<FuncId>,
    take: FuncId,
    slow_take: Async,
) {
    let three = l.all(&[slow_take; 3]);
    // The calls run one after the other, in this order, and what isn't async waits for those before it.
    l.case(T::INT, value("32"), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let calls = (0..3).map(|_| started(slow_take, vec![f.get(s)])).collect();
        let (all, second) = f.bind("all", wait_all(three, calls));
        let part = |i, by| {
            mul(
                make(ExprKind::Field(Box::new(f.get(all)), i), T::INT),
                int(by),
            )
        };
        let sum = add(add(part(0, 1), part(1, 10)), part(2, -10));
        block(
            vec![first, second],
            add(mul(sum, int(2)), f.call(take, vec![f.get(s)])),
        )
    });
    let taker = l.func("taker", &[("s", handle)], T::INT, |f| {
        f.call(take, vec![f.param(0)])
    });
    let two = l.all(&[slow_take, taker]);
    l.case(two.results, value("(5,4,)"), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let calls = vec![
            started(slow_take, vec![f.get(s)]),
            started(taker, vec![f.get(s)]),
        ];
        block(vec![first], wait_all(two, calls))
    });
    // A call has its own copy of the handle, and different ones don't wait for each other.
    let two = l.all(&[slow_take; 2]);
    l.case(two.results, value("(5,7,)"), |f| {
        let calls = [5, 7]
            .map(|n| {
                let s = f.call(open, vec![int(n)]);
                started(slow_take, vec![s])
            })
            .to_vec();
        wait_all(two, calls)
    });
    let many = 30;
    let all = l.all(&vec![slow_take; many]);
    let right: String = (1..=many).rev().map(|n| format!("{n},")).collect();
    l.case(all.results, value(&format!("({right})")), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(many as i32)]));
        let calls = (0..many)
            .map(|_| started(slow_take, vec![f.get(s)]))
            .collect();
        block(vec![first], wait_all(all, calls))
    });
    let Some(close) = close else { return };
    // Closing waits too, and nothing can start after it.
    let closer = l.func("closer", &[("s", handle)], T::INT, |f| {
        block(vec![discard(f.call(close, vec![f.param(0)]))], int(1))
    });
    let two = l.all(&[slow_take, closer]);
    l.case(two.results, value("(5,1,)"), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let calls = vec![
            started(slow_take, vec![f.get(s)]),
            started(closer, vec![f.get(s)]),
        ];
        block(vec![first], wait_all(two, calls))
    });
    let closed = stop(
        "extern.closed",
        "a closed handle was given to a foreign function",
    );
    l.case(T::INT, closed, |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        block(
            vec![first, discard(f.call(close, vec![f.get(s)]))],
            wait(slow_take, vec![f.get(s)]),
        )
    });
}

/// The ways that are asked for, and one that watches the threads.
fn with_threads(count: usize) -> Vec<Way> {
    let mut all = ways(count);
    if std::env::var_os("MOSAIC_WAYS").is_none() {
        all.push(Way {
            name: "clang with checked threads",
            command: "clang -fsanitize=thread -DCHECKED",
            optimize: Optimize::Balanced,
            sanitize: false,
            develop: false,
        });
    }
    all
}

#[test]
fn functions_in_c_run_on_other_threads() {
    let mut l = Later {
        b: Builder::new(),
        funcs: Vec::new(),
        ends: Vec::new(),
    };
    let opaque = l.b.program.opaques.push(Opaque {
        name: "Store".into(),
        foreign: Some("Store *".into()),
        close: None,
        cancel: None,
    });
    let store = l.b.ty(Ty::Opaque(opaque));
    let below = l.b.program.opaques.push(Opaque {
        name: "Cursor".into(),
        foreign: Some("Cursor *".into()),
        close: None,
        cancel: None,
    });
    let cursor = l.b.ty(Ty::Opaque(below));
    let maybe = l.b.optional(store);
    let note = l.b.strukt("Note", &[], &[("n", T::INT), ("text", T::STR)]);
    let held = l.b.strukt("Held", &[], &[("store", store), ("n", T::INT)]);
    let (note, held) = (l.b.struct_ty(note), l.b.struct_ty(held));
    let floats = l.b.list(T::FLOAT);
    let outs = l.b.tuple(&[T::INT, maybe, maybe]);
    let open = l.declare("open_store", &[T::INT], store);
    let close = l.declare("close_store", &[store], T::VOID);
    let stores = l.declare("open_stores", &[], T::INT);
    let take = l.declare("take", &[store], T::INT);
    let slow_take = l.slow("slow_take", &[store], T::INT);
    let slow_add = l.slow("slow_add", &[T::INT, T::INT], T::INT);
    let slow_text = l.slow("slow_text", &[T::STR], T::STR);
    let slow_open = l.slow("slow_open", &[T::INT], store);
    let slow_mean = l.slow("slow_mean", &[floats], T::FLOAT);
    let slow_note = l.slow("slow_note", &[note], note);
    let slow_held = l.slow("slow_held", &[held], held);
    let slow_two = l.slow("slow_two", &[], outs);
    let slow_nothing = l.slow("slow_nothing", &[T::INT], T::VOID);
    let byte = l.b.ty(Ty::Int(IntTy::U8));
    let bytes = l.b.list(byte);
    let with_size = l.b.tuple(&[bytes, T::INT]);
    let slow_bytes = l.slow("slow_bytes", &[T::INT], with_size);
    l.b.program.opaques[opaque].close = Some(close);
    let open_cursor = l.declare("open_cursor", &[store], cursor);
    let slow_cursor = l.slow("slow_cursor", &[store], cursor);
    let slow_next = l.slow("slow_next", &[cursor], T::INT);
    let close_cursor = l.declare("close_cursor", &[cursor], T::VOID);
    l.b.program.opaques[below].close = Some(close_cursor);

    let sums = l.all(&[slow_add; 2]);
    l.case(sums.results, value("(3,7,)"), |_| {
        let calls = [(1, 2), (3, 4)]
            .map(|(a, b)| started(slow_add, vec![int(a), int(b)]))
            .to_vec();
        wait_all(sums, calls)
    });
    l.case(T::STR, value("\"Hi Ana\""), |_| {
        wait(slow_text, vec![string("Ana")])
    });
    l.case(T::STR, no_result("slow_text", "null", "string"), |_| {
        wait(slow_text, vec![string("nobody")])
    });
    l.case(T::STR, value("\"\u{fffd}(\""), |_| {
        wait(slow_text, vec![string("broken")])
    });
    l.case(T::INT, no_result("slow_open", "null", "Store"), |f| {
        let s = wait(slow_open, vec![int(-1)]);
        f.call(take, vec![s])
    });
    l.case(T::INT, value("8"), |f| {
        let s = wait(slow_open, vec![int(8)]);
        f.call(take, vec![s])
    });
    l.case(T::FLOAT, value("1.5"), |f| {
        let items = f.list(T::FLOAT, vec![float(1.0), float(2.0)]);
        wait(slow_mean, vec![items])
    });
    l.case(note, value("(2,\"Hi you\",)"), |_| {
        let given = make(ExprKind::Struct(vec![int(1), string("you")]), note);
        wait(slow_note, vec![given])
    });
    l.case(T::INT, value("63"), |f| {
        let s = f.call(open, vec![int(6)]);
        let (given, first) = f.bind("given", make(ExprKind::Struct(vec![s, int(2)]), held));
        let (got, second) = f.bind("got", wait(slow_held, vec![f.get(given)]));
        let field = |local, i, ty| make(ExprKind::Field(Box::new(f.get(local)), i), ty);
        // The new one has as many as the old one had, which has one less now.
        let left = f.call(take, vec![field(got, 0, store)]);
        let old = f.call(take, vec![field(given, 0, store)]);
        block(
            vec![first, second],
            add(
                mul(sub(add(left, old), int(5)), int(10)),
                field(got, 1, T::INT),
            ),
        )
    });
    l.case(T::INT, value("2"), |_| {
        let all = wait(slow_two, vec![]);
        make(ExprKind::Field(Box::new(all), 0), T::INT)
    });
    l.case(T::INT, value("1"), |_| {
        let done = discard(wait(slow_nothing, vec![int(7)]));
        block(vec![done], int(1))
    });
    l.case(with_size, value("([3,3,],2,)"), |_| {
        wait(slow_bytes, vec![int(3)])
    });
    let shown = mosaic_ir::print::ty(&l.b.program, bytes).to_string();
    let message =
        format!("the foreign function `slow_bytes` gave a negative count, which isn't a `{shown}`");
    l.case(with_size, stop("extern.result", &message), |_| {
        wait(slow_bytes, vec![int(-3)])
    });
    handles(&mut l, store, open, Some(close), take, slow_take);
    // Two cursors of one store never run at the same time, nor one with the store itself.
    let three = l.all(&[slow_next, slow_next, slow_take]);
    l.case(three.results, value("(5,4,3,)"), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let (a, second) = f.bind("a", wait(slow_cursor, vec![f.get(s)]));
        let (b, third) = f.bind("b", f.call(open_cursor, vec![f.get(s)]));
        let calls = vec![
            started(slow_next, vec![f.get(a)]),
            started(slow_next, vec![f.get(b)]),
            started(slow_take, vec![f.get(s)]),
        ];
        block(vec![first, second, third], wait_all(three, calls))
    });
    // The cursor alone keeps its store open.
    l.case(T::INT, value("5"), |f| {
        let s = f.call(open, vec![int(5)]);
        let (c, first) = f.bind("c", wait(slow_cursor, vec![s]));
        block(vec![first], wait(slow_next, vec![f.get(c)]))
    });
    // Closing the store waits for its cursor and closes that first.
    let closer = l.func("closer_of_both", &[("s", store)], T::INT, |f| {
        block(vec![discard(f.call(close, vec![f.param(0)]))], int(1))
    });
    let two = l.all(&[slow_next, closer]);
    l.case(two.results, value("(5,1,)"), |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let (c, second) = f.bind("c", f.call(open_cursor, vec![f.get(s)]));
        let calls = vec![
            started(slow_next, vec![f.get(c)]),
            started(closer, vec![f.get(s)]),
        ];
        block(vec![first, second], wait_all(two, calls))
    });
    let closed = stop(
        "extern.closed",
        "a closed handle was given to a foreign function",
    );
    l.case(T::INT, closed, |f| {
        let (s, first) = f.bind("s", f.call(open, vec![int(5)]));
        let (c, second) = f.bind("c", f.call(open_cursor, vec![f.get(s)]));
        let third = discard(f.call(close, vec![f.get(s)]));
        block(vec![first, second, third], wait(slow_next, vec![f.get(c)]))
    });
    // Everything is closed by now, also what was cancelled.
    l.case(T::INT, value("0"), |f| f.call(stores, vec![]));

    let names = [
        "open_store",
        "close_store",
        "open_stores",
        "take",
        "slow_take",
        "slow_add",
        "slow_text",
        "slow_open",
        "slow_mean",
        "slow_note",
        "slow_held",
        "slow_two",
        "slow_nothing",
        "slow_bytes",
        "open_cursor",
        "slow_cursor",
        "slow_next",
        "close_cursor",
    ];
    attach(
        &mut l.b.program,
        "c",
        "store.h",
        &names.map(|name| (name, "")),
    );
    let foreign = &mut l.b.program.externs.raw[0].funcs;
    let two = foreign.iter_mut().find(|f| f.func == slow_two.func);
    two.expect("it is there").outs = vec![true, true];
    let counted = foreign.iter_mut().find(|f| f.func == slow_bytes.func);
    let counted = counted.expect("it is there");
    counted.outs = vec![false, true];
    let given = Memory {
        count: Some(Count::Param(1)),
        free: Some("free_bytes".into()),
    };
    counted.memory = vec![given, Memory::default()];
    let program = l.b.finish();

    let (folder, _) = folder("later", "store.h", HEADER);
    let library = [File {
        name: "store.c".into(),
        text: LIBRARY.into(),
    }];
    for way in with_threads(8) {
        let times = [f64::INFINITY, 0.0];
        let ran = run_with(
            &program,
            &SourceMap::default(),
            &l.funcs,
            &way,
            &times,
            &library,
            std::slice::from_ref(&folder),
        );
        let mut ran = ran.unwrap_or_else(|e| panic!("{}: {e}", way.name));
        let cancelled = ran.pop().expect("two runs");
        for (i, (ran, right)) in ran.remove(0).into_iter().zip(&l.ends).enumerate() {
            same(&way, i, ran, right);
        }
        for (i, ran) in cancelled.into_iter().enumerate() {
            // What stops before the first wait does so here too, and the last one never waits.
            let right = match &l.ends[i].end {
                End::Stop { code, .. } if code == "extern.closed" => l.ends[i].clone(),
                _ if i + 1 == l.ends.len() => l.ends[i].clone(),
                _ => Ran {
                    printed: vec!["cancelled".into()],
                    end: value(""),
                },
            };
            same(&way, i, ran, &right);
        }
    }
}

fn same(way: &Way, i: usize, mut ran: Ran, right: &Ran) {
    if let End::Stop { line, .. } = &mut ran.end {
        *line = 0;
    }
    assert!(
        ran == *right,
        "{}, case {i}: {}",
        way.name,
        difference(&ran, right)
    );
}

/// The same for a library in Rust or JavaScript, with functions that take a while.
fn counters(
    lang: &str,
    source: &str,
    in_foreign: &[(&str, &str)],
) -> (Program, Vec<FuncId>, Vec<Ran>) {
    let mut l = Later {
        b: Builder::new(),
        funcs: Vec::new(),
        ends: Vec::new(),
    };
    let opaque = l.b.program.opaques.push(Opaque {
        name: "Counter".into(),
        foreign: Some("Counter".into()),
        close: None,
        cancel: None,
    });
    let handle = l.b.ty(Ty::Opaque(opaque));
    let result =
        l.b.enumeration("Result", &[], &[("ok", &[T::INT]), ("error", &[T::STR])]);
    l.b.program.lang.enums.push(("Result".into(), result));
    let result_ty = l.b.enum_ty(result);
    let list = l.b.list(handle);
    let open = l.declare("counter", &[T::INT], handle);
    let next = l.declare("next", &[handle], T::INT);
    let end = l.declare("end", &[handle], T::VOID);
    let slow_open = l.slow("slow_open", &[T::INT], handle);
    let slow_next = l.slow("slow_next", &[handle], T::INT);
    let slow_fail = l.slow("slow_fail", &[T::INT], T::INT);
    let slow_result = l.slow("slow_result", &[T::INT], result_ty);
    let slow_text = l.slow("slow_text", &[T::STR], T::STR);
    let slow_nothing = l.slow("slow_nothing", &[T::INT], T::VOID);
    let slow_sum = l.slow("slow_sum", &[list], T::INT);
    l.b.program.opaques[opaque].close = Some(end);

    l.case(T::INT, value("4"), |f| {
        let c = wait(slow_open, vec![int(4)]);
        f.call(next, vec![c])
    });
    l.case(T::INT, value("2"), |_| wait(slow_fail, vec![int(2)]));
    l.case(T::INT, stop("extern.failed", "too many: 3"), |_| {
        wait(slow_fail, vec![int(3)])
    });
    l.case(result_ty, value(".0(2)"), |_| {
        wait(slow_result, vec![int(2)])
    });
    l.case(result_ty, value(".1(\"too many: 3\")"), |_| {
        wait(slow_result, vec![int(3)])
    });
    let long = "é".repeat(400);
    l.case(T::STR, value(&format!("\"{long}!\"")), |_| {
        wait(slow_text, vec![string(&long)])
    });
    l.case(T::INT, value("1"), |_| {
        let done = discard(wait(slow_nothing, vec![int(7)]));
        block(vec![done], int(1))
    });
    let both = l.all(&[slow_next, slow_sum]);
    // Handles in a list belong to the call as well: the sum is taken after 1 has gone from the first one.
    l.case(T::INT, value("24"), |f| {
        let (c, first) = f.bind("c", f.call(open, vec![int(7)]));
        let items = vec![f.get(c), f.get(c), f.call(open, vec![int(5)])];
        let items = f.list(handle, items);
        let calls = vec![
            started(slow_next, vec![f.get(c)]),
            started(slow_sum, vec![items]),
        ];
        let (all, second) = f.bind("all", wait_all(both, calls));
        let part = |i| make(ExprKind::Field(Box::new(f.get(all)), i), T::INT);
        block(vec![first, second], add(part(0), part(1)))
    });
    if lang == "rust" {
        handles(&mut l, handle, open, Some(end), next, slow_next);
    }
    attach(&mut l.b.program, lang, source, in_foreign);
    (l.b.finish(), l.funcs, l.ends)
}

const COUNTERS: &str = r#"
use std::cell::Cell;
use std::time::Duration;
/// Counts down when it is asked for the next number.
pub struct Counter(Cell<i32>);
pub fn nap() { std::thread::sleep(Duration::from_millis(2)); }
pub fn counter(n: i32) -> Counter { Counter(Cell::new(n)) }
impl Counter {
    pub fn next(&self) -> i32 { self.0.replace(self.0.get() - 1) }
    pub fn slow_next(&self) -> i32 { let n = self.0.get(); nap(); self.0.set(n - 1); n }
}
pub fn slow_sum(all: &[&Counter]) -> i32 { nap(); all.iter().map(|c| c.0.get()).sum() }
"#;

/// Works in the background that call C: `threads_c.mos`. A handle belongs to one thread at a time.
#[test]
fn works_call_functions_in_c() {
    let program = common::foreign::checked(include_str!("threads_c.mos"));
    let find = |name: &str| {
        let mut all = program.funcs.iter_enumerated();
        let func = all.find(|(_, f)| f.name.as_str() == name);
        func.expect("it is there").0
    };
    let funcs: Vec<FuncId> = (0..6).map(|i| find(&format!("case{i}"))).collect();
    let printed: [&[&str]; 6] = [
        &["3 7 11"],
        &["3220 60 1"],
        &["10 7 4 2 made"],
        &["43 0"],
        &["0"],
        &["955 4 1090"],
    ];
    let (folder, _) = folder("works_in_c", "store.h", HEADER);
    let library = [File {
        name: "store.c".into(),
        text: LIBRARY.into(),
    }];
    let mut all = with_threads(4);
    if std::env::var_os("MOSAIC_WAYS").is_none() {
        all.push(common::RACES);
    }
    for way in all {
        let (_, output) = common::generate(&program, &SourceMap::default(), &funcs, &way);
        let text: String = output.files.iter().map(|file| &*file.text).collect();
        assert!(
            output.threads && !text.contains("mos_background("),
            "in place"
        );
        let times = [f64::INFINITY, 0.0];
        let ran = run_with(
            &program,
            &SourceMap::default(),
            &funcs,
            &way,
            &times,
            &library,
            std::slice::from_ref(&folder),
        );
        let mut ran = ran.unwrap_or_else(|e| panic!("{}: {e}", way.name));
        let cancelled = ran.pop().expect("two runs");
        for (i, (ran, printed)) in ran.remove(0).into_iter().zip(printed).enumerate() {
            assert_eq!(ran.printed, printed, "{}: case{i}: {:?}", way.name, ran.end);
            let is_right = match &ran.end {
                End::Value(_) => i != 4,
                End::Stop { code, .. } => i == 4 && code == "extern.closed",
                End::Broken(_) => false,
            };
            assert!(is_right, "{}: case{i}: {:?}", way.name, ran.end);
        }
        for (i, ran) in cancelled.into_iter().enumerate() {
            let is_right = ran.printed == ["cancelled"] && matches!(ran.end, End::Value(_));
            assert!(is_right, "{}: case{i}, cancelled: {ran:?}", way.name);
        }
        // While they run, and one more that would never end. Then all handles are closed.
        let mut all = funcs.clone();
        all.remove(4); // which stops
        all.push(find("case6"));
        let last = find("case7");
        // The half says that nothing may arrive.
        let rounds = -(setting("MOSAIC_ROUNDS", 100) as f64) - 0.5;
        for func in all {
            let ran = run_with(
                &program,
                &SourceMap::default(),
                &[func, last],
                &way,
                &[rounds],
                &library,
                std::slice::from_ref(&folder),
            );
            let ran = ran
                .unwrap_or_else(|e| panic!("{}: {e}", way.name))
                .remove(0);
            println!("{}: {:?}", way.name, ran[0].printed);
            let is_right = ran.iter().all(|ran| matches!(ran.end, End::Value(_)));
            assert!(is_right, "{}: {ran:?}", way.name);
            assert_eq!(ran[1].printed[0], "0", "{}: open handles", way.name);
        }
    }
}

#[test]
fn functions_in_rust_run_on_other_threads() {
    let (_, sources) = folder("later_counters", "counters.rs", COUNTERS);
    let functions = [
        ("counter", ""),
        ("next", "Counter::next"),
        ("end", "drop"),
        ("slow_open", "|n| { nap(); counter(n) }"),
        ("slow_next", "Counter::slow_next"),
        (
            "slow_fail",
            "|n| if n > 2 { panic!(\"too many: {n}\") } else { n }",
        ),
        (
            "slow_result",
            "|n| if n > 2 { Err(format!(\"too many: {n}\")) } else { Ok(n) }",
        ),
        ("slow_text", "|text| format!(\"{text}!\")"),
        ("slow_nothing", "|n| assert!(n == 7)"),
        ("slow_sum", ""),
    ];
    let (program, funcs, right) = counters("rust", "./counters.rs", &functions);
    compare(&program, &sources, &funcs, &right, &[], 8);
}

/// Stands in for an engine: each promise has its value a turn later.
const ENGINE: &str = r#"
#include "mosaic/program.h"
#include <stdlib.h>
#include <string.h>
#include <assert.h>
static void free_answer(mos_answer *answer) { free((void *)(uintptr_t)answer->at); }
static void give(mos_answer *to, uint32_t state, const void *at, size_t count) {
  uint8_t *copy = malloc(count + 1);
  if (count) memcpy(copy, at, count);
  *to = (mos_answer){copy, count, 0, free_answer, state};
}
void mos_js_release(void *handle) { free(handle); }
void mos_js_call(const mos_js_function *f, const uint8_t *args, size_t count, mos_answer *to) {
  const char *run = f->expression;
  int n = 0, *counter = NULL;
  if (*f->signature == '*') memcpy(&counter, args, sizeof counter);
  if (*f->signature == 'i') memcpy(&n, args, sizeof n);
  if (!strcmp(run, "counter")) {
    counter = malloc(sizeof n);
    *counter = n;
    give(to, MOS_GIVEN, &counter, sizeof counter);
  } else if (!strcmp(run, "next")) {
    n = (*counter)--;
    give(to, MOS_GIVEN, &n, sizeof n);
  } else if (!strcmp(run, "sum")) {
    assert(!strcmp(f->signature, "[*=i") && count == 4 + 3 * sizeof counter);
    int sum = 0;
    for (int i = 0; i < 3; i++) memcpy(&counter, args + 4 + (size_t)i * sizeof counter, sizeof counter), sum += *counter;
    give(to, MOS_GIVEN, &sum, sizeof sum);
  } else if (!strcmp(run, "fail") && n > 2) {
    give(to, MOS_FAILED, "too many: 3", 11);
  } else if (!strcmp(run, "fail")) {
    give(to, MOS_GIVEN, &n, sizeof n);
  } else if (!strcmp(run, "loud")) {
    uint8_t *text = malloc(count + 1);
    uint32_t bytes = (uint32_t)count - 4 + 1;
    memcpy(text, args, count);
    memcpy(text, &bytes, 4);
    text[count] = '!';
    give(to, MOS_GIVEN, text, count + 1);
    free(text);
  } else {
    assert(!strcmp(run, "end") || n == 7);
    give(to, MOS_GIVEN, NULL, 0);
  }
}
typedef struct { mos_work own, *work; } promise;
static void nothing(mos_work *own) { (void)own; }
static void has_value(mos_work *own, mos_op *op) {
  mos_work *work = ((promise *)own)->work;
  free(own);
  work->done(work, op);
}
void mos_js_start(const mos_js_function *f, const uint8_t *args, size_t count, mos_op *op, mos_work *work, mos_answer *answer) {
  promise *p = malloc(sizeof *p);
  *p = (promise){{nothing, has_value, NULL, 0, NULL}, work};
  mos_js_call(f, args, count, answer);
  mos_work_start(op, &p->own);
}
"#;

#[test]
fn functions_in_javascript_give_promises() {
    let functions = [
        ("counter", ""),
        ("next", ""),
        ("end", ""),
        ("slow_open", "counter"),
        ("slow_next", "next"),
        ("slow_fail", "fail"),
        ("slow_result", "fail"),
        ("slow_text", "loud"),
        ("slow_nothing", "nothing"),
        ("slow_sum", "sum"),
    ];
    let (program, funcs, right) = counters("js", "numbers", &functions);
    let engine = [File {
        name: "engine.c".into(),
        text: ENGINE.into(),
    }];
    compare(&program, &SourceMap::default(), &funcs, &right, &engine, 8);
}
