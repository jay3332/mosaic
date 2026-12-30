//! The `test` blocks of the standard library and of the examples.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use mosaic_check::{Project, load};
use mosaic_interp::Code;
use mosaic_interp::tools::{Outcome, Report, TestOptions, run_tests};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};

/// Runs all tests of a project, as they are and optimized. Gives how many there are, and what is wrong.
fn run(name: &str, project: &Project) -> (usize, String) {
    let mut wrong = String::new();
    let checked = mosaic_check::check(project);
    for diagnostic in checked.diagnostics.iter().filter(|d| d.is_error()) {
        wrong += &mosaic_base::render::text(project.sources(), diagnostic, false);
    }
    if !wrong.is_empty() {
        return (0, format!("== {name}\n{wrong}"));
    }
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program, &options) {
        Ok(program) => program,
        Err(error) => return (0, format!("== {name}\n{}\n", error.message)),
    };
    let count = program.tests.len();
    if count == 0 {
        return (0, wrong);
    }
    for level in [OptLevel::None, OptLevel::Release] {
        let options = OptOptions {
            level,
            ..OptOptions::default()
        };
        let program = opt(program.clone(), &options);
        let options = TestOptions {
            // For machines that do a lot at once. Most tests take a few milliseconds.
            time_limit: std::time::Duration::from_secs(120),
            step_limit: Some(500_000_000),
            ..TestOptions::default()
        };
        let report = run_tests(&program, project.sources(), &options, &mut |_| {});
        assert_eq!(report.results.len(), count);
        if report.failed() > 0 {
            let _ = writeln!(wrong, "== {name}, {level:?}\n{}", report.to_text());
        }
    }
    (count, wrong)
}

/// Every `.mos` file in `folder` that is a program, and every package.
fn programs(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder).expect("the folder can be read");
    for entry in entries {
        let path = entry.expect("the entry can be read").path();
        if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
            found.push(path);
        } else if path.is_dir() {
            programs(&path, found);
        }
    }
}

#[test]
fn library() {
    let (count, wrong) = run("std", &Project::new());
    assert!(wrong.is_empty(), "\n{wrong}");
    assert!(count >= 7, "only {count} tests");
}

/// `EXAMPLE=board` runs those whose path has this in it, and `EXAMPLES=folder` the programs of another folder.
#[test]
fn examples() {
    let mut paths = Vec::new();
    let other = std::env::var_os("EXAMPLES").map(PathBuf::from);
    let is_other = other.is_some();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    programs(&other.unwrap_or(folder), &mut paths);
    paths.sort();
    let only = std::env::var("EXAMPLE").unwrap_or_default();
    paths.retain(|path| path.to_string_lossy().contains(&only));
    let (mut all, mut count) = (String::new(), 0);
    for path in paths {
        let (tests, wrong) = run(&path.to_string_lossy(), &load(&path).project);
        count += tests;
        all += &wrong;
    }
    assert!(all.is_empty(), "\n{all}");
    assert!(
        count > 60 || is_other || !only.is_empty(),
        "only {count} tests"
    );
}

/// What a test changes itself is shown as soon as it looks, and a scroll bar that goes away again doesn't keep it busy.
#[test]
fn what_a_test_changes_is_shown() {
    let text = r#"
service counter {
  state n = 0
  func add() { n += 1 }
}
service Mine for counter {
  state n = 0
  func add() { n += 1 }
}
component Shown {
  consume counter
  event reached(n: int)
  watch counter.n { reached(counter.n) }
  "n is ${counter.n}"
}
component Long {
  Scroll(height: 100px, id: "long") {
    Column {
      for i in 0..<100 key i { Text("line $i") }
    }
  }
}

test "a service" {
  let counter = Mine()
  let view = render Shown() with { counter }
  counter.add()
  expect view.text == "n is 1"
  counter.add()
  expect view.events == [.reached(1), .reached(2)]
}

test "a scroll bar goes away" {
  let clock = TestClock()
  let view = render Long() with { clock }
  view.by_id("long").scroll(Point(0px, -200px))
  clock.advance(10s)
  view.by_id("long").scroll(Point(0px, -200px))
  clock.advance(850ms)
}
import std.drawing.{Point}
import std.test.{TestClock}
"#;
    let (count, wrong) = run("changes", &Project::single("changes.mos", text));
    assert!(wrong.is_empty(), "\n{wrong}");
    assert_eq!(count, 2);
}

/// `autofocus` and `focus.to` at a component of the library, whose outermost view can't have the focus itself.
#[test]
fn focus_goes_into_a_component() {
    let text = r#"
component Email {
  TextField(label: "Email", value: "", on change(_) {})
}
component Form {
  consume focus
  Column {
    TextField(label: "Name", value: "", autofocus: true, on change(_) {})
    Email(id: "email")
    Column(id: "group") { TextField(id: "street", label: "Street", value: "", on change(_) {}) }
    Button(on click => focus.to("email")) { "to the email" }
    Button(on click => focus.to("group")) { "to the group" }
    Button(on click => focus.to("input")) { "to the inside" }
  }
}
component Keys {
  state count = 0
  Column(
    on key(_) {
      count += 1
      return true
    },
  ) {
    "$count keys"
  }
}

test "focus goes inside" {
  let view = render Form()
  let has = (name: string) => view.find(.text_field, name).focused
  expect has("Name")
  view.find(.button, "to the email").click()
  expect has("Email")
  view.find(.button, "to the group").click()
  expect has("Street")
  // An `id` belongs to the component that writes it, so this one isn't known here.
  view.find(.button, "to the inside").click()
  expect !has("Name") && !has("Email") && !has("Street")
}

test "keys without a focus" {
  let view = render Keys()
  view.press(.down)
  expect view.text == "1 keys"
}
import std.ui.{Button, TextField}
"#;
    let (count, wrong) = run("focus", &Project::single("focus.mos", text));
    assert!(wrong.is_empty(), "\n{wrong}");
    assert_eq!(count, 2);
}

const ITEMS: &str = r#"
struct Snack { name: string, price: int }
const prices: List<int> = [4, 7, -3, 0, -9]

test "for all" { expect forall x in prices { x > 0 } }
test "for all of some" { expect forall x in prices where x != -3 { x + 1 > 0 && x < 5 } }
test "for pairs" { expect forall a, b in prices where a != b { a + b != 4 } }
test "for all of a set" { let seen: Set<string> = ["a", "bc"]; expect forall x in seen { x.count == 1 } }
test "for all in all" {
  let rows = [[1, 2], [3, 40, 5]]
  expect forall row in rows { forall x in row { x < 10 } }
}
test "for one" { expect exists x in prices { x == 5 } }
test "for one of some" { expect exists x in prices where x > 0 { x == 5 } }
test "for one of none" { let none_there: List<int> = []; expect exists x in none_there { x == 5 } }
test "all" {
  let snacks = [Snack("Tea", 2), Snack("Cake", 5)]
  expect snacks.all(snack => snack.price < 5)
}
test "all, with a function" { let is_small = (x: int) => x < 5; expect prices.all(is_small) }
test "any" { expect prices.any(x => x == 5) }
test "the second part" { expect prices.count == 5 && prices.any(x => x == 4) && prices.all(x => x > -9) }
test "these are true" {
  let none_there: List<int> = []
  expect forall x in none_there { x > 5 }
  expect none_there.all(x => x > 5) && !none_there.any(x => x > 5)
  expect prices.all(x => x < 10) && prices.any(x => x == -9)
  expect exists a, b in prices { a + b == 4 && a != b }
}
"#;

/// Runs the tests of a file, which must have no mistakes.
fn checked(source: &str) -> Report {
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    let wrong = checked.diagnostics.iter().find(|d| d.is_error());
    assert!(wrong.is_none(), "{wrong:?}");
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let options = TestOptions::default();
    run_tests(&program, project.sources(), &options, &mut |_| {})
}

#[test]
fn a_failure_names_the_items() {
    let report = checked(ITEMS);
    let one = |name: &str| {
        let result = report.results.iter().find(|result| result.name == name);
        match &result.unwrap_or_else(|| panic!("no {name}")).outcome {
            Outcome::Failed(failure) => {
                assert_eq!(failure.trap.code(), Code::TestExpect, "{:?}", failure.trap);
                let items = failure.trap.items();
                let items = items.unwrap_or_else(|| panic!("{name}: {:?}", failure.trap));
                let sides = failure.trap.sides().map(|sides| sides.join(" and "));
                (items.lines(str::to_owned).join("; "), sides)
            }
            Outcome::Passed => panic!("{name} passed"),
        }
    };
    for (name, items, sides) in [
        ("for all", "`x` is -3, at position 2", Some("-3 and 0")),
        (
            "for all of some",
            "`x` is 7, at position 1",
            Some("7 and 5"),
        ),
        (
            "for pairs",
            "`a` is 4, at position 0; `b` is 0, at position 3",
            Some("4 and 4"),
        ),
        ("for all of a set", "`x` is \"bc\"", Some("2 and 1")),
        (
            "for all in all",
            "`row` is [3, 40, 5], at position 1; `x` is 40, at position 1",
            Some("40 and 10"),
        ),
        ("for one", "none of the 5 items fits: 4, 7, -3, …", None),
        ("for one of none", "there are no items", None),
        ("all, with a function", "the item is 7, at position 1", None),
        ("any", "none of the 5 items fits: 4, 7, -3, …", None),
        ("the second part", "`x` is -9, at position 4", None),
    ] {
        let (seen, both) = one(name);
        assert_eq!((seen.as_str(), both.as_deref()), (items, sides), "{name}");
    }
    // What `where` leaves out isn't counted among those that don't fit.
    let some = report.results.iter().find(|r| r.name == "for one of some");
    match some.map(|result| &result.outcome) {
        Some(Outcome::Failed(failure)) => assert!(failure.trap.items().is_none()),
        _ => panic!("it passed"),
    }
    let (snack, _) = one("all");
    assert!(
        snack.starts_with("`snack` is ")
            && snack.contains("Cake")
            && snack.ends_with("at position 1"),
        "{snack}"
    );
    assert_eq!(report.failed(), 12, "{}", report.to_text());
}

const NOTHING: &str = r#"
struct Snack { name: string, price: int? }
func some(n: int) -> int? = if n > 0 { n } else { none }

test "a number" { expect some(3) == none }
test "the second part" { expect some(0) == none && some(4) == none }
test "none first" { let snack: Snack? = Snack("Tea", none); expect none == snack }
test "none in something" { let whole: List<int?> = [none]; expect whole.first == none }
test "is" { let word: string? = "a"; expect word is none }
test "nothing is there" { expect some(0) != none }
test "these are true" { expect some(0) == none && some(1) != none }
"#;

/// `x == none` is a comparison like the others.
#[test]
fn a_failure_says_what_is_there_instead_of_none() {
    let report = checked(NOTHING);
    let sides = |at: usize| match &report.results[at].outcome {
        Outcome::Failed(failure) => failure.trap.sides().map(|sides| sides.join(" and ")),
        Outcome::Passed => panic!("{} passed", report.results[at].name),
    };
    for (at, wanted) in [
        Some("3 and none"),
        Some("4 and none"),
        Some("Snack(name: \"Tea\", price: none) and none"),
        Some("some(none) and none"),
        Some("\"a\" and none"),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(sides(at).as_deref(), wanted, "{}", report.results[at].name);
    }
    assert_eq!(report.failed(), 6, "{}", report.to_text());
}

const PHOTO: &str = r#"
import std.media.{Snapshot}

test "a photo" {
  let made = [Snapshot([1, 2, 3], size: Size(4px, 3px))]
  expect made == []
}
import std.drawing.{Size}
"#;

/// There can be people in it, and what a test says ends in logs.
#[test]
fn a_photo_is_never_told() {
    let report = checked(PHOTO);
    let Outcome::Failed(failure) = &report.results[0].outcome else {
        panic!("it passed");
    };
    let sides = failure.trap.sides().map(|sides| sides.join(" and "));
    let hidden = "[Snapshot(•••)] and []";
    assert_eq!(sides.as_deref(), Some(hidden), "{}", report.to_text());
}
