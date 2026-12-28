//! `mosaic test`.

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

const COUNTER: &str = "\
export component Counter {
  state count = 0
  Column {
    Text(\"Count: $count\")
    Button(\"More\", on click => count += 1)
  }
}

test \"adds one\" {
  let view = render Counter()
  view.find(.button, \"More\").click()
  expect view.has(.text, \"Count: 1\")
}
import std.ui.{Button}
";

const WRONG: &str = "
test \"adds two\" {
  let view = render Counter()
  print(\"before the click\")
  view.find(.button, \"More\").click()
  expect view.find_all(.text).count == 5
}
";

fn text(json: &Json, name: &str) -> String {
    let found = json.at(name).and_then(Json::as_str);
    found
        .unwrap_or_else(|| panic!("no `{name}` in {json}"))
        .to_owned()
}

fn number(json: &Json, name: &str) -> i64 {
    let found = json.at(name).and_then(Json::as_i64);
    found.unwrap_or_else(|| panic!("no `{name}` in {json}"))
}

#[test]
fn tests_that_pass_are_one_line() {
    let folder = Folder::package(COUNTER);
    let text = folder.run(&["test"]).ended(0);
    assert!(
        text.starts_with("1 test passed in small, 1 file, ") && text.lines().count() == 1,
        "{text}"
    );
    let json = folder.run(&["test", "--json"]).json(0);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(true));
    assert_eq!((number(&json, "passed"), number(&json, "failed")), (1, 0));
}

#[test]
fn a_failure_says_what_was_seen() {
    let folder = Folder::package(&format!("{COUNTER}{WRONG}"));
    let out = folder.run(&["test"]).ended(1);
    for part in [
        "failed: adds two\n",
        "error[test.expect]: this isn't true\n",
        "--> src/main.mos:19:",
        "expect view.find_all(.text).count == 5\n",
        "  right: 5\n",
        "  printed:\n    before the click\n",
        "  on the screen:\n",
        "Count: 1",
        "\n1 test failed, 1 passed in small, 1 file, ",
    ] {
        assert!(out.contains(part), "{part:?} is missing in\n{out}");
    }
    assert!(
        !out.contains("adds one") && !out.contains("the test"),
        "{out}"
    );
    let json = folder.run(&["test", "--json"]).json(1);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(false));
    let failures = json.at("failures").and_then(Json::as_arr).unwrap();
    assert_eq!(failures.len(), 1);
    let failure = &failures[0];
    assert_eq!(text(failure, "test"), "adds two");
    assert_eq!(text(failure, "code"), "test.expect");
    assert_eq!(text(failure, "file"), "src/main.mos");
    assert_eq!(number(failure, "line"), 19);
    assert_eq!(text(failure, "right"), "5");
    assert!(
        failure.at("screens").and_then(Json::as_arr).unwrap()[0]
            .as_str()
            .unwrap()
            .contains("Count: 1")
    );
}

#[test]
fn a_failure_names_the_item() {
    let tests = "test \"prices\" { expect forall x in [4, -3] { x > 0 } }\ntest \"one\" { expect [4, -3].any(x => x == 0) }\n";
    let folder = Folder::package(&format!("{COUNTER}{tests}"));
    let out = folder.run(&["test"]).ended(1);
    for part in [
        "  left:  -3\n  right: 0\n  `x` is -3, at position 1\n",
        "  none of the 2 items fits: 4, -3\n",
    ] {
        assert!(out.contains(part), "{part:?} is missing in\n{out}");
    }
    let json = folder.run(&["test", "--json"]).json(1);
    let failures = json.at("failures").and_then(Json::as_arr).unwrap();
    let item = &failures[0].at("items").and_then(Json::as_arr).unwrap()[0];
    assert_eq!(
        (text(item, "name"), text(item, "value")),
        ("x".into(), "-3".into())
    );
    assert_eq!(number(item, "at"), 1);
    assert_eq!(number(&failures[1], "none_of"), 2);
}

#[test]
fn some_of_them() {
    let other = "test \"sums\" {\n  expect 1 + 1 == 2\n}\n";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", &format!("{COUNTER}{WRONG}")),
        ("src/numbers/sums.mos", other),
    ]);
    for words in [
        &["test", "adds one"][..],
        &["test", ".", "one"],
        &["test", "src/main.mos", "one"],
    ] {
        let text = folder.run(words).ended(0);
        assert!(text.starts_with("1 test passed in small, "), "{text}");
        assert!(text.contains(" left out, "), "{text}");
    }
    for place in ["src/numbers", "src/numbers/sums.mos"] {
        let text = folder.run(&["test", place]).ended(0);
        assert!(
            text.starts_with("1 test passed in small, 1 file, ") && !text.contains("left out"),
            "{text}"
        );
    }
    let text = folder.run(&["test", "."]).ended(1);
    assert!(
        text.contains("1 test failed, 2 passed in small, 2 files"),
        "{text}"
    );
}

#[test]
fn what_makes_no_sense() {
    let folder = Folder::package(COUNTER);
    let text = folder.run(&["test", "adds on"]).ended(0);
    assert!(text.starts_with("1 test passed"), "{text}");
    let text = folder.run(&["test", "removes everything"]).ended(2);
    assert_eq!(
        text,
        "error: no test of small has `removes everything` in its name\n  There is `adds one`.\n"
    );
    let text = folder.run(&["test", "adds", "one"]).ended(2);
    assert_eq!(
        text,
        "error: there is no file or folder `adds`\n  A filter with spaces needs quotes: `mosaic test \"adds one\"`.\n"
    );
    folder.run(&["test", "nothing.mos"]).ended(2);
    folder.run(&["test", "src/nothing/here"]).ended(2);
    // Without tests nothing is wrong, but it is said.
    let empty = Folder::package("export const a = 1\n");
    assert_eq!(empty.run(&["test"]).ended(0), "no tests in small, 1 file\n");
}

#[test]
fn programs_with_errors_arent_tested() {
    let folder = Folder::package(&format!("{COUNTER}const a = b\n"));
    assert_eq!(
        folder.run(&["test"]).ended(1),
        folder.run(&["check"]).ended(1)
    );
    let json = folder.run(&["test", "--json"]).json(1);
    assert!(number(&json, "errors") > 0);
}

#[test]
fn what_never_ends_is_stopped() {
    let folder =
        Folder::package("test \"turns\" {\n  var i = 0\n  while i >= 0 { i = (i + 1) % 7 }\n}\n");
    let text = folder.run(&["test"]).ended(1);
    // The steps decide, also on a slow machine, and not the time.
    assert!(
        text.contains("error[program.interrupted]: this doesn't end"),
        "{text}"
    );
}

#[test]
fn stops_outside_of_the_test_name_it() {
    let code = "\
func share(of: int) -> int {
  return 10 / of
}

test \"shares\" {
  expect share(0) == 1
}
";
    let folder = Folder::package(code);
    let text = folder.run(&["test"]).ended(1);
    assert!(text.contains("error[int.divide_by_zero]"), "{text}");
    assert!(text.contains("--> src/main.mos:2:"), "{text}");
    assert!(text.contains("the test"), "{text}");
}

#[test]
fn pictures_are_kept_beside_the_module() {
    let code = |word: &str| {
        format!(
            "component Word {{\n  Text(\"{word}\")\n}}\n\ntest \"looks the same\" {{\n  let view = render Word() at (80px, 40px)\n  expect view.matches_picture(\"word\")\n}}\n"
        )
    };
    let folder = Folder::package(&code("One"));
    let text = folder.run(&["test"]).ended(0);
    assert!(
        text.starts_with("new picture, right from now on: src"),
        "{text}"
    );
    assert!(folder.path().join("src/word.png").exists());
    let text = folder.run(&["test"]).ended(0);
    assert!(text.starts_with("1 test passed"), "{text}");
    folder.write("src/main.mos", code("Two"));
    let text = folder.run(&["test"]).ended(1);
    assert!(text.contains("word.new.png"), "{text}");
    assert!(folder.path().join("src/word.new.png").exists());
}
