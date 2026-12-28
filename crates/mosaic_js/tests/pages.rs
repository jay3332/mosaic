//! What the finished pages of a program are for people who hear them, and for search engines: links, headings, the main part, and what is in the head.

mod common;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, Output, generate};

const APP: &str = "app Small { title = \"Small\"\n window Main() { Main() } }";

/// Builds something to ship.
fn build(source: &str) -> Output {
    let project = Project::single("small.mos", source.to_owned());
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}\n{source}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let program = opt(program, &OptOptions::release(Default::default()));
    let options = Options::release(Entry::App);
    generate(&program, Some(project.sources()), &options)
        .unwrap_or_else(|missing| panic!("{missing:?}\n{source}"))
}

/// The page of a place.
fn page(output: &Output, path: &str) -> String {
    let text = output.text(path);
    text.unwrap_or_else(|| panic!("no {path}: {:?}", output.manifest()))
        .to_owned()
}

/// The page of a program with one window.
fn only(source: &str) -> String {
    page(&build(&format!("{source}\n{APP}\n")), "index.html")
}

/// The start tags of the elements with a name.
fn tags(html: &str, name: &str) -> Vec<String> {
    let mut found = Vec::new();
    for part in html.split('<').skip(1) {
        let (tag, _) = part.split_once('>').expect("the end of a tag");
        if tag.split([' ', '/']).next() == Some(name) {
            found.push(tag.to_owned());
        }
    }
    found
}

/// The names of all headings in their order.
fn outline(html: &str) -> Vec<String> {
    let names = html.split('<').filter_map(|part| part.get(..2));
    let is_heading = |name: &&str| {
        let bytes = name.as_bytes();
        bytes[0] == b'h' && bytes[1].is_ascii_digit()
    };
    names.filter(is_heading).map(str::to_owned).collect()
}

/// The library has a button that is a link where it has an address, and so has the site of Mosaic.
#[test]
fn a_view_that_can_be_a_link_is_one_for_the_browser() {
    let html = only(
        "component Go {
  property text: string
  property to: string = \"\"
  event click?()
  Row(role: if to != \"\" { .link } else { .button }, href: to, on click => click()) { Text(text) }
}
component Main {
  state n = 0
  Column {
    Go(text: \"Read\", to: \"https://ada.dev/read\")
    Go(text: \"Count $n\", on click => n += 1)
    Button(href: \"https://ada.dev/more\") { \"More\" }
    Button(on click => n += 1) { \"Less\" }
  }
}",
    );
    let links = tags(&html, "a");
    let leads = |to: &str| links.iter().find(|tag| tag.contains(to));
    for to in ["https://ada.dev/read", "https://ada.dev/more"] {
        let tag = leads(to).unwrap_or_else(|| panic!("no link to {to}: {html}"));
        assert!(!tag.contains("role=button"), "{tag}");
    }
    // Without an address it is a button, which the keyboard gets to.
    let buttons = links.iter().filter(|tag| !tag.contains("href"));
    let buttons: Vec<_> = buttons.collect();
    assert_eq!(buttons.len(), 2, "{html}");
    for tag in buttons {
        assert!(tag.contains("role=button"), "{tag}");
        assert!(tag.contains("tabindex=0"), "{tag}");
    }
    assert!(!html.contains("role=link"), "{html}");
}

/// An `<a>` can't have controls in it.
#[test]
fn a_link_with_a_button_in_it_stays_as_it_was() {
    let html = only(
        "component Main { state n = 0
  Row(role: if n == 0 { .link } else { .button }, href: \"https://ada.dev\") {
    Text(\"a\")
    Box(role: .button, on click => n += 1) { \"b\" }
  }
}",
    );
    assert!(tags(&html, "a").is_empty(), "{html}");
    assert!(html.contains("role=link"), "{html}");
}

#[test]
fn headings_are_of_the_level_that_a_component_is_given() {
    let html = only(
        "component Part {
  property title: string
  property level: int = 2
  state open = true
  Column {
    Heading(title, level: level)
    Box(role: .button, on click => open = !open) { \"more\" }
    if open { Text(\"in $title\") }
  }
}
component Main { Column {
  Heading(\"One\", level: 1)
  Heading(\"Two\")
  Heading(\"Three\", level: 3)
  Part(title: \"Four\", level: 4)
  Part(title: \"Two again\")
  Part(title: \"Five\", level: 5)
  Text(\"Six\", level: 6)
} }",
    );
    assert_eq!(
        outline(&html),
        ["h1", "h2", "h3", "h4", "h2", "h5", "h6"],
        "{html}"
    );
    assert!(!html.contains("aria-level"), "{html}");
}

/// No element is right for a level that changes, so the page says it with an attribute, and never two different things.
#[test]
fn a_level_that_changes_is_an_attribute() {
    let html = only(
        "component Main { state deep = 1
  Column {
    Heading(\"One\", level: deep)
    Box(role: .button, on click => deep += 1) { \"deeper\" }
  }
}",
    );
    assert!(outline(&html).is_empty(), "{html}");
    assert!(html.contains("role=heading"), "{html}");
    assert!(html.contains("aria-level=1"), "{html}");
}

/// Programs, how many elements for the main part they have, and what is in it.
const MAIN: &[(&str, usize, &str)] = &[
    (
        "the outermost view",
        1,
        "component Main { Column { Text(\"inside\") } }",
    ),
    (
        "a view of the library around it",
        1,
        "component Main { Scroll { Page(title: \"inside\") { Text(\"a\") } } }",
    ),
    (
        "a component of the library itself",
        1,
        "component Main { Page(title: \"inside\") { Page(title: \"b\") { Text(\"c\") } } }",
    ),
    (
        "beside a bar",
        1,
        "component Main { Column {\n Bar(title: \"outside\") {}\n Scroll { Text(\"inside\") }\n } }",
    ),
    (
        "between two bars",
        1,
        "component Main { Column {
  Bar(title: \"outside\") {}
  Scroll { Text(\"inside\") }
  Bar(title: \"outside\", edge: .bottom) {}
} }",
    ),
    (
        "beside a bar and something in front of the page",
        1,
        "component Main { state open = false
  Column {
    Bar(title: \"outside\") {}
    Scroll { Text(\"inside\", role: .button, on click => open = true) }
    if open { Dialog(title: \"b\", on close => open = false) { Text(\"c\") } }
  }
}",
    ),
    // Which of the two it is, only the program knows.
    (
        "two things beside a bar",
        0,
        "component Main { Column {\n Bar(title: \"a\") {}\n Text(\"b\")\n Scroll { Text(\"c\") }\n } }",
    ),
    (
        "the program says it",
        1,
        "component Main { Row { Text(\"outside\")\n Column(role: .main) { Text(\"inside\") } } }",
    ),
    (
        "one of two",
        1,
        "component Main { state open = true
  if open { Column { Text(\"inside\", role: .button, on click => open = false) } } else { Box { Text(\"b\") } }
}",
    ),
];

#[test]
fn people_can_jump_to_the_main_part() {
    let mut wrong = Vec::new();
    for (name, count, source) in MAIN {
        let html = only(source);
        let found = tags(&html, "main").len() + html.matches("role=main").count();
        let inside = html.split_once("<main").or(html.split_once("role=main"));
        let is_right = inside.is_some_and(|(before, after)| {
            !before.contains(">inside<") && !after.contains("<main") && !after.contains("role=main")
        });
        if found != *count || *count == 1 && !is_right {
            wrong.push(format!("{name}: {found}\n{html}"));
        }
        if let Some((_, after)) = inside {
            let end = after
                .split_once("</main>")
                .map_or(after, |(inside, _)| inside);
            if end.contains(">outside<") {
                wrong.push(format!("{name}: too much is in it\n{html}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const PLACES: &str = "component Home {
  page(title: \"Home\", description: \"All about <birds> & more\")
  Column { Text(\"home\") }
}
component Wren {
  property name: string = \"wrens\"
  page(description: \"A page about $name\")
  Column { Text(\"small\") }
}
component Plain { Column { Text(\"plain\") } }
app Birds {
  route \"/\" => Home()
  route \"/wren\" => Wren()
  route \"/plain\" => Plain()
}";

#[test]
fn a_page_says_what_it_is_about() {
    let output = build(PLACES);
    let description = |path: &str| {
        let html = page(&output, path);
        let tags = tags(&html.replace("&lt;", "("), "meta");
        let found = tags.into_iter().filter(|tag| tag.contains("description"));
        found.collect::<Vec<_>>()
    };
    let home = page(&output, "index.html");
    assert!(
        home.contains("<title>Home</title><meta name=description content=\"All about &lt;birds"),
        "{home}"
    );
    assert_eq!(description("index.html").len(), 1);
    assert_eq!(
        description("wren/index.html"),
        ["meta name=description content=\"A page about wrens\""]
    );
    assert!(description("plain/index.html").is_empty());
    // Every place is a page with a main part.
    for path in ["index.html", "wren/index.html", "plain/index.html"] {
        let html = page(&output, path);
        assert_eq!(tags(&html, "main").len(), 1, "{path}: {html}");
    }
}

/// The first screen can depend on the visitor, and what the page is about doesn't.
#[test]
fn a_page_without_a_first_screen_says_what_it_is_about() {
    let output = build(&format!(
        "component Main {{
  consume clock
  state now = clock.now()
  page(description: \"What day it is\")
  Column {{ Text(now.text()) }}
}}
{APP}"
    ));
    assert!(!output.empty.is_empty(), "the day is known");
    let html = page(&output, "index.html");
    assert!(
        html.contains("<meta name=description content=\"What day it is\">"),
        "{html}"
    );
}

/// An option can't have anything in it that is used by itself, and a row of a grid can.
#[test]
fn rows_that_can_be_pressed_are_those_of_a_grid() {
    let html = only(
        "component Main { state open = \"\"
  Column {
    RowList(
      label: \"Letters\",
      items: [\"Ana\", \"Ben\"],
      key: name => name,
      row: name => ListRow(title: name) { Button(on click => open = \"\") { \"Close $name\" } },
      selected: open,
      on select(name) => open = name,
    )
    RowList(items: [\"One\"], key: name => name, row: name => ListRow(title: name))
  }
}",
    );
    let count = |what: &str| html.matches(what).count();
    assert_eq!(count("role=grid"), 1, "{html}");
    assert_eq!(count("role=row"), 2, "{html}");
    assert_eq!(count("role=cell"), 2, "{html}");
    assert_eq!(count("aria-label=Letters"), 1, "{html}");
    assert!(
        !html.contains("role=option") && !html.contains("role=listbox"),
        "{html}"
    );
    assert_eq!(
        tags(&html, "li").len() + count("role=listitem"),
        1,
        "{html}"
    );
}

/// Browsers ask for `/favicon.ico` when a page says nothing about its icon.
#[test]
fn a_page_says_that_it_has_no_icon() {
    let html = only("component Main { Column { Text(\"a\") } }");
    assert_eq!(tags(&html, "link"), ["link rel=icon href=data:,"], "{html}");
}
