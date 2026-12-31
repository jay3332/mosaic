//! Tests of `mosaic diff`, with repositories of their own.

use std::path::Path;
use std::process::Command;

use mosaic_base::json::Json;

use super::{Diff, Difference, How, Options, Thing, What, When};
use crate::answer::{Answer, Exit};
use crate::stage::Refusal;
use crate::testing::TestFolder;
use crate::workspace::Workspace;

fn git(folder: &Path, arguments: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(arguments)
        .output()
        .expect("git");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn commit(folder: &TestFolder, message: &str) {
    git(folder.path(), &["add", "-A"]);
    git(folder.path(), &["commit", "-q", "-m", message]);
}

/// A repository with a package of one module, in one commit.
fn repository(main: &str) -> TestFolder {
    let folder = TestFolder::package(main);
    git(folder.path(), &["init", "-q", "-b", "main"]);
    commit(&folder, "The first one");
    folder
}

fn diff(folder: &TestFolder) -> Diff {
    diff_with(folder, &Options::default()).unwrap_or_else(|why| panic!("{why:?}"))
}

fn diff_with(folder: &TestFolder, options: &Options) -> Result<Diff, Refusal> {
    let workspace = Workspace::open(folder.path()).expect("a package");
    Diff::of(&workspace, options)
}

/// What is different after a change of one text in the module.
fn after(main: &str, from: &str, to: &str) -> Diff {
    let folder = repository(main);
    assert!(main.contains(from), "{from}");
    folder.write("src/main.mos", main.replace(from, to));
    diff(&folder)
}

fn thing<'a>(diff: &'a Diff, name: &str) -> &'a Thing {
    let mut things = diff.things.iter();
    things
        .find(|thing| thing.name == name)
        .unwrap_or_else(|| panic!("no {name} in {}", diff.text(Default::default())))
}

/// All lines about what people notice, without places.
fn lines(thing: &Thing) -> Vec<String> {
    let line = |difference: &Difference| {
        let changed = |text: &Option<String>| text.as_deref().unwrap_or("nothing").to_owned();
        let (from, to) = (changed(&difference.from), changed(&difference.to));
        let what = [&difference.view, difference.what.name(), &difference.name].join(" ");
        format!("{} {from} → {to}", what.trim())
    };
    thing.differences.iter().map(line).collect()
}

const CARDS: &str = "\
theme Look: Base { look { accent_hue = 200.0 } }
app Cards {
  title = \"Cards\"
  theme = Look
  window Main { Page() }
}
component Page {
  state open = false
  Column(gap: 8px) {
    Card(name: \"One\")
    Card(name: \"Two\")
    Button(\"More\", on click => open = true)
    if open { Text(\"More of them\") }
  }
}
component Card {
  property name: string
  Row(pad: 12px, background: color.surface) { Text(name) }
}
component Mark { Box(width: 20px, height: 20px, background: color.accent) }
import std.ui.{Base, Button}
";

#[test]
fn what_nobody_has_changed_comes_first() {
    let diff = after(CARDS, "accent_hue = 200.0", "accent_hue = 20.0");
    let mark = thing(&diff, "Mark");
    assert_eq!(
        (mark.how, &mark.because_of[..]),
        (How::Accident, &["Look".to_owned()][..])
    );
    let line = &mark
        .differences
        .iter()
        .find(|difference| difference.name == "background")
        .expect("another accent");
    assert_eq!(line.what, What::Look);
    assert!(
        line.place
            .as_deref()
            .is_some_and(|place| place.ends_with("src/main.mos:20:18"))
    );
    // The theme itself was changed, and comes after everything that is because of it.
    assert_eq!(
        diff.things.last().map(|thing| (&*thing.name, thing.how)),
        Some(("Look", How::Changed))
    );
    let text = diff.text(Default::default());
    assert!(
        text.contains("different, though nobody has changed them\n"),
        "{text}"
    );
    assert!(
        text.contains("`look.accent_hue = 200.0` is `look.accent_hue = 20.0` now"),
        "{text}"
    );
    assert_eq!(diff.exit(), Exit::Fine);
}

#[test]
fn a_component_in_another_one_is_told_once() {
    let diff = after(CARDS, "pad: 12px", "pad: 16px");
    let card = thing(&diff, "Card");
    assert_eq!(card.how, How::Changed);
    assert_eq!(
        lines(card),
        ["Row look pad 12px → 16px", "size height 48px → 56px"]
    );
    assert_eq!(card.seen_in, ["Cards", "Page"]);
    assert_eq!(diff.things.len(), 1, "{}", diff.text(Default::default()));
    assert_eq!(diff.same, 1);
}

#[test]
fn what_people_can_do_is_tried() {
    let diff = after(CARDS, "Text(\"More of them\")", "Text(\"All of them\")");
    let page = thing(&diff, "Page");
    assert_eq!(
        lines(page),
        ["Text \"All of them\" words text \"More of them\" → \"All of them\""]
    );
    assert_eq!(
        page.differences[0].seen,
        [When::After("click button \"More\"".to_owned())]
    );

    let diff = after(CARDS, "on click => open = true", "on click => open = false");
    assert_eq!(
        lines(thing(&diff, "Page"))[0],
        "Text \"More of them\" view  → nothing"
    );

    let sends = "component Choice {\n  event choose(at: int)\n  Button(\"Second\", on click => choose(1))\n}\nimport std.ui.{Button}\n";
    let diff = after(sends, "choose(1)", "choose(2)");
    assert_eq!(
        lines(thing(&diff, "Choice")),
        ["sends sends choose(1) → choose(2)"]
    );
}

#[test]
fn other_values_of_properties_are_tried() {
    let main = "\
enum Tone { case calm, case loud }
component Note {
  property busy: bool = false
  property tone: Tone = .calm
  property hint: string? = none
  Column {
    Text(if busy { \"Wait\" } else { \"Ready\" })
    if tone == .loud { Text(\"Loud\") }
    if let hint = hint { Text(\"Hint: $hint\") }
  }
}
";
    let seen = |from: &str, to: &str| {
        let diff = after(main, from, to);
        thing(&diff, "Note")
            .differences
            .iter()
            .map(|one| one.seen.clone())
            .collect::<Vec<_>>()
    };
    let with = |name: &str, value: &str| {
        vec![vec![When::With {
            name: name.into(),
            value: value.into(),
        }]]
    };
    assert_eq!(seen("\"Wait\"", "\"Busy\""), with("busy", "true"));
    assert_eq!(seen("\"Loud\"", "\"Noisy\""), with("tone", "\"loud\""));
    assert_eq!(seen("\"Hint: ", "\"By the way: ").len(), 1);
}

#[test]
fn another_number_of_a_case_breaks_what_was_saved() {
    let main = "\
export enum Kind: uint8 { case hello = 1, case bye = 2 }
export func same(kind: Kind) -> Kind = kind
";
    let changes = |from: &str, to: &str| {
        let diff = after(main, from, to);
        let changes = thing(&diff, "Kind").changes.iter();
        let text = |text: &Option<String>| text.clone().unwrap_or_default();
        changes
            .map(|change| (text(&change.from), text(&change.to), change.breaks))
            .collect::<Vec<_>>()
    };
    let one = |from: &str, to: &str| vec![(from.to_owned(), to.to_owned(), true)];
    assert_eq!(changes("bye = 2", "bye = 3"), one("bye = 2", "bye = 3"));
    assert_eq!(
        changes("bye = 2 }", "bye = 2, case data = 3 }"),
        one("", "data = 3")
    );
}

#[test]
fn where_something_is_seen() {
    let main = "\
component Bar {
  Row(background: if dark { raw #101010 } else { raw #f0f0f0 }, height: if self.width < 500px { 40px } else { 60px }, width: .fill) {}
}
";
    let diff = after(main, "raw #101010", "raw #202020");
    let bar = thing(&diff, "Bar");
    assert_eq!(lines(bar), ["Row look background #101010 → #202020"]);
    let window = |width: u32, dark: bool| When::Window { width, dark };
    assert_eq!(
        bar.differences[0].seen,
        [window(390, true), window(768, true), window(1280, true)]
    );
    assert!(
        diff.text(Default::default())
            .contains("Row background #101010 → #202020, in the dark  ")
    );

    let diff = after(main, "40px", "50px");
    let bar = thing(&diff, "Bar");
    assert_eq!(
        lines(bar),
        ["Row look height 40px → 50px", "size height 40px → 50px"]
    );
    assert_eq!(
        bar.differences[0].seen,
        [window(390, false), window(390, true)]
    );
    assert!(
        diff.text(Default::default())
            .contains("height 40px → 50px, at 390px")
    );
}

#[test]
fn views_that_are_new_gone_and_moved() {
    let main = "\
component List {
  Column(gap: 4px) {
    Text(\"One\")
    Text(\"Two\", id: \"two\")
    Row { Text(\"Three\") }
    Button(\"Go\", on click {})
  }
}
import std.ui.{Button, Card}
";
    let one = |from: &str, to: &str| lines(thing(&after(main, from, to), "List"));
    assert_eq!(
        one("    Text(\"One\")\n", ""),
        ["Text \"One\" view  → nothing", "size height 120px → 92px"]
    );
    // What is in it was there before.
    assert_eq!(
        one(
            "Text(\"Two\", id: \"two\")",
            "Card { Text(\"Two\", id: \"two\") }"
        )[0],
        "Card view nothing → "
    );
    assert_eq!(
        one(
            "Button(\"Go\", on click {})",
            "Button(\"Go\", disabled: true, on click {})"
        ),
        ["button \"Go\" words states  → disabled"]
    );
    assert_eq!(
        one("Row { Text", "Column { Text"),
        ["Column view made with Row → Column"]
    );
}

#[test]
fn rows_of_a_list_are_told_together() {
    let main =
        "component Rows {\n  Column {\n    for i in 0..<4 { Text(\"Row $i\", pad: 2px) }\n  }\n}\n";
    let padded = after(main, "pad: 2px", "pad: 3px");
    let differences = &thing(&padded, "Rows").differences;
    assert_eq!(
        (differences[0].name.as_str(), differences[0].views),
        ("pad", 4)
    );
    assert!(
        padded
            .text(Default::default())
            .contains("Text \"Row 0\" and 3 more like it pad 2px → 3px")
    );
    let named = after(main, "Row $i", "Line $i");
    assert_eq!(thing(&named, "Rows").differences[0].views, 4);
    let longer = after(main, "0..<4", "0..<6");
    assert_eq!(
        (
            &*thing(&longer, "Rows").differences[0].view,
            thing(&longer, "Rows").differences[0].views
        ),
        ("Text \"Row 4\"", 2)
    );
}

#[test]
fn a_picture_says_what_no_property_does() {
    let main = "component Photo {\n  Column { Text(\"A\"); Image(asset(\"dot.png\"), label: \"A dot\", width: 20px, height: 20px) }\n}\n";
    let dot = |color: [u8; 4]| {
        let mut picture = mosaic_paint::Pixmap::new(2, 2);
        picture.pixels_mut().fill(u32::from_ne_bytes(color));
        mosaic_paint::png::encode(&picture)
    };
    let folder = TestFolder::package(main);
    folder.write("dot.png", dot([255, 0, 0, 255]));
    git(folder.path(), &["init", "-q", "-b", "main"]);
    commit(&folder, "A red dot");
    folder.write("dot.png", dot([0, 0, 255, 255]));
    let diff = diff(&folder);
    let photo = thing(&diff, "Photo");
    assert_eq!(
        (photo.how, lines(photo)),
        (
            How::Accident,
            vec!["image \"A dot\" picture picture nothing → nothing".to_owned()]
        )
    );
}

#[test]
fn a_function_for_each_pixel() {
    let main = "component Sky {\n  Column { Text(\"Sky\"); Air(width: 40px, height: 40px) }\n}\ndraw Air() {\n  func pixel(at: Point, size: Size) -> Color {\n    return #2244aa\n  }\n}\nimport std.drawing.{Point, Size}\n";
    let diff = after(main, "#2244aa", "#aa4422");
    let sky = thing(&diff, "Sky");
    assert_eq!(
        (sky.how, &sky.because_of[..]),
        (How::Accident, &["Air".to_owned()][..])
    );
    let text = diff.text(Default::default());
    assert!(text.contains(" looks different"), "{text}");
    assert!(
        text.contains("not compared: problems of Sky but for 390px, because "),
        "{text}"
    );
}

#[test]
fn a_timer_with_another_time() {
    let main = "component Hint {\n  consume clock\n  state shown = false\n  Text(if shown { \"Now\" } else { \"Soon\" })\n  mount {\n    await clock.sleep(300ms)\n    shown = true\n  }\n}\n";
    let diff = after(main, "300ms", "500ms");
    assert_eq!(
        lines(thing(&diff, "Hint")),
        ["action wait 300ms → wait 500ms"]
    );
}

#[test]
fn the_interface_of_a_component() {
    let main = "\
export component Tag {
  property name: string
  property loud: bool = false
  property size: int = 1
  event close()
  Row { Text(name); IconButton(icon: .x, label: \"Close\", on click => close()) }
}
export func twice(of: int) -> int = of * 2
func half(of: int) -> int = of / 2
export struct Point { x: int, y: int = twice(of: half(of: 2)) }
export component Old { Text(\"Old\") }
import std.ui.{IconButton}
";
    let folder = repository(main);
    let new = main
        .replace(
            "  property loud: bool = false\n",
            "  property tone: string\n",
        )
        .replace("size: int = 1", "size: int = 2")
        .replace("event close()", "event close()\n  event open?()")
        .replace("func twice(of: int)", "func twice(number: int)")
        .replace(
            "func half(of: int) -> int = of / 2",
            "func half(of: int) -> int = of / 3",
        )
        .replace("of * 2", "number * 2")
        .replace("twice(of:", "twice(number:")
        .replace("component Old", "component Young");
    folder.write("src/main.mos", new);
    let diff = diff(&folder);
    let changes: Vec<_> = thing(&diff, "Tag")
        .changes
        .iter()
        .map(|change| (change.from.as_deref(), change.to.as_deref(), change.breaks))
        .collect();
    assert_eq!(
        changes,
        [
            (Some("loud: bool = false"), None, true),
            (Some("size: int = 1"), Some("size: int = 2"), false),
            (None, Some("tone: string"), true),
            (None, Some("on open?()"), false),
        ]
    );
    assert!(thing(&diff, "twice").breaks());
    assert_eq!(
        (thing(&diff, "Old").how, thing(&diff, "Young").how),
        (How::Gone, How::New)
    );
    assert!(
        diff.others.contains(&"half".to_owned()),
        "{:?}",
        diff.others
    );
    // What breaks somebody comes before what is new.
    let order: Vec<&str> = diff
        .things
        .iter()
        .map(|thing| thing.name.as_str())
        .collect();
    let at = |name: &str| order.iter().position(|other| *other == name);
    assert!(
        at("Tag") < at("Young") && at("Old") < at("Young"),
        "{order:?}"
    );
}

#[test]
fn what_stops_now_is_a_problem() {
    let main = "\
component Pages {
  state at = 0
  let names = [\"One\", \"Two\"]
  Button(names[at], on click => at = 1)
}
import std.ui.{Button}
";
    let diff = after(main, "at = 1)", "at = 2)");
    let pages = thing(&diff, "Pages");
    assert_eq!(pages.differences[0].what, What::Stop, "{:?}", lines(pages));
    assert_eq!(
        pages.differences[0].seen,
        [When::After("click button \"One\"".to_owned())]
    );
    assert_eq!(diff.exit(), Exit::Problem);
    assert_eq!(diff.json().get("ok"), Some(&Json::Bool(false)));
}

#[test]
fn a_spec_that_promises_less_is_a_problem() {
    let main = "\
component Price {
  property amount: int
  Text(\"$amount\")
  spec {
    given amount >= 0 && amount < 1000
    assert fits(self)
  }
}
import std.test.{fits}
";
    let folder = repository(main);
    folder.write("src/main.mos", main.replace("amount < 1000", "amount < 10"));
    let first = diff(&folder);
    assert_eq!(first.exit(), Exit::Problem);
    let [weaker] = &first.weaker[..] else {
        panic!("{:?}", first.weaker)
    };
    assert_eq!(weaker.name, "Price");
    assert!(
        weaker.lost[0].0.contains("amount < 10"),
        "{:?}",
        weaker.lost
    );
    folder.write(
        "src/main.mos",
        main.replace(
            "assert fits(self)\n",
            "assert fits(self)\n    assert amount >= 0\n",
        ),
    );
    assert_eq!(diff(&folder).exit(), Exit::Fine);
}

#[test]
fn a_warning_that_is_allowed_now() {
    let main = "\
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { \"new $name\" }
component Page {
  Column {
    @allow(call.unnamed, \"was here\")
    Text(save(\"a\", true))
    // More.
  }
}
";
    let folder = repository(main);
    let more = "@allow(call.unnamed, \"is new\")\n    Text(save(\"b\", true))";
    folder.write(
        "src/main.mos",
        format!("// Moved.\n{}", main.replace("// More.", more)),
    );
    let diff = diff(&folder);
    let [one] = &diff.allowed[..] else {
        panic!("{:?}", diff.allowed)
    };
    assert_eq!((&*one.code, &*one.reason), ("call.unnamed", "is new"));
    assert!(one.place.ends_with("src/main.mos:7:5"), "{}", one.place);
    assert_eq!(diff.exit(), Exit::Fine);
    let text = diff.text(Default::default());
    assert!(text.contains("warnings that are allowed now\n"), "{text}");
}

#[test]
fn another_text_that_does_the_same() {
    let folder = repository(CARDS);
    folder.write(
        "src/main.mos",
        CARDS.replace(
            "component Card {\n",
            "/// One of them.\ncomponent Card {\n\n",
        ),
    );
    let same = diff(&folder);
    assert!(same.things.is_empty() && same.others.is_empty(), "{same:?}");
    assert_eq!((same.same, same.size), (3, None));
    assert_eq!(same.commit.title, "The first one");
    assert!(
        same.text(Default::default())
            .ends_with("nothing behaves differently: 3 components as before\n")
    );

    // A module can have another name and place.
    folder.write(
        "src/main.mos",
        CARDS.replace(
            "component Mark { Box(width: 20px, height: 20px, background: color.accent) }\n",
            "",
        ),
    );
    folder.write(
        "src/marks.mos",
        "component Mark { Box(width: 20px, height: 20px, background: color.accent) }\nimport std.ui.{Base}\n",
    );
    let moved = diff(&folder);
    assert!(
        moved.things.is_empty(),
        "{}",
        moved.text(Default::default())
    );
}

#[test]
fn what_the_older_version_is() {
    let folder = repository(CARDS);
    folder.write("src/main.mos", CARDS.replace("pad: 12px", "pad: 16px"));
    commit(&folder, "More room\n\nWith more about it.");
    git(folder.path(), &["tag", "v1.0.0"]);
    let since = |name: &str| {
        diff_with(
            &folder,
            &Options {
                since: name.to_owned(),
                component: None,
                ..Options::default()
            },
        )
    };
    assert!(since("HEAD").expect("a commit").things.is_empty());
    let older = since("HEAD~1").expect("a commit");
    assert_eq!(
        (older.things.len(), &*older.commit.title),
        (1, "The first one")
    );
    assert_eq!(since("v1.0.0").expect("a tag").commit.title, "More room");

    let said = |name: &str| match since(name) {
        Err(Refusal::Failure(failure)) => (failure.message, failure.hints.join("\n")),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        said("v1.0.1"),
        (
            "there is no commit `v1.0.1` here".into(),
            "Is it `v1.0.0`?".into()
        )
    );
    // It is a name, whatever it looks like.
    assert_eq!(said("--all").0, "there is no commit `--all` here");

    folder.write("src/new.mos", "component New { Text(\"New\") }\n");
    let workspace = Workspace::open(&folder.join("src/new.mos")).expect("a package");
    assert_eq!(
        thing(
            &Diff::of(&workspace, &Options::default()).expect("a package"),
            "New"
        )
        .how,
        How::New
    );

    let outside = TestFolder::package(CARDS);
    match diff_with(&outside, &Options::default()) {
        Err(Refusal::Failure(failure)) => {
            assert_eq!(failure.message, "small isn't in a Git repository")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_package_inside_of_a_repository() {
    let manifest =
        |name: &str, more: &str| format!("name = \"{name}\"\nversion = \"1.0.0\"\n{more}");
    let folder = TestFolder::new(&[
        ("parts/mosaic.toml", &manifest("parts", "")),
        (
            "parts/src/tag.mos",
            "export component Tag { Row(pad: 4px) { Text(\"Tag\") } }\n",
        ),
        (
            "apps/shop/mosaic.toml",
            &manifest(
                "shop",
                "[dependencies]\nparts = { path = \"../../parts\" }\n",
            ),
        ),
        (
            "apps/shop/src/main.mos",
            "import parts.tag.{Tag}\ncomponent Shop { Tag() }\n",
        ),
        ("alone.mos", "component Alone { Text(\"Alone\") }\n"),
        ("notes/large.txt", "Not a part of any package."),
    ]);
    git(folder.path(), &["init", "-q", "-b", "main"]);
    commit(&folder, "All of it");
    folder.write(
        "parts/src/tag.mos",
        "export component Tag { Row(pad: 6px) { Text(\"Tag\") } }\n",
    );
    let of = |place: &str| {
        let workspace = Workspace::open(&folder.join(place)).expect("a package");
        Diff::of(&workspace, &Options::default()).expect("both versions")
    };
    // It isn't a component of this package, so what it does here is told here.
    let shop = of("apps/shop");
    assert_eq!(
        (
            thing(&shop, "Shop").how,
            &thing(&shop, "Shop").because_of[..]
        ),
        (How::Accident, &["Tag".to_owned()][..])
    );
    assert_eq!(thing(&of("parts"), "Tag").how, How::Changed);
    assert!(of("alone.mos").things.is_empty());
    folder.write("alone.mos", "component Alone { Text(\"Lonely\") }\n");
    assert_eq!(
        lines(thing(&of("alone.mos"), "Alone")),
        ["Text \"Lonely\" words text \"Alone\" → \"Lonely\""]
    );
}

#[test]
fn places_of_what_is_gone_are_those_in_the_repository() {
    let diff = after(CARDS, "    Button(\"More\", on click => open = true)\n", "");
    let page = thing(&diff, "Page");
    assert_eq!(lines(page)[0], "button \"More\" view  → nothing");
    assert!(
        page.differences[0]
            .place
            .as_deref()
            .is_some_and(|place| place.ends_with("src/main.mos:12:5"))
    );
    let text = diff.text(Default::default());
    assert!(!text.contains("mosaic-diff-"), "{text}");
}

#[test]
fn programs_with_errors() {
    let folder = repository("component One { Text(name) }\ncomponent Two { Text(\"Two\") }\n");
    folder.write(
        "src/main.mos",
        "component One { Text(\"One\") }\ncomponent Two { Text(\"Two\") }\n",
    );
    let fixed = diff(&folder);
    assert!(fixed.things.is_empty());
    let text = fixed.text(Default::default());
    let left_out = "\nnot compared: One, Two and the specs, because the older version has errors\n";
    assert!(text.contains(left_out), "{text}");
    let error = "src/main.mos:1:22: there is no name `name` here\nnothing was compared\n";
    assert!(text.ends_with(error), "{text}");
    folder.write("src/main.mos", "component One { Text(name) }\n");
    assert!(matches!(
        diff_with(&folder, &Options::default()),
        Err(Refusal::Errors(_))
    ));
}

#[test]
fn one_component_and_the_same_answer_every_time() {
    let folder = repository(CARDS);
    folder.write(
        "src/main.mos",
        CARDS
            .replace("pad: 12px", "pad: 16px")
            .replace("gap: 8px", "gap: 9px"),
    );
    let only = |name: &str| {
        diff_with(
            &folder,
            &Options {
                component: Some(name.to_owned()),
                ..Options::default()
            },
        )
    };
    let names = |diff: &Diff| {
        diff.things
            .iter()
            .map(|thing| thing.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&only("Page").expect("a component")), ["Page"]);
    assert_eq!(names(&only("Cards").expect("the app")), ["Cards"]);
    assert!(matches!(only("Pages"), Err(Refusal::Failure(_))));
    assert_eq!(
        diff(&folder).json().to_string(),
        diff(&folder).json().to_string()
    );
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let folder = repository(CARDS);
    std::os::unix::fs::symlink("/", folder.join("src/all")).expect("a link");
    commit(&folder, "A link");
    std::fs::remove_file(folder.join("src/all")).expect("a link");
    folder.write("src/main.mos", CARDS.replace("pad: 12px", "pad: 16px"));
    let workspace = Workspace::open(folder.path()).expect("a package");
    let before = super::Before::open(&workspace, "HEAD", None).expect("a commit");
    let place = before.workspace.package().folder.clone();
    assert!(
        place.join("src/main.mos").is_file()
            && std::fs::symlink_metadata(place.join("src/all")).is_err()
    );
    drop(before);
    assert!(!place.exists());
}
