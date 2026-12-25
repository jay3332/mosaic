//! What is said about tests, without the program `mosaic` around it. Its own tests have the rest.

use super::*;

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
"#;
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    let text = tested.text(Style::default());
    assert_eq!((tested.passed, tested.failed), (1, 0), "{text}");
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
