//! The examples of the repository and of the description of the language: nothing is said about them.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use common::{check_all, project, sound};
use mosaic_check::{Project, load};

/// What is wrong with a program that should be right. `is_whole` is for one that uses all that it declares.
fn wrong(name: &str, project: &Project, is_whole: bool) -> String {
    let checked = check_all(project);
    let mut out = String::new();
    let told = checked
        .diagnostics
        .iter()
        .filter(|d| is_whole || d.is_error());
    for diagnostic in told {
        out += &mosaic_base::render::text(project.sources(), diagnostic, false);
    }
    if out.is_empty() {
        for problem in sound(checked.program) {
            let _ = writeln!(out, "{problem}");
        }
    }
    if out.is_empty() {
        out
    } else {
        format!("== {name}\n{out}\n")
    }
}

/// Every `.mos` file in `folder` that is a program, and every package.
fn programs(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder).expect("the folder can be read");
    for entry in entries {
        let path = entry.expect("the entry can be read").path();
        if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
            found.push(path);
        } else if path.is_dir() {
            programs(&path, found);
        }
    }
}

#[test]
fn examples() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = Vec::new();
    programs(&folder, &mut paths);
    paths.sort();
    assert!(paths.len() > 20, "only {} examples", paths.len());
    let mut all = String::new();
    for path in paths {
        let loaded = load(&path);
        for diagnostic in &loaded.diagnostics {
            all += &mosaic_base::render::text(loaded.project.sources(), diagnostic, false);
        }
        all += &wrong(&path.to_string_lossy(), &loaded.project, true);
    }
    assert!(all.is_empty(), "\n{all}");
}

/// Blocks in `language.md` that use names from elsewhere: something that the block has in it, and what the program has
/// besides. All others are complete.
const BESIDES: &[(&str, &str)] = &[
    (
        "async func save(note: Note)",
        "
struct Note { id: int64, text: string }
enum SaveError { case gave_up(after: Duration) }",
    ),
    (
        "component TrackList {",
        "
struct Track { id: int64, title: string }
struct Failure { message: string }
async func fetch_tracks(album: int64) -> Result<List<Track>, Failure> = .ok([Track(id: album, title: \"One\")])
component TrackRow { property track: Track; event play(); Button(track.title, on click => play()) }
component ErrorNote { property message: string; event retry(); Button(message, on click => retry()) }
service analytics { func log(event: string, about: string) { print(\"$event: $about\") } }
struct Session { id: int; func close() needs { } { print(\"closed $id\") } }
service audio { func open_session() -> Session = Session(1) }
import std.ui.{Button}
",
    ),
    (
        "component Rows {",
        "
struct Item { id: int, name: string, detail: string }",
    ),
    (
        "platform MapView {",
        "
type Percent = int where self >= 0 && self <= 100
struct Coordinate { latitude: float, longitude: float }",
    ),
    (
        "service cart {",
        "
struct Money { cents: int }
struct Order { id: string }
enum PayError { case offline(HttpError), case unreadable(JsonError) }
struct Product {
  name: string
  price: int
  const sample = Product(\"Tea\", 3)
}
import std.http.{HttpError}
import std.json.{JsonError}
",
    ),
    (
        "component PayButton {",
        "
enum Pay { case open, case paid }
import std.ui.{Button}",
    ),
    (
        "test \"searches once",
        "
component SearchBox {
  event search(text: string)
  state query = \"\"
  TextField(label: \"Search\", value: bind query)
  watch query needs { clock } { await clock.sleep(300ms); search(query) }
}
component InviteRow { \"Ana\" }
import std.ui.{TextField}",
    ),
    (
        "app Notes {",
        "
theme Studio: Base { look { radius_scale = 0.5 } }
theme StudioDark: Studio { look { dark = true } }
component NoteList { \"All notes\" }
component NoteEditor { property id: string; \"Note $id\" }
import std.ui.{Base}",
    ),
];

#[test]
fn blocks_of_the_language() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/language.md");
    let text = std::fs::read_to_string(path).unwrap();
    let mut used = 0;
    let mut all = String::new();
    let blocks: Vec<&str> = text.split("```mosaic\n").skip(1).collect();
    assert!(
        blocks.len() > 10,
        "the blocks are written in another way now"
    );
    for block in blocks {
        let mut code = block.split("```").next().unwrap().to_owned();
        for (_, besides) in BESIDES.iter().filter(|(of, _)| block.contains(of)) {
            used += 1;
            code += besides;
        }
        // Its other members are left out there.
        let members = "component PayButton {\n  state pay: Pay = .open\n  Button(\"Pay\", on click => pay = .paid)\n";
        code = code.replace("component PayButton {\n", members);
        let name = format!("{}…", code.lines().next().unwrap());
        all += &wrong(&name, &project(&code), false);
    }
    assert_eq!(used, BESIDES.len(), "a block was changed");
    assert!(all.is_empty(), "\n{all}");
}
