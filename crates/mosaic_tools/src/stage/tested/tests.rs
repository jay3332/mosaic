use super::super::{Seen, Shots, Stage};
use super::*;
use crate::style::Style;

const ROWS: &str = "\
export component InviteRow {
  property name: string
  state is_open = false
  Row(gap: 8px) {
    Text(name)
    Button(\"More\", on click => is_open = true)
    if is_open { \"Invited by mail\" }
  }
}
export component Rows {
  Column(gap: 4px) {
    Text(\"People\")
    InviteRow(name: \"Ana\")
    InviteRow(name: \"Ben\")
  }
}
import std.ui.{Button}
";

const TESTS: &str = "\
import rows.{Rows, InviteRow}

test \"a row opens\" {
  let view = render Rows() at (400px, 300px)
  view.find_all(.button)[1].click()
  expect view.has(.text, \"Invited by mail\")
}
test \"a row opens twice\" {
  let view = render InviteRow(name: \"Cem\") at (300px, 100px)
  view.find(.button).click()
  expect view.has(.text, \"Never there\")
  view.find(.button).click()
}
test \"two windows\" {
  let small = render InviteRow(name: \"Dora\") at (320px, 60px)
  let large = render InviteRow(name: \"Emil\") at (640px, 60px)
  let other = render Rows() at (200px, 200px)
  large.find(.button).click()
}
test \"only numbers\" { expect 1 + 1 == 2 }
test \"only wrong numbers\" { expect 1 + 1 == 3 }
test \"dark by itself\" { let view = render Rows() with { dark: true } at (200px, 200px) }
test \"never ends\" {
  let view = render Rows()
  var i = 0
  while true { i += 1 }
}
";

fn people() -> Workspace {
    let mut workspace = Workspace::in_memory("people");
    workspace.set_modules(&[("rows.mos", ROWS), ("rows_test.mos", TESTS)]);
    workspace
}

fn seen(component: Option<&str>, test: &str, settings: &[(&str, &str)]) -> (String, crate::Exit) {
    seen_in(&people(), component, test, settings)
}

fn seen_in(
    workspace: &Workspace,
    component: Option<&str>,
    test: &str,
    settings: &[(&str, &str)],
) -> (String, crate::Exit) {
    let around = Surroundings::read(settings.iter().copied()).unwrap();
    let subject = match Subject::of_test(workspace, None, component, test) {
        Ok(subject) => subject,
        Err(failure) => return text(&failure),
    };
    match Seen::look(workspace, &subject, &around) {
        Ok(seen) => text(&seen),
        Err(refusal) => text(&*refusal.answer(workspace)),
    }
}

fn text(answer: &dyn crate::Answer) -> (String, crate::Exit) {
    (answer.text(Style::default()), answer.exit())
}

#[track_caller]
fn has(text: &str, all: &[&str], none: &[&str]) {
    for part in all {
        assert!(text.contains(part), "{part:?} isn't in\n{text}");
    }
    for part in none {
        assert!(!text.contains(part), "{part:?} is in\n{text}");
    }
}

#[test]
fn the_end_of_a_test_is_shown() {
    let (text, exit) = seen(None, "a row opens", &[]);
    has(
        &text,
        &["a row opens", "400x300", "Ana", "Ben", "Invited by mail"],
        &["fails"],
    );
    assert_eq!(exit, crate::Exit::Fine);
}

#[test]
fn a_test_that_fails_is_shown_where_it_does() {
    let (text, exit) = seen(None, "opens twice", &[("size", "900x700")]);
    has(
        &text,
        &[
            "300x100",
            "Cem",
            "Invited by mail",
            "the test fails here: this isn't true",
            "rows_test.mos:11",
        ],
        &["900"],
    );
    assert_eq!(exit, crate::Exit::Problem);
}

/// The test passes as it does with `mosaic test`, and what it leaves gets larger text, in code and on the screen.
#[test]
fn text_grows_after_the_end() {
    let mut workspace = Workspace::in_memory("sizes");
    let main = "\
export component Sizes {
  state began_large = font.body.size > 20px
  Column(gap: 4px) {
    Text(if font.body.size > 20px { \"Large\" } else { \"Small\" })
    if began_large { \"Large from the start\" }
    Box(id: \"high\", height: control.height, width: 20px)
  }
}
test \"small\" {
  let view = render Sizes() at (400px, 300px)
  expect view.has(.text, \"Small\")
}
import std.ui.{Base}
";
    workspace.set_modules(&[("main.mos", main)]);
    let (usual, _) = seen_in(&workspace, None, "small", &[]);
    has(&usual, &["Small", "20x36"], &["Large"]);
    let (large, exit) = seen_in(&workspace, None, "small", &[("text-scale", "2")]);
    has(
        &large,
        &["\"Large\"", "20x72"],
        &["Small", "start", "fails"],
    );
    assert_eq!(exit, crate::Exit::Fine);
}

#[test]
fn a_component_is_what_is_shown_of_a_test() {
    let (text, exit) = seen(Some("InviteRow"), "a row opens", &[]);
    has(
        &text,
        &["InviteRow \"a row opens\"", "Ana"],
        &["People", "Ben", "400x300"],
    );
    assert_eq!(exit, crate::Exit::Fine);
    // One in each window.
    let (text, _) = seen(Some("Rows"), "two windows", &[]);
    has(&text, &["People", "Ana"], &["Dora", "Emil"]);
    let (text, _) = seen(Some("InviteRow"), "two windows", &[]);
    has(
        &text,
        &["Dora", "Emil", "Ana", "Invited by mail"],
        &["Ben", "People"],
    );
}

#[test]
fn a_component_has_the_corner_of_its_own_picture() {
    let workspace = people();
    let subject = Subject::of_test(&workspace, None, Some("InviteRow"), "a row opens").unwrap();
    let mut shots = Shots::take(&workspace, &subject, &[Surroundings::default()]).unwrap();
    let whole = Subject::of_test(&workspace, None, None, "a row opens").unwrap();
    let mut stage = Stage::open(&workspace, &whole, &Surroundings::default()).unwrap();
    let mut part = Stage::open(&workspace, &subject, &Surroundings::default()).unwrap();
    let (width, height) = part.size();
    assert!(width <= 400.0 && height < 100.0, "{width}x{height}");
    let cut = part.picture(1.0, None);
    let all = stage.picture(1.0, None);
    // It is below the title.
    let at = |x: i32, y: i32| (0..8).all(|i| cut.get(i, i) == all.get(x + i, y + i));
    assert!((1..200).any(|y| at(0, y)));
    assert_eq!((cut.width(), cut.height()), (width as u32, height as u32));
    // One picture alone has nothing around it.
    let sheet = shots.sheet(Some(1.0));
    assert_eq!(
        (sheet.pixels.width(), sheet.pixels.height()),
        (cut.width(), cut.height())
    );
}

#[test]
fn what_is_asked_for_comes_after_the_end() {
    let (text, _) = seen(None, "a row opens", &[("size", "250"), ("dark", "both")]);
    has(
        &text,
        &[
            "\"a row opens\" 250x",
            ", dark: the same as",
            "Invited by mail",
        ],
        &["400x300"],
    );
    // What the test says itself stays.
    let (text, _) = seen(None, "dark by itself", &[]);
    has(&text, &["200x200, dark"], &[]);
    let (text, _) = seen(None, "a row opens", &[("after", "click button \"More\" 1")]);
    has(&text, &["Invited by mail"], &[]);
}

#[test]
fn what_a_test_says_itself_is_refused() {
    for (name, value) in [
        ("props", "{\"name\": \"Zoe\"}"),
        ("with", "http=FakeHttp"),
        ("locale", "de"),
        ("time", "2027-01-01T10:00"),
        ("terminal", ""),
    ] {
        let (text, exit) = seen(None, "a row opens", &[(name, value)]);
        has(
            &text,
            &[&format!("`{name}` can't be given to a test")],
            &["Ana"],
        );
        assert_eq!(exit, crate::Exit::Usage);
    }
}

#[test]
fn a_test_without_a_window_says_so() {
    let (text, exit) = seen(None, "only numbers", &[]);
    has(
        &text,
        &["`only numbers` has nothing on the screen", "render"],
        &[],
    );
    assert_eq!(exit, crate::Exit::Usage);
    let (text, exit) = seen(None, "only wrong numbers", &[]);
    has(
        &text,
        &[
            "`only wrong numbers` fails at rows_test.mos:21",
            "left: 2",
            "right: 3",
        ],
        &[],
    );
    assert_eq!(exit, crate::Exit::Problem);
}

#[test]
fn a_test_that_never_ends_is_stopped() {
    let (text, exit) = seen(None, "never ends", &[]);
    has(
        &text,
        &["this doesn't end, or needs far too long", "Ana"],
        &[],
    );
    assert_eq!(exit, crate::Exit::Problem);
}

#[test]
fn a_test_is_found_by_its_name() {
    let of = |test: &str| seen(None, test, &[]);
    // The whole name wins over others that have it in theirs.
    has(&of("a row opens").0, &["Ben"], &["Cem"]);
    let (text, exit) = of("row");
    has(
        &text,
        &[
            "several tests of people have `row` in their name",
            "`a row opens`",
            "`a row opens twice`",
        ],
        &["two windows"],
    );
    assert_eq!(exit, crate::Exit::Usage);
    let (text, _) = of("two window's");
    has(
        &text,
        &[
            "no test of people has `two window's` in its name",
            "Is it `two windows`?",
        ],
        &[],
    );
    let (text, _) = seen(Some("Nobody"), "a row opens", &[]);
    has(&text, &["Nobody"], &["Ana"]);
    let mut workspace = people();
    workspace.set_modules(&[("a.mos", "test \"x\" {}"), ("b.mos", "test \"x\" {}")]);
    let failure = Subject::of_test(&workspace, None, None, "x").unwrap_err();
    has(
        &text_of(&failure),
        &["several tests of people are called `x`", "`a.mos`, `b.mos`"],
        &[],
    );
}

#[test]
fn two_tests_of_one_name_in_a_file_are_a_mistake() {
    let mut workspace = people();
    workspace.set_modules(&[("a.mos", "test \"x\" {}\ntest \"x\" {}")]);
    let subject = Subject::of_test(&workspace, None, None, "x").unwrap();
    let Err(refusal) = Stage::open(&workspace, &subject, &Surroundings::default()) else {
        panic!("it runs");
    };
    let (text, _) = text(&*refusal.answer(&workspace));
    has(
        &text,
        &["already has a test", "a.mos:2"],
        &["Name the file"],
    );
}

fn text_of(failure: &Failure) -> String {
    text(failure).0
}

#[test]
fn a_component_that_is_not_there_is_no_picture() {
    let mut workspace = people();
    let more = format!("{ROWS}component Other {{ \"other\" }}\n");
    workspace.set_modules(&[("rows.mos", &more), ("rows_test.mos", TESTS)]);
    let subject = Subject::of_test(&workspace, None, Some("Other"), "a row opens").unwrap();
    let Err(refusal) = Stage::open(&workspace, &subject, &Surroundings::default()) else {
        panic!("it is there");
    };
    let (text, exit) = text(&*refusal.answer(&workspace));
    has(
        &text,
        &["`Other` isn't on the screen at the end of the test `a row opens`"],
        &[],
    );
    assert_eq!(exit, crate::Exit::Usage);
}
