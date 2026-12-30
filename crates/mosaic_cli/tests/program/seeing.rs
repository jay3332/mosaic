//! Commands that show a program: `tree`.

use std::path::Path;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

const ROW: &str = "\
export component PersonRow {
  property name: string
  event invite()
  Row(pad: 16px, gap: 12px, align: .center) {
    Text(name, fill: true)
    Button(\"Invite\", on click => invite())
  }
}
component Broken {
  property count: int = 0
  Text(\"${10 / count}\")
}
import std.ui.{Button}
";

/// The words of a tree without places and sizes, which depend on fonts.
fn words(tree: &str) -> String {
    let is_place = |word: &str| {
        let is_number = |part: &str| part.parse::<f32>().is_ok();
        word.split_once([',', 'x'])
            .is_some_and(|(a, b)| is_number(a) && is_number(b))
    };
    let lines = tree.lines().map(|line| {
        let words = line.split(' ').filter(|word| !is_place(word));
        words.collect::<Vec<_>>().join(" ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_tree_is_short() {
    let folder = Folder::package(ROW);
    let text = folder.run(&["tree", "PersonRow"]).ended(0);
    let expected = "\
PersonRow
  Row pad 16 gap 12
    Text \"Ana de Vries\"
    Button button \"Invite\"  on click
problems: none
made up: name = \"Ana de Vries\"";
    assert_eq!(words(&text), expected);
    // The same in every way to say it, and every time.
    for what in ["src/main.mos", "src/main.mos:PersonRow"] {
        assert_eq!(folder.run(&["tree", what]).ended(0), text);
    }
    let given = folder.run(&["tree", "PersonRow", "--props", "{\"name\": \"Bo\"}"]);
    let given = given.ended(0);
    assert!(
        given.contains("Text \"Bo\"") && !given.contains("made up"),
        "{given}"
    );
    let places = folder.run(&["tree", "PersonRow", "--source"]).ended(0);
    assert!(
        places.contains("  on click  at src/main.mos:6:5\n"),
        "{places}"
    );
}

/// Things have no box in the window, so a line says which they are and what is in them.
#[test]
fn a_tree_has_things_in_space() {
    let program = "import std.scene3d.{Group, Mesh, Scene3D}\n\nexport component Tower {\n  Scene3D(\"A tower\", height: 200px) {\n    Group(at: float3(0, 1, 0)) {\n      for i in 0..<2 { Mesh(.box(1, 1, 1), id: \"floor $i\") }\n    }\n  }\n}\nimport std.num.{float3}\n";
    let folder = Folder::package(program);
    let text = folder.run(&["tree", "Tower"]).ended(0);
    let expected = "\
Tower
  Scene3D image \"A tower\"
    Group in space
      Mesh #floor 0 in space
      Mesh #floor 1 in space
problems: none";
    assert_eq!(words(&text), expected);
    // Whoever can turn it can do so with the keyboard too.
    let turned = program
        .replace(
            "export component Tower {",
            "export component Tower {\n  state camera = Camera()",
        )
        .replace("height: 200px", "camera: bind camera, height: 200px")
        .replace("{Group", "{Camera, Group");
    let folder = Folder::package(&turned);
    let text = folder.run(&["tree", "Tower"]).ended(0);
    assert!(
        text.contains("slider \"Turn\"") && text.contains("problems: none"),
        "{text}"
    );
}

#[test]
fn several_at_once() {
    let folder = Folder::package(ROW);
    let options = [
        "tree",
        "PersonRow",
        "--size",
        "300,600x200",
        "--dark",
        "both",
    ];
    let text = folder.run(&options).ended(0);
    let headings: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("PersonRow"))
        .collect();
    assert_eq!(headings.len(), 4, "{text}");
    assert!(headings[1] == "PersonRow 600x200", "{text}");
    assert!(
        headings[3] == "PersonRow 600x200, dark: the same as PersonRow 600x200",
        "{text}"
    );
    assert_eq!(text.matches("made up").count(), 1, "{text}");
    // An option that is there twice has both.
    let options = [
        "tree",
        "PersonRow",
        "--size",
        "300",
        "--size",
        "600x200",
        "--dark",
        "both",
    ];
    assert_eq!(folder.run(&options).ended(0), text);
}

#[test]
fn for_programs() {
    let folder = Folder::package(ROW);
    let json = folder
        .run(&["tree", "--json", "PersonRow", "--size", "300x100"])
        .json(0);
    let view = &json.at("views").and_then(Json::as_arr).unwrap()[0];
    let text = |json: &Json, name: &str| json.at(name).and_then(Json::as_str).map(str::to_owned);
    assert_eq!(text(view, "name").as_deref(), Some("PersonRow"));
    let row = &view.at("tree").and_then(Json::as_arr).unwrap()[0];
    assert_eq!(text(row, "name").as_deref(), Some("Row"));
    assert_eq!(row.at("width").and_then(Json::as_i64), Some(300));
    let button = &row.at("inside").and_then(Json::as_arr).unwrap()[1];
    assert_eq!(text(button, "label").as_deref(), Some("Invite"));
    assert_eq!(text(button, "source").as_deref(), Some("src/main.mos:6:5"));
    assert_eq!(
        view.at("made_up")
            .and_then(|all| text(all, "name"))
            .as_deref(),
        Some("\"Ana de Vries\"")
    );
}

#[test]
fn what_is_wrong() {
    let folder = Folder::package(ROW);
    // The program stops.
    let text = folder.run(&["tree", "Broken"]).ended(1);
    assert!(
        text.contains("error[int.") && text.contains("--> src/main.mos:11:"),
        "{text}"
    );
    let json = folder.run(&["tree", "Broken", "--json"]).json(1);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(false));
    assert!(
        json.at("views").and_then(Json::as_arr).unwrap()[0]
            .at("stopped")
            .is_some()
    );
    // Nothing to show.
    let text = folder.run(&["tree", "PersonRo"]).ended(2);
    assert_eq!(
        text,
        "error: small has no component `PersonRo`\n  Is it `PersonRow`?\n"
    );
    let text = folder.run(&["tree", "/people"]).ended(2);
    assert!(text.contains("has no `app`"), "{text}");
    folder.run(&["tree", "nothing.mos"]).ended(2);
    // Options.
    let text = folder
        .run(&["tree", "PersonRow", "--size", "wide"])
        .ended(2);
    assert!(text.contains("`size` can't be `wide`"), "{text}");
    let text = folder.run(&["tree", "PersonRow", "--dark=bot"]).ended(2);
    assert!(text.contains("`both`"), "{text}");
    let json = folder
        .run(&["tree", "PersonRow", "--json", "--props", "3"])
        .json(2);
    assert!(json.at("error").is_some());
}

/// A program with errors isn't run, but only those count that have to do with what is shown.
#[test]
fn errors_are_those_of_check() {
    let folder = Folder::package(ROW);
    folder.write(
        "src/other.mos",
        "export component Other { Text(1 + \"\") }\n",
    );
    let text = folder.run(&["tree", "PersonRow"]).ended(0);
    assert!(
        text.ends_with("left out for their errors: src/other.mos\n"),
        "{text}"
    );
    let tree = folder.run(&["tree", "Other"]).ended(1);
    assert_eq!(tree, folder.run(&["check"]).ended(1));
    let json = folder.run(&["tree", "Other", "--json"]).json(1);
    assert_eq!(json, folder.run(&["check", "--json"]).json(1));
}

/// What a program needs besides itself to be shown, and why it can't be yet.
const SPECIAL: [(&str, &[&str], i32); 3] = [
    ("checkout.mos", &["--with", "payments=Bank"], 0),
    // Only functions for the graphics card.
    ("kernels.mos", &[], 2),
    // It needs functions in C, which a stage never runs.
    ("sqlime", &[], 1),
];

#[test]
fn every_example() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut all = Vec::new();
    for folder in [
        examples.clone(),
        examples.join("apps"),
        examples.join("ports"),
    ] {
        let entries = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        all.extend(entries.filter(|path| {
            path.extension().is_some_and(|e| e == "mos") || path.join("mosaic.toml").exists()
        }));
    }
    assert!(all.len() > 25, "{all:?}");
    all.sort();
    let folder = Folder::new(&[("mosaic.toml", MANIFEST)]);
    let (count, mut wrong) = (all.len(), 0);
    for path in all {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let special = SPECIAL.iter().find(|(special, ..)| *special == name);
        let (options, code) = special.map_or((&[][..], 0), |(_, options, code)| (*options, *code));
        let path = path.to_string_lossy();
        let words: Vec<&str> = ["tree", &path]
            .into_iter()
            .chain(options.iter().copied())
            .collect();
        let ran = folder.run(&words);
        if ran.code == Some(1) && code == 0 {
            // Then the checker reports mistakes in it, in another order: those of the file that is shown come first.
            let checked = folder.run(&["check", &path]).ended(1);
            let count = |text: &str| {
                text.lines()
                    .rev()
                    .find(|l| l.contains(" error"))
                    .map(str::to_owned)
            };
            assert_eq!(count(&ran.out), count(&checked), "{name}");
            wrong += 1;
            continue;
        }
        let text = ran.ended(code);
        if code == 0 {
            // More than one view, and all of them have places, except what a `layout` leaves out because it can't be seen.
            let is_seen = |line: &str| !line.contains("not placed") || line.contains("opacity 0");
            assert!(
                text.lines().count() > 3 && text.lines().all(is_seen),
                "{name}:\n{text}"
            );
        }
    }
    assert!(wrong * 3 < count, "{wrong} of {count} have mistakes");
}

#[test]
fn what_can_come_next() {
    let folder = Folder::package(ROW);
    let complete = |words: &[&str]| {
        let all: Vec<&str> = ["__complete", "tree"]
            .into_iter()
            .chain(words.iter().copied())
            .collect();
        let text = folder.run(&all).ended(0);
        let words = text
            .lines()
            .map(|line| line.split('\t').next().unwrap_or_default().to_owned());
        words.collect::<Vec<_>>()
    };
    assert_eq!(complete(&["Per"]), ["PersonRow", "\u{1}files"]);
    assert_eq!(complete(&["--dark", "bo"]), ["both", "\u{1}files"]);
    assert_eq!(complete(&["--dark", "Per"]), ["PersonRow", "\u{1}files"]);
    assert_eq!(complete(&["--size", "390,8"]), ["390,820x1180"]);
    assert!(complete(&["--theme", ""]).contains(&"Base".to_owned()));
}

const ROW_TESTS: &str = "\
import main.{PersonRow}

component People {
  property names: List<string>
  Column {
    \"All people\"
    for name in names key name { PersonRow(name: name, on invite { }) }
  }
}
test \"shows two people\" {
  let view = render People(names: [\"Ana\", \"Bo\"]) at (300px, 200px)
}
test \"shows three people\" {
  let view = render People(names: [\"Ana\", \"Bo\", \"Cy\"]) at (300px, 200px)
  expect view.find_all(.button).count == 2
}
test \"shows nobody\" { expect 1 == 1 }
";

/// A test is a sample: its end can be seen as a tree and as a picture, and so can the place where it fails.
#[test]
fn what_a_test_shows() {
    let folder = Folder::package(ROW);
    folder.write("src/row_test.mos", ROW_TESTS);
    let text = folder.run(&["tree", "--test", "two people"]).ended(0);
    for part in ["\"shows two people\"", "300x200", "All people", "Ana", "Bo"] {
        assert!(text.contains(part), "{part:?} isn't in\n{text}");
    }
    let text = folder.run(&["tree", "PersonRow", "--test", "two people"]);
    let text = text.ended(0);
    assert!(
        text.contains("Ana") && !text.contains("Bo") && !text.contains("All people"),
        "{text}"
    );
    let options = ["--test", "three", "-o", "three.png"];
    let ran = folder.run(&[&["render"], &options[..]].concat());
    let text = ran.ended(1);
    assert!(
        text.contains("the test fails here: this isn't true"),
        "{text}"
    );
    assert!(text.contains("left: 3, right: 2"), "{text}");
    assert!(folder.path().join("three.png").exists());
    // The words around the name of a test don't belong into the name of a file.
    let json = folder
        .run(&["render", "PersonRow", "--test", "two", "--json"])
        .json(0);
    let picture = &json.at("pictures").and_then(Json::as_arr).unwrap()[0];
    let path = picture.at("path").and_then(Json::as_str);
    assert_eq!(path, Some(".mosaic/PersonRow-shows-two-people.png"));
    let text = folder.run(&["tree", "--test", "shows"]).ended(2);
    assert!(text.contains("several tests of"), "{text}");
    let text = folder.run(&["tree", "--test", "shows too people"]).ended(2);
    assert!(text.contains("Is it `shows two people`?"), "{text}");
    let text = folder.run(&["tree", "--test", "nobody"]).ended(2);
    assert!(text.contains("has nothing on the screen"), "{text}");
    let text = folder.run(&["tree", "--live", "--test", "nobody"]).ended(2);
    assert!(text.contains("a test runs by itself"), "{text}");
}
