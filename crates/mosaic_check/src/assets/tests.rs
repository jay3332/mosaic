//! Files in real folders. What is said about paths in general is among the cases in `tests/cases/apps.txt`.

mod computed;

use std::path::{Path, PathBuf};
use std::{env, fs};

use mosaic_ir::{Const, ExprKind};

use crate::package::Loader;
use crate::{Checked, check};

/// A package that is removed at the end.
struct Package(PathBuf);

impl Package {
    fn new(name: &str, main: &str) -> Self {
        let folder = format!("mosaic-assets-{}-{name}", std::process::id());
        let folder = env::temp_dir().join(folder);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let package = Self(fs::canonicalize(folder).unwrap());
        package.write("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n");
        package.write("src/main.mos", main);
        package
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let place = self.at(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, content).unwrap();
    }

    fn check(&self) -> Checked {
        checked(&self.0)
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checked(path: &Path) -> Checked {
    let loader = Loader {
        offline: true,
        save_lock: false,
        ..Loader::default()
    };
    let loaded = loader.load(path);
    assert_eq!(loaded.diagnostics, []);
    check(&loaded.project)
}

/// The code and message of each problem.
fn problems(checked: &Checked) -> Vec<String> {
    let all = checked.diagnostics.iter();
    all.map(|d| format!("{}: {}", d.code, d.message)).collect()
}

/// The text of a constant, or the texts in it.
#[track_caller]
fn texts(checked: &Checked, name: &str) -> Vec<&'static str> {
    assert_eq!(problems(checked), Vec::<String>::new());
    let mut globals = checked.program.globals.iter();
    let global = globals.find(|global| global.name.as_str().ends_with(name));
    let text = |kind: &ExprKind| match kind {
        ExprKind::Const(Const::Str(text)) => text.as_str(),
        other => panic!("{other:?}"),
    };
    match &global.expect("it is there").value.expr.kind {
        ExprKind::List(items) => items.iter().map(|item| text(&item.kind)).collect(),
        one => vec![text(one)],
    }
}

#[test]
fn a_text_is_part_of_the_program() {
    let package = Package::new(
        "text",
        "export const terms = asset.text(\"texts/terms.md\")\n",
    );
    package.write("texts/terms.md", "# Terms\r\n\n\"$x\" \\ é\0👋");
    let checked = package.check();
    assert_eq!(texts(&checked, "terms"), ["# Terms\r\n\n\"$x\" \\ é\0👋"]);
    assert_eq!(checked.assets, [], "nothing comes with the program");
    // Some editors put a mark at the start.
    package.write("texts/terms.md", "\u{feff}Terms");
    assert_eq!(texts(&package.check(), "terms"), ["Terms"]);
    package.write("texts/terms.md", "");
    assert_eq!(texts(&package.check(), "terms"), [""]);
}

#[test]
fn what_is_no_text() {
    let package = Package::new("binary", "export const text = asset.text(\"text.dat\")\n");
    package.write("text.dat", b"abc\xff\xfe");
    assert_eq!(
        problems(&package.check()),
        ["asset.unreadable: `text.dat` isn't text in UTF-8: byte 3 can't be read"]
    );
    package.write("text.dat", vec![b'a'; 1_000_000]);
    assert_eq!(problems(&package.check()), Vec::<String>::new());
    package.write("text.dat", vec![b'a'; 1_000_001]);
    assert_eq!(
        problems(&package.check()),
        ["asset.unreadable: `text.dat` has 1.1 MB, and a text in a program has at most 1 MB"]
    );
}

#[test]
fn names_of_files() {
    let package = Package::new("names", "export const all = asset.names(\"chapters\")\n");
    for name in [
        "b.md",
        "ä.md",
        "B.md",
        "a.md",
        ".hidden",
        "10.md",
        "9.md",
        "more/c.md",
    ] {
        package.write(&format!("chapters/{name}"), "");
    }
    // By code points, so it is the same on every computer.
    assert_eq!(
        texts(&package.check(), "all"),
        ["10.md", "9.md", "B.md", "a.md", "b.md", "ä.md"]
    );
    package.write("src/main.mos", "export const all = asset.names(\"\")\n");
    assert_eq!(texts(&package.check(), "all"), ["mosaic.toml"]);
}

#[test]
fn a_single_file_has_the_files_beside_it() {
    let package = Package::new("single", "");
    package.write(
        "one/one.mos",
        "export const text = asset.text(\"one.mos\")\n",
    );
    let checked = checked(&package.at("one/one.mos"));
    assert_eq!(
        texts(&checked, "text"),
        ["export const text = asset.text(\"one.mos\")\n"]
    );
}

#[test]
fn each_package_has_its_own_files() {
    let package = Package::new(
        "packages",
        "import cards.{title}\nexport const own = asset.text(\"title.txt\")\nexport const other = title\n",
    );
    package.write(
        "mosaic.toml",
        "name = \"small\"\nversion = \"1.0.0\"\n[dependencies]\ncards = { path = \"cards\" }\n",
    );
    package.write("title.txt", "Small");
    package.write(
        "cards/mosaic.toml",
        "name = \"cards\"\nversion = \"1.0.0\"\n",
    );
    package.write(
        "cards/src/cards.mos",
        "export const title = asset.text(\"title.txt\")\n",
    );
    package.write("cards/title.txt", "Cards");
    let checked = package.check();
    assert_eq!(texts(&checked, "own"), ["Small"]);
    assert_eq!(texts(&checked, "title"), ["Cards"]);
}

#[test]
fn capital_letters_must_be_right_everywhere() {
    let package = Package::new("capitals", "export const text = asset.text(\"Notes.md\")\n");
    package.write("notes.md", "");
    let checked = package.check();
    assert_eq!(
        problems(&checked),
        ["asset.missing: the package has no file `Notes.md`"]
    );
    assert_eq!(
        checked.diagnostics[0].fixes[0].edits[0].text,
        "\"notes.md\""
    );
}

/// Whoever builds a package from somebody else doesn't give it files of their own.
#[cfg(unix)]
#[test]
fn links_lead_nowhere_else() {
    let package = Package::new(
        "links",
        "export const a = asset.text(\"secret.txt\")\nexport const b = asset.text(\"all/secret.txt\")\nexport const c = asset.names(\"all\")\nexport func d() -> image = asset(\"secret.png\")\n",
    );
    let other = Package::new("links-other", "");
    other.write("files/secret.txt", "secret");
    other.write("files/secret.png", "secret");
    let link = |to: PathBuf, from: &str| std::os::unix::fs::symlink(to, package.at(from)).unwrap();
    link(other.at("files/secret.txt"), "secret.txt");
    link(other.at("files/secret.png"), "secret.png");
    link(other.at("files"), "all");
    let outside = |path| format!("asset.missing: `{path}` is a link that leads out of the package");
    assert_eq!(
        problems(&package.check()),
        ["secret.txt", "all/secret.txt", "all", "secret.png"].map(outside)
    );

    // A link that stays inside is as good as a file.
    package.write("src/main.mos", "export const a = asset.text(\"b.txt\")\n");
    package.write("texts/a.txt", "inside");
    link(package.at("texts/a.txt"), "b.txt");
    assert_eq!(texts(&package.check(), "a"), ["inside"]);
}

#[test]
fn files_that_change_are_noticed() {
    let package = Package::new(
        "seen",
        "export const text = asset.text(\"notes.md\")\nexport const all = asset.names(\"chapters\")\nexport func logo() -> image = asset(\"logo.png\")\n",
    );
    package.write("notes.md", "one");
    package.write("chapters/a.md", "one");
    // It isn't there yet, which matters too.
    let checked = package.check();
    assert_eq!(
        problems(&checked),
        ["asset.missing: the package has no file `logo.png`"]
    );
    let changed = |checked: &Checked| -> Vec<PathBuf> {
        let changed = checked.seen.iter().filter(|seen| seen.has_changed());
        let mut places: Vec<PathBuf> = changed.map(|seen| seen.place().to_owned()).collect();
        places.sort();
        places
    };
    assert_eq!(checked.seen.len(), 3);
    assert_eq!(changed(&checked), Vec::<PathBuf>::new());
    // What is in the files of a folder doesn't matter, and neither do hidden ones.
    package.write("chapters/a.md", "two and more");
    package.write("chapters/.b.md.swp", "");
    assert_eq!(changed(&checked), Vec::<PathBuf>::new());
    package.write("logo.png", "");
    assert_eq!(changed(&checked), [package.at("logo.png")]);
    package.write("chapters/b.md", "one");
    package.write("notes.md", "another one");
    assert_eq!(
        changed(&checked),
        ["chapters", "logo.png", "notes.md"].map(|path| package.at(path))
    );
    fs::remove_file(package.at("logo.png")).unwrap();
    assert_eq!(changed(&checked).len(), 2);
}
