//! Small programs, one for each kind of value. They come before the large ones: what is wrong is easier to see in them.

use std::rc::Rc;

use mosaic_check::{Project, imports_for};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{Func, FuncId, Program};

use crate::common::interp::expected;
use crate::common::{End, Ran, run};

/// A program with the imports that it needs. They stand behind it, so that its lines stay where they are.
pub fn with_imports(source: &str) -> String {
    format!("{source}\n{}", imports_for(source))
}

/// The program, and its functions without parameters.
pub fn program(source: &str) -> (Project, Program, Vec<FuncId>) {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", with_imports(source));
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:#?}", checked.diagnostics);
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("no endless types");
    let is_wanted =
        |f: &Func| f.span.file == file && f.params == 0 && f.captures == 0 && f.owner.is_none();
    let funcs = program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| is_wanted(f));
    let funcs = funcs.map(|(id, _)| id).collect();
    (project, program, funcs)
}

/// What machine code does. Every function without parameters does the same in the interpreter.
pub fn same(source: &str) -> Vec<Ran> {
    let (project, program, funcs) = program(source);
    assert!(!funcs.is_empty());
    let all = run(&program, project.sources(), &funcs);
    let program = Rc::new(program);
    let right = expected(&program, project.sources(), &funcs);
    let mut out = Vec::new();
    for ((func, ran), right) in funcs.iter().zip(all).zip(right) {
        let name = program.funcs[*func].name;
        let ran = ran.unwrap_or_else(|what| panic!("{name} needs {what}"));
        let right = right.expect("it ends");
        assert!(
            ran.agrees(&right),
            "{name}\n  gives {ran:?}\n  not   {right:?}"
        );
        out.push(ran);
    }
    out
}

#[test]
fn adds_two_numbers() {
    let ran = same("func add(a: int, b: int) -> int = a + b\nfunc three() -> int = add(1, 2)");
    assert_eq!(ran[0].end, End::Value("3".into()));
}

#[test]
fn numbers() {
    same("
        func half(a: int, b: int) -> (int, int) = (a / b, a % b)
        func halves() -> List<(int, int)> = [half(7, 2), half(-7, 2), half(7, -2), half(-2147483648, 3)]
        func by_zero() -> (int, int) = half(1, 0)
        func too_large() -> (int, int) = half(-2147483648, -1)
        func twice(x: uint8) -> uint8 = x * 2
        func small() -> uint8 = twice(127)
        func small_stop() -> uint8 = twice(128)
        func shift(a: int, by: int) -> (int, int) = (a << by, a >> by)
        func shifts() -> ((int, int), (int, int)) = (shift(-5, 31), shift(77, 3))
        func shift_stop() -> (int, int) = shift(1, 32)
        func floats(a: float, b: float) -> (float, float, float, float, bool) = (a + b, a - b, a * b, a / b, a < b)
        func some_floats() -> List<(float, float, float, float, bool)> = [floats(0.1, 0.2), floats(1.0, 0.0), floats(0.0 - 1.0, 3.0)]
        func round_stop() -> int = (1e10 * 5.0).round()
        func dims(a: px, k: float) -> (px, float, bool) = (a * k, a / 3px, a > 7px)
        func some_dims() -> (px, float, bool) = dims(5px, 1.5)
    ");
}

#[test]
fn control_flow() {
    same("
        func steps(n: int) -> int {
          var (x, steps) = (n, 0)
          while x != 1 { x = if x % 2 == 0 { x / 2 } else { x * 3 + 1 }; steps += 1; if steps > 500 { break } }
          return steps
        }
        func some_steps() -> (int, int, int) = (steps(27), steps(1), steps(97))
        func sum(n: int) -> int { var all = 0; for i in 1..n { if i % 3 == 0 { continue }; all += i }; return all }
        func sums() -> (int, int, int) = (sum(0), sum(1), sum(100))
        func to_the_end() -> int { var n = 0; for i in 2147483645..2147483647 { n += i % 10 }; return n }
        func kind(x: int) -> int = match x { case 0 => 5  case 1..9 => 6  case n if n < 0 => n  case 10 | 100 => 7  case _ => 8 }
        func kinds() -> List<int> = [kind(0), kind(9), kind(-4), kind(100), kind(11)]
        func deep(n: int) -> int = if n == 0 { 0 } else { 1 + deep(n - 1) }
        func a_thousand() -> int = deep(1000)
        func later() -> int { var x = 1; if x > 0 { defer { x *= 10 }; x += 1 }; return x }
    ");
}

#[test]
fn structs_and_enums() {
    same("
        struct Point2 { x: int, y: int64 }
        struct Line { from: Point2, to: Point2, wide: bool }
        enum Shape { case dot  case box(w: int, h: int)  case line(Line)  case both(Shape, Shape) }
        func line(n: int) -> Line = Line(Point2(n, 1), Point2(2, 3), n > 1)
        func moved(l: Line) -> Line { var l = l; l.to.x += 5; l.from = l.to; return l }
        func lines() -> (Line, Line, bool) = (line(1), moved(line(2)), line(4) == line(4))
        func area(s: Shape) -> int = match s { case dot => 0  case box(w, h) => w * h  case line(l) => l.to.x  case both(a, b) => area(a) + area(b) }
        func shape(n: int) -> Shape = if n == 0 { .dot } else if n == 1 { .box(3, 4) } else if n == 2 { .line(line(n)) } else { .both(shape(n - 1), shape(n - 2)) }
        func shapes() -> List<Shape> = [shape(0), shape(1), shape(2), shape(5)]
        func areas() -> (int, int, bool, bool) = (area(shape(2)), area(shape(6)), shape(5) == shape(5), shape(5) == shape(4))
        func maybe(n: int) -> Point2? = if n > 0 { Point2(n, 0) } else { none }
        func some() -> (Point2?, Point2?, int?, bool) = (maybe(0), maybe(1), maybe(3)?.x, maybe(2) == none)
    ");
}

#[test]
fn texts_and_lists() {
    same(
        r#"
        func hello(name: string, n: int) -> string = "Hello $name, $n times ${n > 2} ${1.5 * float(n)}"
        func hellos() -> List<string> = [hello("you", 3), hello("", -1), "é" + hello("日本", 0)]
        func built(n: int) -> string { var out = ""; for i in 0..<n { out += "$i"; out += "-" }; return out }
        func some() -> (string, int, bool) = (built(20), built(3).count, built(2) == "0-1-")
        func changed() -> (List<int>, List<int>, List<int>) { var a = [1, 2, 3]; let b = a; a.push(4); a[0] = 9; var c = a; c[1] += 1; return (a, b, c) }
        func rows() -> List<List<string>> { var all: List<List<string>> = []; var row: List<string> = []; for i in 0..<4 { row.push("$i"); all.push(row) }; return all }
        func far() -> int { let xs = [1, 2]; return xs[sum(xs)] }
        func sum(xs: List<int>) -> int { var n = 0; for x in xs { n += x }; return n }
        func maps() -> (Map<string, int>, int?, int?) { var m = ["a": 1, "b": 2]; m["c"] = 3; m["a"] = 5; let _ = m.remove("b"); return (m, m["a"], m["b"]) }
        func sets() -> (Set<int>, bool) { var s = Set.from([3, 1, 3]); let _ = s.insert(7); return (s, s.contains(1)) }
        func text(n: int) -> string = json.encode(["é \"$n\"": [n, n + 1], "": []])
        func jsons() -> (string, Map<string, List<int>>?) = (text(1), match json.decode<Map<string, List<int>>>(text(2)) { case ok(m) => m  case error(_) => none })
        func no_json() -> string = match json.decode<List<int>>("[1, 2.5]") { case ok(_) => ""  case error(e) => "${e.path}: ${e.message}" }
        func emptied(n: int) -> Set<int>? { var out: Set<int>? = Set.from([n]); for _ in 0..<n { out = none }; return out }
        func some_emptied() -> List<Set<int>?> = [emptied(0), emptied(1), emptied(2)]
        func same() { print(hello("print", 1)); print("") }
        import std.json
    "#,
    );
}

#[test]
fn functions_as_values() {
    same(
        r#"
        func twice(f: (int) -> int, x: int) -> int = f(f(x))
        func add(n: int) -> (int) -> int = x => x + n
        func numbers() -> (int, int) = (twice(add(3), 1), twice(x => x * x, 3))
        func texts(n: int) -> List<string> { var all: List<() -> string> = []; for i in 0..<n { all.push(() => "$i!") }; return all.map(f => f()) }
        func some_texts() -> List<string> = texts(3)
        func sorted() -> List<string> = ["b", "c", "a"].sorted()
        func long() -> List<string> = ["bbb", "c", "aa"].sorted(by: x => x.count)
    "#,
    );
}

/// A list in JSON that has an item twice, for a set and for the keys of a map.
#[test]
fn sets_out_of_json() {
    same(
        r#"
        func set(text: string) -> Set<int>? = match json.decode<Set<int>>(text) { case ok(s) => s  case error(_) => none }
        func words(text: string) -> Set<string>? = match json.decode<Set<string>>(text) { case ok(s) => s  case error(_) => none }
        func sets() -> List<Set<int>?> = [set("[1, 1]"), set("[1, 2, 1, 3, 2]"), set("[]"), set("[1, 1, true]")]
        func some_words() -> List<Set<string>?> = [words("[\"a\", \"b\", \"a\"]"), words("[\"a\", \"a\", 1]")]
        import std.json
    "#,
    );
}

/// Where the condition of a type stops, it isn't true.
#[test]
fn conditions_that_stop() {
    let ran = same(
        r#"
        type Half = int where 100 / self > 2
        func half(n: int) -> Half? = Half.from(n)
        func some() -> List<Half?> = [half(1), half(80), half(-5)]
        func zero() -> List<Half?> = [half(1), half(0)]
        func outside() -> string = match json.decode<List<Half>>("[1, 0]") { case ok(_) => "all"  case error(e) => "${e.path}: ${e.message}" }
        import std.json
    "#,
    );
    assert!(ran.iter().all(|ran| matches!(ran.end, End::Value(_))));
}

/// A stop says the same as the interpreter, and names the same line.
#[test]
fn stops() {
    let source = r#"
func bad(n: int) -> int {
  if n > 2 { panic("no $n") }
  let xs = [1, 2]
  return xs[n] +
    1 / (n - 1)
}
func one() -> int = bad(3)
func two() -> int = bad(2)
func three() -> int = bad(1)
func four() -> int {
  let most = 2147483647
  return most +
    bad(0) + 2
}
func five() {
  var xs = [1, 2]
  let far = 7
  xs[
    far
  ] = 1
}
"#;
    let lines: Vec<(String, u32, String)> = (same(source).into_iter())
        .map(|ran| match ran.end {
            End::Stop {
                code,
                line,
                message,
            } => (code, line, message),
            other => panic!("{other:?}"),
        })
        .collect();
    let right = [
        ("program.panic", 3, "no 3"),
        (
            "list.index",
            5,
            "position 2 is outside of a list with 2 items",
        ),
        ("int.divide_by_zero", 6, "division by 0"),
        ("int.overflow", 13, "the result is too large for its type"),
        (
            "list.index",
            19,
            "position 7 is outside of a list with 2 items",
        ),
    ];
    assert_eq!(
        lines,
        right.map(|(code, line, message)| (code.to_owned(), line, message.to_owned()))
    );
}
