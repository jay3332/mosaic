//! A script has only what its program needs. What decides that is found out in the generator, so here are small programs on both sides of each line.

mod common;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, Output, generate};

const APP: &str = "app Small { window Main(title: \"Small\") { Main() } }";

/// Builds a program for reading, which leaves out as much as the smallest one.
fn build(source: &str) -> Output {
    let source = format!("{source}\n{APP}\n");
    let project = Project::single("small.mos", source.clone());
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let program = opt(program, &OptOptions::default());
    generate(&program, None, &Options::dev(Entry::App))
        .unwrap_or_else(|missing| panic!("{missing:?}\n{source}"))
}

/// Whether the script has a function of the runtime.
fn has(output: &Output, name: &str) -> bool {
    let script = output.files.iter().find(|file| file.path == "app.js");
    script.is_some_and(|file| file.text.contains(&format!("const {name} = ")))
}

/// Views of a program with a `Tile` that has an `animate`, and whether the script moves it among its siblings.
const BESIDE: &[(&str, bool, &str)] = &[
    // Nothing comes or goes.
    ("alone", false, "Row { Tile() }"),
    ("two of them", false, "Row {\n Tile()\n Tile()\n }"),
    ("a sibling that changes", false, "Row {\n Tile(open)\n Text(\"{open}\")\n Tile()\n }"),
    ("an `if` beside the parent", false, "Row {\n if open { Text(\"a\") }\n Row { Tile() }\n }"),
    ("an `if` in a sibling", false, "Row {\n Row { if open { Text(\"a\") } }\n Tile()\n }"),
    ("an `if` around it", false, "Row { if open { Tile() } }"),
    ("either of two", false, "Row { if open { Tile() } else { Tile(true) } }"),
    ("an `if` that never changes", false, "Row {\n Maybe(true)\n Tile()\n }"),
    ("a `for` that never changes", false, "Row { for n in [1, 2, 3] {\n Tile()\n Text(\"{n}\")\n } }"),
    ("children", false, "Around { Tile() }"),
    ("a value", false, "Slot(shown: Tile())"),
    ("it isn't said", false, "Row {\n if open { Text(\"a\") }\n Plain()\n }"),
    ("the `provide` around it", false, "Row { provide level = count { Tile() } }"),
    // Something does.
    ("an `if` before it", true, "Row {\n if open { Text(\"a\") }\n Tile()\n }"),
    ("an `if` behind it", true, "Row {\n Tile()\n if open { Text(\"a\") }\n }"),
    ("in another `if`", true, "Row {\n if open { Tile() }\n if !open { Tile() }\n }"),
    ("`match`", true, "Row {\n match count {\n case 0 => Text(\"a\")\n case _ => {}\n }\n Tile()\n }"),
    ("a `for` beside it", true, "Row {\n for n in list { Text(\"{n}\") }\n Tile()\n }"),
    ("in a `for`", true, "Row { for n in list key n { Tile() } }"),
    ("in a `for` with an `if`", true, "Row { for n in [1, 2] {\n Tile()\n if open { Text(\"{n}\") }\n } }"),
    ("rounds with an `if`", true, "Row { for n in [1, 2] { if count == n { Text(\"a\") } else { Tile() } } }"),
    ("a component that is an `if`", true, "Row {\n Maybe(open)\n Tile()\n }"),
    ("in a component that is an `if`", true, "Row {\n Maybe(open)\n MaybeTile(!open)\n }"),
    ("children beside an `if`", true, "Opened(open) { Tile() }"),
    ("children with an `if`", true, "Before { if open { Text(\"a\") } }"),
    ("a value beside it", true, "Slot(shown: if open { Maybe(true) } else { none })"),
    ("a view from a function", true, "Slot(shown: made(count))"),
    ("a component that calls a function for each", true, "Each(item: _ => Tile(), count: count)"),
    ("a call that says it", true, "Row {\n if open { Text(\"a\") }\n Plain(animate: linear(200ms))\n }"),
    ("the size of the component", true, "Sized()"),
    ("a `provide` around it", true, "Row {\n provide level = 2 { Tile() }\n if open { Text(\"a\") }\n }"),
];

const PARTS: &str = "
context level: int = 1
component Tile {
  property on: bool = false
  Box(size: if on { 20px } else { 10px }, background: #ff0000, animate: linear(200ms))
}
component Plain {
  Box(size: 10px, background: #ff0000)
}
component Maybe {
  property open: bool
  if open { Text(\"a\") }
}
component MaybeTile {
  property open: bool
  if open { Tile() }
}
component Around {
  property children: View
  Row {
    Text(\"before\")
    children
  }
}
component Opened {
  property open: bool
  property children: View
  Row {
    if open { Text(\"a\") }
    children
  }
}
component Before {
  property children: View
  Row {
    children
    Tile()
  }
}
component Slot {
  property shown: View?
  Row {
    if let view = shown { view }
    Tile()
  }
}
component Each {
  property item: (int) -> View
  property count: int
  Row { for n in 0..<count { item(n) } }
}
component Sized {
  Row(width: .fill) {
    if self.width > 100px { Text(\"wide\") }
    Tile()
  }
}
";

#[test]
fn moving_among_siblings() {
    let mut wrong = Vec::new();
    for (name, moves, views) in BESIDE {
        let source = format!(
            "{PARTS}
component Main {{
  state open = false
  state count = 0
  state list = [1, 2, 3]
  func made(n: int) -> View? = if n > 1 {{ Maybe(true) }} else {{ none }}
  func next() {{
    open = !open
    count += 1
    list = [2, 1]
  }}
  Column(label: \"all\", on click => next()) {{
    {views}
  }}
}}"
        );
        if has(&build(&source), "moves") != *moves {
            wrong.push(format!("{name}: should it move? {moves}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Only the script knows the speed of a spring that is turned around, whatever is beside the view.
#[test]
fn springs_go_on() {
    for (motion, hears) in [
        ("spring(120.0, 14.0)", true),
        ("linear(200ms)", false),
        ("if on { linear(200ms) } else { .instant }", true),
    ] {
        let source = format!(
            "component Main {{
  state on = false
  Box(width: if on {{ 20px }} else {{ 10px }}, height: 10px, animate: {motion}, label: \"a\", on click => on = !on)
}}"
        );
        let output = build(&source);
        assert_eq!(has(&output, "onTransition"), hears, "{motion}");
        assert!(!has(&output, "moves"), "{motion}");
    }
}
