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
