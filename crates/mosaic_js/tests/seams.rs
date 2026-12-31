//! Rules that hold between the parts of the generator, from the program to a real browser: themes of parts and what they open, sizes of components that share
//! a view, keys that nobody uses, the first focus, and links from strangers.

mod common;

use std::any::Any;
use std::rc::Rc;

use common::app::{build, run_tests};
use mosaic_check::Project;
use mosaic_interp::Runtime;
use mosaic_interp::platform::Memory;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

/// What opens in a part that has a theme has it too, wherever the browser shows it.
const THEMES: &str = r#"
theme Day: Base {
  color {
    text = if look.dark { #eeeeee } else { #111111 }
    surface = if look.dark { #222222 } else { #fefefe }
    scrim = if look.dark { #330000 } else { #003300 }
  }
}
component Card {
  property name: string
  Box(id: name, size: 20px, background: color.surface)
}
component Main {
  state night = false
  state menu = false
  state asks = false
  Column(gap: 4px) {
    Card(name: "out")
    Card(name: "called", theme: Day.dark)
    Column(id: "part", theme: if night { Day.dark } else { Day }) {
      Card(name: "in")
      Row(id: "hinted", size: 40px) {
        Layer(anchor: .below, hover_only: true) { Card(name: "hint") }
      }
      Row {
        Button(on click => menu = true) { "Menu" }
        if menu {
          Layer(anchor: .below, on dismiss => menu = false) {
            Text("in the menu", id: "words")
            Card(name: "menu")
          }
        }
      }
      if asks {
        Layer(anchor: .window, modal: true, scrim: color.scrim, on dismiss => asks = false) { Card(name: "dialog") }
      }
    }
    Button(on click => night = !night) { "Night" }
    Button(on click => asks = true) { "Ask" }
  }
}
import std.ui.{Base, Button}
"#;

/// Two components have the same view as their root, and each hears of the side that it uses, also of a view that takes the place of the first one.
const SIZES: &str = r#"
component Main {
  state wide = 100px
  state high = 50px
  state other = false
  Column(align: .start) {
    Box(width: wide) { Outer(high: high, other: other) }
    Button(on click => wide += 20px) { "Wider" }
    Button(on click => high += 10px) { "Higher" }
    Button(on click => other = !other) { "Other" }
  }
}
component Outer {
  property high: px
  property other: bool
  Inner(high: high, other: other, wide: self.width)
  watch self.width { print("wide ${(self.width / 1px).round()}") }
}
component Inner {
  property high: px
  property other: bool
  property wide: px
  if other {
    Row(id: "root", width: 100%, height: high + 5px) { Text("w${(wide / 1px).round()} h${(self.height / 1px).round()}", id: "found") }
  } else {
    Box(id: "root", width: 100%, height: high) { Text("w${(wide / 1px).round()} h${(self.height / 1px).round()}", id: "found") }
  }
  watch self.height { print("high ${(self.height / 1px).round()}") }
}
import std.ui.{Button}
"#;

/// The first focus goes into a component, and keys that nobody uses scroll. What is `inert` gets nothing.
const KEYS: &str = r#"
component Field {
  Column {
    Text("Name")
    Box(focusable: true, id: "first", size: 20px)
    Box(focusable: true, size: 20px)
  }
}
component Main {
  state used = 0
  Column(height: 300px, width: 200px) {
    Field(autofocus: true)
    Button(inert: true, id: "asleep", on click => used += 1) { "used $used" }
    Column(focusable: true, id: "around", fill: true, on key(k) {
      if k.is(.end) {
        used += 10
        return true
      }
    }) {
      Scroll(id: "list", fill: true) {
        for i in 0..100 { Text("$i", height: 20px) }
      }
    }
  }
}
import std.ui.{Button}
"#;

/// A view that is found by its `id` can be the root of another component, which has a choice of roots.
const IDS: &str = r#"
component Main {
  consume focus
  state wide = false
  Column(gap: 8px) {
    Either(wide: wide)
    Button(on click => wide = !wide) { "Other" }
    Button(on click => focus.to("either")) { "Go" }
  }
}
component Either {
  property wide: bool
  if wide {
    Row(id: "either", focusable: true) { Text("wide") }
  } else {
    Box(id: "either", focusable: true) { Text("narrow") }
  }
}
import std.ui.{Button}
"#;

/// A finger on what can be dragged scrolls nothing, wherever the handler is written. What is said to assistive technology takes no room.
const FINGERS: &str = r#"
component Main {
  state own = 0px
  state given = 0px
  Scroll(fill: true) {
    Column {
      Box(id: "own", height: 100px, on drag(d) => own += d.delta.y)
      Handle(on drag(d) => given += d.delta.y)
      if own != 0px || given != 0px { Text("moved $own $given", id: "moved", live: .polite) }
      Box(id: "rest", height: 2000px)
    }
  }
}
component Handle {
  event drag(d: Drag)
  Box(id: "given", height: 100px, on drag(d) => drag(d))
}
import std.input.{Drag}
"#;

/// A field without a ring has none, though another element in it has the focus.
const RINGS: &str = r##"
component Main {
  state text = ""
  Column(focus_ring: #ff0000) {
    TextInput(value: bind text, label: "with")
    TextInput(value: bind text, label: "without", focus_ring: .clear)
    TextInput(value: bind text, label: "focused", when focused { set focus_ring = .clear })
  }
}
"##;

/// In a `Box`, a later child covers an earlier one, whatever CSS paints late.
const COVERS: &str = r#"
component Main {
  Column(pad: 10px, gap: 10px) {
    Pair { Box(size: 100%, background: gradient([#ff0000, #0000ff], angle: 90deg)) }
    Pair { Box(size: 100%, background: #0000ff, opacity: 90%) }
    Pair { Box(size: 100%, background: #0000ff, offset_x: 5px) }
    Pair { Box(size: 100%, background: #0000ff, scale: 90%) }
    Pair { Column(size: 100%) { Box(size: 100%, background: #0000ff, rotate: 10deg) } }
    Pair { Box(size: 100%, background: #0000ff, blur: 1px) }
    Box(size: 40px) {
      for color in [#ff0000, #0000ff] {
        Column(size: 100%) { Box(size: 100%, background: color, opacity: 90%) }
      }
      Box(size: 100%, id: "last", background: #00ff00)
    }
  }
}
component Pair {
  property children: View
  Box(size: 40px) {
    children
    Box(size: 100%, label: "over", background: #00ff00)
  }
}
import std.style.{gradient}
"#;

/// An icon without a thickness of its own has that of its data. A gradient is there in a grid whose columns fit in a limited width, whether anything is in it or not.
const PICTURES: &str = r##"
const own: IconData = IconData("own", path: "M2 2L22 22", stroke: 3.0)
component Main {
  state bold = false
  state rows = 1
  Column(gap: 4px, width: 300px) {
    Icon(.x, id: "usual", size: 24px, when bold { set stroke_width = 5.0 })
    Icon(own, id: "own", size: 24px, when bold { set stroke_width = 5.0 })
    Grid(
      id: "tiles",
      columns: .fit(min: 80px),
      min_width: 200px,
      min_height: 40px,
      background: .radial(50%, 25%, 75%, [Stop(#ff0000, 0%), Stop(#0000ff, 100%)]),
    ) {
      for i in 0..<rows { Box(height: 20px, label: "tile $i") }
    }
    Button(on click => bold = !bold) { "Bold" }
    Button(on click => rows = 1 - rows) { "Rows" }
  }
}
import std.style.{IconData, Stop}
import std.ui.{Button}
"##;

/// Only addresses that `Address` reads are links, whether they are known when the program is built or not.
const LINKS: &str = r#"
component Main {
  state places = ["javascript:alert(1)", "https://a.example/", " JavaScript:alert(2)", "/notes", "//b.example", "data:text/html,x"]
  Column {
    Row(href: "javascript:alert(1)", id: "constant") { "constant" }
    Row(href: "mailto:a@b.example", id: "mail") { "mail" }
    for place in places key place { Row(href: place) { place } }
  }
}
"#;

/// What these views show is in their grounds and shadows, and a system that forces its own colors on a page takes both away.
const FORCED: &str = r#"
component Main {
  state on = false
  state way = 2
  state part = 25
  state tint: Color? = #dc2626
  // The options of `Segments` begin at whole pixels.
  Column(pad: 19px, gap: 12px) {
    Switch(label: "Sounds", value: bind on, hide_label: true)
    Progress(label: "Loading", value: 25%)
    Slider(label: "Volume", value: bind part, hide_label: true)
    Segments(label: "Way", options: [1, 2, 3], name: n => "$n", value: way, on change(to) => way = to)
    Tabs(label: "Parts", options: ["One", "Two"], name: n => n, value: "One", on change(_) {}) { Text("Part") }
    Row(gap: 12px) {
      Button(active: true, on click {}) { "Bold" }
      Button(active: false, on click {}) { "Italic" }
    }
    Row(gap: 12px) {
      Box(role: .button, label: "Here", selected: true, size: 40px, on click {})
      Box(role: .button, label: "There", selected: false, size: 40px, on click {})
    }
    Divider()
    ColorField(label: "Tint", value: tint, swatches: [("Red", #dc2626), ("Blue", #2563eb)], on change(to) => tint = to)
  }
}
import std.ui.{Button, ColorField, Divider, Progress, Segments, Slider, Switch, Tabs}
"#;

const PRESSED: &str = r#"
component Main {
  state on = true
  state to = ""
  Column {
    Button(active: on, on click {}) { "Bold" }
    Button(active: true, href: "/page") { "Page" }
    Button(active: on, href: to, on click {}) { "Both" }
    Button(on click => on = !on) { "Turn" }
    Button(on click => to = if to == "" { "/both" } else { "" }) { "Lead" }
  }
}
import std.ui.{Button}
"#;

#[test]
fn rules_between_the_parts() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/seams/seams.js");
    for (name, source) in [
        ("themes", THEMES),
        ("sizes", SIZES),
        ("ids", IDS),
        ("rings", RINGS),
        ("covers", COVERS),
        ("pictures", PICTURES),
        ("fingers", FINGERS),
        ("links", LINKS),
        ("keys", KEYS),
        ("forced", FORCED),
        ("pressed", PRESSED),
    ] {
        let source = format!(
            "{source}\napp Seams {{\n  title = \"Seams\"\n  window Main(width: 400px, height: 600px) {{ Main() }}\n}}\n"
        );
        let project = Project::single("seams.mos", source);
        let mut checked = mosaic_check::check(&project);
        let shown: String = (checked.diagnostics.iter())
            .filter(|found| found.is_error())
            .map(|found| mosaic_base::render::text(project.sources(), found, false))
            .collect();
        assert!(checked.is_ok(), "{shown}");
        mosaic_check::start(&project, &mut checked).expect("an app");
        let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
        for (kind, level, options) in [
            ("dev", OptLevel::Dev, Options::dev(Entry::App)),
            ("release", OptLevel::Release, Options::release(Entry::App)),
        ] {
            let passes = OptOptions {
                level,
                ..Default::default()
            };
            let output = generate(&opt(program.clone(), &passes), None, &options)
                .unwrap_or_else(|missing| panic!("{missing:?}"));
            let folder = common::folder(&format!("seams_{name}_{kind}"));
            for file in &output.files {
                // Nothing about themes is in programs that don't set one for a part.
                assert!(
                    name == "themes" || !file.text.contains("data-theme"),
                    "{name}: {}",
                    file.path
                );
                // Nor about controls that a program doesn't have. Only a release build knows that no `Button` stays pressed.
                assert!(
                    matches!(name, "forced" | "pressed")
                        || kind == "dev"
                        || !file.text.contains("forced-colors"),
                    "{name}: {}",
                    file.path
                );
                std::fs::write(folder.join(&file.path), &file.text).expect("a file for a test");
            }
            common::node(&folder, script, &[name]);
        }
    }
}

/// `press` in a `test` block scrolls the same as in the interpreter.
#[test]
fn keys_scroll_in_tests() {
    if !common::has_browser() {
        return;
    }
    for is_dev in [true, false] {
        let app = build(
            "crates/mosaic_js/tests/programs/keys.mos",
            &Entry::Tests,
            is_dev,
        );
        let program = Rc::clone(&app.program);
        let found = run_tests(&[app]).remove(0).remove(0);
        assert_eq!(found.error, None, "{}", found.printed);
        let mut runtime = Runtime::new(program, Box::new(Memory::default()), Default::default());
        runtime.run_test(0).expect("a test that is right");
        let platform: &mut dyn Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
        let wanted = memory.printed.join("\n");
        for line in ["first 0 60", "insert", "second 0 400", "wide 260 0"] {
            assert!(wanted.contains(line), "{line} in\n{wanted}");
        }
        assert_eq!(found.printed, wanted, "is_dev: {is_dev}");
    }
}
