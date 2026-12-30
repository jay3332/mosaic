//! Functions in Swift. Programs for Linux can't have any, but its compiler exists there, too, and does the same with the same files.

mod common;

use std::process::Command;

use common::foreign::{attach, attached, cases, checked, compare, folder, stop};
use common::{End, Ran, run_with, ways};
use mosaic_base::Span;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Optimize, Program};

/// Whether there is a compiler. On the computers that test each change there is one.
fn has_swift() -> bool {
    let there = Command::new("swiftc").arg("--version").output().is_ok();
    let must = cfg!(all(target_os = "linux", target_arch = "x86_64"))
        && std::env::var_os("GITHUB_ACTIONS").is_some();
    assert!(there || !must, "no `swiftc`");
    there
}

const SHAPES: &str = r#"
import Foundation

struct Point {
    var x: Int32
    var name: String
    var rest: [Double]
    var type: Bool?
}
struct Wrong: LocalizedError {
    var errorDescription: String? { "that is no number" }
}
enum Plain: Error { case small(Int) }

func moved(_ p: Point, by: Int32) -> Point {
    Point(x: p.x + by, name: p.name + "'", rest: p.rest.map { $0 + 0.5 }, type: p.type.map { !$0 })
}
func count(_ text: String?, all: [Int32]?) -> Int32? {
    guard let text, let all else { return nil }
    return Int32(text.count) + all.reduce(0, +)
}
func number(_ text: String) throws -> Int32 {
    guard let n = Int32(text) else { throw Wrong() }
    return n
}
func plain(_ n: Int32) throws -> Int32 {
    if n < 3 { throw Plain.small(Int(n)) }
    return n
}
"#;

const VALUES: &str = r#"
struct Point { x: int, name: string, rest: List<float>, type: bool? }

func sum(a: int8, b: uint16, c: int64, d: uint64) -> (int64, uint64) = (int64(a) + int64(b) + c, d)
func mixed(a: float, b: float32, c: bool, d: char, e: Color) -> (bool, char, float32, float, Color) = (!c, d, b, a * 2.0, e)
func moved(p: Point, by: int) -> Point = Point(p.x + by, p.name + "'", p.rest.map(x => x + 0.5), if let t = p.type { !t } else { none })
func first(all: List<string>) -> string? = all.first
func reversed(b: List<uint8>) -> List<uint8> = b.reversed()
func count(text: string?, all: List<int>?) -> int? {
  if let t = text {
    if let numbers = all { return t.count + numbers.sum() }
  }
  return none
}
func swapped(all: List<(int, string?)>) -> List<(string?, int)> = all.map(p => (p.1, p.0))
func number(text: string) -> Result<int, string> = if text == "12" { .ok(12) } else { .error("that is no number") }
func plain(n: int) -> Result<int, string> = if n < 3 { .error("small($n)") } else { .ok(n) }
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
func case_count() -> int? = count("abc", [1, 2, 3])
func case_no_count() -> int? = count(none, [1])
func case_swapped() -> List<(string?, int)> = swapped([(1, "x"), (-1, none)])
func case_number() -> Result<int, string> = number("12")
func case_no_number() -> Result<int, string> = number("a")
func case_plain() -> Result<int, string> = plain(2)
func case_check() -> List<List<Point>> = check([Point(1, "a", [1.0], none), Point(2, "b", [], false)])
func case_nothing() -> int { nothing(1); return 1 }
"#;

const IN_SWIFT: &[(&str, &str)] = &[
    ("sum", "{ a, b, c, d in (Int64(a) + Int64(b) + c, d) }"),
    ("mixed", "{ a, b, c, d, e in (!c, d, b, a * 2, e) }"),
    ("moved", "moved(_:by:)"),
    ("first", "{ $0.first }"),
    ("reversed", "{ $0.reversed() }"),
    ("count", "count(_:all:)"),
    ("swapped", "{ $0.map { ($0.1, $0.0) } }"),
    ("number", ""),
    ("plain", ""),
    ("check", "{ [$0.reversed(), []] }"),
    ("nothing", "{ $0 + 1 }"),
];

#[test]
fn values_go_to_swift_and_back() {
    if !has_swift() {
        return;
    }
    let (program, cases, right) = attached(VALUES, "swift", "./shapes.swift", IN_SWIFT);
    let (_, sources) = folder("swift_shapes", "shapes.swift", SHAPES);
    compare(&program, &sources, &cases, &right, &[], 3);
}

const LATER: &str = r#"
import Dispatch

struct Wrong: Error, CustomStringConvertible {
    var description: String { "too many" }
}

/// A function of a system that says later what it found out.
func asked(_ n: Int32, tell: @escaping @Sendable (Int32) -> Void) {
    DispatchQueue.global().asyncAfter(deadline: .now() + .milliseconds(5)) { tell(n + 1) }
}
func ask(_ n: Int32) async -> Int32 {
    await withCheckedContinuation { answer in asked(n) { answer.resume(returning: $0) } }
}
func fail(_ n: Int32) async throws -> Int32 {
    if await ask(n) > 3 { throw Wrong() }
    return n
}
func now(_ n: Int32) throws -> Int32 {
    if n > 3 { throw Wrong() }
    return n
}
func at(_ all: [Int32], _ i: Int32) -> Int32 { all[Int(i)] }
"#;

/// The bodies of the functions without `case` in their name are never used.
const WAITING: &str = r#"
async func ask(n: int) -> int needs { } { return n }
async func shown(n: int) -> string needs { } { return "" }
async func fail(n: int) -> int needs { } { return n }
async func tried(n: int) -> Result<int, string> needs { } { return .ok(n) }
func now(n: int) -> int needs { } { return n }
func at(all: List<int>, i: int) -> int needs { } { return i }

async func case_waits() -> int needs { } {
  let a = await ask(1)
  print(await shown(a))
  return await ask(a)
}
async func case_result() -> Result<int, string> needs { } { return await tried(7) }
async func case_failed() -> int needs { } { return await fail(7) }
func case_threw() -> int needs { } { return now(4) }
func case_ended() -> int needs { } { return at([1, 2], 2) }
func case_after() -> int needs { } { return at([1, 2], 1) }
"#;

fn with_swift(text: &str, source: &str, functions: &[(&str, &str)]) -> Program {
    let mut program = checked(text);
    attach(&mut program, "swift", source, functions);
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Speed)
    };
    opt(program, &options)
}

#[test]
fn functions_in_swift_wait_and_fail() {
    if !has_swift() {
        return;
    }
    let functions = [
        ("ask", ""),
        ("shown", "{ n in \"<\\(await ask(n))>\" }"),
        ("fail", ""),
        ("tried", "fail"),
        ("now", ""),
        ("at", ""),
    ];
    let program = with_swift(WAITING, "./later.swift", &functions);
    let (_, sources) = folder("swift_later", "later.swift", LATER);
    let end = |end| Ran {
        printed: Vec::new(),
        end,
    };
    let right = [
        Ran {
            printed: vec!["<3>".into()],
            end: End::Value("3".into()),
        },
        end(End::Value(".1(\"too many\")".into())),
        end(stop("extern.failed", "too many")),
        end(stop("extern.failed", "too many")),
        end(stop(
            "extern.failed",
            "the foreign function `at` made a mistake that ends a program in Swift",
        )),
        end(End::Value("2".into())),
    ];
    compare(&program, &sources, &cases(&program), &right, &[], 3);
}

/// What the build says about a library that doesn't fit.
fn refused(source: &str, function: (&str, &str)) -> String {
    let text = "func twice(n: int) -> int needs { } { return n }\nfunc case_twice() -> int needs { } { return twice(1) }";
    let mut program = with_swift(text, source, &[function]);
    // The library has files of its own, which the sources here don't have.
    let funcs = program.funcs.iter_mut();
    funcs.for_each(|func| func.span = Span::default());
    let (_, sources) = folder("swift_wrong", "wrong.swift", "\nlet half = 1 / \"2\"\n");
    let all = [f64::INFINITY];
    let main = cases(&program);
    run_with(&program, &sources, &main, &ways(1)[0], &all, &[], &[]).expect_err("it can't be built")
}

#[test]
fn a_mistake_in_swift_is_shown_where_it_is() {
    if !has_swift() {
        return;
    }
    let error = refused("./wrong.swift", ("twice", "{ $0 * 2 }"));
    assert!(error.contains("wrong.swift:2:"), "{error}");
    // One in the declaration is shown there.
    let error = refused("Foundation", ("twice", "{ \"\\($0)\" }"));
    assert!(error.contains("main.mos:1:"), "{error}");
    let error = refused("wrong.swift", ("twice", ""));
    assert!(error.contains("begins with `./`"), "{error}");
}
