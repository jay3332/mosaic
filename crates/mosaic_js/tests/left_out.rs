//! A script has only what its program needs. What decides that is found out in the generator, so here are small programs on both sides of each line.

mod common;

use mosaic_check::{Project, imports_for};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, Output, explain, generate};

const APP: &str = "app Small { window Main(title: \"Small\") { Main() } }";

/// Builds a program for reading, which leaves out as much as the smallest one.
fn build(source: &str) -> Output {
    build_with(&format!("{source}\n{APP}\n"), &Options::dev(Entry::App))
}

/// The same for a program that has an `app`.
fn build_with(source: &str, options: &Options) -> Output {
    let (project, program) = ready(source);
    generate(&program, Some(project.sources()), options)
        .unwrap_or_else(|missing| panic!("{missing:?}\n{source}"))
}

/// A program as the generator gets it for something to ship, with the imports that its text lacks.
fn ready(source: &str) -> (Project, Program) {
    let source = format!("{source}\n{}", imports_for(source));
    let project = Project::single("small.mos", source);
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let program = opt(program, &OptOptions::release(Default::default()));
    (project, program)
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
    (
        "a sibling that changes",
        false,
        "Row {\n Tile(open)\n Text(\"{open}\")\n Tile()\n }",
    ),
    (
        "an `if` beside the parent",
        false,
        "Row {\n if open { Text(\"a\") }\n Row { Tile() }\n }",
    ),
    (
        "an `if` in a sibling",
        false,
        "Row {\n Row { if open { Text(\"a\") } }\n Tile()\n }",
    ),
    ("an `if` around it", false, "Row { if open { Tile() } }"),
    (
        "either of two",
        false,
        "Row { if open { Tile() } else { Tile(true) } }",
    ),
    (
        "an `if` that never changes",
        false,
        "Row {\n Maybe(true)\n Tile()\n }",
    ),
    (
        "a `for` that never changes",
        false,
        "Row { for n in [1, 2, 3] {\n Tile()\n Text(\"{n}\")\n } }",
    ),
    ("children", false, "Around { Tile() }"),
    ("a value", false, "Slot(shown: Tile())"),
    (
        "it isn't said",
        false,
        "Row {\n if open { Text(\"a\") }\n Plain()\n }",
    ),
    (
        "the `provide` around it",
        false,
        "Row { provide level = count { Tile() } }",
    ),
    // Something does.
    (
        "an `if` before it",
        true,
        "Row {\n if open { Text(\"a\") }\n Tile()\n }",
    ),
    (
        "an `if` behind it",
        true,
        "Row {\n Tile()\n if open { Text(\"a\") }\n }",
    ),
    (
        "in another `if`",
        true,
        "Row {\n if open { Tile() }\n if !open { Tile() }\n }",
    ),
    (
        "`match`",
        true,
        "Row {\n match count {\n case 0 => Text(\"a\")\n case _ => {}\n }\n Tile()\n }",
    ),
    (
        "a `for` beside it",
        true,
        "Row {\n for n in list { Text(\"{n}\") }\n Tile()\n }",
    ),
    ("in a `for`", true, "Row { for n in list key n { Tile() } }"),
    (
        "in a `for` with an `if`",
        true,
        "Row { for n in [1, 2] {\n Tile()\n if open { Text(\"{n}\") }\n } }",
    ),
    (
        "rounds with an `if`",
        true,
        "Row { for n in [1, 2] { if count == n { Text(\"a\") } else { Tile() } } }",
    ),
    (
        "a component that is an `if`",
        true,
        "Row {\n Maybe(open)\n Tile()\n }",
    ),
    (
        "in a component that is an `if`",
        true,
        "Row {\n Maybe(open)\n MaybeTile(!open)\n }",
    ),
    ("children beside an `if`", true, "Opened(open) { Tile() }"),
    (
        "children with an `if`",
        true,
        "Before { if open { Text(\"a\") } }",
    ),
    (
        "a value beside it",
        true,
        "Slot(shown: if open { Maybe(true) } else { none })",
    ),
    ("a view from a function", true, "Slot(shown: made(count))"),
    (
        "a component that calls a function for each",
        true,
        "Each(item: _ => Tile(), count: count)",
    ),
    (
        "a call that says it",
        true,
        "Row {\n if open { Text(\"a\") }\n Plain(animate: linear(200ms))\n }",
    ),
    ("the size of the component", true, "Sized()"),
    (
        "a `provide` around it",
        true,
        "Row {\n provide level = 2 { Tile() }\n if open { Text(\"a\") }\n }",
    ),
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
import std.style.{linear}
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
        ("if on { linear(200ms) } else { .instant }", false),
        ("if on { spring(120.0, 14.0) } else { .instant }", true),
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

/// What an event has is worked out only if the program reads it, also by comparing all of it.
#[test]
fn fields_of_events_that_nobody_reads() {
    for (does, letters, clicks) in [
        ("on key(k) => text = k.text", false, false),
        ("on key(k) => text = k.base", true, false),
        ("on key(k) => text = \"${k == Key(.enter)}\"", true, false),
        (
            "on pointer_down(p) => text = \"${p.position.x}\"",
            false,
            false,
        ),
        ("on pointer_down(p) => text = \"${p.clicks}\"", false, true),
        (
            "on pointer_down(p) { if p.kind is .touch { text = \"a\" } }",
            false,
            false,
        ),
    ] {
        let source = format!(
            "import std.input.{{Key}}

component Main {{
  state text = \"\"
  Column {{
    Box(size: 10px, label: \"a\", role: .group, focusable: true, {does})
    Text(text)
  }}
}}"
        );
        let output = build(&source);
        assert_eq!(has(&output, "baseOf"), letters, "{does}");
        assert_eq!(has(&output, "clicksOf"), clicks, "{does}");
        assert_eq!(has(&output, "placeOf"), does.contains("position"), "{does}");
    }
}

/// A tooltip takes no keys and keeps nobody from anything, unlike a menu and a dialog.
#[test]
fn layers_that_take_nothing() {
    for (view, asks, is_modal, at_pointer) in [
        (
            "IconButton(.x, label: \"a\", on click => open = !open)",
            false,
            false,
            false,
        ),
        (
            "if open { Layer(anchor: .below) { Text(\"b\") } }",
            false,
            false,
            false,
        ),
        (
            "if open { Layer(anchor: .below, modal: false) { Text(\"b\") } }",
            false,
            false,
            false,
        ),
        (
            "if open { Layer(anchor: .pointer) { Text(\"b\") } }",
            false,
            false,
            true,
        ),
        (
            "if open { Layer(anchor: .below, on dismiss => open = false) { Text(\"b\") } }",
            true,
            false,
            false,
        ),
        (
            "if open { Layer(modal: true) { Text(\"b\") } }",
            true,
            true,
            false,
        ),
        (
            "if open { Layer(modal: wide) { Text(\"b\") } }",
            true,
            true,
            false,
        ),
    ] {
        let source = format!(
            "component Main {{
  state open = false
  state wide = false
  Column {{
    Button(\"a\", on click => open = !open)
    Button(\"b\", on click => wide = !wide)
    {view}
  }}
}}"
        );
        let output = build(&source);
        assert!(has(&output, "openLayer"), "{view}");
        for name in ["dismissTop", "frontLayer", "onKeyDown"] {
            assert_eq!(has(&output, name), asks, "{name}: {view}");
        }
        for name in ["tabAround", "isBehind", "stopsIn"] {
            assert_eq!(has(&output, name), is_modal, "{name}: {view}");
        }
        let script = output.text("app.js").expect("a script");
        assert_eq!(script.contains("_point = "), at_pointer, "{view}");
    }
}

/// Tooltips come one after the other, and nobody gets into one. All other layers have an order, and give back the focus.
#[test]
fn layers_with_an_order() {
    for (view, is_there) in [
        ("IconButton(.x, label: \"a\", on click => n += 1)", false),
        (
            "Box(size: 10px) { Layer(hover_only: true, hidden: true) { Text(\"b\") } }",
            false,
        ),
        (
            "Box(size: 10px) { Layer(hover_only: true) { Text(\"b\") } }",
            true,
        ),
        (
            "Box(size: 10px) { Layer(hover_only: true, hidden: true, z: 1) { Text(\"b\") } }",
            true,
        ),
        ("if n > 0 { Layer(anchor: .below) { Text(\"b\") } }", true),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{\n Button(\"a\", on click => n += 1)\n {view}\n }} }}"
        );
        let output = build(&source);
        assert!(has(&output, "openLayer"), "{view}");
        assert_eq!(has(&output, "orderLayers"), is_there, "{view}");
        let script = output.text("app.js").expect("a script");
        assert_eq!(script.contains("back.focus("), is_there, "{view}");
    }
}

/// A layer that goes away is above everything else, so nobody has to know where it was beside others. The button has an `animate` and isn't beside it.
#[test]
fn layers_that_go_away() {
    for (view, looks) in [
        ("IconButton(.x, label: \"a\", on click => n += 1)", false),
        (
            "if n > 0 { Layer(anchor: .below, exit: .fade) { Text(\"b\") } }",
            false,
        ),
        ("if n > 0 { Popup(exit: .fade) }", false),
        ("if n > 0 { Text(\"b\", exit: .fade) }", true),
        (
            "if n > 0 { Layer(anchor: .below) { Text(\"b\", exit: Transition(opacity: 0%, with_parent: true)) } }",
            true,
        ),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{\n Row {{ Button(\"a\", on click => n += 1) }}\n {view}\n }} }}
component Popup {{ Layer(anchor: .below) {{ Text(\"b\") }} }}"
        );
        let output = build(&source);
        assert!(has(&output, "leave"), "{view}");
        for name in ["lookAt", "beforeChange", "addStage"] {
            assert_eq!(has(&output, name), looks, "{name}: {view}");
        }
    }
}

/// What becomes smaller as it goes, and what has a motion for each part, is known from the transition, unless it is computed.
#[test]
fn how_views_go_away() {
    for (exit, collapses, has_parts) in [
        (".fade", false, false),
        (
            "Transition(opacity: 0%, motion: linear(200ms))",
            false,
            false,
        ),
        ("Transition(opacity: 0%, collapse: true)", true, false),
        (
            "Transition(opacity: 0%, motion: Motions(linear(200ms), opacity: linear(100ms)))",
            false,
            true,
        ),
        ("if n > 5 { .fade } else { .expand }", true, true),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{\n Button(\"a\", on click => n += 1)\n if n > 0 {{ Text(\"b\", exit: {exit}) }}\n }} }}"
        );
        let output = build(&source);
        assert!(has(&output, "leave"), "{exit}");
        assert_eq!(has(&output, "collapsed"), collapses, "{exit}");
        assert_eq!(has(&output, "playEach"), has_parts, "{exit}");
    }
}

/// A tooltip and a long press wait with a timer of the browser. Only tasks need all timers in order.
#[test]
fn short_waits() {
    for (view, is_there) in [
        ("IconButton(.x, label: \"a\", on click => n += 1)", false),
        ("Box(size: 10px, on long_press => n += 1)", false),
        ("Button(\"b\", on click => later())", true),
    ] {
        let source = format!(
            "component Main {{
  consume clock
  state n = 0
  async func later() {{
    await clock.sleep(1s)
    n += 1
  }}
  Column {{
    Text(\"$n\")
    {view}
  }}
}}"
        );
        let output = build(&source);
        for name in ["fire", "arm", "timers"] {
            assert_eq!(has(&output, name), is_there, "{name}: {view}");
        }
        assert_eq!(has(&output, "waits"), !is_there, "{view}");
    }
}

/// Taking over the first screen is the same for all programs, but only some have templates that begin with something else than an element, or go on
/// after it.
#[test]
fn templates_with_several_nodes() {
    for (views, is_there) in [
        ("Text(\"$n\")", false),
        ("if n > 0 { Text(\"$n\") }", false),
        ("if n > 0 {\n Text(\"$n\")\n Text(\"b\")\n }", true),
        ("Perhaps(on: n > 0)", true),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{\n Text(\"a\", role: .button, on click => n += 1)\n {views}\n }} }}
component Perhaps {{ property on: bool\n if on {{ Text(\"c\") }} }}
{APP}"
        );
        let output = build_with(&source, &Options::release(Entry::App));
        let script = output.text("app.js").expect("a script");
        assert!(script.contains("[_]"), "{views}");
        assert_eq!(script.contains("starts-with"), is_there, "{views}");
    }
}

/// Moving to another place goes on with the speed of before only for a spring, and only that has to be worked out.
#[test]
fn moving_without_springs() {
    for (motion, is_there) in [
        ("linear(200ms)", false),
        ("spring(120.0, 14.0)", true),
        ("if n > 5 { .instant } else { spring(120.0, 14.0) }", true),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{
  Button(\"a\", on click => n += 1)
  if n > 0 {{ Text(\"b\") }}
  Box(size: 10px, animate: {motion})
}} }}"
        );
        let output = build(&source);
        assert!(has(&output, "moves"), "{motion}");
        for name in ["speedAlong", "easingOf"] {
            assert_eq!(has(&output, name), is_there, "{name}: {motion}");
        }
    }
}

/// The window is looked at only for what the program asks of it.
#[test]
fn facts_that_nobody_asks_for() {
    for (asks, there) in [
        ("window.width > 500px", "innerWidth"),
        ("window.height > 500px", "innerHeight"),
        ("reduced_motion", "(prefers-reduced-motion:reduce)"),
        ("can_hover", "(hover:hover)"),
    ] {
        let source = format!("component Main {{ Text(if {asks} {{ \"a\" }} else {{ \"b\" }}) }}");
        let output = build(&source);
        let script = output.text("app.js").expect("a script");
        assert!(has(&output, "lookAround"), "{asks}");
        for fact in [
            "innerWidth",
            "innerHeight",
            "(prefers-reduced-motion:reduce)",
            "(hover:hover)",
        ] {
            assert_eq!(script.contains(fact), fact == there, "{fact}: {asks}");
        }
    }
}

/// Only a `View` value that depends on a state has to know where it is shown.
#[test]
fn views_that_never_change() {
    for (content, is_there) in [("Text(\"b\")", false), ("Text(\"$n\")", true)] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{
  Button(\"a\", on click => n += 1)
  Frame {{ {content} }}
  Frame {{ Text(\"d\") }}
}} }}
component Frame {{ property children: View\n state open = true
  Column(role: .button, label: \"c\", on click => open = !open) {{ if open {{ children }} }}
}}"
        );
        let output = build(&source);
        let script = output.text("app.js").expect("a script");
        assert!(has(&output, "show"), "{content}");
        assert_eq!(has(&output, "refresh"), is_there, "{content}");
        assert_eq!(script.contains("_live"), is_there, "{content}");
    }
}

/// Views of a program, whether its script has a say in links, and whether it follows some of them itself.
const LINKS: &[(&str, bool, bool, &str)] = &[
    (
        "a button",
        false,
        false,
        "Button(\"a\", on click => count += 1)",
    ),
    (
        "one with an icon",
        false,
        false,
        "IconButton(.x, label: \"a\", on click => count += 1)",
    ),
    (
        "a row of a list",
        false,
        false,
        "ListRow(\"a\", on click => count += 1)",
    ),
    (
        "a card",
        false,
        false,
        "CardButton(on click => count += 1) { Text(\"a\") }",
    ),
    (
        "a menu",
        false,
        false,
        "if count > 0 { Menu(on close => count = 0) { MenuItem(\"a\", on click => count += 1) } }",
    ),
    (
        "an address that is empty",
        false,
        false,
        "Text(\"a\", role: .link, href: \"\", on click => count += 1)",
    ),
    (
        "only links",
        false,
        false,
        "Column {\n Link(\"a\", href: \"https://ada.dev\")\n Text(\"b\", role: .link, href: \"#b\")\n }",
    ),
    (
        "an address that changes",
        false,
        false,
        "Text(\"a\", role: .link, href: address)",
    ),
    (
        "a link beside a button",
        true,
        false,
        "Column {\n Link(\"a\", href: \"https://ada.dev\")\n Button(\"b\", on click => count += 1)\n }",
    ),
    (
        "an address that changes beside a button",
        true,
        false,
        "Column {\n Text(\"a\", role: .link, href: address)\n Button(\"b\", on click => count += 1)\n }",
    ),
    (
        "one that is disabled",
        true,
        false,
        "Text(\"a\", role: .link, href: \"https://ada.dev\", disabled: true)",
    ),
    (
        "a link with a control in it",
        true,
        true,
        "Row(role: .link, href: \"https://ada.dev\", focusable: true) { Button(\"b\", on click => count += 1) }",
    ),
];

#[test]
fn links() {
    let mut wrong = Vec::new();
    for (name, hears, opens, views) in LINKS {
        let source = format!(
            "component Main {{
  state count = 0
  computed address = if count > 0 {{ \"https://ada.dev\" }} else {{ \"\" }}
  Column {{
    {views}
  }}
}}"
        );
        let output = build(&source);
        let script = output.text("app.js").expect("a script");
        let found = (
            script.contains("closest?.('a[href],[role=link][href]')"),
            has(&output, "followLink"),
        );
        if found != (*hears, *opens) {
            wrong.push(format!("{name}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Programs, and whether they have a script when they are ready to ship.
const STILL: &[(&str, bool, &str)] = &[
    ("text", false, "component Main { Text(\"a\") }"),
    (
        "a link",
        false,
        "component Main { Link(\"a\", href: \"https://ada.dev\") }\nimport std.ui.{Link}",
    ),
    (
        "a link that leads nowhere",
        false,
        "component Main { Text(\"a\", role: .link, href: \"#a\") }",
    ),
    (
        "a link whose clicks are heard",
        true,
        "component Main { Link(\"a\", href: \"https://ada.dev\", on click => print(\"a\")) }\nimport std.ui.{Link}",
    ),
    (
        "links of a component that nobody listens to",
        false,
        "component Main { Column {\n More(\"ada\")\n More(\"bob\")\n } }
component More { property name: string\n event click?()\n Link(name, href: \"https://$name.dev\", on click => click()) }
import std.ui.{Link}",
    ),
    // Keys scroll it before anything in it was pressed, which browsers do for whole pages only.
    (
        "something that scrolls",
        true,
        "component Main { Scroll { Text(\"a\", height: 2000px) } }",
    ),
    (
        "something that scrolls sideways",
        false,
        "component Main { Scroll(axis: .horizontal) { Text(\"a\", width: 2000px) } }",
    ),
    (
        "a table of texts",
        false,
        "component Main { Table(label: \"Prices\", rows: [1, 2, 3], key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n €\")]) }",
    ),
    (
        "a table that sorts",
        true,
        "component Main { Table(label: \"Prices\", rows: [1, 2, 3], key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n €\", order: (a, b) => a.compare(b))]) }",
    ),
    (
        "all that can lead somewhere",
        false,
        "component Main { Column {
  Button(href: \"https://ada.dev\") { \"a\" }
  CardButton(href: \"https://ada.dev/more\") { Text(\"b\") }
  for name in [\"ada\", \"bob\"] { Link(name, href: \"https://$name.dev\") }
} }
import std.ui.{Button, CardButton, Link}",
    ),
    (
        "one that leads nowhere among them",
        false,
        "component Main { Column {
  CardButton(href: \"#there\") { Text(\"b\") }
  for name in [\"ada\", \"bob\"] { Link(name, href: \"https://$name.dev\") }
} }
import std.ui.{CardButton, Link}",
    ),
    (
        "one of them in something that is clicked",
        true,
        "component Main { state n = 0
  Column(role: .button, label: \"a\", on click => n += 1) { Link(\"$n\", href: \"https://ada.dev\") }
}
import std.ui.{Link}",
    ),
    (
        "one of them is heard",
        true,
        "component Main { Column {\n More(\"ada\")\n More(\"bob\", on click => print(\"b\"))\n } }
component More { property name: string\n event click?()\n Link(name, href: \"https://$name.dev\", on click => click()) }
import std.ui.{Link}",
    ),
    (
        "an address that the program computes",
        false,
        "component Main {
  let names = [\"ada\", \"bob\"]
  Column { for name in names { Link(name, href: \"https://$name.dev\") } }
}
import std.ui.{Link}",
    ),
    (
        "a link that is disabled",
        true,
        "component Main { Text(\"a\", role: .link, href: \"https://ada.dev\", disabled: true) }",
    ),
    (
        "a link with a control in it",
        true,
        "component Main { Row(role: .link, href: \"https://ada.dev\", focusable: true) { Link(\"b\", href: \"https://bob.dev\") } }\nimport std.ui.{Link}",
    ),
    (
        "a click",
        true,
        "component Main { Text(\"a\", role: .button, on click => print(\"a\")) }",
    ),
];

const HOME: &str = "component Home { Column {
  Text(\"about\", role: .link, href: \"/about/#team\")
  Text(\"elsewhere\", role: .link, href: \"https://ada.dev\")
} }
component About { Text(\"home\", role: .link, href: \"/\") }";

/// Apps with places, the parts of `app` in the second text, and whether they have a script.
const SITES: &[(&str, bool, &str, &str)] = &[
    ("places with pages", false, "", ""),
    (
        "a place with a name in it",
        true,
        "component Book { property id: string\n Text(id) }",
        "route \"/books/:id\" => Book(id: route.id)",
    ),
    (
        "a link to nowhere",
        true,
        "component Lost { Text(\"a\", role: .link, href: \"/lost\") }",
        "route \"/x\" => Lost()",
    ),
    (
        "a link that asks something",
        true,
        "component Asks { Text(\"a\", role: .link, href: \"/about?a=1\") }",
        "route \"/x\" => Asks()",
    ),
    (
        "a place with something live",
        true,
        "component Live { state n = 0\n Text(\"$n\", role: .button, on click => n += 1) }",
        "route \"/x\" => Live()",
    ),
    (
        "a place that comes slowly",
        true,
        "component Slow { Text(\"a\", enter: Transition(opacity: 0%), animate: linear(200ms)) }\nimport std.style.{linear}",
        "route \"/x\" => Slow()",
    ),
    (
        "what was there before",
        true,
        "component Past { consume router\n if router.can_go_back { Text(\"a\") } }",
        "route \"/x\" => Past()",
    ),
    (
        "the place that it is at",
        false,
        "component Here { consume router\n Text(router.path) }",
        "route \"/x\" => Here()",
    ),
];

/// Two views that scroll sideways with the same state, more that the program does with it, and whether the script has to know their places.
const IN_STEP: &[(&str, bool, &str)] = &[
    ("nothing else", false, ""),
    ("somebody reads it", true, "Text(\"${side.offset.x}\")"),
    (
        "somebody sets it",
        true,
        "Text(\"end\", role: .button, on click => side = .end)",
    ),
];

#[test]
fn what_scrolls_together_needs_no_place() {
    for (name, needs, more) in IN_STEP {
        let one =
            "Scroll(axis: .horizontal, position: bind side) { Box(width: 2000px, height: 9px) }";
        let source = format!(
            "component Main {{ state side: ScrollPosition = .start\n Column {{\n {one}\n {one}\n {more}\n }} }}\n{APP}\n"
        );
        let output = build_with(&source, &Options::release(Entry::App));
        let script = output.text("app.js").expect("a script");
        // Only what tells a program of places and sizes looks at this.
        assert_eq!(
            script.contains("getClientRects"),
            *needs,
            "{name}: {script}"
        );
    }
}

/// Only a page with something that goes sideways lets Tab get to it.
#[test]
fn a_stop_for_what_goes_sideways() {
    for (view, needs) in [
        (
            "Scroll(axis: .horizontal) { Text(\"a\", width: 2000px) }",
            true,
        ),
        ("Scroll(height: 9px) { Text(\"a\", height: 2000px) }", false),
        ("Text(\"a\")", false),
    ] {
        let source = format!(
            "component Main {{ state n = 0\n Column {{\n Text(\"$n\", role: .button, on click => n += 1)\n {view}\n }} }}"
        );
        assert_eq!(has(&build(&source), "stopSideways"), needs, "{view}");
    }
}

/// What a `Table` has only for some of its uses, by words that no minifier changes.
#[test]
fn a_table_has_what_it_is_used_for() {
    let build = |rows: &str, more: &str| {
        let source = format!(
            "component Main {{ state count = 3\n Column {{\n Text(\"more\", role: .button, on click => count += 1)\n Table(label: \"Prices\", \
             rows: {rows}, key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n €\")]{more}) }} }}\n{APP}\n"
        );
        let output = build_with(&source, &Options::release(Entry::App));
        output.text("app.js").expect("a script").to_owned()
    };
    let any = build("(0..<count).map(n => n)", "");
    let few = build("(0..<count).map(n => n)", ", lazy: false");
    let known = build("(0..<count).map(n => n).take(50)", "");
    // Only a lazy list asks for the space that isn't filled.
    let is_lazy = |script: &str| script.contains("paddingBottom");
    assert_eq!(
        [&any, &few, &known].map(|script| is_lazy(script)),
        [true, false, false]
    );
    assert!(few.len() + 3000 < any.len(), "{} {}", few.len(), any.len());
    assert!(!any.contains("makes all of its"), "{any}");
}

#[test]
fn pages_without_a_script() {
    let mut wrong = Vec::new();
    let shipped = Options::release(Entry::App);
    let mut check = |name: &str, needs: bool, source: &str| {
        let output = build_with(source, &shipped);
        let has_script = output.text("app.js").is_some();
        let is_asked_for = output.files.iter().any(|file| file.text.contains("app.js"));
        if has_script != needs || is_asked_for != needs || output.needs.is_empty() == needs {
            wrong.push(format!(
                "{name}: has a script {has_script}, asks for it {is_asked_for}, because of {:?}",
                output.needs
            ));
        }
    };
    for (name, needs, source) in STILL {
        check(name, *needs, &format!("{source}\n{APP}\n"));
    }
    for (name, needs, more, routes) in SITES {
        let app = format!(
            "app Small {{ route \"/\" => Home()\n route \"/about\" => About()\n {routes} }}"
        );
        check(name, *needs, &format!("{HOME}\n{more}\n{app}\n"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the runtime does in the script of a program, with who asks for it.
#[test]
fn what_the_runtime_is_for() {
    let source = format!(
        "component Main {{
  state open = false
  Column {{
    Text(\"a\", role: .button, on click => open = !open)
    if open {{ Text(\"b\") }}
    Tile()
    Link(\"c\", href: \"https://ada.dev\")
  }}
}}
component Tile {{ Box(width: 10px, height: 10px, animate: linear(200ms), background: color.accent) }}
{APP}
import std.style.{{linear}}
import std.ui.{{Link}}"
    );
    let (project, program) = ready(&source);
    let options = Options::release(Entry::App);
    let output = generate(&program, Some(project.sources()), &options).expect("a script");
    let shares = explain(&program, project.sources(), &options, &output, &str::len);
    let shares = shares.expect("the same script");
    let whole = output.text("app.js").expect("a script").len();
    let all: usize = shares.iter().map(|share| share.size).sum();
    assert!(all < whole, "{all} of {whole}");
    let of = |name: &str| {
        let share = shares.iter().find(|share| share.name == name);
        share.unwrap_or_else(|| panic!("no {name}: {shares:?}"))
    };
    for (name, what, line) in [
        ("moving siblings", "`animate`", 10),
        ("clicks", "`on click`", 4),
        ("links", "`href` of `Link`", 0),
    ] {
        let share = of(name);
        assert!(share.size > 100, "{share:?}");
        assert_eq!(share.size, share.compressed);
        let need = &share.needs[0];
        assert_eq!(need.what, what);
        let place = project.sources().locate(need.at);
        let is_there = match line {
            0 => place.starts_with("std/ui/basics.mos:"),
            line => place.starts_with(&format!("small.mos:{line}:")),
        };
        assert!(is_there, "{name}: {place}");
    }
    assert!(
        shares.iter().all(|share| share.name != "layers"),
        "{shares:?}"
    );
}

/// A place in the source map for each character of a short script, or nothing for what is of the runtime.
#[test]
fn the_runtime_is_no_ones_in_the_source_map() {
    let source = format!(
        "component Main {{ state n = 0\n Text(\"$n\", role: .button, on click => n += 1) }}\n{APP}"
    );
    let output = build_with(&source, &Options::release(Entry::App));
    let map = output.text("app.js.map").expect("a map");
    let (_, mappings) = map.split_once("\"mappings\":\"").expect("mappings");
    // Whatever begins without a source has one number only, and there is at least one of these behind something of the program.
    let segments = mappings
        .split_once('"')
        .expect("their end")
        .0
        .split([',', ';']);
    let numbers = |segment: &str| {
        let is_last = |c: &char| "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef".contains(*c);
        segment.chars().filter(is_last).count()
    };
    let segments: Vec<usize> = segments.map(numbers).collect();
    let first = segments
        .iter()
        .position(|count| *count > 1)
        .expect("a place in the program");
    assert!(segments[first..].contains(&1), "{segments:?}");
}

/// Nothing of carrying is there for files from other programs, nor the picking up where things are only taken.
#[test]
fn only_what_carries_has_the_code_for_it() {
    let shown = |views: &str| {
        let source = format!(
            "import std.input.{{DropItem}}\nimport std.ui.{{Table, TableColumn, Tree, TreeItem}}\ncomponent Main {{\n state names: List<string> = [\"a\", \"b\"]\n state open = false\n {views}\n}}"
        );
        build(&source)
    };
    let files = shown(
        "Column(on drop(files: List<DropItem>) => open = !files.is_empty) {\n for name in names { Row(focusable: true, on click => open = !open) { name } }\n }",
    );
    for name in ["carrying", "takes", "noteItems", "carries"] {
        assert!(!has(&files, name), "{name}");
    }
    let sheet = |output: &Output| {
        let sheet = output.files.iter().find(|file| file.path == "app.css");
        sheet.is_some_and(|file| file.text.contains(".lifted"))
    };
    assert!(!sheet(&files));
    let list = shown(
        "Column(on drop(name: string, before: string?) => names.place(name, before: before, by: n => n)) {\n for name in names key name { Row(carry: name) { name } }\n }",
    );
    for name in ["carrying", "takes", "noteItems", "carries"] {
        assert!(has(&list, name), "{name}");
    }
    assert!(!has(&list, "setGrip"));
    assert!(sheet(&list));
    let tree = |more: &str| {
        shown(&format!(
            "Tree(label: \"Files\", items: names.map(n => TreeItem(id: n, title: n)), on select(_) {{}}, {more})"
        ))
    };
    let table = shown(
        "Table(label: \"Names\", rows: names, key: n => n, columns: [TableColumn(\"Name\", text: n => n)])",
    );
    for still in [tree(""), table] {
        for name in ["carrying", "takes", "noteItems", "carries"] {
            assert!(!has(&still, name), "{name}");
        }
    }
    assert!(has(&tree("on move(id, _, _) => names = [id]"), "carrying"));
}

/// Only where a view hears keys and a field is typed in does a script ask which of the two a key is for.
#[test]
fn only_fields_with_keys_around_ask_who_is_first() {
    let around = "on key(k) if k.types(\"n\") => text = \"\"";
    for (view, is_there) in [
        ("Column { TextField(\"Name\", value: bind text) }", false),
        ("Column(AROUND) { Text(text) }", false),
        (
            "Column(AROUND) { TextField(\"Name\", value: bind text) }",
            true,
        ),
        ("TextField(\"Name\", value: bind text, AROUND)", true),
    ] {
        let source = format!(
            "import std.ui.{{TextField}}\ncomponent Main {{\n state text = \"\"\n {}\n}}",
            view.replace("AROUND", around)
        );
        assert_eq!(has(&build(&source), "isTyped"), is_there, "{view}");
    }
}

/// A program without commands doesn't look at keys for them, and one whose command is always `none` is such a program.
#[test]
fn only_commands_have_the_code_for_them() {
    let shown = |views: &str| {
        let source = format!(
            "component Main {{\n state count = 0\n computed add = Command(\"Add\", keys: Shortcut(\"j\"), run: () => count += 1)\n {views}\n}}"
        );
        let output = build(&source);
        ["hearKeys", "askKeys", "onCommandKey", "onCommandPress"].map(|name| has(&output, name))
    };
    for (views, there) in [
        ("Button(on click => add.run()) { \"$count\" }", false),
        (
            "Button(command: none, on click => count += 1) { \"$count\" }",
            false,
        ),
        (
            "Row(command: none, on click => count += 1) { \"$count\" }",
            false,
        ),
        ("Row(on key(k) => k.shortcut(\"j\")) { \"$count\" }", false),
        ("Button(command: add) { \"$count\" }", true),
        ("Row(commands: [add]) { \"$count\" }", true),
    ] {
        assert_eq!(shown(views), [there; 4], "{views}");
    }
}

/// The words of a `Button` without any come from its command, and can be empty. Where every button has its own, no style is there for that.
#[test]
fn views_that_every_use_gives_leave_no_styles_behind() {
    let cares_for_empty_texts = |button: &str| {
        let source = format!(
            "component Main {{\n state count = 0\n let add = Command(\"Add\", run: () => print(\"add\"))\n {button}\n}}"
        );
        let output = build(&source);
        output.files.iter().any(|file| file.text.contains("200b"))
    };
    assert!(!cares_for_empty_texts(
        "Button(on click => count += 1) { \"$count\" }"
    ));
    assert!(cares_for_empty_texts("Button(command: add)"));
}

/// Programs that show Markdown, and whether they color code. `POSTS` is a list with a text.
const COLORED: &[(&str, bool, &str)] = &[
    (
        "one text",
        false,
        "component Main { Markdown(\"Use `a` for\\n\\n- b\\n\\n```\\nc\\n```\") }",
    ),
    (
        "one text with a language",
        true,
        "component Main { Markdown(\"a\\n\\n> ~~~ js\\n> b\\n> ~~~\") }",
    ),
    (
        "one of several",
        false,
        "const posts = [Post(\"a\", text: \"*b*\"), Post(\"c\", text: \"`d`\")]
component Main { state at = 0
  Column { Button(\"Next\", on click => at += 1); if let post = posts.get(at) { Page(post) } } }",
    ),
    (
        "one of several, and one has a language",
        true,
        "const posts = [Post(\"a\", text: \"*b*\"), Post(\"c\", text: \"```js\\nd\\n```\")]
component Main { state at = 0
  Column { Button(\"Next\", on click => at += 1); if let post = posts.get(at) { Page(post) } } }",
    ),
    (
        "either of two",
        false,
        "component Main { state is_long = false
  Column { Button(\"More\", on click => is_long = true); Markdown(if is_long { \"a **b**\" } else { \"a\" }) } }",
    ),
    (
        "what somebody types",
        true,
        "component Main { state text = \"a\"
  Column { TextArea(\"Text\", value: bind text); Markdown(text) } }",
    ),
    (
        "a field that changes",
        true,
        "component Main { state post = Post(\"a\", text: \"b\")
  Column { TextArea(\"Text\", value: bind post.text); Page(post) } }",
    ),
    (
        "a text that is put together",
        true,
        "component Main { state name = \"js\"
  Column { Button(\"b\", on click => name = \"c\"); Markdown(\"```$name\\na\\n```\") } }",
    ),
    (
        "out of JSON",
        true,
        "component Main { state found: Post? = none; state count = 0
  Column {
    Button(\"Read\", on click => { count += 1; found = json.decode<Post>(\"{\\\"name\\\": \\\"$count\\\"}\").value })
    Page(found ?? Post(\"a\", text: \"b\"))
  } }",
    ),
    (
        "code of its own beside it",
        true,
        "component Main { Column { Markdown(\"a\"); Code(\"let a = 1\", language: \"swift\") } }",
    ),
];

#[test]
fn colors_of_code() {
    let mut wrong = Vec::new();
    for (name, is_colored, program) in COLORED {
        let source = format!(
            "import std.json
import std.markdown.{{Markdown}}
import std.ui.{{Button, Code, TextArea}}

struct Post {{ name: string; text: string }}
component Page {{ property post: Post
  Markdown(post.text) }}
{program}"
        );
        let output = build(&source);
        let script = output.text("app.js").expect("a script");
        // Only the coloring knows the names of languages.
        if script.contains("kotlin") != *is_colored {
            wrong.push(*name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
