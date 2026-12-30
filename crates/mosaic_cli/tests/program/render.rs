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
import std.ui.{Button}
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
    assert!(path.ends_with("mosaic/PersonRow.png"), "{path}");
    assert!(other.path().join(Path::new(path)).exists(), "{path}");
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
    // The third one is higher, because its long word takes several lines. So all of them say their size.
    assert_eq!(
        files[..2],
        [
            "all/PersonRow-390x68-name-A-B",
            "all/PersonRow-390x68-name-A-B-2"
        ]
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
        "component Wide { Row(width: 600px, height: 40px, background: #ff0000) { \"wide\" } }\n",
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

/// What the program writes in a terminal that calls itself `name`, and has letters of 10 by 20 pixels in 100 columns and 40 rows.
#[cfg(unix)]
fn in_terminal(folder: &Folder, words: &[&str], name: &str, attributes: &str) -> String {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::process::Stdio;

    let size = libc::winsize {
        ws_row: 40,
        ws_col: 100,
        ws_xpixel: 1000,
        ws_ypixel: 800,
    };
    let (mut ours, mut theirs) = (0, 0);
    // SAFETY: the pointers are to numbers and to a size, and both ends are new and belong to nobody else.
    let (mut ours, theirs) = unsafe {
        let none = std::ptr::null_mut();
        let size = (&raw const size).cast_mut();
        let failed = libc::openpty(&mut ours, &mut theirs, none, none.cast(), size);
        assert_eq!(failed, 0);
        (File::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs))
    };
    let end = || Stdio::from(theirs.try_clone().unwrap());
    let mut command = folder.command(words);
    command.env("TERM", "xterm-256color").env_remove("TMUX");
    let mut program = command
        .stdin(end())
        .stdout(end())
        .stderr(end())
        .spawn()
        .unwrap();
    drop(command);
    drop(theirs);
    let (mut out, mut part, mut has_answered) = (Vec::new(), [0; 4096], false);
    // Linux says that the other end is gone with an error.
    while let Ok(count) = ours.read(&mut part) {
        if count == 0 {
            break;
        }
        out.extend_from_slice(&part[..count]);
        if !has_answered && out.windows(3).any(|bytes| bytes == b"\x1b[c") {
            let answer = format!("\x1bP>|{name}\x1b\\\x1b[6;20;10t\x1b[?{attributes}c");
            ours.write_all(answer.as_bytes()).unwrap();
            has_answered = true;
        }
    }
    assert!(program.wait().unwrap().success());
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(unix)]
#[test]
fn right_in_the_terminal() {
    let folder = Folder::package(ROW);
    let words = ["render", "PersonRow", "--size", "300x100"];
    let line = ".mosaic/PersonRow.png\x1b[0m  600x200, 2 pixels for each px\r\n";
    let shown = |name: &str, attributes: &str, start: &str| {
        let text = in_terminal(&folder, &words, name, attributes);
        let text = text.replace("\x1b[22m", "\x1b[0m");
        let (_, rest) = text.split_once(start).unwrap_or_else(|| panic!("{text:?}"));
        // The picture first, and then where it is.
        assert!(rest.contains(line), "{name}: {text:?}");
    };
    shown("kitty(0.35.2)", "62", "\x1b_Ga=T,f=100,q=2,m=");
    shown("iTerm2 3.5.0", "62;4", "\x1b]1337;File=inline=1;size=");
    shown("foot(1.16.2)", "62;4;22", "\x1bP0;1q\"1;1;300;100");
    // No pictures there, or somebody has said where it goes.
    let has_none = |words: &[&str], name: &str| {
        let text = in_terminal(&folder, words, name, "62;22");
        assert!(
            !text.contains("\x1b_G") && !text.contains("\x1bP"),
            "{text:?}"
        );
        assert!(text.contains("600x200"), "{text:?}");
    };
    has_none(&words, "VTE(7600)");
    has_none(&[&words[..], &["-o", "a.png"]].concat(), "kitty(0.35.2)");
}

/// Painted by the C that a chip runs too.
#[test]
fn on_a_small_device() {
    let app = "app Small { window Main { Text(\"Hello\") } }\n";
    let folder = Folder::package(app);
    let words = ["render", "--target", "device", "-o", "a.png"];
    let text = folder.run(&words).ended(0);
    assert!(text.starts_with("a.png  320x240\n"), "{text}");
    assert_eq!(size(&folder, "a.png"), (320, 240));
    let more = ["--size", "200x100", "--json"];
    let json = folder.run(&[&words[..], &more].concat()).json(0);
    assert_eq!(
        (number(&json, "width"), number(&json, "height")),
        (200, 100)
    );
    let text = folder.run(&[&words[..], &["--dark"]].concat()).ended(2);
    assert!(text.contains("`--dark` doesn't work with `--target device`"));
}
