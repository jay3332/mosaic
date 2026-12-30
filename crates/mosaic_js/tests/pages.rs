//! What the finished pages of a program are for people who hear them, and for search engines: links, headings, the main part, and what is in the head.

mod common;

use mosaic_base::Symbol;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, Output, generate};

const APP: &str = "app Small { title = \"Small\"\n window Main() { Main() } }";

/// Builds something to ship.
fn build(source: &str) -> Output {
    build_with(source, None)
}

/// The same with an icon, which makes a page that can be installed. Nobody looks for the file here.
fn build_with(source: &str, icon: Option<&str>) -> Output {
    let source = &format!("{source}\n{}", mosaic_check::imports_for(source));
    let project = Project::single("small.mos", source.as_str());
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}\n{source}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    if let Some(app) = &mut checked.program.app {
        app.icon = icon.map(str::to_owned);
    }
    let web = MonoOptions {
        target: Some(Symbol::new("web")),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &web).expect("a program that ends");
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
        // A script has signs of its own.
        let tag = part.split_once('>').map_or(part, |(tag, _)| tag);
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
}
import std.ui.{Button}",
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

/// Such as a `ListRow` with a switch in it.
#[test]
fn a_row_that_leads_nowhere_is_no_stop() {
    let row = |href: &str| {
        only(&format!(
            "component Main {{ state n = 0
  Row(role: if n == 0 {{ .generic }} else {{ .link }}, href: {href}) {{
    Text(\"a\")
    Box(role: .button, on click => n += 1) {{ \"b\" }}
  }}
}}"
        ))
    };
    let stops = |html: &str| {
        let rows = tags(html, "div");
        rows.iter().filter(|tag| tag.contains("tabindex=0")).count()
    };
    let html = row("if n == 0 { \"\" } else { \"/a\" }");
    assert_eq!(stops(&html), 0, "{html}");
    let html = row("if n == 0 { \"/a\" } else { \"\" }");
    assert_eq!(stops(&html), 1, "{html}");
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
} }
import std.ui.{Heading}",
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
}
import std.ui.{Heading}",
    );
    assert!(outline(&html).is_empty(), "{html}");
    assert!(html.contains("role=heading"), "{html}");
    assert!(html.contains("aria-level=1"), "{html}");
}

/// So it is in the bar of menus that the ARIA practices describe.
#[test]
fn an_entry_that_opens_a_menu_says_so() {
    let html = only(
        "component Main { state is_open = false
  Row(role: .menu_bar) {
    Box(role: .menu_item, expanded: is_open, on click => is_open = !is_open) { \"File\" }
    Box(role: .menu_item, on click => is_open = false) { \"Close\" }
    Box(role: .button, expanded: is_open, on click => is_open = !is_open) { \"More\" }
  }
}",
    );
    assert_eq!(html.matches("aria-expanded=false").count(), 2, "{html}");
    assert_eq!(html.matches("aria-haspopup=menu").count(), 1, "{html}");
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
        "component Main { Scroll { Page(title: \"inside\") { Text(\"a\") } } }\nimport std.ui.{Page}",
    ),
    (
        "a component of the library itself",
        1,
        "component Main { Page(title: \"inside\") { Page(title: \"b\") { Text(\"c\") } } }\nimport std.ui.{Page}",
    ),
    (
        "beside a bar",
        1,
        "component Main { Column {\n Bar(title: \"outside\") {}\n Scroll { Text(\"inside\") }\n } }\nimport std.ui.{Bar}",
    ),
    (
        "between two bars",
        1,
        "component Main { Column {
  Bar(title: \"outside\") {}
  Scroll { Text(\"inside\") }
  Bar(title: \"outside\", edge: .bottom) {}
} }
import std.ui.{Bar}",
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
}
import std.ui.{Bar, Dialog}",
    ),
    // Which of the two it is, only the program knows.
    (
        "two things beside a bar",
        0,
        "component Main { Column {\n Bar(title: \"a\") {}\n Text(\"b\")\n Scroll { Text(\"c\") }\n } }\nimport std.ui.{Bar}",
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
        let tags = tags(&html, "meta");
        let found = tags.into_iter().filter(|tag| tag.contains("description"));
        found.collect::<Vec<_>>()
    };
    let home = page(&output, "index.html");
    assert!(
        home.contains(
            "<title>Home</title><meta name=description content=\"All about <birds> &amp; more\">"
        ),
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

/// Only the place of a text that needs the day is empty, and nothing in the page is the day of the build.
#[test]
fn a_text_that_needs_the_day_leaves_out_only_its_place() {
    let with = |views: &str| {
        let main = "component Main {\n  consume clock\n  computed today = clock.today\n  Column(width: .fill, height: .fill)";
        build(&format!("{main} {{ {views} }}\n}}\n{APP}"))
    };
    let year = |html: &str| (2020..2060).any(|year| html.contains(&year.to_string()));
    let shows = |script: &str| script.contains("[_w]");

    let output = with("Text(\"Above\")\nText(today.text(.full), max_lines: 1)\nText(\"Below\")");
    let html = page(&output, "index.html");
    assert!(output.empty.is_empty(), "{:?}", output.empty);
    assert!(
        html.contains("Above</p>") && html.contains("Below</p>"),
        "{html}"
    );
    assert_eq!(html.matches("visibility:hidden").count(), 1, "{html}");
    assert!(!year(&html), "{html}");
    assert!(shows(&page(&output, "app.js")));

    // Without a room of its own, what comes after it is left out too.
    let output = with("Text(\"Above\")\nText(today.text(.full))\nText(\"Below\")");
    let html = page(&output, "index.html");
    assert_eq!(html.matches("visibility:hidden").count(), 2, "{html}");

    // Nobody knows which one it will be, so neither is there.
    let output = with(
        "Text(\"Above\")\nif today.weekday == .sunday { Text(\"Closed\") } else { Text(\"Open\") }",
    );
    let html = page(&output, "index.html");
    assert!(
        html.contains("Above</p>") && html.contains("<!--?-->"),
        "{html}"
    );
    assert!(!html.contains("Closed") && !html.contains("Open"), "{html}");

    // Nothing would be left to be seen.
    let output = with("Text(today.text(.full))\nText(\"Below\")");
    assert!(!output.empty.is_empty());
    assert!(!shows(&page(&output, "app.js")));

    // A page with an empty place shows nothing else that comes later, such as what a component shows when it knows its width. In a
    // column with a padding that isn't the width of the window.
    let wide = "component Wide { Row(width: .fill) { if self.width < 90px { Text(\"Narrow\") }\n Text(\"Beside\") } }";
    let output = build(&format!(
        "{wide}\ncomponent Main {{\n consume clock\n Column(width: .fill, height: .fill, pad: 8px) {{ Text(\"Above\")\n Wide()\n Text(clock.today.text(.full), max_lines: 1) }}\n}}\n{APP}"
    ));
    let html = page(&output, "index.html");
    assert!(output.empty.is_empty(), "{:?}", output.empty);
    assert_eq!(html.matches("visibility:hidden").count(), 2, "{html}");

    // The same goes for a page that knows the day too late to show it.
    let late = "component Late {\n consume clock\n state day = clock.today\n Row(width: .fill) { if self.width < 90px { Text(day.text(.short)) }\n Text(\"Beside\", on click => day = day.plus_days(1)) } }";
    let output = build(&format!(
        "{late}\ncomponent Main {{ Column(width: .fill, height: .fill, pad: 8px) {{ Text(\"Above\")\n Late() }} }}\n{APP}"
    ));
    let html = page(&output, "index.html");
    assert!(output.empty.is_empty(), "{:?}", output.empty);
    assert_eq!(html.matches("visibility:hidden").count(), 1, "{html}");

    // Nobody asks for the time or measures here.
    let output = build(&format!(
        "component Main {{ state n = 0\n Column {{ Text(\"$n\"); Button(on click => n += 1) {{ \"More\" }} }} }}\n{APP}\nimport std.ui.{{Button}}"
    ));
    assert!(output.empty.is_empty() && !shows(&page(&output, "app.js")));
}

/// How large a text is depends on the fonts of the visitor. A box of a fixed size around it keeps the rest where it is.
#[test]
fn a_measured_text_leaves_out_only_its_place() {
    let with = |views: &str| {
        let main =
            "component Main {\n  state name = \"Wren\"\n  Column(width: .fill, height: .fill)";
        build(&format!("{main} {{ {views} }}\n}}\n{APP}"))
    };
    let measured = "Box(width: font.body.longest_word(name)) { Text(name) }";

    let output = with(&format!(
        "Text(\"Above\")\nRow(height: 40px) {{ {measured} }}\nText(\"Below\")"
    ));
    let html = page(&output, "index.html");
    assert!(output.empty.is_empty(), "{:?}", output.empty);
    assert!(
        html.contains("Above</p>") && html.contains("Below</p>"),
        "{html}"
    );
    assert_eq!(html.matches("visibility:hidden").count(), 1, "{html}");

    // Nobody knows whether there is room for it.
    let output = with(
        "Text(\"Above\")\nif font.body.measure(name).width > 40px { Text(\"Long\") } else { Text(\"Short\") }",
    );
    let html = page(&output, "index.html");
    assert!(
        html.contains("Above</p>") && html.contains("<!--?-->"),
        "{html}"
    );
    assert!(!html.contains("Long") && !html.contains("Short"), "{html}");

    // Nothing would be left to be seen.
    let output = with(measured);
    let why = output.empty.first().map(|(_, why)| why.as_str());
    assert!(
        why.is_some_and(|why| why.contains("how large a text is")),
        "{why:?}"
    );
}

/// An option can't have anything in it that is used by itself, and a row of a grid can.
#[test]
fn rows_that_can_be_pressed_are_those_of_a_grid() {
    let output = build(&format!(
        "component Main {{ state open = \"\"
  RowList(
    label: \"Letters\",
    items: [\"Ana\", \"Ben\"],
    key: name => name,
    row: name => ListRow(title: name) {{ Button(on click => open = \"\") {{ \"Close $name\" }} }},
    selected: open,
    on select(name) => open = name,
  )
}}
{APP}
import std.ui.{{Button, ListRow, RowList}}"
    ));
    // The rows of such a list are made by the script.
    let script = page(&output, "app.js");
    // It writes a role into an element, or gives it one later.
    let has_role = |role: &str| {
        [format!("role={role}"), format!("\"{role}\"")]
            .iter()
            .any(|text| script.contains(text))
    };
    for role in ["grid", "row", "cell"] {
        assert!(has_role(role), "no {role}: {script}");
    }
    for role in ["listbox", "option"] {
        assert!(!has_role(role), "{role}: {script}");
    }
}

/// Browsers ask for `/favicon.ico` when a page says nothing about its icon.
#[test]
fn a_page_says_that_it_has_no_icon() {
    let html = only("component Main { Column { Text(\"a\") } }");
    assert_eq!(tags(&html, "link"), ["link rel=icon href=data:,"], "{html}");
}

const SITE: &str = "import std.ui.{Redirect}

component Home {
  page(title: \"Rice & more\", description: \"What we cook\", also: [\"/feed.xml\"])
  Column {
    Text(\"home\", id: \"start\")
    Text(\"the menu\", href: \"/menu/crème\")
    Text(\"another\", href: \"/old#rice\")
  }
}
component Dish {
  property name: string
  page(title: name, picture: image.url(\"/rice.png\"), about: .object([\"@type\": .text(\"Recipe\")]))
  Text(name, id: \"rice\")
}
component Draft { page(listed: false); Text(\"not yet\") }
component Lost { page(title: \"Nothing here\"); Text(\"Look elsewhere\") }
";

const SITE_APP: &str = "app Restaurant {
  title = \"Restaurant\"
  site = \"https://ana.example\"
  route \"/\" => Home()
  for name in [\"crème\", \"rice\"] { route \"/menu/$name\" => Dish(name: name) }
  route \"/draft\" => Draft()
  route \"/old\" => Redirect(to: \"/menu/rice\")
  route \"/feed.xml\" => \"<feed/>\"
";

#[test]
fn a_page_of_a_site_says_where_it_is() {
    let output = build(&format!("{SITE}{SITE_APP}}}"));
    let home = page(&output, "index.html");
    for part in [
        "<title>Rice &amp; more</title><meta name=description content=\"What we cook\">",
        "<link rel=alternate type=application/atom+xml href=/feed.xml>",
        "<link rel=canonical href=\"https://ana.example/\">",
        "<meta property=og:title content=\"Rice &amp; more\">",
        "<meta property=og:description content=\"What we cook\">",
    ] {
        assert!(home.contains(part), "no {part}: {home}");
    }
    let dish = page(&output, "menu/crème/index.html");
    for part in [
        "<title>crème</title>",
        "<link rel=canonical href=\"https://ana.example/menu/cr%C3%A8me/\">",
        "<meta property=og:image content=https://ana.example/rice.png>",
        "\"@type\":\"Recipe\"",
        "\"name\":\"crème\"",
        "\"url\":\"https://ana.example/menu/cr%C3%A8me/\"",
    ] {
        assert!(dish.contains(part), "no {part}: {dish}");
    }
    let draft = page(&output, "draft/index.html");
    assert!(
        draft.contains("<meta name=robots content=noindex>"),
        "{draft}"
    );
}

#[test]
fn a_site_has_a_map_and_a_page_for_other_places() {
    let output = build(&format!("{SITE}{SITE_APP}}}"));
    let map = page(&output, "sitemap.xml");
    let listed: Vec<&str> = (map.split("<loc>").skip(1))
        .filter_map(|part| Some(part.split_once("</loc>")?.0))
        .collect();
    assert_eq!(
        listed,
        [
            "https://ana.example/",
            "https://ana.example/menu/cr%C3%A8me/",
            "https://ana.example/menu/rice/",
        ]
    );
    let robots = page(&output, "robots.txt");
    assert!(robots.ends_with("Sitemap: https://ana.example/sitemap.xml\n"));
    let other = page(&output, "404.html");
    assert!(
        other.contains("<h1>404</h1><a href=\"/\">Restaurant</a>"),
        "{other}"
    );

    let own = format!(
        "{SITE}{SITE_APP}  route \"/robots.txt\" => \"own\"\n  route \"/*rest\" => Lost()\n}}"
    );
    let output = build(&own);
    assert_eq!(output.text("robots.txt"), None);
    let other = page(&output, "404.html");
    assert!(
        other.contains("<title>Nothing here</title>") && other.contains("Look elsewhere"),
        "{other}"
    );
    assert!(!other.contains("canonical"), "{other}");
}

/// Then all other places are in the browser, and a program without a site has no addresses for a map.
#[test]
fn a_route_with_a_name_needs_the_script_everywhere() {
    let output = build(
        "component Home { Text(\"home\", href: \"/books/1\") }
component Book { property id: string; Text(id) }
app Books {
  route \"/\" => Home()
  route \"/books/:id\" => Book(id: route.id)
}",
    );
    let other = page(&output, "404.html");
    assert!(other.contains("src=app.js"), "{other}");
    assert!(!other.contains(">home<"), "{other}");
    assert_eq!(output.text("sitemap.xml"), None);
    assert_eq!(output.text("robots.txt"), None);
    assert!(output.broken.is_empty(), "{:?}", output.broken);
}

#[test]
fn a_redirect_needs_no_script() {
    let output = build(&format!("{SITE}{SITE_APP}}}"));
    assert_eq!(output.text("app.js"), None, "{:?}", output.needs);
    let old = page(&output, "old/index.html");
    for part in [
        "<title>rice</title>",
        "<link rel=canonical href=\"https://ana.example/menu/rice/\">",
        "<meta http-equiv=refresh content=\"0;url=/menu/rice\">",
        "<a href=/menu/rice>rice</a>",
    ] {
        assert!(old.contains(part), "no {part}: {old}");
    }
}

/// The address of a `Link` is a property, so what it is stands in the page only.
#[test]
fn links_that_lead_out_of_a_site_need_no_script() {
    let output = build(
        "component Home {
  Column {
    Link(\"rice\", href: \"/rice\")
    Link(\"other\", href: \"https://ben.example/menus\")
    Link(\"mail\", href: \"mailto:ana@ana.example\")
  }
}
app Restaurant {
  route \"/\" => Home()
  route \"/rice\" => Home()
  route \"/old\" => Redirect(to: \"/rice\")
}
import std.ui.{Link, Redirect}",
    );
    assert_eq!(output.text("app.js"), None, "{:?}", output.needs);
}

/// It begins at its top, which is known before anything has a size.
#[test]
fn a_page_that_scrolls_has_a_first_screen() {
    let output = build(
        "component Home { Column(height: 3000px) { Text(\"rice and beans\") } }
component Site { Scroll(width: .fill, height: .fill) { Router() } }
app Restaurant {
  route \"/\" => Home()
  route \"/beans\" => Home()
  window Main { Site() }
}",
    );
    assert!(output.empty.is_empty(), "{:?}", output.empty);
    for path in ["index.html", "beans/index.html"] {
        let html = page(&output, path);
        assert!(html.contains("rice and beans"), "{html}");
    }
}

/// In Safari, the keyboard gets only to what HTML says. A page with a script scrolls it for every key that nobody has used.
#[test]
fn what_goes_sideways_is_a_stop_only_without_a_script() {
    let table = "Table(label: \"Prices\", rows: [1, 2, 3], key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n €\")])";
    let wide = "Text(\"a\", width: 2000px)";
    let stops = |html: &str| -> Vec<String> {
        let mut found = tags(html, "div");
        found.retain(|tag| tag.contains("tabindex=0"));
        found
    };
    for (name, view) in [
        (Some("Prices"), table.to_owned()),
        (
            Some("Plan"),
            format!("Scroll(axis: .horizontal, label: \"Plan\") {{ {wide} }}"),
        ),
        (None, format!("Scroll(axis: .horizontal) {{ {wide} }}")),
    ] {
        // Alone it would be the `<main>` of the page, which says its name itself.
        let html = only(&format!("component Main {{ Column {{ {view} }} }}"));
        assert!(!html.contains("app.js"), "{html}");
        let found = stops(&html);
        assert_eq!(found.len(), 1, "{view}: {html}");
        // The element that scrolls can be in the one with the name.
        let has_name = name.is_some_and(|name| {
            let is_named = |tag: &String| tag.contains(&format!("role=group aria-label={name}"));
            tags(&html, "div").iter().any(is_named)
        });
        assert_eq!(has_name, name.is_some(), "{view}: {html}");
        assert!(found[0].contains("outline-offset:-2px"), "{}", found[0]);

        let html = only(&format!(
            "component Main {{ state n = 0\n Column {{\n Button(on click => n += 1) {{ \"$n\" }}\n {view}\n }} }}"
        ));
        assert!(html.contains("app.js"), "{html}");
        assert!(stops(&html).is_empty(), "{view}: {html}");
    }
    // `Markdown` always has a script. The runtime gives the stop the name of the table, which is that of the heading above it.
    let html = only(
        "import std.markdown.{Markdown}\ncomponent Main { Markdown(\"# Prices\\n\\n|a|\\n|-|\") }",
    );
    assert!(html.contains("role=table aria-label=Prices"), "{html}");
    assert!(stops(&html).is_empty(), "{html}");
    // The titles of a long table go along with its rows, so browsers are told to leave them out.
    let long = table.replace("[1, 2, 3]", "(0..<300).map(n => n)");
    let html = only(&format!("component Main {{ {long} }}"));
    let mut left_out = tags(&html, "div");
    left_out.retain(|tag| tag.contains("tabindex=-1"));
    assert_eq!(left_out.len(), 1, "{html}");
}

/// A redirect is a page without a script, so it isn't what asks for one.
#[test]
fn a_redirect_is_no_reason_for_a_script() {
    let output = build(
        "component Home { state n = 0; Text(\"$n\", on click => n += 1) }
app Restaurant {
  route \"/\" => Home()
  route \"/old\" => Redirect(to: \"/\")
}
import std.ui.{Redirect}",
    );
    let needs: Vec<&str> = output.needs.iter().map(|need| &*need.what).collect();
    assert!(!needs.is_empty());
    assert!(
        !needs.iter().any(|what| what.contains("mount")),
        "{needs:?}"
    );
}

/// ARIA forbids a name for a `<p>` or a `<div>` without a role.
#[test]
fn what_has_a_name_has_a_role() {
    let output = build(&format!(
        "component Main {{
  state n = 0
  Column {{
    Text(\"M\", label: \"Monday\")
    Text(\"3\", label: \"Three\", live: .polite)
    Row(label: \"Days\") {{ Text(\"plain\") }}
    Text(\"x\", label: .decorative)
    Text(\"$n\", label: \"Count $n\")
    Button(\"More\", on click => n += 1)
  }}
}}
{APP}
"
    ));
    let html = page(&output, "index.html");
    for tag in [
        "role=img aria-label=Monday",
        "role=group aria-label=Three",
        "role=group aria-label=Days",
        // What changes is set by the script, the name first.
        "aria-label=\"Count 0\" role=img",
    ] {
        assert!(html.contains(tag), "{tag}: {html}");
    }
    let mut named = tags(&html, "p");
    named.retain(|tag| tag.contains("role="));
    assert_eq!(named.len(), 3, "{html}");
}

/// The address of a route in a `for` begins like those that lead to it.
#[test]
fn a_broken_address_is_shown_where_the_link_is() {
    let source = "component Dish {
  property name: string
  Text(name, href: \"/menu/${name}s\")
}
app Restaurant {
  title = \"Restaurant\"
  for name in [\"rice\", \"soup\"] {
    route \"/menu/$name\" => Dish(name: name)
  }
}";
    let output = build(source);
    let found: Vec<&str> = output.broken.iter().map(|link| &*link.address).collect();
    assert_eq!(found, ["/menu/rices", "/menu/soups"]);
    for link in &output.broken {
        let text = &source[link.at.start as usize..link.at.end as usize];
        assert_eq!(text, "\"/menu/${name}s\"");
    }
}

/// Then its page is empty.
#[test]
fn a_site_without_a_first_page_does_not_lead_there() {
    let output = build(
        "component Home { Text(\"rice\", href: \"/\") }
app Restaurant {
  site = \"https://ana.example\"
  title = \"Restaurant\"
  route \"/rice\" => Home()
}",
    );
    let first = page(&output, "index.html");
    assert!(
        first.contains("content=noindex") && !first.contains("canonical"),
        "{first}"
    );
    let lost = page(&output, "404.html");
    assert!(lost.contains("<h1>404</h1>Restaurant"), "{lost}");
    let found: Vec<&str> = output.broken.iter().map(|link| &*link.address).collect();
    assert_eq!(found, ["/"]);
}

/// Servers give `404.html` for the address that a redirect in it leads to, so nobody would get anywhere.
#[test]
fn the_page_for_other_places_leads_to_places_too() {
    for lost in [
        "Redirect(to: \"/start\")",
        "Text(\"start\", href: \"/start\")",
    ] {
        let imports = mosaic_check::imports_for(lost);
        let output = build(&format!(
            "app Restaurant {{\n  route \"/\" => Text(\"rice\")\n  route \"/*rest\" => {lost}\n}}\n{imports}"
        ));
        let found: Vec<&str> = output.broken.iter().map(|link| &*link.address).collect();
        assert_eq!(found, ["/start"], "{lost}");
        assert_eq!(output.broken[0].pages, ["/404.html"]);
    }
}

#[test]
fn links_that_lead_nowhere_are_found() {
    let output = build(
        "component Home {
  Column {
    for name in [\"rice\", \"soup\"] { Text(name, href: \"/menu/$name\") }
    Text(\"whole\", href: \"https://ana.example/menus\")
    Text(\"part\", href: \"/menu#dishs\")
    Text(\"right\", href: \"/menu#dishes\")
    Text(\"here\", id: \"here\", href: \"#here\")
    Text(\"own\", href: \"#hero\")
    Text(\"file\", href: \"/all.txt\")
    Text(\"other\", href: \"https://ben.example/menus\")
  }
}
component Menu { Text(\"dishes\", id: \"dishes\") }
app Restaurant {
  site = \"https://ana.example\"
  route \"/\" => Home()
  route \"/menu\" => Menu()
  route \"/menu/rice\" => Menu()
  route \"/all.txt\" => \"rice\"
  route \"/*rest\" => Menu()
}",
    );
    let found: Vec<(&str, bool, Option<&str>)> = (output.broken.iter())
        .map(|link| (&*link.address, link.is_part, link.near.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("#hero", true, Some("#here")),
            ("/menu#dishs", true, Some("/menu#dishes")),
            ("/menu/soup", false, None),
            ("/menus", false, Some("/menu")),
        ]
    );
    assert_eq!(output.broken[0].pages, ["/"]);
}

/// Only a program that browsers can open something with has the code for that, and it has a script for it on each of its pages.
#[test]
fn a_page_hears_of_what_browsers_open_only_with_the_settings() {
    let app = |settings: &str| {
        format!(
            "component Home {{ Link(\"Tea\", href: \"/tea\") }}\ncomponent Tea {{ Text(\"Tea\") }}\n\
             app Small {{\n  title = \"Small\"\n{settings}  route \"/\" => Home()\n  route \"/tea\" => Tea()\n}}\nimport std.ui.{{Link}}\n"
        )
    };
    let icon = Some("icon.svg");
    let without = build_with(&app(""), icon);
    assert_eq!(without.text("app.js"), None);
    // Browsers have no name for this one.
    let dotted = build_with(&app("  schemes = [\"com.example.tea\"]\n"), icon);
    assert_eq!(dotted.files, without.files);
    let with = build_with(&app("  schemes = [\"tea\", \"com.example.tea\"]\n"), icon);
    let script = with.text("app.js").expect("a script");
    assert!(script.contains("launchQueue"), "{script}");
    assert!(script.contains("web+tea"), "{script}");
    assert!(!script.contains("com.example.tea"), "{script}");
    for path in ["index.html", "tea/index.html"] {
        let html = page(&with, path);
        assert!(html.contains("app.js"), "{path}: {html}");
        // It shows the same at first.
        assert!(html.contains("Tea"), "{path}: {html}");
    }
    let mut needs = with.needs.iter().map(|need| need.what.as_str());
    assert!(needs.any(|what| what == "`schemes`"), "{:?}", with.needs);
    // Without an icon, nobody can install it.
    let source = app("  schemes = [\"tea\"]\n");
    assert_eq!(build(&source).text("app.js"), None);
}

/// Controls of the library whose words stay whole in narrow places. The browser finds how wide that is, so nothing waits for the script.
#[test]
fn controls_are_there_before_the_script() {
    for (view, words) in [
        (
            "Checkbox(\"Send me the plan\", value: bind on)",
            "Send me the plan",
        ),
        (
            "RadioGroup(label: \"City\", options: [\"Oslo\", \"Rome\"], name: c => c, value: bind city)",
            "Rome",
        ),
        (
            "Slider(label: \"Guests\", value: bind guests, low: 1, high: 9)",
            "Guests",
        ),
        (
            "Stat(\"Visitors\", value: \"1,204\", change: \"+12%\")",
            "1,204",
        ),
        (
            "Section(\"Costs\", actions: Link(\"All\", href: \"https://example.com\")) { \"Nothing spent yet\" }",
            "Costs",
        ),
        (
            "Page(title: \"Settings\", back: () => {}) { \"Nothing to set\" }",
            "Settings",
        ),
        (
            "MenuButton(\"Sort\") { MenuItem(\"By name\", keys: Shortcut(\"n\"), on click => on = true) }",
            "Sort",
        ),
    ] {
        let source = format!(
            "component Main {{\n state on = false\n state city = \"Oslo\"\n state guests = 2\n Column {{ {view} }}\n}}\n{APP}\n"
        );
        let output = build(&source);
        assert!(output.empty.is_empty(), "{view}: {:?}", output.empty);
        assert!(page(&output, "index.html").contains(words), "{view}");
        // And no script that measures a text comes along.
        if let Some(script) = output.text("app.js") {
            assert!(!script.contains("loadingdone"), "{view}");
        }
    }
}

/// A text that a program measures itself still needs a browser.
#[test]
fn a_measured_text_waits_for_the_script() {
    let source = format!(
        "component Main {{ Text(\"Oslo\", min_width: font.body.longest_word(\"Oslo\")) }}\n{APP}\n"
    );
    let output = build(&source);
    assert!(!output.empty.is_empty());
    let script = output.text("app.js").expect("a script");
    assert!(script.contains("loadingdone"));
}

/// Who copies a title doesn't get the words that keep its place wide enough.
#[test]
fn text_that_nobody_sees_is_not_copied() {
    for (opacity, is_kept_out) in [("0%", true), ("50%", false)] {
        let html = only(&format!(
            "component Main {{ Column {{\n Text(\"a\", opacity: {opacity})\n Text(\"b\")\n}} }}"
        ));
        assert_eq!(
            html.contains("-webkit-user-select:none"),
            is_kept_out,
            "{html}"
        );
    }
}

/// A component that is as wide as the window knows its width from the start, whatever is above and below it.
#[test]
fn what_is_as_wide_as_the_window_needs_no_script() {
    let asks = "component Wide { Column(width: .fill) { if self.width >= 800px { \"rice\" } else { \"beans\" } } }";
    let wide = |view: &str, more: &str| {
        let html = only(&format!("{asks}\n{more}\ncomponent Main {{ {view} }}"));
        assert!(!html.contains("beans"), "{html}");
        html.contains("rice")
    };
    for view in [
        "Wide()",
        "Column(width: .fill) { Text(\"above\"); Wide() }",
        "Column(width: .fill, height: .fill) { Box(width: .fill) { Wide() }; Wide(fill: true) }",
    ] {
        assert!(wide(view, ""), "{view}");
    }
    let around = "component Around { property children: View\n Column(width: .fill) { children } }";
    assert!(wide("Around { Wide() }", around));
    for view in [
        "Row(width: .fill) { Wide(); Text(\"beside\") }",
        "Column { Wide() }",
        "Column(width: .fill, pad: 8px) { Wide() }",
        "Column(width: .fill, max_width: 900px) { Wide() }",
        "Column(width: .fill, border: color.line) { Wide() }",
        "Column(width: .fill) { Wide(width: 200px) }",
        "Column(width: .fill) { Wide(); Row(width: .fill) { Wide(); Text(\"beside\") } }",
    ] {
        assert!(!wide(view, ""), "{view}");
    }

    // The sidebar is there with something below it.
    let source = "component Main {
  Column(width: .fill, height: .fill) {
    SidebarLayout(title: \"Studio\", fill: true, navigation: NavItem(\"Projects\", href: \"/\")) { \"None yet\" }
    Text(\"Playing\")
  }
}
import std.ui.{NavItem, SidebarLayout}";
    assert!(only(source).contains("Projects"));

    // On a route, the router tells where it is.
    for (main, is_wide) in [("Router()", true), ("Box(pad: 8px) { Router() }", false)] {
        let output = build(&format!(
            "{asks}\napp Places {{\n route \"/\" => Wide()\n window Main {{ {main} }}\n}}"
        ));
        assert_eq!(
            page(&output, "index.html").contains("rice"),
            is_wide,
            "{main}"
        );
    }
}

/// Colors of the theme are known for a light device and for a dark one, and so is what is mixed from them.
#[test]
fn mixed_colors_need_no_script() {
    for view in [
        "Row(background: (if on { color.accent_soft } else { color.fill }).covered(color.hover), on click => on = !on) { \"Photos\" }",
        "Tree(label: \"Folders\", items: [TreeItem(\"photos\", \"Photos\")], on select(id) => on = !on)",
    ] {
        let output = build(&format!(
            "component Main {{\n state on = false\n Column {{ {view} }}\n}}\n{APP}\n"
        ));
        assert!(output.empty.is_empty(), "{view}: {:?}", output.empty);
        assert!(page(&output, "index.html").contains("Photos"), "{view}");
    }
}
