//! What is said about tests, without the program `mosaic` around it. Its own tests have the rest.

use mosaic_interp::Given;

use super::*;
use crate::testing::TestFolder;

#[test]
fn long_values_are_cut_around_the_difference() {
    assert_eq!(apart("a", "b"), ("a".to_owned(), "b".to_owned()));
    let start = "x".repeat(5000);
    let (left, right) = apart(
        &format!("{start}left{start}"),
        &format!("{start}right{start}"),
    );
    assert!(left.starts_with("…x") && left.contains("xleftx") && left.ends_with("x…"));
    assert!(right.contains("xrightx"));
    assert!(left.chars().count() <= VALUE + 2);
    // One that ends where the other goes on.
    let (left, right) = apart(&start, &format!("{start}!"));
    assert!(left.ends_with('x') && right.ends_with("x!"));
}

#[test]
fn only_own_tests_count() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[
        ("a.mos", "test \"one\" {\n  expect 1 == 1\n}\n"),
        ("b.mos", "export const b = 1\n"),
    ]);
    let tested = run(&workspace, None, None).unwrap();
    assert_eq!((tested.passed, tested.failed, tested.left_out), (1, 0, 0));
    assert!(tested.results.is_empty());
    workspace.set_modules(&[("b.mos", "export const b = 1\n")]);
    let tested = run(&workspace, None, None).unwrap();
    assert_eq!((tested.passed, tested.left_out), (0, 0));
    assert_eq!(tested.text(Style::default()), "no tests in app, 1 file\n");
}

#[test]
fn texts_cant_change_the_terminal() {
    let mut workspace = Workspace::in_memory("app");
    let code = "test \"red\" {\n  print(\"\\u{1b}[31mred\")\n  expect false\n}\n";
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).unwrap();
    assert_eq!(tested.failed, 1);
    let text = tested.text(Style::default());
    assert!(
        !text.contains('\u{1b}') && text.contains("[31mred"),
        "{text}"
    );
}

/// The library is only checked where the program uses it, and here nothing names `TestClock` or `TestRandom`.
#[test]
fn tests_have_a_clock_that_nobody_names() {
    let mut workspace = Workspace::in_memory("app");
    let code = r#"component Now {
  consume clock, random
  state at = -1.0
  state die = 0
  Column {
    Button("Look", on click {
      at = clock.now().ms
      die = random.int(1, 6)
    })
    Text("$at, $die")
  }
}

test "begins at 0" {
  let view = render Now()
  view.find(.button, "Look").click()
  expect view.has(.text, "0.0, 4") || view.has(.text, "0, 4")
}
import std.ui.{Button}
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    let text = tested.text(Style::default());
    assert_eq!((tested.passed, tested.failed), (1, 0), "{text}");
}

/// What never comes to rest is shown where it is written, and not where the test begins.
#[test]
fn what_starts_again_and_again() {
    let mut workspace = Workspace::in_memory("app");
    let code = r#"component Range {
  state low = 1
  state high = 5
  watch low { high = low + 5 }
  watch high { low = high - 4 }
  Button(on click => low += 1) { "$low to $high" }
}
component Growing {
  state wide = 10px
  Box(width: wide, height: 10px, on resize(_) => wide += 1px) { "a" }
}
component Loading {
  state n = 0
  async computed more = later(n)
  watch more.value { n += 1 }
  Button(on click => n += 1) { "$n" }
}
async func later(n: int) -> int = n + 1
test "a watch" {
  let view = render Range()
  view.find(.button).click()
}
test "a size" {
  let view = render Growing()
  expect view.text == "a"
}
test "a load" {
  let view = render Loading()
  view.find(.button).click()
}
import std.ui.{Button}
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).unwrap();
    let text = tested.text(Style::default());
    for (what, at) in [
        (
            "this `watch` starts again and again, because what it changes",
            "4:9",
        ),
        (
            "this runs again and again, because what it changes",
            "10:37",
        ),
        (
            "this `watch` starts again and again, because what it changes",
            "15:14",
        ),
    ] {
        let found = text
            .split("error[turn.endless]: ")
            .any(|one| one.starts_with(what) && one.contains(&format!("--> a.mos:{at}\n")));
        assert!(found, "{what}: {text}");
    }
}

/// `this isn't true` alone would send people back to write `== ""` instead.
#[test]
fn what_a_call_was_given_is_told() {
    let mut workspace = Workspace::in_memory("app");
    let code = r#"import std.cli.{TestCli, cli}

func complain_of(line: int) needs { cli } {
  for n in 1..200 { cli.complain("note $n") }
  cli.complain("-:$line: a mistake")
}

test "complains" with { cli: TestCli() } {
  complain_of(5)
  cli.print("done")
  expect cli.complaints.contains("-:4: ")
}
test "the start" {
  let name = "Ada"
  expect name.starts_with("B")
}
test "not" {
  let names = ["Ada", "Bo"]
  let one = "Bo"
  expect !names.contains(one)
}
test "empty" {
  let names = ["Ada", "Bo"]
  expect names.is_empty
}
test "once" {
  let numbers = [1]
  expect numbers.concat([2]).contains(numbers.count + 2)
}
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    let text = tested.text(Style::default());
    let told = |name: &str, line: &str| {
        let of = text.split("failed: ").find(|one| one.starts_with(name));
        let of = of.unwrap_or_else(|| panic!("{name}: {text}"));
        assert!(of.lines().any(|one| one.starts_with(line)), "{line}: {of}");
    };
    let complaints = text
        .lines()
        .find(|line| line.starts_with("  cli.complaints: …"))
        .expect(&text);
    assert!(complaints.contains("-:5: a mistake"), "{complaints}");
    assert!(complaints.chars().count() < VALUE + 40);
    told("complains", "  written:");
    told("complains", "    done");
    told("complains", "    note 1");
    told("the start", "  name: \"Ada\"");
    told("not", "  names: [\"Ada\", \"Bo\"]");
    told("not", "  one: \"Bo\"");
    told("empty", "  names: [\"Ada\", \"Bo\"]");
    told("once", "  numbers.concat([2]): [1, 2]");
    told("once", "  numbers.count + 2: 3");
    assert!(!text.contains("\"B\":"), "{text}");
    let json = tested.json().to_string();
    assert!(json.contains(r#""what":"names""#), "{json}");
}

#[test]
fn long_values_are_cut_around_what_is_nearly_there() {
    let long = format!("\"{}Total: 12 €{}\"", "x".repeat(5000), "y".repeat(5000));
    let shown = |func: &str, wanted: &str| {
        let given = |value: &str, is_constant| Given {
            span: Span::default(),
            value: value.to_owned(),
            is_constant,
        };
        let asked = Asked {
            func: func.to_owned(),
            given: vec![given(&long, false), given(wanted, true)],
        };
        around(&asked, &long)
    };
    let near = shown("contains", "\"Total: 13 €\"");
    assert!(near.contains("xTotal: 12 €y"), "{near}");
    assert!(near.starts_with('…') && near.ends_with('…'));
    assert!(near.chars().count() <= VALUE + 2);
    assert!(shown("contains", "\"q\"").starts_with("\"xx"));
    assert!(shown("starts_with", "\"y\"").starts_with("\"xx"));
    assert!(shown("ends_with", "\"x\"").ends_with("yy\""));
}

/// Nobody can do anything about a line of the library, but about what it was given.
#[test]
fn a_stop_in_the_library_is_shown_in_the_program() {
    let mut workspace = Workspace::in_memory("app");
    let code = r#"export component Total {
  state bills = [int.greatest]
  computed total = bills.sum()
  Column {
    Text("Total $total")
    Button(on click => bills.push(5)) { "Add" }
  }
}

test "adds" {
  let view = render Total()
  view.find(.button, "Add").click()
}
import std.ui.{Button}
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    let text = tested.text(Style::default());
    let first = "error[int.overflow]: the result is too large for its type\n  --> a.mos:3:20\n";
    assert!(text.contains(first), "{text}");
    let note = "this leads to std/core/num.mos:";
    assert!(text.contains(note), "{text}");
    let json = tested.json().to_string();
    assert!(json.contains(note), "{json}");
}

/// Most buttons have a hint, and nobody sees it before pointing at them.
#[test]
fn closed_layers_are_not_on_the_screen() {
    let mut workspace = Workspace::in_memory("app");
    let code = r#"component Page {
  Column {
    IconButton(icon: .star, label: "Keep", on click => print("kept"))
    Text("it is closed")
  }
}

test "opens" {
  let view = render Page()
  expect view.has(.text, "it is open")
}
import std.ui.{IconButton}
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    assert_eq!(tested.failed, 1);
    for text in [tested.text(Style::default()), tested.json().to_string()] {
        assert!(
            text.contains("Keep") && text.contains("it is closed"),
            "{text}"
        );
        assert!(!text.contains("Tooltip"), "{text}");
    }
}

#[test]
fn pictures_of_the_package_are_there() {
    let main = "test \"a logo\" {\n  let view = render Image(asset(\"logo.png\"), label: \"The logo\", width: 100px)\n  expect view.find(.image, \"The logo\").bounds.height == 70px\n}\n";
    let folder = TestFolder::package(main);
    let logo = mosaic_paint::Pixmap::new(20, 14);
    folder.write("logo.png", mosaic_paint::png::encode(&logo));
    let workspace = Workspace::open(folder.path()).unwrap();
    let tested = run(&workspace, None, None).unwrap();
    let text = tested.text(Style::default());
    assert_eq!((tested.passed, tested.failed), (1, 0), "{text}");
}
