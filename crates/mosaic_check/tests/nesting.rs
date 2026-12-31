//! Things in one another, level after level: the checker takes a little longer with each of them, and never twice as long.

mod common;
#[path = "../../mosaic_syntax/tests/common/mod.rs"]
mod syntax;

use std::time::{Duration, Instant};

use common::check_all;
use mosaic_check::{Checked, Project};
use syntax::forms::{AROUND, CHAINS, PIECES, PREFIXES};

/// Nothing here takes longer, also beside other work. It is a second at most otherwise.
const LIMIT: Duration = Duration::from_secs(10);

/// How many levels. What doubles with each of them passes the limit before it takes many minutes.
const LEVELS: &[usize] = &[4, 8, 12, 16, 20, 24, 28, 60];

/// So many are more than the parser allows for some forms.
const MANY: usize = 120;

/// A beginning, a piece that comes again and again, a middle, what closes the piece, and an end.
struct Form<'a>([&'a str; 5]);

impl Form<'_> {
    fn text(&self, levels: usize) -> String {
        let [start, open, middle, close, end] = self.0;
        let (open, close) = (open.repeat(levels), close.repeat(levels));
        format!("{start}{open}{middle}{close}{end}")
    }
}

/// Checks programs with a file for each form, and says how long that took.
fn timed(forms: &[Form], levels: usize) -> (Project, Checked, Duration) {
    let mut project = Project::new();
    let package = project.add_package("example", "example/");
    for (i, form) in forms.iter().enumerate() {
        project.add_file(package, &format!("form{i}.mos"), form.text(levels));
    }
    let start = Instant::now();
    let checked = check_all(&project);
    let took = start.elapsed();
    (project, checked, took)
}

/// Checks a single file, and says how long that took.
fn timed_alone(text: String) -> (Checked, Duration) {
    let mut project = Project::new();
    let package = project.add_package("example", "example/");
    project.add_file(package, "types.mos", text);
    let start = Instant::now();
    let checked = check_all(&project);
    (checked, start.elapsed())
}

/// Checks forms with more and more levels, all of them together, because the library is checked every time too. Some rules
/// only look at programs without mistakes, so those that should have none are checked for that.
#[track_caller]
fn none_doubles(forms: &[Form], are_right: bool) {
    let many = (!are_right).then_some(MANY);
    for levels in LEVELS.iter().copied().chain(many) {
        let (project, checked, took) = timed(forms, levels);
        println!("{levels} levels: {took:?}");
        let mut errors = checked.diagnostics.iter().filter(|d| d.is_error());
        if let Some(error) = errors.next().filter(|_| are_right) {
            let shown = mosaic_base::render::text(project.sources(), error, false);
            panic!("{levels} levels: {shown}");
        }
        if took > LIMIT {
            let slow = forms
                .iter()
                .map(|form| (timed(std::slice::from_ref(form), levels).2, form.0));
            let slowest = slow.max().unwrap();
            panic!("{levels} levels took {took:?}. The slowest is {slowest:?}");
        }
    }
}

/// Views and values with others in them, without mistakes, because some rules only look at programs that are right.
const RIGHT: &[(&str, &str)] = &[
    ("Row { ", " }"),
    ("Row { Column { ", " }; Spacer() }"),
    ("Twice { ", " }"),
    ("Passes { ", " }"),
    ("Button(on click => { n += 1 }) { ", " }"),
    ("Button(on click => {}, children: ", ")"),
    ("Card { ", " }"),
    ("CardButton(on click => {}) { ", " }"),
    ("Callout(text: \"a\") { ", " }"),
    ("EmptyState(title: \"a\") { ", " }"),
    ("Field(label: \"a\") { ", " }"),
    ("RowGroup { ", " }"),
    ("RowList(items: [1], key: i => \"$i\", row: i => ", ")"),
    ("ListRow(title: \"a\") { ", " }"),
    ("Section(title: \"a\") { ", " }"),
    ("Disclosure(title: \"a\") { ", " }"),
    ("Popover(on close => {}) { ", " }"),
    ("Menu(on close => {}) { ", " }"),
    ("MenuButton(label: \"a\") { ", " }"),
    ("Dialog(title: \"a\", on close => {}) { ", " }"),
    ("Sheet(title: \"a\", on close => {}) { ", " }"),
    ("Page(title: \"a\") { ", " }"),
    ("DropZone(on files(_) => {}) { ", " }"),
    ("SplitPane(first: Text(\"a\"), second: ", ")"),
    (
        "SidebarLayout(title: \"a\", navigation: Text(\"a\")) { ",
        " }",
    ),
    (
        "DetailLayout(title: \"a\", open: true, details: Text(\"a\"), on close => {}) { ",
        " }",
    ),
    ("if n > 0 { ", " }"),
    ("if n > 0 { ", " } else { \"b\" }"),
    ("if n > 0 { \"b\" } else { ", " }"),
    ("for i in [1, 2] key i { ", " }"),
    ("match n { case 0 => ", "; case _ => Text(\"b\") }"),
];

const IN_COMPONENT: &str = "component P {\n  state n = 1\n  Column {";

/// What follows, with components that show what they get in two places, themselves or through another one.
const COMPONENTS: &str = "}
}

component Twice {
  property children: View
  Column {
    Row { children }
    Row { children }
  }
}

component Passes {
  property children: View
  Button(on click => {}) { Twice { children } }
}

import std.ui.{Button, Callout, Card, CardButton, DetailLayout, Dialog, Disclosure, DropZone, EmptyState, Field, ListRow}
import std.ui.{Menu, MenuButton, Page, Popover, RowGroup, RowList, Section, Sheet, SidebarLayout, SplitPane}
";

#[test]
fn views_in_views() {
    let form = |(open, close): &(&'static str, &'static str)| {
        Form([IN_COMPONENT, open, "Text(\"a\")", close, COMPONENTS])
    };
    let forms: Vec<Form> = RIGHT.iter().map(form).collect();
    none_doubles(&forms, true);
}

/// Calls without a type by themselves, where every call around them asks what is missing.
#[test]
fn calls_that_wait() {
    const FUNCS: &str = "func same<A>(x: A) -> A = x
func either<A>(a: List<A>, b: List<A>) -> List<A> = a.concat(b)
";
    let start = |code: &str| format!("{FUNCS}const a = {code}");
    let starts = ["either([1], ", "[1] == same("].map(start);
    let mut forms = Vec::new();
    for start in &starts {
        for (open, close) in [
            ("same(", ")"),
            ("either([], ", ")"),
            ("either(", ", [])"),
            ("either(b: [], a: ", ")"),
            ("if true { ", " } else { [] }"),
        ] {
            forms.push(Form([start, open, "[]", close, ")\n"]));
        }
    }
    none_doubles(&forms, true);
}

/// Whether a type can be compared, or be the key of a map, is asked once for each type and not on every way to it.
#[test]
fn types_in_types() {
    for levels in [8, 16, 20, 24, 28, 40] {
        let types = (1..=levels).map(|i| {
            let of = i - 1;
            format!("struct S{i} {{ a: S{of}, b: List<S{of}>, c: E{of} }}\n")
                + &format!(
                    "enum E{i} {{ case a(x: E{of}, y: S{of}), case b(x: (E{of}, S{of}?)) }}\n"
                )
        });
        let types: String = types.collect();
        let (checked, took) = timed_alone(format!(
            "struct S0 {{ a: int }}
enum E0 {{ case a, case b(x: S0) }}
{types}
func is_same(a: S{levels}, b: S{levels}) -> bool = a == b
func keys(a: E{levels}) -> Map<E{levels}, int> = [a: 1]
"
        ));
        let error = checked.diagnostics.iter().find(|d| d.is_error());
        assert!(error.is_none(), "{levels} levels: {error:?}");
        assert!(took < LIMIT, "{levels} levels: {took:?}");
    }
}

/// Each of these needs itself in two ways with larger type arguments, which is a mistake that is found soon.
#[test]
fn types_that_grow() {
    for text in [
        "struct S<T> { a: List<S<List<T>>>, b: List<S<Set<T>>>, c: T }",
        "enum S<T> { case a(x: S<List<T>>), case b(x: S<T?>), case c(x: T) }",
    ] {
        let more =
            "func f(x: S<int>) -> bool = x == x\nfunc g(x: S<int>) -> Map<S<int>, int> = [x: 1]\n";
        let (checked, took) = timed_alone(format!("{text}\n{more}"));
        let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"generic.infinite"), "{text}: {codes:?}");
        assert!(took < LIMIT, "{text}: {took:?}");
    }
}

/// What the parser is tried with, which is broken in most cases.
#[test]
fn things_around_others() {
    let mut forms = Vec::new();
    for (open, close) in AROUND {
        forms.push(Form(["func f() {\n", open, "a", close, "\n}"]));
        forms.push(Form(["component A {\n", open, "a", close, "\n}"]));
    }
    // Once, each of these doubled the time.
    let end = "\n}\nimport std.ui.{Button}";
    forms.push(Form(["func f() {\n", "Button { ", "1", " }", end]));
    forms.push(Form(["func f() {\n", "Button(", "1", ")", end]));
    // Where there is no text, the checker looks for a name in every level. Buttons without one are a mistake.
    for (open, close) in RIGHT {
        forms.push(Form([IN_COMPONENT, open, "Spacer()", close, COMPONENTS]));
    }
    for (start, piece, end) in CHAINS {
        forms.push(Form([start, piece, "", "", end]));
    }
    none_doubles(&forms, false);
}

#[test]
fn pieces_that_never_end() {
    for prefix in PREFIXES {
        let form = |piece: &&'static str| Form([prefix, piece, "", "", ""]);
        let forms: Vec<Form> = PIECES.iter().map(form).collect();
        none_doubles(&forms, false);
    }
}
