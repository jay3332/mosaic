//! The `test` blocks of the standard library and of the examples.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use mosaic_check::{Project, load};
use mosaic_interp::tools::{TestOptions, run_tests};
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
"#;
    let (count, wrong) = run("focus", &Project::single("focus.mos", text));
    assert!(wrong.is_empty(), "\n{wrong}");
    assert_eq!(count, 2);
}
