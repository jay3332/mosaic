//! `mosaic diff`: what behaves differently since a commit.

use std::process::Command;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

const LIST: &str = "\
export component Entry {
  property name: string
  property busy: bool = false
  event pick()
  Row(gap: 8px, pad: 12px, background: color.surface) {
    Text(name)
    Button(\"Take\", disabled: busy, on click => pick())
  }
}
component App {
  state taken = 0
  Column(gap: 8px, pad: 16px) {
    Entry(name: \"Milk\", on pick => taken += 1)
    if taken > 0 { Text(\"$taken taken\", id: \"count\") }
  }
}
import std.ui.{Button}
";

fn git(folder: &Folder, words: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(words)
        .current_dir(folder.path())
        .output()
        .expect("git");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{words:?}: {errors}");
}

fn repository() -> Folder {
    let folder = Folder::package(LIST);
    commit(&folder);
    folder
}

fn commit(folder: &Folder) {
    git(folder, &["init", "--quiet"]);
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Take one"]);
}

#[test]
fn says_what_behaves_differently() {
    let folder = repository();
    let same = folder.run(&["diff"]).ended(0);
    assert!(
        same.ends_with(" \"Take one\"\n\nnothing behaves differently: 2 components as before\n"),
        "{same}"
    );

    let new = LIST
        .replace("pad: 12px", "pad: 10px")
        .replace("$taken taken", "$taken in the bag");
    folder.write(
        "src/main.mos",
        new.replace("  property busy: bool = false\n", "")
            .replace(", disabled: busy", ""),
    );
    let text = folder.run(&["diff"]).ended(0);
    let lines: Vec<&str> = text.lines().skip(2).collect();
    assert_eq!(
        lines,
        [
            "changed in a way that breaks those who use them",
            "  Entry  src/main.mos:1:18",
            "    breaks: `busy: bool = false` is gone",
            "    Row pad 12px → 10px  src/main.mos:4:3",
            "    height 60px → 56px",
            "    App shows it too",
            "",
            "changed",
            "  App  src/main.mos:9:11",
            "    Text #count \"1 in the bag\" text \"1 taken\" → \"1 in the bag\", after click button \"Take\"  src/main.mos:13:20",
        ],
        "{text}"
    );
    // One component, with all that is different in it, from another folder.
    let elsewhere = Folder::new(&[]);
    let place = folder.path().to_string_lossy().into_owned();
    let text = elsewhere
        .run(&["diff", "main", "--in", &place, "--component", "Entry"])
        .ended(0);
    assert!(
        text.contains(" is gone\n") && !text.contains("in the bag"),
        "{text}"
    );
}

#[test]
fn compares_pages_of_any_size() {
    let main = "app Small {\n  window Main { Hello() }\n}\ncomponent Hello {\n  state count = 0\n  Button(\"a {count}\", on click => count += 1)\n}\nimport std.ui.{Button}\n";
    let folder = Folder::package(main);
    // This is about what is shipped.
    folder.write("mosaic.toml", format!("{MANIFEST}max_script = 0\n"));
    commit(&folder);
    folder.write("src/main.mos", main.replace("\"a {", "\"another {"));
    let text = folder.run(&["diff"]).ended(0);
    assert!(text.contains("the program for the web"), "{text}");
}

#[test]
fn says_it_to_programs() {
    let folder = repository();
    folder.write("src/main.mos", LIST.replace("\"Take\"", "\"Grab\""));
    let answer = folder.run(&["diff", "--json"]).json(0);
    assert_eq!(answer.at("since.name").and_then(Json::as_str), Some("HEAD"));
    let entry = answer.at("different.0").expect("a component");
    let text = |path: &str| entry.at(path).and_then(Json::as_str);
    assert_eq!(
        (text("name"), text("how"), text("source")),
        (Some("Entry"), Some("changed"), Some("src/main.mos:1:18"))
    );
    let difference = "differences.0.";
    let text = |name: &str| text(&format!("{difference}{name}"));
    assert_eq!(
        (text("view"), text("what"), text("name")),
        (Some("button \"Grab\""), Some("words"), Some("text"))
    );
    assert_eq!(
        (text("from"), text("to")),
        (Some("\"Take\""), Some("\"Grab\""))
    );
    assert_eq!(
        entry
            .at("differences.0.seen.0.width")
            .and_then(Json::as_f64),
        Some(390.0)
    );
    assert_eq!(entry.at("seen_in.0").and_then(Json::as_str), Some("App"));
}

#[test]
fn ends_with_a_problem() {
    let folder = repository();
    // It stops after a click.
    folder.write(
        "src/main.mos",
        LIST.replace("taken += 1", "taken += 1 / taken"),
    );
    let text = folder.run(&["diff"]).ended(1);
    assert!(
        text.contains(" stops: ") && text.contains(", after click button \"Take\""),
        "{text}"
    );
    folder.write("src/main.mos", LIST.replace("Text(name)", "Text(nmae)"));
    let text = folder.run(&["diff"]).ended(1);
    assert!(text.contains("error[name.unknown]"), "{text}");
}

#[test]
fn says_what_to_do_without_an_older_version() {
    let folder = repository();
    let text = folder.run(&["diff", "mian"]).ended(2);
    assert!(
        text.contains("there is no commit `mian` here") && text.contains("Is it `main`?"),
        "{text}"
    );
    let alone = Folder::package(LIST);
    let text = alone.run(&["diff"]).ended(2);
    assert!(text.contains("small isn't in a Git repository"), "{text}");
    git(&alone, &["init", "--quiet"]);
    let text = alone.run(&["diff"]).ended(2);
    assert!(
        text.contains("this repository has no commits yet"),
        "{text}"
    );
}
