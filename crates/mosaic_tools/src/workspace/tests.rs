use std::sync::Arc;

use super::*;
use crate::testing::TestFolder;

fn codes(workspace: &Workspace) -> Vec<&'static str> {
    workspace.diagnostics().map(|d| d.code).collect()
}

#[test]
fn a_package_and_its_files() {
    let folder = TestFolder::package("export func f(n: int) -> int = n\n");
    folder.write("src/cards/track_row.mos", "import main.{f}\n");
    let workspace = Workspace::open(folder.path()).unwrap();
    assert_eq!(workspace.name(), "small");
    let paths: Vec<_> = workspace
        .files()
        .map(|f| workspace.module_path(f).unwrap())
        .collect();
    assert_eq!(paths, ["cards.track_row", "main"]);
    assert_eq!(codes(&workspace), ["import.unused"]);
    assert_eq!(workspace.report(View::default()).subject, "small, 2 files");
    let main = workspace
        .file_at(&folder.join("src/../src/main.mos"))
        .unwrap();
    assert!(workspace.can_edit(main));
    assert_eq!(
        workspace.place(main),
        Some(folder.join("src/main.mos").as_path())
    );
    let library = workspace.sources().find("std/core/math.mos").unwrap();
    assert!(!workspace.can_edit(library));
    assert_eq!(workspace.module_path(library), None);

    // From a file inside of it, too.
    let inside = Workspace::open(&folder.join("src/main.mos")).unwrap();
    assert_eq!(inside.files().count(), 2);
}

#[test]
fn texts_of_an_editor_count() {
    let folder = TestFolder::package("const a = 1\n");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let main = folder.join("src/main.mos");
    assert!(codes(&workspace).is_empty());

    assert!(workspace.set_text(&main, "const a = b\n"));
    assert_eq!(codes(&workspace), ["name.unknown"]);
    // Reading the disk doesn't change what is in the editor.
    assert!(!workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["name.unknown"]);
    assert!(workspace.forget_text(&main).unwrap());
    assert!(codes(&workspace).is_empty());
    assert!(!workspace.forget_text(&main).unwrap());

    // A file that isn't saved yet.
    let new = folder.join("src/new.mos");
    assert!(workspace.set_text(&new, "import main.{c}\n"));
    assert_eq!(codes(&workspace), ["import.unknown_item"]);
    let file = workspace.file_at(&new).unwrap();
    assert_eq!(workspace.module_path(file).unwrap(), "new");
    assert!(workspace.can_edit(file));
    assert_eq!(workspace.files().count(), 2);
    folder.write("src/new.mos", "import main.{c}\n");
    workspace.refresh().unwrap();
    assert_eq!(workspace.files().count(), 2);
    assert_eq!(codes(&workspace), ["import.unknown_item"]);

    // Files of others.
    assert!(!workspace.set_text(&folder.join("else.mos"), "const a = b\n"));
    assert!(!workspace.set_text(&folder.join("src/notes.txt"), "const a = b\n"));
    assert_eq!(codes(&workspace), ["import.unknown_item"]);
}

#[test]
fn a_file_that_cannot_be_read_is_mended_in_the_editor() {
    let folder = TestFolder::package("const a = 1\n");
    folder.write("src/bad.mos", b"const b = \"\xff\"\n");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    assert_eq!(codes(&workspace), ["syntax.encoding"]);
    assert!(workspace.set_text(&folder.join("src/bad.mos"), "const b = \"é\"\n"));
    assert_eq!(codes(&workspace), Vec::<&str>::new());
    assert_eq!(workspace.files().count(), 2);
}

#[test]
fn changes_on_the_disk() {
    let folder = TestFolder::package("const a = 1\n");
    folder.write("src/other.mos", "const b = 2\n");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    assert!(codes(&workspace).is_empty());
    assert!(!workspace.refresh().unwrap());

    let other = workspace.file_at(&folder.join("src/other.mos")).unwrap();
    let tree = Arc::clone(workspace.project().parsed(other));
    folder.write("src/main.mos", "const a = c\n");
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["name.unknown"]);
    // The other file wasn't parsed again.
    assert!(Arc::ptr_eq(&tree, workspace.project().parsed(other)));

    folder.write("src/third.mos", "const c = d\n");
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["name.unknown", "name.unknown"]);

    folder.write(
        "mosaic.toml",
        "name = \"small\"\nversion = \"1.0.0\"\nx = 1\n",
    );
    assert!(workspace.refresh().unwrap());
    assert!(codes(&workspace).contains(&"package.file"));

    // Nothing to see while there is no package, and all is well afterwards.
    std::fs::remove_file(folder.join("mosaic.toml")).unwrap();
    std::fs::rename(folder.join("src"), folder.join("away")).unwrap();
    assert!(workspace.refresh().is_err());
    assert_eq!(workspace.files().count(), 3);
    std::fs::rename(folder.join("away"), folder.join("src")).unwrap();
    folder.write("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n");
    folder.write("src/main.mos", "const a = 1\n");
    folder.write("src/third.mos", "const c = 2\n");
    assert!(workspace.refresh().unwrap());
    assert!(codes(&workspace).is_empty());
}

#[test]
fn a_single_file() {
    let folder = TestFolder::new(&[("one.mos", "const a = b\n"), ("two.mos", "const b = 1\n")]);
    let mut workspace = Workspace::open(&folder.join("one.mos")).unwrap();
    assert_eq!(workspace.name(), "one");
    assert_eq!(workspace.files().count(), 1);
    assert_eq!(codes(&workspace), ["name.unknown"]);
    assert_eq!(workspace.watched(), [folder.join("one.mos")]);
    assert!(!workspace.set_text(&folder.join("two.mos"), "const b = c\n"));
    folder.write("one.mos", "const a = 1\n");
    assert!(workspace.refresh().unwrap());
    assert!(codes(&workspace).is_empty());
}

#[test]
fn nothing_to_open_says_what_to_do() {
    let folder = TestFolder::new(&[("one.mos", "const a = 1\n")]);
    let failure = Workspace::open(folder.path()).unwrap_err();
    assert_eq!(failure.exit, crate::Exit::Usage);
    assert!(failure.message.contains("mosaic.toml"), "{failure:?}");
    assert!(failure.hints[0].contains("one.mos"), "{failure:?}");
    assert!(failure.hints[1].contains("mosaic new"), "{failure:?}");
    let failure = Workspace::open(&folder.join("nowhere")).unwrap_err();
    assert!(failure.message.contains("no file or folder"), "{failure:?}");
}

#[test]
fn a_package_in_memory() {
    let mut workspace = Workspace::in_memory("app");
    assert!(codes(&workspace).is_empty());
    let row = ("cards/row.mos", "export const size = 1\n");
    workspace.set_modules(&[("main.mos", "import cards.row.{size}\n"), row]);
    assert_eq!(codes(&workspace), ["import.unused"]);
    let paths = |workspace: &Workspace| -> Vec<_> {
        let files = workspace.files();
        files.map(|f| workspace.module_path(f).unwrap()).collect()
    };
    assert_eq!(paths(&workspace), ["main", "cards.row"]);
    let checked: *const Checked = workspace.checked();

    // The same again isn't a change.
    workspace.set_modules(&[row, ("main.mos", "import cards.row.{size}\n")]);
    assert_eq!(checked, workspace.checked() as *const Checked);

    // Checking everything looks at the whole library, and what it says about that isn't for the user.
    assert_eq!(codes(&workspace), ["import.unused"]);

    let fixes = crate::fix::fix_in_memory(&mut workspace, false);
    assert_eq!(fixes.changed.len(), 1);
    assert_eq!(
        (&*fixes.changed[0].path, &*fixes.changed[0].after),
        ("main.mos", "")
    );

    // What isn't there any more, and what comes back.
    let main = (
        "main.mos",
        "import cards.row.{size}\nexport const a = size\n",
    );
    workspace.set_modules(&[main]);
    assert_eq!(paths(&workspace), ["main"]);
    assert_eq!(codes(&workspace), ["import.unknown_module"]);
    workspace.set_modules(&[row, main]);
    assert_eq!(paths(&workspace), ["main", "cards.row"]);
    assert!(codes(&workspace).is_empty());
}

#[test]
fn files_with_translations() {
    let folder = TestFolder::package(
        "import std.locale.{Words}\n\nexport func f(name: string) -> Words = \"Hello $name\"\n",
    );
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let mut watcher = crate::watch::Watcher::for_sources(workspace.watched());
    folder.write("languages/de.toml", "\"Hello $name\" = \"Hallo $nmae\"\n");
    folder.write("languages/notes.txt", "Nobody watches this");
    assert_eq!(watcher.changes(), [folder.join("languages/de.toml")]);
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["language.hole"]);
    let main = workspace.file_at(&folder.join("src/main.mos")).unwrap();
    let tree = Arc::clone(workspace.project().parsed(main));

    // An editor has another text.
    let german = folder.join("languages/de.toml");
    assert!(workspace.can_edit(workspace.file_at(&german).unwrap()));
    assert!(workspace.set_text(&german, "\"Hello $name\" = \"Hallo $name\"\n"));
    assert_eq!(codes(&workspace), Vec::<&str>::new());
    assert_eq!(workspace.files().count(), 1);
    assert!(workspace.forget_text(&german).unwrap());
    assert_eq!(codes(&workspace), ["language.hole"]);

    folder.write("languages/de.toml", "\"Hello $name\" = \"\"\n");
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["language.missing"]);
    assert!(Arc::ptr_eq(&tree, workspace.project().parsed(main)));
    assert!(!workspace.refresh().unwrap());
    std::fs::rename(german, folder.join("languages/german.toml")).unwrap();
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["language.unknown"]);
}

#[test]
fn translations_are_fixed() {
    let folder = TestFolder::package(
        "import std.locale.{Words}\n\nexport func f(name: string) -> Words = \"Hello $name\"\n",
    );
    folder.write(
        "languages/ja.toml",
        "# Greetings\n\"Hello $name\" = \"$nameさん\"\n",
    );
    let mut workspace = Workspace::open(folder.path()).unwrap();
    crate::fix::fix(&mut workspace, false).unwrap();
    let text = std::fs::read_to_string(folder.join("languages/ja.toml")).unwrap();
    assert_eq!(text, "# Greetings\n\"Hello $name\" = \"${name}さん\"\n");
}

/// A file that `asset.value` reads is shown and mended like the modules, also one in a folder outside of the package.
#[test]
fn files_with_data_are_mended() {
    let folder = TestFolder::package(
        "export struct Dish { name: string; price: float = 0.0 }\nexport const inside: List<Dish> = asset.value(\"dishes.json\")\nexport const outside: Map<string, Dish> = asset.value(\"guide/dishes.toml\")\n",
    );
    let place = |path: &str| folder.join(path);
    let manifest = std::fs::read_to_string(place("mosaic.toml")).unwrap();
    let outside = TestFolder::new(&[]);
    let name = outside.path().file_name().unwrap().to_str().unwrap();
    folder.write(
        "mosaic.toml",
        format!("{manifest}\n[assets]\nguide = \"../{name}\"\n"),
    );
    folder.write("dishes.json", "[{ \"name\": \"Rice\", \"prise\": 4.5, }]");
    outside.write("dishes.toml", "[rice]\nname = \"Rice\"\nprise = 4.5\n");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    assert_eq!(codes(&workspace), ["asset.content", "asset.content"]);
    crate::fix::fix(&mut workspace, true).unwrap();
    let text = std::fs::read_to_string(place("dishes.json")).unwrap();
    assert_eq!(text, "[{ \"name\": \"Rice\", \"price\": 4.5 }]");
    let text = std::fs::read_to_string(outside.join("dishes.toml")).unwrap();
    assert_eq!(text, "[rice]\nname = \"Rice\"\nprice = 4.5\n");
    assert_eq!(codes(&workspace), Vec::<&str>::new());
}

/// The same for the texts of a folder. A new one is noticed, and so is a picture that was missing.
#[test]
fn folders_of_texts_are_mended_and_followed() {
    let folder = TestFolder::package(
        "import std.markdown\nexport struct Post { order: int = 0 }\nexport const posts = markdown.files<Post>(\"posts\")\n",
    );
    folder.write(
        "posts/a.md",
        "---\norder:1\n---\n![A pot](../pots/pot.png)\n",
    );
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let mut watcher = crate::watch::Watcher::for_workspace(&workspace);
    assert_eq!(codes(&workspace), ["asset.content", "asset.missing"]);
    crate::fix::fix(&mut workspace, true).unwrap();
    let text = std::fs::read_to_string(folder.join("posts/a.md")).unwrap();
    assert_eq!(text, "---\norder: 1\n---\n![A pot](../pots/pot.png)\n");
    assert_eq!(codes(&workspace), ["asset.missing"]);
    watcher.changes();
    watcher.follow(&workspace);

    let mut follow = |workspace: &mut Workspace, path: &str, text: &str, noticed: &str| {
        folder.write(path, text);
        assert_eq!(watcher.changes(), [folder.join(noticed)], "{path}");
        assert!(workspace.refresh().unwrap(), "{path}");
        watcher.follow(workspace);
    };
    follow(&mut workspace, "pots/pot.png", "one", "pots/pot.png");
    assert_eq!(codes(&workspace), Vec::<&str>::new());
    follow(
        &mut workspace,
        "posts/more/b.md",
        "---\nordr: 1\n---\n",
        "posts",
    );
    assert_eq!(codes(&workspace), ["asset.content"]);
    follow(&mut workspace, "posts/more/b.md", "Text", "posts/more/b.md");
    assert_eq!(codes(&workspace), Vec::<&str>::new());
}

/// Whoever waits for changes hears of files that the program is made of, and of no others.
#[test]
fn files_that_are_read_while_compiling() {
    let folder = TestFolder::package(
        "export const my_notes = asset.text(\"notes.md\")\nexport const all = asset.names(\"chapters\")\nexport func logo() -> image = asset(\"logo.png\")\n",
    );
    folder.write("notes.md", "one");
    folder.write("other.md", "one");
    folder.write("chapters/a.md", "one");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let mut watcher = crate::watch::Watcher::for_workspace(&workspace);
    // This is what is missing, so it matters when it comes.
    assert_eq!(codes(&workspace), ["asset.missing"]);
    folder.write("logo.png", "one");
    assert_eq!(watcher.changes(), [folder.join("logo.png")]);
    assert!(workspace.refresh().unwrap());
    watcher.follow(&workspace);
    assert_eq!(codes(&workspace), Vec::<&str>::new());
    let checked: *const Checked = workspace.checked();

    // Nothing of this is in the program.
    folder.write("other.md", "three");
    folder.write("chapters/a.md", "three");
    assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
    assert!(!workspace.refresh().unwrap());
    assert_eq!(checked, workspace.checked() as *const Checked);

    let has_the_text = |workspace: &Workspace| {
        let mut globals = workspace.checked().program.globals.iter();
        let notes = globals.find(|global| global.name.as_str().ends_with("my_notes"));
        format!("{:?}", notes.unwrap().value.expr.kind).contains("Str(`three`)")
    };
    assert!(!has_the_text(&workspace));
    for (path, noticed) in [
        ("notes.md", "notes.md"),
        ("chapters/b.md", "chapters"),
        ("chapters/more/c.md", "chapters"),
        ("logo.png", "logo.png"),
    ] {
        folder.write(path, "three");
        assert_eq!(watcher.changes(), [folder.join(noticed)]);
        assert!(workspace.refresh().unwrap(), "{path}");
        watcher.follow(&workspace);
        assert!(has_the_text(&workspace), "{path}");
        assert!(!workspace.refresh().unwrap(), "{path}");
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
    }
    std::fs::remove_file(folder.join("notes.md")).unwrap();
    assert_eq!(watcher.changes(), [folder.join("notes.md")]);
    assert!(workspace.refresh().unwrap());
    assert_eq!(codes(&workspace), ["asset.missing"]);
}

/// Git, the packages and whoever asks each write a folder in their own way. `mosaic diff` compares them.
#[test]
fn one_folder_has_one_path() {
    for (given, wanted) in [
        (r"\\?\C:\Users\é\shop", r"C:\Users\é\shop"),
        // Without what is in front, this one would be a folder of the program's own.
        (r"\\?\UNC\server\shop", r"\\?\UNC\server\shop"),
        ("/home/é/shop", "/home/é/shop"),
    ] {
        assert_eq!(without_prefix(given.into()), Path::new(wanted));
    }
    let folder = TestFolder::package("component One { Text(\"One\") }\n");
    let opened = Workspace::open(folder.path()).expect("a package");
    let whole = fs::canonicalize(folder.path()).expect("it is there");
    let around = folder.join("src").join("..");
    // As Git writes it: with `/` on every system.
    let slashes = whole.to_string_lossy().replace(r"\\?\", "");
    let slashes = PathBuf::from(slashes.replace('\\', "/"));
    for spelling in [&whole, &around, &slashes] {
        assert_eq!(one_path(spelling), opened.package().folder, "{spelling:?}");
    }
}
