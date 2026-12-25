use mosaic_base::{Diagnostic, FileId, FixStatus, Severity, SourceMap, Span};

use super::*;
use crate::style::Style;

const PLAIN: Style = Style {
    color: false,
    width: None,
};

fn at(sources: &SourceMap, file: FileId, text: &str) -> Span {
    let start = sources.file(file).text.find(text).expect("it is there") as u32;
    Span::new(file, start, start + text.len() as u32)
}

#[test]
fn a_mistake_with_its_reason_and_fix() {
    let mut sources = SourceMap::new();
    let file = sources.add(
        "src/app.mos",
        "\n\n\n\n\n\n\n\n\n  Row(width: 320) {\n    Text(\"a\")\n  }\n",
    );
    let span = at(&sources, file, "320");
    let d = Diagnostic::error(
        "type.mismatch",
        span,
        "`width` needs `Extent`, but this is `int`",
    )
    .note("Lengths have a unit.")
    .fix(FixStatus::Certain, "write `320px`", span, "320px")
    .fix(FixStatus::Likely, "write `320fr`", span, "320fr");
    assert_eq!(
        text(&sources, &d, PLAIN),
        "\
error[type.mismatch]: `width` needs `Extent`, but this is `int`
  --> src/app.mos:10:14
10 |   Row(width: 320) {
   |              ^^^
   = Lengths have a unit.
fix: write `320px`
10 +   Row(width: 320px) {
or: write `320fr`
"
    );
    let colored = text(
        &sources,
        &d,
        Style {
            color: true,
            width: Some(80),
        },
    );
    assert!(
        colored.starts_with("\x1b[1;31merror[type.mismatch]\x1b[0m\x1b[1m: `width`"),
        "{colored:?}"
    );
    // Only what is new is green.
    assert!(
        colored.contains("Row(width: 320\x1b[32mpx\x1b[0m) {"),
        "{colored:?}"
    );
}

#[test]
fn places_in_one_line_and_in_other_files() {
    let mut sources = SourceMap::new();
    let a = sources.add("a.mos", "const size = 1\nconst size = 2\n");
    let b = sources.add("b.mos", "\n  const size = 3\n");
    let d = Diagnostic::error(
        "name.duplicate",
        Span::new(a, 21, 25),
        "`size` is there twice",
    )
    .label(Span::new(a, 6, 10), "the first one")
    .label(Span::new(a, 15, 20), "a constant")
    .label(at(&sources, b, "size"), "and here");
    assert_eq!(
        text(&sources, &d, PLAIN),
        "\
error[name.duplicate]: `size` is there twice
 --> a.mos:2:7
1 | const size = 1
  |       ---- the first one
2 | const size = 2
  |       ^^^^
  | ----- a constant
 --> b.mos:2:9
2 |   const size = 3
  |         ---- and here
"
    );
}

#[test]
fn problems_of_whole_files_show_no_line() {
    let mut sources = SourceMap::new();
    let file = sources.add("src/App.mos", "const a = 1\n");
    let start = Span::new(file, 0, 0);
    let d = Diagnostic::error("module.name", start, "`App` can't be the name of a module");
    assert_eq!(
        text(&sources, &d, PLAIN),
        "error[module.name]: `App` can't be the name of a module\n --> src/App.mos:1:1\n"
    );
    // In others, the start of the file is a place like any other.
    let d = Diagnostic::error("syntax.expected", start, "x");
    assert!(
        text(&sources, &d, PLAIN).ends_with("1 | const a = 1\n  | ^\n"),
        "{}",
        text(&sources, &d, PLAIN)
    );
}

#[test]
fn fixes_in_other_lines_show_what_goes() {
    let mut sources = SourceMap::new();
    let file = sources.add("a.mos", "import a.{B}\n\nconst c = 1\nconst d = B\n");
    let span = at(&sources, file, "const c");
    let d = Diagnostic::warning("x.y", span, "m").fix_edits(
        FixStatus::Certain,
        "move it",
        vec![
            mosaic_base::Edit {
                span: at(&sources, file, "const c = 1\n"),
                text: String::new(),
            },
            mosaic_base::Edit {
                span: at(&sources, file, "import a.{B}"),
                text: "import b.{B}".into(),
            },
        ],
    );
    assert_eq!(
        text(&sources, &d, PLAIN),
        "\
warning[x.y]: m
 --> a.mos:3:1
3 | const c = 1
  | ^^^^^^^
fix: move it
1 - import a.{B}
1 + import b.{B}
"
    );
}

#[test]
fn long_fixes_are_cut() {
    let mut sources = SourceMap::new();
    let file = sources.add("a.mos", "x\n");
    let new = "line\n".repeat(30);
    let d = Diagnostic::error("x.y", Span::new(file, 0, 1), "m").fix(
        FixStatus::Likely,
        "write it",
        Span::new(file, 0, 0),
        new,
    );
    let shown = text(&sources, &d, PLAIN);
    assert!(shown.contains("maybe: write it"), "{shown}");
    assert_eq!(shown.matches("+ line").count(), 8, "{shown}");
    assert!(shown.ends_with("… 22 more lines\n"), "{shown}");
}

#[test]
fn escapes_in_the_source_are_not_obeyed() {
    let mut sources = SourceMap::new();
    let file = sources.add("a\x1b.mos", "a \x1b[31m b \u{202e}c\n");
    let d = Diagnostic::error("x.y", Span::new(file, 2, 3), "`\x1b` isn't code");
    let shown = text(&sources, &d, PLAIN);
    assert!(!shown.contains(['\x1b', '\u{202e}']), "{shown:?}");
}

#[test]
fn a_narrow_terminal() {
    let mut sources = SourceMap::new();
    let file = sources.add("a.mos", "Row(width: 320)");
    let span = Span::new(file, 11, 14);
    let message = "this is an `int`, and an `Extent` is expected for the width of a view";
    let title = "give it the unit `px`, which is what a number of points on the screen is";
    let d = Diagnostic::error("type.mismatch", span, message).fix(
        FixStatus::Likely,
        title,
        span,
        "320px",
    );
    let shown = |width| {
        let style = Style {
            color: false,
            width,
        };
        text(&sources, &d, style)
    };
    let narrow = shown(Some(50));
    assert_eq!(
        narrow.lines().take(3).collect::<Vec<_>>(),
        [
            "error[type.mismatch]: this is an `int`, and an",
            "    `Extent` is expected for the width of a view",
            " --> a.mos:1:12"
        ]
    );
    assert!(narrow.lines().all(|line| line.len() <= 50), "{narrow}");
    // A program that reads it gets one line.
    for width in [None, Some(120)] {
        assert!(shown(width).contains(message), "{}", shown(width));
        assert!(shown(width).contains(title), "{}", shown(width));
    }
}

#[test]
fn a_hundred_thousand_columns() {
    let mut sources = SourceMap::new();
    let line = "a + ".repeat(25_000);
    let file = sources.add("a.mos", line.as_str());
    let span = Span::new(file, 50_000, 50_001);
    let d = Diagnostic::error("x.y", span, "m").fix(FixStatus::Certain, "write `b`", span, "b");
    let style = Style {
        color: false,
        width: Some(60),
    };
    let shown = text(&sources, &d, style);
    for line in shown.lines().filter(|l| l.contains(" + ")) {
        assert!(crate::style::width(line) <= 60, "{line}");
    }
    assert!(shown.contains(" + b + a"), "{shown}");
}

#[test]
fn the_most_basic_problems_come_first() {
    let mut sources = SourceMap::new();
    let (a, b) = (sources.add("a.mos", "aaaa"), sources.add("b.mos", "bbbb"));
    let make = |severity, code, file, start| {
        Diagnostic::new(severity, code, Span::new(file, start, start), "m")
    };
    let all = [
        make(Severity::Warning, "naming.case", a, 0),
        make(Severity::Error, "type.mismatch", a, 1),
        make(Severity::Error, "type.mismatch", a, 0),
        make(Severity::Error, "name.unknown", b, 0),
        make(Severity::Error, "syntax.expected", b, 3),
        make(Severity::Error, "package.file", b, 0),
    ];
    let view = View::default();
    let report = Report::new(&sources, "x", &all, &|_| true, view);
    let order: Vec<(&str, u32)> = report
        .problems
        .iter()
        .map(|d| (d.code, d.span.start))
        .collect();
    assert_eq!(
        order,
        [
            ("package.file", 0),
            ("syntax.expected", 3),
            ("name.unknown", 0),
            ("type.mismatch", 0),
            ("type.mismatch", 1),
            ("naming.case", 0)
        ]
    );
    assert_eq!(report.summary(), "5 errors, 1 warning");
    assert_eq!(report.exit(), Exit::Problem);

    // The file that was asked for.
    let view = View {
        limit: 2,
        first: Some(a),
    };
    let report = Report::new(&sources, "x", &all, &|_| true, view);
    assert_eq!(report.problems.len(), 2);
    assert_eq!(report.omitted, 4);
    assert!(report.problems.iter().all(|d| d.code == "type.mismatch"));
    assert_eq!((report.errors, report.warnings), (5, 1));
}

#[test]
fn json_has_the_form_of_the_design() {
    let mut sources = SourceMap::new();
    let file = sources.add("src/app.mos", "\u{feff}a: é320\n");
    let span = at(&sources, file, "320");
    let d = Diagnostic::error("type.mismatch", span, "m")
        .label(Span::new(file, 3, 4), "here")
        .note("n")
        .fix(FixStatus::Certain, "Write 320px", span, "320px")
        .with_data("size", "[1, 2]");
    let all = [d];
    let report = Report::new(&sources, "x", &all, &|_| true, View::default());
    let json = report.json();
    assert_eq!(json.at("ok"), Some(&Json::Bool(false)));
    assert_eq!(json.get("omitted"), None);
    let expected = r#"{"file":"src/app.mos","line":1,"column":5,"end_line":1,"end_column":8,"code":"type.mismatch","severity":"error","message":"m","notes":["n"],"related":[{"file":"src/app.mos","line":1,"column":1,"end_line":1,"end_column":2,"message":"here"}],"size":[1,2],"fixes":[{"title":"Write 320px","certain":true,"edits":[{"file":"src/app.mos","start":8,"end":11,"text":"320px"}]}]}"#;
    assert_eq!(json.at("diagnostics.0").unwrap().to_string(), expected);
    // Bytes of the file as it is, so that others can make the change.
    let text = &sources.file(file).text;
    assert_eq!(&text[8..11], "320");
}

#[test]
fn numbers_for_people() {
    assert_eq!(count(1, "error"), "1 error");
    assert_eq!(count(0, "error"), "0 errors");
    assert_eq!(count(1_234_567, "error"), "1,234,567 errors");
    assert_eq!(count(999, "error"), "999 errors");
}
