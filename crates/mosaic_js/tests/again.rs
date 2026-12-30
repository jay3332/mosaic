//! A page that `mosaic run` loads anew after a change goes on with the state that still has a place.

mod common;

use std::path::Path;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

const APP: &str = r##"
enum Shape {
  case dot
  case circle(radius: float)
  case named(string, int64)
}
struct Place { x: int, y: int }
struct Note { title: string, at: Place, tags: List<string> = [] }
type Small = int where self >= 0 && self <= 9

service Basket {
  consume clock
  state items: List<string> = []
  state holders = 0
  async func hold() {
    holders += 1
    defer { holders -= 1 }
    await clock.sleep(1h)
  }
  func add(item: string) { items.push(item) }
}

component Entry {
  property name: string
  state open = false
  Row {
    Button(on click => open = !open) { name }
    if open { Text("open") }
  }
}

component Main {
  consume Basket, clock
  state notes: List<Note> = []
  state shape: Shape = .dot
  state seen: Set<int> = []
  state names: Map<Place, string> = [:]
  state big: int64 = 1
  state small: Small = 1
  state maybe: string? = none
  state paint = #ff0000
  state part = 0.0
  state chosen = 0
  state act: () -> string = () => "at first"
  computed shape_text = match shape {
    case .dot => "dot"
    case .circle(r) => "circle $r"
    case .named(name, n) => "$name $n"
  }
  mount { await Basket.hold() }
  mount {
    defer {
      if !notes.is_empty { panic("no end") }
    }
    await clock.sleep(1h)
  }
  Column {
    Text("A: ${notes.map(n => "${n.title}@${n.at.x}${n.tags.join("+")}").join(",")}")
    Text("${shape_text}, ${seen.contains(2)}, ${names[Place(x: 1, y: 2)] ?? "-"}, $big, $small")
    Text("${maybe ?? "none"}, ${paint == #00ff00}, ${part}, ${act()}")
    Text("item ${["a", "b", "c"][chosen]}, ${Basket.items.count}, ${Basket.holders}")
    Button(on click => {
      notes.push(Note(title: "n${notes.count}", at: Place(x: notes.count, y: 0)))
      notes[0].tags.push("t")
      shape = if shape == .dot { .circle(1.5) } else { .named("it", 9000000000000000000) }
      seen.insert(2)
      names[Place(x: 1, y: 2)] = "here"
      big = 9000000000000000001
      small = 7
      maybe = "some"
      paint = #00ff00
      part = 1.0 / 3.0
      chosen = 2
      act = () => "later"
      Basket.add("x")
    }) { "Go" }
    for name in ["one", "two"] key name { Entry(name: name) }
  }
}

app One { window Main(title: "One", width: 400px, height: 400px) { Main() } }
import std.ui.{Button}
"##;

/// What is changed in the version before, and what the page says then.
const CHANGES: &[(&str, &str, &str)] = &[
    (
        "",
        "",
        "A: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, later | item c, 2, 1 | Go | one | two | open",
    ),
    // A function belongs to the program that made it.
    (
        "A: ",
        "B: ",
        "B: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, at first | item c, 2, 1 | Go | one | two | open",
    ),
    // What is new in a struct has its default, and a case can stand at another place.
    (
        "tags: List<string> = [] }",
        "tags: List<string> = []  more: int = 7 }",
        "B: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, at first | item c, 2, 1 | Go | one | two | open",
    ),
    (
        "case dot\n  case circle(radius: float)",
        "case circle(radius: float)\n  case dot",
        "B: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, at first | item c, 2, 1 | Go | one | two | open",
    ),
    // The value is still one of those that the type is for. Items stand in another order.
    (
        "self <= 9",
        "self <= 8",
        "B: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, at first | item c, 2, 1 | Go | one | two | open",
    ),
    (
        "[\"one\", \"two\"]",
        "[\"two\", \"three\", \"one\"]",
        "B: n0@0t+t,n1@1 | it 9000000000000000000, true, here, 9000000000000000001, 7 | some, true, 0.3333333333333333, at first | item c, 2, 1 | Go | two | open | three | one",
    ),
    // There is no third item any more, so the old state ends the program, and it starts again without.
    (
        "[\"a\", \"b\", \"c\"]",
        "[\"a\", \"b\"]",
        "B: | dot, false, -, 1, 1 | none, false, 0, at first | item a, 0, 1 | Go | two | three | one",
    ),
];

/// The page of a program as `mosaic run` makes it.
fn write(folder: &Path, source: &str) {
    let project = Project::single("one.mos", source);
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let keep = MonoOptions {
        defaults: true,
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    let options = Options {
        keeps_state: true,
        ..Options::dev(Entry::App)
    };
    let output = generate(&opt(program, &OptOptions::default()), None, &options)
        .unwrap_or_else(|missing| panic!("{missing:?}"));
    std::fs::create_dir_all(folder).expect("a folder for a version");
    for file in &output.files {
        std::fs::write(folder.join(&file.path), &file.text).expect("a file for a test");
    }
}

#[test]
fn state_stays_where_it_has_a_place() {
    if !common::has_browser() {
        return;
    }
    let folder = common::folder("again");
    let mut source = APP.to_owned();
    let mut wanted = Vec::new();
    for (number, (from, to, says)) in CHANGES.iter().enumerate() {
        if !from.is_empty() {
            assert!(source.contains(from), "{from}");
            source = source.replacen(from, to, 1);
        }
        write(&folder.join(number.to_string()), &source);
        wanted.push(*says);
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/again/again.js");
    common::node(&folder, script, &wanted);
}

const SIGN_IN: &str = r##"
component Main {
  consume clock
  state name = ""
  state word = ""
  state copy = ""
  state ends: List<string> = []
  async func part(name: string) {
    var n = 0
    defer { ends.push("$name $n") }
    defer {
      n += 1
      panic("$name stops")
    }
    await clock.sleep(1h)
  }
  mount {
    defer {
      if !copy.is_empty { panic("no user has $word") }
    }
    await clock.sleep(1h)
  }
  mount {
    defer { ends.push("around") }
    await (part("one"), part("two"))
  }
  Column {
    TextField(label: "Name", value: bind name)
    TextField(label: "Password", value: bind word, input: .password)
    Button("Copy", on click => copy = "it is $word")
    Text("[$copy]")
  }
}

app One { window Main(title: "One", width: 400px, height: 400px) { Main() } }
import std.ui.{Button, TextField}
"##;

/// The storage of a page is no place for a password, not even until the page is there again.
#[test]
fn a_typed_password_starts_again() {
    if !common::has_browser() {
        return;
    }
    let folder = common::folder("again-passwords");
    write(&folder, SIGN_IN);
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/again/passwords.js");
    common::node(&folder, script, &[]);
}
