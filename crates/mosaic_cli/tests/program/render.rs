//! `mosaic render`. What is on the pictures is tested where they are painted.

use std::path::Path;

use mosaic_base::json::Json;

use crate::common::Folder;

const ROW: &str = "\
export component PersonRow {
  property name: string
  Row(pad: 16px, gap: 12px, align: .center) {
    Text(name, fill: true)
    Button(\"Invite\", on click {})
  }
}
component Broken {
  property count: int = 0
  Text(\"${10 / count}\")
}
";

/// The width and height that a PNG file says it has.
#[track_caller]
fn size(folder: &Folder, path: &str) -> (u32, u32) {
    let file = std::fs::read(folder.path().join(path)).expect("a picture");
    size_of(&file)
}

#[track_caller]
fn size_of(file: &[u8]) -> (u32, u32) {
    assert!(file.starts_with(b"\x89PNG\r\n\x1a\n"));
    let side = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
    (side(16), side(20))
}

fn number(json: &Json, name: &str) -> i64 {
    json.at(name).and_then(Json::as_i64).unwrap()
}

#[test]
fn one_picture_is_only_what_is_shown() {
    let folder = Folder::package(ROW);
    let text = folder
        .run(&["render", "PersonRow", "--size", "300x100", "-o", "row.png"])
        .ended(0);
    assert_eq!(size(&folder, "row.png"), (600, 200));
    assert_eq!(
        text,
        "row.png  600x200, 2 pixels for each px\nproblems: none\nmade up: name = \"Ana de Vries\"\n"
    );
    // Exactly as large as somebody wants it.
    let options = ["--size", "300x100", "--scale", "1", "-o", "row.png"];
    let text = folder.run(&[&["render", "PersonRow"], &options[..]].concat());
    assert!(text.ended(0).starts_with("row.png  300x100\n"));
    assert_eq!(size(&folder, "row.png"), (300, 100));
}

#[test]
fn a_place_that_nobody_has_to_name() {
    let folder = Folder::package(ROW);
    let text = folder.run(&["render", "PersonRow"]).ended(0);
    assert!(text.starts_with(".mosaic/PersonRow.png  780x"), "{text}");
    assert_eq!(size(&folder, ".mosaic/PersonRow.png").0, 780);
    // Git leaves it alone, and so does Mosaic.
    assert_eq!(folder.read(".mosaic/.gitignore"), "*\n");
    folder.run(&["check"]);
    folder.run(&["render", "PersonRow"]).ended(0);
    // Another folder, and no package around it.
    let other = Folder::new(&[("a.mos", ROW)]);
    let json = other.run(&["render", "a.mos", "--json"]).json(0);
    let picture = &json.at("pictures").and_then(Json::as_arr).unwrap()[0];
    let path = picture.at("path").and_then(Json::as_str).unwrap();
    assert!(Path::new(path).is_absolute(), "{path}");
    assert!(!other.path().join(".mosaic").exists());
}

#[test]
fn several_on_a_sheet() {
    let folder = Folder::package(ROW);
    let options = [
        "--size",
        "300x100,600x100",
        "--dark",
        "both",
        "-o",
        "a/b.png",
    ];
    let words = [&["render", "PersonRow", "--json"], &options[..]].concat();
    let json = folder.run(&words).json(0);
    let all = json.at("pictures").and_then(Json::as_arr).unwrap();
    let [picture] = all else {
        panic!("{json}");
    };
    let sides = (number(picture, "width"), number(picture, "height"));
    let (width, height) = size(&folder, "a/b.png");
    assert_eq!(sides, (width.into(), height.into()));
    let views = picture.at("views").and_then(Json::as_arr).unwrap();
    let labels = views
        .iter()
        .map(|view| view.at("label").and_then(Json::as_str).unwrap());
    let labels: Vec<_> = labels.collect();
    assert_eq!(
        labels,
        [
            "300x100, light",
            "600x100, light",
            "300x100, dark",
            "600x100, dark"
        ]
    );
    // Each has its place, and none is on another.
    let places = views.iter().map(|view| {
        let place = view.at("place").and_then(Json::as_arr).unwrap();
        let sides: Vec<i64> = place.iter().map(|side| side.as_i64().unwrap()).collect();
        <[i64; 4]>::try_from(sides).unwrap()
    });
    let places: Vec<[i64; 4]> = places.collect();
    for (at, [x, y, w, h]) in places.iter().enumerate() {
        assert!(*x > 0 && *y > 0 && x + w < sides.0 && y + h < sides.1);
        for [x2, y2, w2, h2] in &places[..at] {
            assert!(x + w <= *x2 || x2 + w2 <= *x || y + h <= *y2 || y2 + h2 <= *y);
        }
    }
}

#[test]
fn large_ones_get_smaller_and_say_so() {
    let folder = Folder::package(ROW);
    let words = [
        "render",
        "PersonRow",
        "--size",
        "3000x400,390",
        "-o",
        "a.png",
    ];
    let text = folder.run(&words).ended(0);
    let (width, height) = size(&folder, "a.png");
    assert!(
        width.max(height) <= 1568 && width > 1400,
        "{width}x{height}"
    );
    assert!(text.contains(", made smaller to "), "{text}");
    let text = folder
        .run(&[&words[..], &["--scale", "1"]].concat())
        .ended(0);
    assert!(size(&folder, "a.png").0 > 3000);
    assert!(!text.contains("smaller"), "{text}");
}

#[test]
fn each_in_a_file() {
    let folder = Folder::package(ROW);
    let options = ["--size", "300x100,600x100", "--dark", "both", "-o", "all/"];
    let text = folder
        .run(&[&["render", "PersonRow"], &options[..]].concat())
        .ended(0);
    let files = text.lines().filter(|line| line.contains(".png"));
    let files: Vec<&str> = files.map(|line| line.split("  ").next().unwrap()).collect();
    let expected = [
        "300x100-light",
        "600x100-light",
        "300x100-dark",
        "600x100-dark",
    ];
    assert_eq!(
        files,
        expected.map(|name| format!("all/PersonRow-{name}.png"))
    );
    for file in files {
        size(&folder, file);
    }
}

#[test]
fn files_have_names_of_their_own() {
    let folder = Folder::package(ROW);
    let long = format!(
        "{}{{\"name\": \"{}\"}}]",
        "[{\"name\": \"A B\"}, {\"name\": \"A-B\"}, ",
        "é".repeat(200)
    );
    let text = folder
        .run(&["render", "PersonRow", "--props", &long, "-o", "all"])
        .ended(0);
    let files = text.lines().filter_map(|line| line.split_once(".png"));
    let files: Vec<&str> = files.map(|(file, _)| file).collect();
    assert_eq!(
        files[..2],
        ["all/PersonRow-name-A-B", "all/PersonRow-name-A-B-2"]
    );
    assert_eq!(files.len(), 3);
}

#[test]
fn states_next_to_each_other() {
    let folder = Folder::package(ROW);
    let states = [
        "--after",
        "",
        "--after",
        "hover button",
        "--after=focus button \"Invite\"",
    ];
    let words = [
        &["render", "PersonRow", "--json", "-o", "a.png"],
        &states[..],
    ]
    .concat();
    let json = folder.run(&words).json(0);
    let picture = &json.at("pictures").and_then(Json::as_arr).unwrap()[0];
    let views = picture.at("views").and_then(Json::as_arr).unwrap();
    let labels = views
        .iter()
        .map(|view| view.at("label").and_then(Json::as_str).unwrap());
    let labels: Vec<_> = labels.collect();
    let expected = [
        "at the start",
        "after hover button",
        "after focus button \"Invite\"",
    ];
    assert_eq!(labels, expected);
    let text = folder
        .run(&["render", "PersonRow", "--after", "click button \"Invit\""])
        .ended(2);
    let first = "error: `click button \"Invit\"` can't be done: there is no button \"Invit\"";
    assert!(text.starts_with(first), "{text}");
    assert!(text.contains("\n    button \"Invite\"\n"), "{text}");
}

#[test]
fn problems_are_said_once() {
    let folder = Folder::package(
        "component Wide { Row(width: 600px, height: 40px, background: .red) { \"wide\" } }\n",
    );
    let options = ["--size", "300x300,400x300,900x300", "-o", "a.png"];
    let text = folder
        .run(&[&["render", "Wide"], &options[..]].concat())
        .ended(0);
    assert_eq!(text.matches("outside: ").count(), 1, "{text}");
    let place = "\n    in 300x300, and with other numbers in 400x300\n";
    assert!(text.contains(place), "{text}");
    assert!(
        text.contains("empty below the last view is left out"),
        "{text}"
    );
}

#[test]
fn to_standard_output() {
    let folder = Folder::package(ROW);
    let mut command = folder.command(&["render", "PersonRow", "--size", "300x100", "-o", "-"]);
    let output = command.output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    assert_eq!(size_of(&output.stdout), (600, 200));
    let words = ["render", "PersonRow", "-o", "-", "--json"];
    folder.run(&words).json(2);
}

#[test]
fn what_is_wrong() {
    let folder = Folder::package(ROW);
    let text = folder.run(&["render", "PersonRow", "-o", "a.jpg"]).ended(2);
    assert!(text.contains("isn't a name for a PNG file"), "{text}");
    folder.write("file", "");
    let text = folder
        .run(&["render", "PersonRow", "-o", "file/a.png"])
        .ended(3);
    assert!(text.contains("can't be written"), "{text}");
    // A program that stops still shows how far it came, but one with errors has no picture.
    let text = folder.run(&["render", "Broken", "-o", "b.png"]).ended(1);
    assert!(
        text.contains("error[int.") && text.starts_with("b.png"),
        "{text}"
    );
    folder.write(
        "src/other.mos",
        "export component Other { Text(1 + \"\") }\n",
    );
    let text = folder.run(&["render", "Other", "-o", "c.png"]).ended(1);
    assert_eq!(text, folder.run(&["tree", "Other"]).ended(1));
    assert!(!folder.path().join("c.png").exists());
}
