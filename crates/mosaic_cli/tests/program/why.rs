//! `mosaic why`: what decides how a view looks.

use mosaic_base::json::Json;

use crate::common::Folder;

const LIST: &str = "\
component Entry {
  property name: string
  Row(gap: 8px, background: color.surface) { Text(name) }
}
component App {
  state names = [\"Milk\", \"Bread\"]
  Column(gap: 8px, pad: 16px) {
    for name in names key name {
      Entry(name: name, id: name, background: if name == \"Milk\" { color.accent } else { color.surface_raised })
    }
    Text(\"${names.count} things\", id: \"count\")
    Button(\"Clear\", on click => names = [])
  }
}
import std.ui.{Button}
";

/// The lines of an answer without its last one, which says where it was seen.
fn lines(answer: &str) -> Vec<&str> {
    let lines = answer.lines();
    lines.filter(|line| !line.starts_with("seen at ")).collect()
}

#[test]
fn says_what_decides() {
    let folder = Folder::package(LIST);
    let text = folder.run(&["why", "App", "#Milk", "background"]).ended(0);
    let lines = lines(&text);
    assert!(
        lines[0].starts_with("background of Entry #Milk is #"),
        "{text}"
    );
    let decides = "  decides  if name == \"Milk\" { color.accent } else { color.surface_rais…  argument of Entry, src/main.mos:9:47";
    assert_eq!(lines[1], decides, "{text}");
    assert!(
        lines[2].starts_with("  weaker   color.surface = #"),
        "{text}"
    );
    assert!(
        lines[2].ends_with("  root of Entry, src/main.mos:3:29"),
        "{text}"
    );
    assert_eq!(lines[3], "made from", "{text}");
    assert!(text.contains("\n  name = \"Milk\" "), "{text}");
    assert!(
        text.ends_with("\nseen at src/main.mos:9:7, App 390x164\n"),
        "{text}"
    );
    // A place in the source says as much: what to show, which view, and which property.
    let place = folder.run(&["why", "src/main.mos:9:47"]).ended(0);
    assert_eq!(place, text.trim_end().to_owned() + ", and 1 more like it\n");
    // A window and what is done in it count.
    let text = folder.run(&["why", "App", "#count", "width", "--size", "200"]);
    let text = text.ended(0);
    assert!(text.contains("\n  result     168px\n"), "{text}");
    let cleared = [
        "why",
        "App",
        "#count",
        "text",
        "--after",
        "click button \"Clear\"",
    ];
    let text = folder.run(&cleared).ended(0);
    assert!(
        text.starts_with("text of Text #count \"0 things\" is \"0 things\""),
        "{text}"
    );
}

#[test]
fn for_programs() {
    let folder = Folder::package(LIST);
    let words = ["why", "--json", "App", "#Milk", "background"];
    let json = folder.run(&words).json(0);
    let text = |json: &Json, name: &str| json.at(name).and_then(Json::as_str).map(str::to_owned);
    assert_eq!(text(&json, "view").as_deref(), Some("Entry #Milk"));
    assert_eq!(text(&json, "source").as_deref(), Some("src/main.mos:9:7"));
    let property = &json
        .at("properties")
        .and_then(Json::as_arr)
        .expect("a list")[0];
    assert_eq!(text(property, "name").as_deref(), Some("background"));
    let chain = property.at("chain").and_then(Json::as_arr).expect("a list");
    let found: Vec<_> = chain
        .iter()
        .map(|said| {
            ["counts", "kind", "from", "source"].map(|name| text(said, name).expect("a text"))
        })
        .collect();
    assert_eq!(
        found,
        [
            [
                "decides",
                "argument",
                "argument of Entry",
                "src/main.mos:9:47"
            ],
            ["weaker", "root", "root of Entry", "src/main.mos:3:29"],
        ]
    );
    let used = property
        .at("made_from")
        .and_then(Json::as_arr)
        .expect("a list");
    assert_eq!(text(&used[0], "name").as_deref(), Some("name"));

    let json = folder
        .run(&["why", "--json", "App", "#count", "width"])
        .json(0);
    let steps = json
        .at("properties")
        .and_then(Json::as_arr)
        .expect("a list")[0]
        .at("steps");
    let steps = steps.and_then(Json::as_arr).expect("steps");
    let last = steps.last().expect("a step");
    assert_eq!(text(last, "name").as_deref(), Some("result"));
    assert_eq!(last.at("size").and_then(Json::as_f64), Some(358.0));
}

#[test]
fn says_what_makes_views_update() {
    let folder = Folder::package(LIST);
    let words = ["why", "App", "--updates", "click button \"Clear\""];
    let text = folder.run(&words).ended(0);
    let expected = "\
click button \"Clear\"
  changed
    App.names  [\"Milk\", \"Bread\"] → []  App.on_click, src/main.mos:12:33
  updated";
    assert!(text.starts_with(expected), "{text}");
    assert!(
        text.contains("    App/Text  text   because of names, src/main.mos:11:10\n"),
        "{text}"
    );
    assert!(
        text.ends_with("  gone\n    Entry #Milk\n    Entry #Bread\n"),
        "{text}"
    );
    let json = folder.run(&["why", "App", "--json", "-u", "click button \"Clear\""]);
    let json = json.json(0);
    let step = &json.at("steps").and_then(Json::as_arr).expect("a list")[0];
    let changed = &step.at("changed").and_then(Json::as_arr).expect("a list")[0];
    assert_eq!(changed.at("to").and_then(Json::as_str), Some("[]"));

    // What can't be done is a problem of the program or of the question, and not of the tool.
    let text = folder.run(&["why", "App", "-u", "click #gone"]).ended(1);
    assert!(
        text.contains("  not done: nothing has the id `gone`"),
        "{text}"
    );
    let text = folder.run(&["why", "App", "#count", "-u", "click #count"]);
    assert!(text.ended(2).contains("`#count` is one word too many"));
}

#[test]
fn what_is_wrong() {
    let folder = Folder::package(LIST);
    for (words, expected) in [
        (&["why"][..], "needs a <what>"),
        (&["why", "App", "#Beer"], "nothing has the id `Beer`"),
        (
            &["why", "App", "#Milk", "backgruond"],
            "Is it `background`?",
        ),
        (
            &["why", "App", "#Milk", "width", "now"],
            "`now` is one word too many",
        ),
        (&["why", "src/main.mos:99"], "has only 14 lines"),
        (
            &[
                "why",
                "src/main.mos:3",
                "--props",
                "{}",
                "--size",
                "300,400",
            ],
            "one",
        ),
        (&["why", "App", "button \"Clean\""], "button \"Clear\""),
    ] {
        let text = folder.run(words).ended(2);
        assert!(text.contains(expected), "{words:?}: {text}");
    }
    // What isn't on the screen yet has a way to be there.
    folder.write(
        "src/main.mos",
        "component App {\n  state open = false\n  Column {\n    if open { Text(\"Hi\") }\n  }\n}\n",
    );
    let text = folder.run(&["why", "src/main.mos:4:15"]).ended(2);
    assert!(
        text.contains("isn't shown now") && text.contains("--after"),
        "{text}"
    );
    folder.write("src/main.mos", "component App { Text(1) }\n");
    let text = folder.run(&["why", "App"]).ended(1);
    assert!(text.contains("error["), "{text}");
}
