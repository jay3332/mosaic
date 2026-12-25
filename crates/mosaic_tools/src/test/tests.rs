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

#[test]
fn tests_have_a_clock_that_nobody_names() {
    let mut workspace = Workspace::in_memory("app");
    let code = "\
component Late {
  consume clock
  state is_there = false
  watch is_there {
    await clock.sleep(1s)
    is_there = true
  }
  Text(if is_there { \"there\" } else { \"not yet\" })
}

test \"waits\" {
  let clock = TestClock()
  let view = render Late() with { clock }
  expect view.text == \"not yet\"
  clock.advance(1s)
  expect view.text == \"there\"
}

component Now {
  consume clock
  Text(\"${clock.now().seconds}\")
}

test \"begins at 0\" {
  let view = render Now()
  expect view.text == \"0\"
}
";
    workspace.set_modules(&[("a.mos", code)]);
    let tested = run(&workspace, None, None).expect("it has no errors");
    let text = tested.text(Style::default());
    assert_eq!((tested.passed, tested.failed), (2, 0), "{text}");
}
