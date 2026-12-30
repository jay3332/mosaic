//! What tests can do with views and services, in programs that [`common::lower`] can compile. The files in `tests/library` have more of it,
//! for the checker.

mod common;

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_interp::Runtime;
use mosaic_interp::platform::Memory;

/// Services of the library, as they are there.
fn services(names: &[&str]) -> String {
    let all = include_str!("../../../std/core/services.mos");
    let find = |name: &&str| {
        let start = all.find(&format!("export service {name} "));
        let text = &all[start.expect("the library has it")..];
        &text[..text.find("\n}\n").expect("its end") + 3]
    };
    names.iter().map(find).collect()
}

/// Runs every test of a program, and compares what they print.
#[track_caller]
fn check(source: &str, wanted: &str) {
    let program = common::lower(source);
    assert_eq!(program.tests.len(), source.matches("\ntest \"").count());
    let mut printed = Vec::new();
    for (i, test) in program.tests.iter().enumerate() {
        let program = Rc::new(program.clone());
        let platform = Box::new(Memory::default());
        let mut runtime = Runtime::new(program, platform, common::options());
        let result = runtime.run_test(i);
        printed.extend(common::printed(&mut runtime));
        assert!(
            result.is_ok(),
            "{:?}: {}\n{printed:#?}",
            test.name,
            result.unwrap_err()
        );
    }
    assert_eq!(printed.join("\n"), wanted);
}

const FORM: &str = r#"
component Form {
  state name = ""
  state is_sure = false
  state clicks = 0
  Column {
    Text("A form", role: .heading, level: 1)
    TextInput(label: "Name", value: name, on change(v) => name = v, on submit => print("submitted $name"))
    Box(role: .checkbox, label: "Sure", width: 20px, height: 20px, selected: is_sure, focusable: true, on click => is_sure = !is_sure)
    Button(disabled: !is_sure, on click => print("saved $name")) { "Save" }
    Box(
      id: "handle", width: 40px, height: 20px,
      on drag(d) { if d.phase is .ended { print("moved ${d.offset.x} ${d.offset.y}") } },
      on double_click => clicks += 2,
    )
    Text("clicks: $clicks")
    Box(role: .dialog, label: "Never", hidden: true)
  }
}

test "a form is filled in" {
  let view = render Form()
  let save = view.find(.button, "Save")
  let name = view.find(.text_field, "Name")
  expect save.disabled
  save.click()
  name.type("Ada")
  expect name.value == "Ada" && name.focused
  view.type("!")
  view.press(.enter)
  let sure = view.find(.checkbox, "Sure")
  expect !sure.selected
  sure.click()
  expect sure.selected && !save.disabled
  expect sure.focused && !name.focused
  save.click()
  expect view.has(.heading, "A form") && !view.has(.dialog)
  for line in view.spoken { print(line) }
  name.type("Bo")
  expect name.value == "Bo"
  view.shortcut("a")
  view.type("Cy")
  expect name.value == "Cy"
}

test "the mouse" {
  let view = render Form() at (300, 200)
  let handle = view.by_id("handle")
  handle.drag(Point(30px, 10px))
  handle.double_click()
  expect view.text.contains("clicks: 2")
  expect handle.bounds.width == 40px
  view.resize(400px, 300px)
  handle.hover()
}
import std.drawing.{Point}
import std.ui.{Button}
"#;

#[test]
fn views() {
    let printed = "submitted Ada!
saved Ada!
A form, heading level 1
Name, text field, Ada!
Sure, checkbox, selected
Save, button
clicks: 0
moved 30px 10px
moved 0px 0px
moved 0px 0px";
    check(FORM, printed);
}

const SERVICES: &str = r#"
export struct AppWindow { private at: int }
export service window_covers { func show(at: int) {} }
intrinsic func open_window(at: int) -> bool

component Services {
  consume clock
  consume storage
  consume clipboard
  consume system
  consume log
  consume window
  state line = "nothing yet"
  Column {
    Button(on click => storage.set("key", "value")) { "store" }
    Button(on click => line = storage.get("key") ?? "nothing") { "load" }
    Button(on click => storage.remove("key")) { "forget" }
    Button(on click {
      let _ = await clipboard.write_text("copied")
      line = await clipboard.read_text() ?? "nothing"
    }) { "copy" }
    Button(on click {
      await clock.sleep(1500ms)
      line = "waited"
    }) { "wait" }
    Button(on click => log.info("noted by ${system.platform()}")) { "log" }
    Text(line, id: "line")
  }
}

test "services" {
  let clock = TestClock()
  let view = render Services() with { clock }
  for name in ["load", "store", "load", "forget", "load", "copy", "log", "wait"] {
    view.find(.button, name).click()
    print("$name: ${view.by_id("line").text}")
  }
  clock.advance(1400ms)
  expect !view.text.contains("waited")
  clock.advance(100ms)
  expect view.text.contains("waited")
}
import std.test.{TestClock}
import std.ui.{Button}
"#;

const AROUND: &str = r#"
context size: int = 1
context dark: bool = false
component Shows {
  consume clock
  consume size
  state line = "nothing yet"
  state at: float = clock.now().ms
  computed mode: string = if dark { "dark" } else { "light" }
  Column {
    Text("size $size, $mode, $at")
    Button(on click { await clock.sleep(1s); line = "waited" }) { "wait" }
    Text(line)
  }
}
func now() -> string needs { clock } = "at ${clock.now().ms}"

test "with" with { clock: TestClock(at: Instant(5000.0)), size: 3, dark: true } {
  print(now())
  let view = render Shows()
  print(view.text)
  let other = render Shows() with { clock: TestClock(at: Instant(7.0)), dark: false }
  print(other.text)
  print(now())
}

test "moved" with { clock: TestClock(at: Instant(5000.0)) } {
  clock.advance(1s)
  print(now())
  print((render Shows() with { clock }).text)
}

test "without" {
  print(now())
  print((render Shows()).text)
}
import std.test.{TestClock}
import std.time.{Instant}
import std.ui.{Button}
"#;

#[test]
fn a_test_has_services_of_its_own() {
    check(
        AROUND,
        "at 5000\nsize 3, dark, 5000\nwait\nnothing yet\nsize 3, light, 7\nwait\nnothing yet\nat 5000\nat 6000\nsize 1, light, 6000\nwait\nnothing yet\nat 0\nsize 1, light, 0\nwait\nnothing yet",
    );
}

#[test]
fn services_that_a_program_uses() {
    let names = ["storage", "clipboard", "system", "log", "window"];
    let printed = "load: nothing\nstore: nothing\nload: value\nforget: value\nload: nothing\ncopy: copied\nnoted by web\nlog: copied\nwait: copied";
    check(&format!("{}\n{SERVICES}", services(&names)), printed);
}

/// A library does only what it is told, so what is wrong is at one of these places.
#[test]
fn a_stop_knows_who_called() {
    let source = r#"
func half(n: int) -> int = 10 / n
func deep(n: int) -> int = if n == 0 { half(0) } else { deep(n - 1) }
component Half {
  property by: int
  Text("${half(by)}")
}
component App {
  state n = 1
  Column {
    Half(by: n)
    Button(on click => n = 0) { "Less" }
  }
}

test "a call" {
  print("${deep(9)}")
}
test "a component" {
  let view = render App()
  view.find(.button).click()
}
import std.ui.{Button}
"#;
    let program = Rc::new(common::lower(source));
    let stop = |test: usize| {
        let platform = Box::new(Memory::default());
        let mut runtime = Runtime::new(program.clone(), platform, common::options());
        runtime.run_test(test).unwrap_err()
    };
    let text = |span: Span| &source[span.start as usize..span.end as usize];
    let trap = stop(0);
    assert_eq!(trap.span().map(text), Some("10 / n"));
    let callers: Vec<&str> = trap.callers().map(text).collect();
    let (outermost, calls) = callers.split_last().unwrap();
    assert_eq!(calls, ["half(0)", "deep(n - 1)", "deep(9)"]);
    assert!(outermost.starts_with("test \"a call\""), "{outermost}");
    // Whose place is asked for: the innermost one that counts.
    let has = |part: &'static str| move |span: Span| text(span).contains(part);
    let places = trap.places(has("deep")).unwrap();
    assert_eq!(
        (text(places.0), places.1.map(text)),
        ("deep(n - 1)", Some("10 / n"))
    );
    assert_eq!(trap.places(|_| true), Some((trap.span().unwrap(), None)));
    assert_eq!(trap.places(|_| false), Some((trap.span().unwrap(), None)));

    let trap = stop(1);
    let callers: Vec<&str> = trap.callers().map(text).collect();
    // First the call, then the component that it happened in, by its name where it is used.
    assert_eq!(callers, ["half(by)", "Half"]);
}
