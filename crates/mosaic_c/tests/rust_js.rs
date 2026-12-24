//! Functions in Rust and JavaScript. Each foreign function here also has a body in Mosaic, which does the same: what the interpreter says about
//! that is what the program has to give.

mod common;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::interp::expected;
use common::{End, Ran, difference, generate, run_with, ways};
use mosaic_base::{SourceMap, Span};
use mosaic_c::File;
use mosaic_check::Project;
use mosaic_ir::builder::*;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Expr, Extern, ExternFunc, ExternId, FuncBody, FuncId, Opaque, Optimize, Program, Ty,
    TypeTable as T,
};

fn checked(source: &str) -> Program {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{errors:#?}");
    mono_with(
        checked.program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types")
}

/// Makes functions of the program foreign: by name, with the expression in the other language if it isn't the name.
fn attach(program: &mut Program, lang: &str, source: &str, all: &[(&str, &str)]) {
    let id = ExternId(program.externs.len() as u32);
    let mut funcs = Vec::new();
    for (index, (name, foreign)) in all.iter().enumerate() {
        let func = program
            .funcs
            .iter_enumerated()
            .find(|(_, f)| f.name.as_str() == *name)
            .unwrap_or_else(|| panic!("no {name}"))
            .0;
        program.funcs[func].body = FuncBody::Extern(id, index as u32);
        program.funcs[func].is_pure = false;
        funcs.push(ExternFunc {
            func,
            foreign: (!foreign.is_empty()).then(|| (*foreign).to_owned()),
            outs: Vec::new(),
        });
    }
    program.externs.push(Extern {
        lang: lang.into(),
        source: source.into(),
        options: Vec::new(),
        funcs,
        span: Span::default(),
    });
}

/// All functions without parameters whose names start with `case`.
fn cases(program: &Program) -> Vec<FuncId> {
    program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| f.name.as_str().starts_with("case"))
        .map(|(id, _)| id)
        .collect()
}

/// A program with foreign functions, its cases, and what they do with the bodies that these functions have in Mosaic.
fn attached(
    text: &str,
    lang: &str,
    source: &str,
    all: &[(&str, &str)],
) -> (Program, Vec<FuncId>, Vec<Ran>) {
    let program = checked(text);
    let right = expected(&Rc::new(program.clone()), &cases(&program))
        .into_iter()
        .map(|ran| ran.expect("it ends"))
        .collect();
    let mut program = program;
    attach(&mut program, lang, source, all);
    let program = opt(
        program,
        &OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Speed)
        },
    );
    let cases = cases(&program);
    (program, cases, right)
}

/// A folder with a file, and sources whose module is in it.
fn folder(name: &str, file: &str, text: &str) -> (PathBuf, SourceMap) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join(file), text).expect("written");
    let mut sources = SourceMap::default();
    sources.add(folder.join("main.mos").to_string_lossy(), "");
    (folder, sources)
}

fn compare(
    program: &Program,
    sources: &SourceMap,
    cases: &[FuncId],
    right: &[Ran],
    more: &[File],
    count: usize,
) {
    for way in ways(count) {
        let ran = run_with(program, sources, cases, &way, &[f64::INFINITY], more, &[])
            .unwrap_or_else(|e| panic!("{}: {e}", way.name))
            .remove(0);
        for ((ran, right), case) in ran.into_iter().zip(right).zip(cases) {
            let ran = match ran.end {
                End::Stop { code, message, .. } => Ran {
                    end: End::Stop {
                        code,
                        message,
                        line: 0,
                    },
                    printed: ran.printed,
                },
                _ => ran,
            };
            assert!(
                ran == *right,
                "{}, {}: {}",
                way.name,
                program.funcs[*case].name,
                difference(&ran, right)
            );
        }
    }
}

const SHAPES: &str = r#"
#[derive(Clone)]
pub struct Point {
    pub x: i32,
    pub name: String,
    pub rest: Vec<f64>,
    pub r#type: Option<bool>,
}
pub fn moved(p: Point, by: i32) -> Point {
    Point { x: p.x + by, name: p.name + "'", rest: p.rest.iter().map(|x| x + 0.5).collect(), r#type: p.r#type.map(|t| !t) }
}
pub fn count(text: Option<&str>, all: Option<&[i32]>) -> Option<i32> {
    Some(text?.len() as i32 + all?.iter().sum::<i32>())
}
"#;

/// Functions in Mosaic, what they are in Rust, and calls.
const RUST: &str = r#"
struct Point { x: int, name: string, rest: List<float>, type: bool? }
type Small = int where self < 10

func sum(a: int8, b: uint16, c: int64, d: uint64) -> (int64, uint64) = (int64(a) + int64(b) + c, d)
func mixed(a: float, b: float32, c: bool, d: char, e: Color) -> (bool, char, float32, float, Color) = (!c, d, b, a * 2.0, e)
func moved(p: Point, by: int) -> Point = Point(p.x + by, p.name + "'", p.rest.map(x => x + 0.5), if let t = p.type { !t } else { none })
func first(all: List<string>) -> string? = all.first
func reversed(b: List<uint8>) -> List<uint8> = b.reversed()
func scaled(xs: List<float>, by: float) -> List<float> = xs.map(x => x * by)
func count(text: string?, all: List<int>?) -> int? {
  if let t = text {
    if let numbers = all { return t.count + numbers.sum() }
  }
  return none
}
func upper(s: string) -> string = s.upper()
func swapped(all: List<(int, string?)>) -> List<(string?, int)> = all.map(p => (p.1, p.0))
func small(n: int) -> Small = 3
func number(text: string) -> Result<int, string> = if text == "12" { .ok(12) } else { .error("invalid digit found in string") }
func check(points: List<Point>) -> List<List<Point>> = [points.reversed(), []]
func nothing(n: int) {}

func case_sum() -> (int64, uint64) = sum(-5, 60000, 5_000_000_000, 18_000_000_000_000_000_000)
func case_mixed() -> (bool, char, float32, float, Color) = mixed(-0.0, 1.5, false, 'λ', #12345678)
func case_moved() -> Point = moved(Point(1, "Ana", [1.0, -2.5], none), 41)
func case_moved_twice() -> Point = moved(moved(Point(1, "", [], true), 1), 1)
func case_first() -> string? = first(["ä", "b"])
func case_no_first() -> string? = first([])
func case_reversed() -> List<uint8> = reversed([1, 2, 255])
func case_many() -> List<uint8> = reversed(List.filled(1000, 7))
func case_scaled() -> List<float> = scaled([1.0, 0.5, -3.0], 3.0)
func case_count() -> int? = count("abc", [1, 2, 3])
func case_no_count() -> int? = count(none, [1])
func case_none_counted() -> int? = count("abc", none)
func case_upper() -> string = upper("aé" + "z".repeated(500))
func case_swapped() -> List<(string?, int)> = swapped([(1, "x"), (-1, none)])
func case_small() -> int = small(3) + 1
func case_number() -> Result<int, string> = number("12")
func case_no_number() -> Result<int, string> = number("a")
func case_check() -> List<List<Point>> = check([Point(1, "a", [1.0], none), Point(2, "b", [], false)])
func case_nothing() -> int { nothing(1); return 1 }
"#;

const IN_RUST: &[(&str, &str)] = &[
    ("sum", "|a, b, c, d| (i64::from(a) + i64::from(b) + c, d)"),
    ("mixed", "|a, b, c, d, e| (!c, d, b, a * 2.0, e)"),
    ("moved", ""),
    ("first", "|all| all.first().copied()"),
    (
        "reversed",
        "|b| b.iter().rev().copied().collect::<Vec<u8>>()",
    ),
    (
        "scaled",
        "|xs, by| xs.iter().map(|x| x * by).collect::<Vec<_>>()",
    ),
    ("count", ""),
    ("upper", "str::to_uppercase"),
    (
        "swapped",
        "|all| all.iter().map(|(n, text)| (*text, *n)).collect::<Vec<_>>()",
    ),
    ("small", "|n| n"),
    ("number", "str::parse::<i32>"),
    (
        "check",
        "|points| vec![points.iter().rev().cloned().collect::<Vec<Point>>(), Vec::new()]",
    ),
    ("nothing", "|n| assert!(n == 1)"),
];

#[test]
fn values_go_to_rust_and_back() {
    let (program, cases, right) = attached(RUST, "rust", "./shapes.rs", IN_RUST);
    let (_, sources) = folder("shapes", "shapes.rs", SHAPES);
    compare(&program, &sources, &cases, &right, &[], 3);
}

/// Something that counts, and how many of them are gone. Without `end`, the value is dropped.
const COUNTERS: &str = r#"
use std::cell::Cell;
use std::sync::atomic::{AtomicI32, Ordering};
pub struct Counter(Cell<i32>);
static GONE: AtomicI32 = AtomicI32::new(0);
pub fn counter(n: i32) -> Counter { Counter(Cell::new(n)) }
impl Counter {
    pub fn next(&self) -> i32 { self.0.replace(self.0.get() + 1) }
}
impl Drop for Counter {
    fn drop(&mut self) { GONE.fetch_add(1, Ordering::Relaxed); }
}
pub fn gone() -> i32 { GONE.load(Ordering::Relaxed) }
"#;

/// The same behind the functions of an engine for JavaScript, and one that gives back what it gets.
const ENGINE: &str = r#"
#include "mosaic/program.h"
#include <stdlib.h>
#include <string.h>
#include <assert.h>
static int gone;
static void free_answer(mos_answer *answer) { free((void *)answer->at); }
static void answer(mos_answer *to, uint32_t state, const void *at, size_t count) {
  uint8_t *copy = malloc(count + 1);
  if (count) memcpy(copy, at, count);
  *to = (mos_answer){copy, count, 0, free_answer, state};
}
void mos_js_release(void *handle) { gone++; free(handle); }
void mos_js_call(const mos_js_function *f, const uint8_t *args, size_t count, mos_answer *to) {
  const char *run = f->expression, *result = strchr(f->signature, '=');
  assert(result && !strcmp(f->package, "numbers") && !f->version);
  int *counter = NULL, n = 0;
  if (*f->signature == '*') memcpy(&counter, args, sizeof counter);
  if (*f->signature == 'i') memcpy(&n, args, sizeof n);
  if (!strcmp(run, "(x) => x")) {
    assert((size_t)(result - f->signature) == strlen(result + 1) && !strncmp(f->signature, result + 1, strlen(result + 1)));
    answer(to, MOS_GIVEN, args, count);
  } else if (!strcmp(run, "counter") || !strcmp(run, "maybe")) {
    counter = malloc(sizeof n);
    *counter = n;
    uint8_t packed[1 + sizeof counter] = {1};
    memcpy(packed + 1, &counter, sizeof counter);
    bool maybe = *run == 'm';
    if (maybe && n < 0) packed[0] = 0, free(counter);
    answer(to, MOS_GIVEN, packed + !maybe, maybe ? n < 0 ? 1 : sizeof packed : sizeof counter);
  } else if (!strcmp(run, "next")) {
    n = (*counter)++;
    answer(to, MOS_GIVEN, &n, sizeof n);
  } else if (!strcmp(run, "end")) {
    answer(to, MOS_GIVEN, NULL, 0);
  } else if (!strcmp(run, "gone")) {
    answer(to, MOS_GIVEN, &gone, sizeof gone);
  } else if (!strcmp(run, "fail") && n > 2) {
    answer(to, MOS_FAILED, "too many: 3", 11);
  } else if (!strcmp(run, "fail")) {
    answer(to, MOS_GIVEN, &n, sizeof n);
  } else {
    answer(to, MOS_OTHER, "undefined", 9);
  }
}
"#;

fn stop(code: &str, message: &str) -> End {
    End::Stop {
        code: code.into(),
        line: 0,
        message: message.into(),
    }
}

/// Handles, exceptions and values of a wrong type. `has_end` says whether the library has a function that closes a counter.
fn counters(
    lang: &str,
    source: &str,
    has_end: bool,
    in_foreign: &[(&str, &str)],
) -> (Program, Vec<FuncId>, Vec<Ran>) {
    let mut b = Builder::new();
    let opaque = b.program.opaques.push(Opaque {
        name: "Counter".into(),
        foreign: Some("Counter".into()),
        close: None,
    });
    let handle = b.ty(Ty::Opaque(opaque));
    let maybe_handle = b.optional(handle);
    let result = b.enumeration("Result", &[], &[("ok", &[T::INT]), ("error", &[T::STR])]);
    b.program.lang.enums.push(("Result".into(), result));
    let result_ty = b.enum_ty(result);
    let [counter, maybe, next, end, gone, fail, fail_result, other] = [
        ("counter", vec![("n", T::INT)], handle),
        ("maybe", vec![("n", T::INT)], maybe_handle),
        ("next", vec![("c", handle)], T::INT),
        ("end", vec![("c", handle)], T::VOID),
        ("gone", vec![], T::INT),
        ("fail", vec![("n", T::INT)], T::INT),
        ("fail_result", vec![("n", T::INT)], result_ty),
        ("other", vec![], T::BOOL),
    ]
    .map(|(name, params, ret)| b.declare(name, &params, ret));
    if has_end {
        b.program.opaques[opaque].close = Some(end);
    }
    let mut ends = Vec::new();
    let mut funcs = Vec::new();
    let mut case = |b: &mut Builder, ret, end: End, body: &dyn Fn(&mut Body<'_>) -> Expr| {
        funcs.push(b.func(&format!("case{}", funcs.len()), &[], ret, |f| body(f)));
        ends.push(Ran {
            printed: Vec::new(),
            end,
        });
    };
    let value = |text: &str| End::Value(text.into());
    // Two owners, one of them in a list; after the last one, one more is gone.
    case(&mut b, T::INT, value("91"), &|f| {
        let (before, first) = f.bind("before", f.call(gone, vec![]));
        let (c, second) = f.bind("c", f.call(counter, vec![int(5)]));
        let list = f.list(handle, vec![f.get(c), f.get(c)]);
        let (list, third) = f.bind("list", list);
        let used = discard(f.call(next, vec![f.get(c)]));
        let dropped = assign(list, f.list(handle, vec![]));
        let inner = block(
            vec![second, third, used, dropped],
            f.call(next, vec![f.get(c)]),
        );
        let (n, inner) = f.bind("n", inner);
        let now = sub(f.call(gone, vec![]), f.get(before));
        // 90 for the one that is gone, and 1 when the second call gave 6.
        block(
            vec![first, inner],
            add(mul(now, int(90)), sub(f.get(n), int(5))),
        )
    });
    if has_end {
        case(&mut b, T::INT, value("1"), &|f| {
            let (before, first) = f.bind("before", f.call(gone, vec![]));
            let (c, second) = f.bind("c", f.call(counter, vec![int(5)]));
            block(
                vec![first, second, discard(f.call(end, vec![f.get(c)]))],
                sub(f.call(gone, vec![]), f.get(before)),
            )
        });
        case(
            &mut b,
            T::INT,
            stop(
                "extern.closed",
                "a closed handle was given to a foreign function",
            ),
            &|f| {
                let (c, first) = f.bind("c", f.call(counter, vec![int(5)]));
                block(
                    vec![first, discard(f.call(end, vec![f.get(c)]))],
                    f.call(next, vec![f.get(c)]),
                )
            },
        );
    }
    for (n, is_none) in [(1, "false"), (-1, "true")] {
        case(&mut b, T::BOOL, value(is_none), &|f| {
            make(
                mosaic_ir::ExprKind::Is(
                    Box::new(f.call(maybe, vec![int(n)])),
                    Box::new(mosaic_ir::Pattern::None),
                ),
                T::BOOL,
            )
        });
    }
    case(&mut b, T::INT, value("2"), &|f| f.call(fail, vec![int(2)]));
    case(&mut b, T::INT, stop("extern.failed", "too many: 3"), &|f| {
        f.call(fail, vec![int(3)])
    });
    case(&mut b, result_ty, value(".0(2)"), &|f| {
        f.call(fail_result, vec![int(2)])
    });
    case(&mut b, result_ty, value(".1(\"too many: 3\")"), &|f| {
        f.call(fail_result, vec![int(3)])
    });
    if lang == "js" {
        case(
            &mut b,
            T::BOOL,
            stop(
                "extern.result",
                "the foreign function `other` gave undefined, which isn't a `bool`",
            ),
            &|f| f.call(other, vec![]),
        );
    }
    for case in &funcs {
        b.program.funcs[*case].is_pure = false;
    }
    attach(&mut b.program, lang, source, in_foreign);
    (b.finish(), funcs, ends)
}

#[test]
fn handles_and_failures_of_rust() {
    let (_, sources) = folder("counters", "counters.rs", COUNTERS);
    for end in ["", "|counter| drop(counter)"] {
        let functions = [
            ("counter", ""),
            ("maybe", "|n| (n >= 0).then(|| counter(n))"),
            ("next", "Counter::next"),
            ("gone", ""),
            (
                "fail",
                "|n| if n > 2 { panic!(\"too many: {n}\") } else { n }",
            ),
            (
                "fail_result",
                "|n| if n > 2 { Err(format!(\"too many: {n}\")) } else { Ok(n) }",
            ),
            ("other", "|| true"),
            ("end", if end.is_empty() { "|_| ()" } else { end }),
        ];
        let (program, funcs, right) =
            counters("rust", "./counters.rs", !end.is_empty(), &functions);
        compare(&program, &sources, &funcs, &right, &[], 1);
    }
}

#[test]
fn a_mistake_in_rust_is_reported() {
    let mut b = Builder::new();
    let func = b.declare("name", &[("n", T::INT)], T::STR);
    let main = b.func("main", &[], T::STR, |f| f.call(func, vec![int(1)]));
    attach(&mut b.program, "rust", "std", &[("name", "|n| n + 1")]);
    let error = run_with(
        &b.finish(),
        &SourceMap::default(),
        &[main],
        &ways(1)[0],
        &[f64::INFINITY],
        &[],
        &[],
    )
    .expect_err("a number isn't a text");
    assert!(
        error.starts_with("the crate \"std\" isn't there, or doesn't have what is declared here"),
        "{error}"
    );
    assert!(
        error.contains("`i32: Give<String>` is not satisfied"),
        "{error}"
    );
}

/// What a value of each type is after it was packed and unpacked.
const ECHOES: &str = r#"
enum Tone { case info  case good  case bad }
struct Point { x: int8, at: (float, float32), tone: Tone? }
func e0(x: Map<string, List<int>>) -> Map<string, List<int>> = x
func e1(x: Set<string>) -> Set<string> = x
func e2(x: List<Point>) -> List<Point> = x
func e3(x: (Tone, bool?, char?, string?)) -> (Tone, bool?, char?, string?) = x
func e4(x: Map<int, Point?>) -> Map<int, Point?> = x
func e5(x: List<List<string>>) -> List<List<string>> = x
func e6(x: (int64, uint64, uint32, int16, uint16)) -> (int64, uint64, uint32, int16, uint16) = x
func e7(x: Duration) -> Duration = x
func e8(x: List<char>) -> List<char> = x
func e9(x: Set<int>) -> Set<int> = x
func case_map() -> Map<string, List<int>> = e0(["b": [1, 2], "a": []])
func case_empty_map() -> Map<string, List<int>> = e0([:])
func case_set() -> Set<string> = e1(Set.from(["x", "y", "x"]))
func case_points() -> List<Point> = e2([Point(-128, (0.1, 0.5), .bad), Point(1, (-0.0, 1.0), none)])
func case_options() -> (Tone, bool?, char?, string?) = e3((.good, false, none, "ü"))
func case_others() -> (Tone, bool?, char?, string?) = e3((.info, none, 'x', none))
func case_numbers() -> Map<int, Point?> = e4([3: none, -1: Point(0, (0.0, 0.0), .info)])
func case_lists() -> List<List<string>> = e5([[], ["a", ""], ["z".repeated(3000)]])
func case_ends() -> (int64, uint64, uint32, int16, uint16) = e6((-9_000_000_000_000_000_000, 18_000_000_000_000_000_000, 4_000_000_000, -32768, 65535))
func case_time() -> Duration = e7(1.5s)
func case_chars() -> List<char> = e8(['a', '😀'])
func case_ints() -> Set<int> = e9(Set.from([5, 4, 5]))
"#;

#[test]
fn values_go_to_javascript_and_back() {
    let names: Vec<String> = (0..10).map(|n| format!("e{n}")).collect();
    let echoes: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "(x) => x"))
        .collect();
    let (program, funcs, right) = attached(ECHOES, "js", "numbers", &echoes);
    let signatures = [
        "%t[i",
        "#t",
        "[{x:c,at:(df),tone:?<info,good,bad>}",
        "(<info,good,bad>?b?h?t)",
        "%i?{x:c,at:(df),tone:?<info,good,bad>}",
        "[[t",
        "(lLIsS)",
        "d",
        "[h",
        "#i",
    ];
    let (_, output) = generate(&program, &SourceMap::default(), &funcs, &ways(1)[0]);
    for signature in signatures {
        assert!(
            output.files[0]
                .text
                .contains(&format!("\"{signature}={signature}\"")),
            "{signature} is missing"
        );
    }
    let engine = [File {
        name: "engine.c".into(),
        text: ENGINE.into(),
    }];
    compare(&program, &SourceMap::default(), &funcs, &right, &engine, 4);
}

#[test]
fn handles_and_failures_of_javascript() {
    let engine = [File {
        name: "engine.c".into(),
        text: ENGINE.into(),
    }];
    let functions = [
        "counter",
        "maybe",
        "next",
        "gone",
        "fail",
        "fail_result",
        "other",
        "end",
    ]
    .map(|name| (name, if name == "fail_result" { "fail" } else { "" }));
    for has_end in [false, true] {
        let (program, funcs, right) = counters("js", "numbers", has_end, &functions);
        compare(&program, &SourceMap::default(), &funcs, &right, &engine, 2);
    }
}
