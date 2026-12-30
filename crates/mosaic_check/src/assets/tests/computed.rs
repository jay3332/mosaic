//! Paths that are computed, in real folders.

use super::*;

/// The texts that the program looks up by their paths.
fn looked_up(checked: &Checked) -> Vec<&'static str> {
    assert_eq!(problems(checked), Vec::<String>::new());
    let mut globals = checked.program.globals.iter();
    let table = globals.find(|global| global.name == "files");
    let ExprKind::Map(entries) = &table.expect("it is there").value.expr.kind else {
        panic!("it isn't a table");
    };
    let texts = entries.iter().map(|(_, text)| match &text.kind {
        ExprKind::Const(Const::Str(text)) => text.as_str(),
        other => panic!("{other:?}"),
    });
    texts.collect()
}

/// The paths of the files that come with the program.
fn shipped(checked: &Checked) -> Vec<&str> {
    let mut paths: Vec<&str> = checked.assets.iter().map(|a| a.path.as_str()).collect();
    paths.sort_unstable();
    paths
}

#[test]
fn they_are_like_those_that_are_written() {
    let package = Package::new(
        "computed",
        r#"
const names = asset.names("photos")
export const texts = names.map(name => asset.text("texts/$name.md"))
export func photo(at: int) -> image = asset("photos/${names[at]}")
export const photos: List<image> = names.map(name => asset("photos/$name"))
"#,
    );
    for name in ["cat.png", "dog.png"] {
        package.write(&format!("photos/{name}"), "");
        package.write(&format!("texts/{name}.md"), name);
    }
    let checked = package.check();
    assert_eq!(looked_up(&checked), ["cat.png", "dog.png"]);
    assert_eq!(shipped(&checked), ["photos/cat.png", "photos/dog.png"]);
    // The folder and each file once.
    assert_eq!(checked.seen.len(), 5);
    let changed = |checked: &Checked| checked.seen.iter().any(crate::Seen::has_changed);
    assert!(!changed(&checked));
    package.write("texts/dog.png.md", "another one");
    assert!(changed(&checked));

    // The new picture has no text yet, and the program is made again when it is there.
    package.write("photos/emu.png", "");
    let checked = package.check();
    assert_eq!(
        problems(&checked),
        ["asset.missing: the package has no file `texts/emu.png.md`"]
    );
    assert!(!changed(&checked));
    package.write("texts/emu.png.md", "emu");
    assert!(changed(&checked));
}

/// A function of another package opens the files of that package, also with a path from here.
#[test]
fn a_function_opens_the_files_of_its_package() {
    let package = Package::new(
        "computed-packages",
        "import cards.{title}\nexport const other = [\"one\", \"two\"].map(name => title(name))\n",
    );
    package.write(
        "mosaic.toml",
        "name = \"small\"\nversion = \"1.0.0\"\n[dependencies]\ncards = { path = \"cards\" }\n",
    );
    package.write(
        "cards/mosaic.toml",
        "name = \"cards\"\nversion = \"1.0.0\"\n",
    );
    package.write(
        "cards/src/cards.mos",
        "export func title(name: string) -> string = asset.text(\"$name.txt\")\n",
    );
    for (path, text) in [
        ("one.txt", "Small"),
        ("cards/one.txt", "Cards"),
        ("cards/two.txt", "Two"),
    ] {
        package.write(path, text);
    }
    assert_eq!(looked_up(&package.check()), ["Cards", "Two"]);
    std::fs::remove_file(package.at("cards/one.txt")).unwrap();
    assert_eq!(
        problems(&package.check()),
        ["asset.missing: the package has no file `one.txt`"]
    );
}

/// A folder with many files is read once for all of them.
#[test]
fn many_files() {
    let main = "export const names = asset.names(\"photos\")\nexport const photos: List<image> = names.map(name => asset(\"photos/$name\"))\n";
    let package = Package::new("computed-many", main);
    for i in 0..500 {
        package.write(&format!("photos/{i}.png"), "");
    }
    let checked = package.check();
    assert_eq!(problems(&checked), Vec::<String>::new());
    assert_eq!(checked.assets.len(), 500);
    assert_eq!(checked.seen.len(), 501);
}

#[test]
fn the_icon_of_an_app_comes_along() {
    let package = Package::new(
        "icon",
        "app Tea {\n  icon = \"tea.svg\"\n  window Main { Text(\"Tea\") }\n}\n",
    );
    package.write("tea.svg", "<svg xmlns='http://www.w3.org/2000/svg'/>");
    assert_eq!(shipped(&package.check()), ["tea.svg"]);
}
