//! `[standards]` in `mosaic.toml`: a program with one mistake for each criterion of WCAG that the compiler decides.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::{fs, process};

use mosaic_base::Severity;
use mosaic_check::check;
use mosaic_check::codes::explain;
use mosaic_check::codes::wcag::{By, CRITERIA};
use mosaic_check::package::Loader;

/// Each line with a mistake ends with the number of the criterion and the code.
const NOTES: &str = r##"
import std.media.{Media, player}

theme Faint: Base {
  color { line_strong = #e0e0e0 } // 1.4.11 theme.contrast
}

component Notes {
  consume player
  state notes: List<string> = []
  state x = 0px
  mount {
    player.play(Media.url("https://example.com/rain.mp3")) // 1.4.2 access.unasked_sound
  }
  Column(width: .fill, height: .fill) { // 1.4.10 layout.overflow
    Text("Notes", color: raw #c8c8c8, background: raw #ffffff) // 1.4.3 access.contrast
    Button(label: "Create", on click => add()) { "Another one" } // 2.5.3 access.other_name
    Box(width: 40px, height: 40px, label: "Clear", focus_ring: .clear, on click => notes = []) // 2.4.7 access.focus_ring
    Box(width: 20px, height: 40px, label: "Undo", role: .button, on click => undo()) // 2.5.8 access.small_view
    Box(size: 48px, offset_x: x, background: color.accent, on drag(d) => x += d.delta.x) // 2.5.7 access.only_drag
    Box(width: 40px, height: 40px, on click => undo()) { Icon(.x) } // 4.1.2 access.no_label
    for note in notes key note { Text(note) }
  }
  func add() { notes.push("Note ${notes.count + 1}") }
  func undo() { if !notes.is_empty { let _ = notes.pop() } }
}

app Example {
  window Main() { Notes() }
}
import std.ui.{Base, Button}
"##;

const MANIFEST: &str = r#"name = "notes"
version = "1.0.0"
language = "german" # 3.1.1 language.unknown
"#;

/// A package in a folder that goes away again.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("mosaic-standards-{}-{name}", process::id()));
        let _ = fs::remove_dir_all(&folder);
        Self(folder)
    }

    fn write(&self, path: &str, text: &str) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }

    /// The file, line, code and severity of all that is wrong with the package in a folder of this one.
    fn check(&self, package: &str) -> BTreeSet<(String, usize, &'static str, bool)> {
        let loader = Loader {
            cache: self.0.join("cache"),
            offline: true,
            save_lock: false,
            files: None,
        };
        let loaded = loader.load(&self.0.join(package));
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        let sources = loaded.project.sources();
        let found = check(&loaded.project).diagnostics;
        let found = found.iter().map(|one| {
            let file = sources.file(one.span.file);
            let line = file.line_col(one.span.start).line as usize;
            let name = file.path.rsplit('/').next().unwrap();
            (name.to_owned(), line, one.code, one.is_error())
        });
        found.collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the ends of lines say: the line, the number of the criterion and the code.
fn said<'t>(text: &'t str, mark: &str) -> Vec<(usize, &'t str, &'t str)> {
    let lines = text.lines().enumerate();
    lines
        .filter_map(|(at, line)| {
            let (_, words) = line.rsplit_once(mark)?;
            let (number, code) = words.split_once(' ')?;
            Some((at + 1, number, code))
        })
        .collect()
}

/// What should be found, if the codes that `is_raised` picks are errors, whatever they are otherwise.
fn expected(is_raised: impl Fn(&str) -> bool) -> BTreeSet<(String, usize, &'static str, bool)> {
    let all = [
        ("mosaic.toml", said(MANIFEST, " # ")),
        ("main.mos", said(NOTES, " // ")),
    ];
    let all = all.into_iter().flat_map(|(file, said)| {
        said.into_iter()
            .map(move |(line, _, code)| (file, line, code))
    });
    all.map(|(file, line, code)| {
        let entry = explain(code).unwrap();
        let is_error = entry.severity == Severity::Error || is_raised(code);
        (file.to_owned(), line, entry.code, is_error)
    })
    .collect()
}

#[test]
fn each_criterion_of_the_compiler_has_a_mistake() {
    let mut said = [said(MANIFEST, " # "), said(NOTES, " // ")].concat();
    said.sort_by_key(|(_, number, _)| *number);
    let numbers: Vec<&str> = said.iter().map(|(_, number, _)| *number).collect();
    let by_compiler = CRITERIA.iter().filter(|one| one.by == By::Compiler);
    let mut decided: Vec<&str> = by_compiler.map(|one| one.number).collect();
    decided.sort_unstable();
    assert_eq!(numbers, decided);
    for (_, number, code) in said {
        let criterion = CRITERIA.iter().find(|one| one.number == number).unwrap();
        assert!(criterion.codes.contains(&code), "{number} {code}");
    }
}

#[test]
fn what_is_asked_for_is_an_error() {
    let folder = Folder::new("notes");
    folder.write("notes/src/main.mos", NOTES);
    // Without a standard, all is as it always was.
    for lines in ["", "[standards]\n", "[standards]\nlighthouse = 95\n"] {
        folder.write("notes/mosaic.toml", &format!("{MANIFEST}{lines}"));
        assert_eq!(folder.check("notes"), expected(|_| false), "{lines}");
    }
    for version in ["2.2 AA", "2.1 AA"] {
        let lines = format!("{MANIFEST}[standards]\nwcag = \"{version}\"\n");
        folder.write("notes/mosaic.toml", &lines);
        let is_raised = |code: &str| code.starts_with("access.");
        assert_eq!(folder.check("notes"), expected(is_raised), "{version}");
    }
}

/// The package that is built says what holds for all that it shows, and what the others say doesn't matter.
#[test]
fn packages_that_others_use() {
    let faint =
        "export component Faint { Text(\"a\", color: raw #dddddd, background: raw #ffffff) }\n";
    let asks = "[standards]\nwcag = \"2.2 AA\"\n";
    let folder = Folder::new("packages");
    folder.write(
        "app/src/main.mos",
        "import faint.faint.{Faint}\nexport component Page { Faint() }\n",
    );
    folder.write("faint/src/faint.mos", faint);
    let app = "name = \"app\"\nversion = \"1.0.0\"\n";
    let uses = "[dependencies]\nfaint = { path = \"../faint\" }\n";
    let used = "name = \"faint\"\nversion = \"1.0.0\"\n";
    for (of_app, of_faint, is_error) in [("", "", false), (asks, "", true), ("", asks, false)] {
        folder.write("app/mosaic.toml", &format!("{app}{uses}{of_app}"));
        folder.write("faint/mosaic.toml", &format!("{used}{of_faint}"));
        let found = ("faint.mos".to_owned(), 1, "access.contrast", is_error);
        assert_eq!(folder.check("app"), BTreeSet::from([found]));
    }
}
