//! The router of an app and the history of the browser, in a real browser: an address that a person opens, links, and going back.

mod common;

use std::path::PathBuf;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

const APP: &str = r#"
component Main {
  consume router
  state clicks = 0
  Column {
    Text("place ${router.path}, ${router.history.count} in all")
    Text("next", role: .link, href: "/books/4")
    Text("same", role: .link, href: router.path)
    Text("${clicks} clicks", on click => clicks += 1)
    Button("back", on click => router.back())
  }
}

app Places {
  title = "Places"
  window Main(width: 400px, height: 600px) { Main() }
}
import std.ui.{Button}
"#;

/// Nothing in it asks for the router: only links and routes use it.
const ROUTES: &str = r#"
component Home { Text("next", role: .link, href: "/books/4") }

component Book {
  property id: string
  Column {
    Text("book $id")
    Text("another", role: .link, href: "/books/5")
    Text("home", role: .link, href: "/")
  }
}

app Routes {
  title = "Routes"
  route "/" => Home()
  route "/books/:id" => Book(id: route.id)
}
"#;

/// A page that asks before it is left, until its button is pressed.
const ASKS: &str = r#"
import std.app.{Leaving}
import std.ui.{Button}

component Home { Column { Text("home"); Text("write", role: .link, href: "/write") } }
component Write {
  consume router
  state changed = false
  state way: Leaving? = none
  Column {
    Text("writing ${router.history.count} to ${way?.path ?? "nowhere"}")
    Button("change", on click => changed = !changed)
    Button("sort", on click => router.push("?by=name"))
    Button("other", on click => router.push("/other"))
    Button("save", on click { router.push("/other"); changed = false })
    Button("discard", on click { if let to = way { router.leave(to) } })
    if changed { Hold(on asked(to) => way = to) }
  }
}
component Hold {
  event asked(to: Leaving)
  consume router, window
  mount { while true { asked(await router.leaving()) } }
  mount { while true { await window.closing(); print("never") } }
  Text("unsaved")
}
component Other { Text("other") }

app Asks {
  title = "Asks"
  route "/" => Home()
  route "/write" => Write()
  route "/other" => Other()
}
"#;

/// Two lists below each other, each with a head that stays.
const HEADS: &str = r#"
import std.ui.{Button}

component Part {
  property name: string
  state clicks = 0
  Column(id: "list_$name") {
    Text("$name $clicks", id: "head_$name", sticky: .top, height: 60px, background: color.surface)
    for i in 0..<12 { Button(height: 40px, on click => clicks += 1) { "$name $i" } }
  }
}

component Main {
  Scroll(id: "box", height: 100%) { Column { Part(name: "a"); Part(name: "b") } }
}

app Heads {
  title = "Heads"
  window Main(width: 400px, height: 300px) { Main() }
}
"#;

const LONG: &str = r#"
import std.ui.{Button}

component Main {
  state clicks = 0
  Scroll(id: "box", height: 100%) {
    Column(lazy: true) { for i in 0..<500 { Button(height: 40px, on click => clicks += i) { "item $i" } } }
  }
}

app Long {
  title = "Long"
  window Main(width: 400px, height: 300px) { Main() }
}
"#;

/// Each item has no height before its `layout` has run.
const LONG_WITH_LAYOUTS: &str = r#"
layout Line {
  func arrange(children: Children, limits: Limits) -> Size {
    children[0].place(x: 0px, y: 0px, width: limits.width)
    return Size(limits.width, children[0].height)
  }
}

component Main {
  Scroll(id: "box", height: 100%) {
    Column(lazy: true) { for i in 0..<500 { Line { Text("item $i", height: 40px) } } }
  }
}

app LongWithLayouts {
  title = "Long, with layouts"
  window Main(width: 400px, height: 300px) { Main() }
}
import std.drawing.{Children, Limits, Size}
"#;

/// Only its links do something, so browsers can do all of it by themselves.
const STILL: &str = r#"
component Around {
  property children: View
  Column {
    Row(role: .navigation) {
      Link("Home", href: "/")
      Link("About", href: "/about")
      Link("Team", href: "/about/team")
    }
    children
  }
}
component Home { Around { Text("Welcome") } }
component About {
  Around {
    Text("About us")
    Button(href: "/") { "Back home" }
  }
}
component Team { Around { Text("Ada") } }

app Site {
  title = "Site"
  route "/" => Home()
  route "/about" => About()
  route "/about/team" => Team()
}
import std.ui.{Button, Link}
"#;

/// What the browser opens with it. Without the settings, nothing in it would need a script.
const OPENED: &str = r#"
component Home {
  consume arrivals
  state names: List<string> = []
  mount { while true { for file in await arrivals.opened() { names.push(file.name) } } }
  Column {
    Text("home")
    for name in names key name { Text("file $name") }
  }
}
component One {
  property id: string
  Text("list $id")
}

app Todo {
  title = "Todo"
  schemes = ["todo", "com.example.todo"]
  file_types = [FileType("To-do list", endings: ["todo"], mime: "application/x-todo", is_own: true)]
  route "/" => Home()
  route "/lists/:id" => One(id: route.id)
}
import std.app.{FileType, arrivals}
"#;

/// Makes the page of an app, and gives the folder in which it is.
fn page(source: &str, name: &str, base_path: &str, is_dev: bool) -> PathBuf {
    let project = Project::single("places.mos", source.to_owned());
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    // A page without one can't be installed. Here nobody looks for the file.
    if let Some(app) = &mut checked.program.app
        && !app.schemes.is_empty()
    {
        app.icon = Some("icon.svg".to_owned());
    }
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let passes = OptOptions {
        level: if is_dev {
            OptLevel::Dev
        } else {
            OptLevel::Release
        },
        ..Default::default()
    };
    let usual = if is_dev {
        Options::dev
    } else {
        Options::release
    };
    let options = Options {
        base_path: base_path.to_owned(),
        ..usual(Entry::App)
    };
    let output = generate(&opt(program, &passes), None, &options)
        .unwrap_or_else(|missing| panic!("{missing:?}"));
    let folder = common::folder(&format!("{name}_{is_dev}"));
    for file in &output.files {
        let place = folder.join(&file.path);
        let parent = place.parent().expect("it is in the folder");
        std::fs::create_dir_all(parent).expect("a folder for a test");
        std::fs::write(place, &file.text).expect("a file for a test");
    }
    folder
}

#[test]
fn a_page_and_its_history() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/places.js");
    for (base_path, is_dev) in [("/", true), ("/shop/", false)] {
        common::node(
            &page(APP, "places", base_path, is_dev),
            script,
            &[base_path],
        );
    }
}

#[test]
fn links_find_a_router_that_nothing_else_uses() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/routes.js");
    for is_dev in [true, false] {
        common::node(&page(ROUTES, "routes", "/", is_dev), script, &[]);
    }
}

#[test]
fn an_installed_page_opens_addresses_and_files() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/opened.js");
    for base_path in ["/", "/shop/"] {
        let folder = page(OPENED, "opened", base_path, false);
        common::node(&folder, script, &[base_path]);
    }
}

#[test]
fn a_page_can_ask_before_it_is_left() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/asks.js");
    for is_dev in [true, false] {
        common::node(&page(ASKS, "asks", "/", is_dev), script, &[]);
    }
}

#[test]
fn bodies_there_and_back() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/bodies.js");
    let source = include_str!("../../mosaic_interp/tests/http/bodies.mos");
    let expected = include_str!("../../mosaic_interp/tests/http/bodies.txt");
    for is_dev in [true, false] {
        let printed = common::node(&page(source, "bodies", "/", is_dev), script, &[]);
        assert_eq!(printed, expected, "{is_dev}");
    }
}

#[test]
fn answers_in_parts() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/bodies.js");
    let source = include_str!("../../mosaic_interp/tests/http/parts.mos");
    let expected = include_str!("../../mosaic_interp/tests/http/parts.txt");
    for is_dev in [true, false] {
        let printed = common::node(&page(source, "parts", "/", is_dev), script, &[]);
        assert_eq!(printed, expected, "{is_dev}");
    }
}

#[test]
fn streams_and_uploads() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/bodies.js");
    let source = include_str!("../../mosaic_interp/tests/http/again.mos");
    let expected = include_str!("../../mosaic_interp/tests/http/again.txt");
    for is_dev in [true, false] {
        let printed = common::node(&page(source, "again", "/", is_dev), script, &[]);
        assert_eq!(printed, expected, "{is_dev}");
    }
}

#[test]
fn a_site_works_without_a_script() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/still.js");
    for is_dev in [true, false] {
        let folder = page(STILL, "still", "/", is_dev);
        assert_eq!(folder.join("app.js").exists(), is_dev);
        common::node(&folder, script, &[&is_dev.to_string()]);
    }
}

/// A site in one language shows everybody the same, so its dates are in the HTML for all visitors.
#[test]
fn dates_of_a_site_are_in_the_page() {
    for (site, is_site) in [("", false), ("site = \"https://shop.example\"", true)] {
        let shown = "Text(Date(2026, 11, 2).text())";
        let source = format!(
            "import std.time.{{Date}}\n\napp Shop {{\n  {site}\n  window Main {{ {shown} }}\n}}\n"
        );
        let folder = page(&source, &format!("dates_{is_site}"), "/", false);
        let html = std::fs::read_to_string(folder.join("index.html")).expect("a page");
        assert!(html.contains("2026"), "{html}");
        assert_eq!(!html.contains("languages"), is_site, "{html}");
    }
}

#[test]
fn the_focus_is_never_behind_a_head_that_stays() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/heads.js");
    for is_dev in [true, false] {
        common::node(&page(HEADS, "heads", "/", is_dev), script, &[]);
    }
}

#[test]
fn tab_goes_on_in_a_long_list() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/long.js");
    for is_dev in [true, false] {
        common::node(&page(LONG, "long", "/", is_dev), script, &[]);
    }
}

#[test]
fn a_long_list_waits_for_the_layouts_in_its_items() {
    if !common::has_browser() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/places/layouts.js");
    for is_dev in [true, false] {
        let page = page(LONG_WITH_LAYOUTS, "layouts", "/", is_dev);
        common::node(&page, script, &[]);
    }
}
