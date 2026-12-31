//! Whole packages in temporary folders, with real repositories.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use mosaic_base::FixStatus;

use super::*;
use crate::Project;

/// A folder that is removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("mosaic-package-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(fs::canonicalize(folder).unwrap())
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let place = self.at(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }

    /// Writes a `mosaic.toml` with these lines after the name and version, and a module with the name of the package.
    fn package(&self, name: &str, version: &str, lines: &str) {
        let short = name.rsplit('/').next().unwrap();
        self.write(
            &format!("{name}/mosaic.toml"),
            &format!("name = \"{short}\"\nversion = \"{version}\"\n{lines}\n"),
        );
        let text = format!("export const version: string = \"{version}\"\n");
        self.write(&format!("{name}/src/{short}.mos"), &text);
    }

    fn git(&self, repository: &str, arguments: &[&str]) {
        let settings = self.at("no-settings");
        fs::write(&settings, "").unwrap();
        let output = Command::new("git")
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "init.defaultBranch=main", "-C"])
            .arg(self.at(repository))
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", &settings)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Commits everything in a folder, and puts tags on it.
    fn commit(&self, repository: &str, tags: &[&str]) {
        if !self.at(repository).join(".git").exists() {
            self.git(repository, &["init", "--quiet"]);
        }
        self.git(repository, &["add", "--all"]);
        self.git(
            repository,
            &[
                "commit",
                "--quiet",
                "--allow-empty",
                "--message",
                "a change",
            ],
        );
        for tag in tags {
            self.git(repository, &["tag", tag]);
        }
    }

    /// Writes and commits a version of a package.
    fn release(&self, name: &str, version: &str, lines: &str) {
        self.package(name, version, lines);
        self.commit(name, &[&format!("v{version}")]);
    }

    fn url(&self, repository: &str) -> String {
        format!("file://{}", self.at(repository).display())
    }

    /// A line of `[dependencies]`.
    fn on(&self, repository: &str, version: &str) -> String {
        let name = repository.rsplit('/').next().unwrap();
        format!(
            "dependencies.{name} = {{ git = \"{}\", version = \"{version}\" }}\n",
            self.url(repository)
        )
    }

    fn loader(&self) -> Loader {
        Loader {
            cache: self.at("cache"),
            offline: false,
            save_lock: true,
            files: None,
        }
    }

    fn load(&self, path: &str) -> Loaded {
        self.loader().load(&self.at(path))
    }

    fn load_offline(&self, path: &str) -> Loaded {
        let loader = Loader {
            offline: true,
            ..self.loader()
        };
        loader.load(&self.at(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn codes(loaded: &Loaded) -> Vec<(&str, &str)> {
    let diagnostics = loaded.diagnostics.iter();
    diagnostics.map(|one| (one.code, &*one.message)).collect()
}

/// Names and versions of all packages.
fn packages(loaded: &Loaded) -> Vec<String> {
    let packages = loaded.packages.iter();
    packages
        .map(|package| format!("{} {}", package.name, package.version.unwrap()))
        .collect()
}

/// The paths of all modules but those of the library.
fn modules(project: &Project) -> Vec<String> {
    let files = project.files().filter(|file| !project.is_std(*file));
    files
        .map(|file| project.files[crate::project::FileIx(file.0)].path.clone())
        .collect()
}

/// The version of the package that a name means in another one.
fn meaning(loaded: &Loaded, of: usize, name: &str) -> String {
    let package = &loaded.project.packages[loaded.packages[of].id];
    let (_, on) = package
        .dependencies
        .iter()
        .find(|(known, _)| known == name)
        .unwrap();
    let on = loaded
        .packages
        .iter()
        .find(|package| package.id == *on)
        .unwrap();
    format!("{} {}", on.name, on.version.unwrap())
}

#[test]
fn a_file_by_itself() {
    let folder = Folder::new("file");
    folder.write("hello.mos", "app Hello { }\n");
    folder.write("other.mos", "app Other { }\n");
    let loaded = folder.load("hello.mos");
    assert_eq!(codes(&loaded), []);
    assert_eq!(modules(&loaded.project), ["hello.mos"]);
    assert_eq!(loaded.packages[0].version, None);
    assert_eq!(loaded.lock_path(), None);
    let file = loaded.file_at(&folder.at("hello.mos")).unwrap();
    assert_eq!(loaded.place(file), Some(&*folder.at("hello.mos")));
    assert_eq!(
        &*loaded.project.sources().file(file).text,
        "app Hello { }\n"
    );
}

#[test]
fn a_package_from_every_path_into_it() {
    let folder = Folder::new("paths");
    folder.package("mail", "1.0.0", "");
    folder.write("mail/src/cards/track_row.mos", "");
    folder.write("mail/src/.hidden.mos", "");
    folder.write("mail/src/notes.txt", "");
    folder.write("mail/script.mos", "app Script { }\n");
    folder.write("mail/src/inner/mosaic.toml", "");
    folder.write("mail/src/inner/a.mos", "");
    for path in [
        "mail",
        "mail/mosaic.toml",
        "mail/src",
        "mail/src/mail.mos",
        "mail/src/cards",
    ] {
        let loaded = folder.load(path);
        assert_eq!(codes(&loaded), [], "{path}");
        assert_eq!(
            modules(&loaded.project),
            ["cards/track_row.mos", "mail.mos"],
            "{path}"
        );
        assert_eq!(packages(&loaded), ["mail 1.0.0"]);
        assert!(!folder.at("mail/mosaic.lock").exists());
    }
    // It isn't in the source root.
    assert_eq!(
        modules(&folder.load("mail/script.mos").project),
        ["script.mos"]
    );
}

#[test]
fn both_endings_mean_the_same() {
    let folder = Folder::new("endings");
    folder.write("hello.mosaic", "app Hello { }\n");
    let loaded = folder.load("hello.mosaic");
    assert_eq!(modules(&loaded.project), ["hello.mosaic"]);
    assert!(loaded.diagnostics.is_empty());

    folder.write("mail/mosaic.toml", "name = \"mail\"\nversion = \"0.1.0\"\n");
    folder.write("mail/src/mail.mos", "");
    folder.write("mail/src/cards/row.mosaic", "");
    folder.write("mail/src/Wrong.mosaic", "");
    folder.write("mail/src/notes.mosaics", "");
    let loaded = folder.load("mail");
    assert_eq!(
        modules(&loaded.project),
        ["Wrong.mosaic", "cards/row.mosaic", "mail.mos"]
    );
    let [error] = &loaded.diagnostics[..] else {
        panic!("{:?}", loaded.diagnostics);
    };
    assert!(
        error
            .notes
            .iter()
            .any(|note| note.contains("Rename `Wrong.mosaic`, for example to `wrong.mosaic`"))
    );
}

#[test]
fn paths_that_lead_nowhere() {
    let folder = Folder::new("nowhere");
    folder.write("examples/a.mos", "");
    folder.write("examples/a.txt", "");
    for (path, message, notes) in [
        ("missing", "there is no file or folder", 0),
        (
            "examples/a.txt",
            "is neither a package nor a `.mos` file",
            0,
        ),
        ("examples", "has no `mosaic.toml`, so it isn't a package", 1),
    ] {
        let loaded = folder.load(path);
        assert_eq!(loaded.diagnostics.len(), 1);
        let error = &loaded.diagnostics[0];
        assert!(error.message.contains(message), "{}", error.message);
        assert_eq!((error.code, error.notes.len()), ("package.file", notes));
        // It can be shown.
        mosaic_base::render::text(loaded.project.sources(), error, false);
    }
}

#[test]
fn packages_by_path() {
    let folder = Folder::new("by-path");
    folder.package(
        "app",
        "1.0.0",
        "dependencies.shared = { path = \"../shared\" }\ndependencies.ui = { path = \"ui\" }",
    );
    folder.package(
        "shared",
        "0.3.0",
        "dependencies.base = { path = \"../app/ui\" }",
    );
    folder.package("app/ui", "2.0.0", "");
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    assert_eq!(packages(&loaded), ["app 1.0.0", "shared 0.3.0", "ui 2.0.0"]);
    assert_eq!(meaning(&loaded, 0, "shared"), "shared 0.3.0");
    assert_eq!(meaning(&loaded, 0, "ui"), "ui 2.0.0");
    // The same folder is the same package under every name.
    assert_eq!(meaning(&loaded, 1, "base"), "ui 2.0.0");
    assert_eq!(loaded.project.root(), Some(loaded.packages[0].id));
}

#[test]
fn wrong_paths_and_circles() {
    let folder = Folder::new("circles");
    folder.package(
        "a",
        "1.0.0",
        "dependencies.gone = { path = \"../gone\" }\ndependencies.b = { path = \"../b\" }\ndependencies.a = { path = \".\" }",
    );
    folder.package("b", "1.0.0", "dependencies.c = { path = \"../c\" }");
    folder.package(
        "c",
        "1.0.0",
        "dependencies.back = { path = \"../a\" }\ndependencies.empty = { path = \"../empty\" }",
    );
    fs::create_dir_all(folder.at("empty")).unwrap();
    let loaded = folder.load("a");
    let mut found = codes(&loaded);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("package.cycle", "`a` depends on itself"),
            (
                "package.cycle",
                "`a` depends on itself through 2 other packages"
            ),
            (
                "package.file",
                "`../empty` has no `mosaic.toml`, so it isn't a package"
            ),
            ("package.file", "there is no folder `../gone`"),
        ]
    );
    let sources = loaded.project.sources();
    let circle = loaded
        .diagnostics
        .iter()
        .find(|one| one.message.contains("other packages"))
        .unwrap();
    assert_eq!(sources.slice(circle.span), "back");
    assert!(
        sources
            .file(circle.span.file)
            .path
            .ends_with("c/mosaic.toml")
    );
    assert_eq!(circle.notes, ["The circle is a → b → c → a."]);
}

#[test]
fn names_of_files() {
    let folder = Folder::new("names");
    folder.package("app", "1.0.0", "");
    for path in [
        "Track.mos",
        "let.mos",
        "my-cards/a.mos",
        "my-cards/b.mos",
        "fine/ok.mos",
    ] {
        folder.write(&format!("app/src/{path}"), "");
    }
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [
            ("module.name", "`Track` can't be the name of a module"),
            (
                "module.name",
                "`let` is a word of the language, so no module can have this name"
            ),
            (
                "module.name",
                "`my-cards` can't be the name of a folder of modules"
            ),
        ]
    );
    assert_eq!(
        loaded.diagnostics[0].notes[1],
        "Rename `Track.mos`, for example to `track.mos`."
    );
}

#[test]
fn files_that_are_not_text() {
    let folder = Folder::new("bytes");
    folder.package("app", "1.0.0", "");
    fs::write(folder.at("app/src/bad.mos"), b"const a: int = 1 // \xff\n").unwrap();
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [(
            "syntax.encoding",
            "this is not UTF-8 text: byte 20 can't be read"
        )]
    );
    assert_eq!(loaded.diagnostics[0].span.start, 20);
    assert_eq!(modules(&loaded.project), ["app.mos"]);
}

/// What imports from such a file says nothing about it: the file has its own error.
#[test]
fn imports_from_files_that_are_not_text() {
    let folder = Folder::new("bytes-imported");
    folder.package("cards", "1.0.0", "");
    folder.package(
        "app",
        "1.0.0",
        "dependencies.cards = { path = \"../cards\" }",
    );
    let bad = b"export const a: int = 1 // \xff\n";
    fs::write(folder.at("app/src/bad.mos"), bad).unwrap();
    fs::write(folder.at("cards/src/row.mos"), bad).unwrap();
    let write = |text: &str| fs::write(folder.at("app/src/app.mos"), text).unwrap();
    write(
        "import bad\nimport bad.{a}\nimport cards.row.{a as b}\n\nfunc main() { print(\"${a + b + bad.a}\") }\n",
    );
    let loaded = folder.load("app");
    let found = codes(&loaded);
    assert!(
        found.iter().all(|(code, _)| *code == "syntax.encoding"),
        "{found:?}"
    );
    assert_eq!(found.len(), 2);
    assert_eq!(crate::check(&loaded.project).diagnostics, []);

    write("import worse.{a}\n\nfunc main() { print(\"${a}\") }\n");
    let checked = crate::check(&folder.load("app").project);
    assert_eq!(checked.diagnostics[0].code, "import.unknown_module");
}

#[test]
fn languages_are_those_of_the_files() {
    let folder = Folder::new("languages");
    let languages = |loaded: &Loaded| -> Vec<String> {
        let program = crate::check(&loaded.project).program;
        program
            .languages
            .iter()
            .map(|tag| tag.to_string())
            .collect()
    };
    folder.package("app", "1.0.0", "");
    assert_eq!(languages(&folder.load("app")), [""; 0]);
    folder.write("app/languages/de.toml", "\"Save\" = \"Sichern\"\n");
    folder.write("app/languages/en.toml", "");
    folder.write("app/languages/de-AT.toml", "");
    folder.write("app/languages/fr.po", "");
    folder.write("app/languages/old/it.toml", "");
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    assert_eq!(languages(&loaded), ["en", "de", "de-AT"]);
    assert_eq!(modules(&loaded.project), ["app.mos"]);
    let shown: Vec<_> = (loaded.project.translations())
        .map(|file| &loaded.project.sources().file(file).path)
        .collect();
    assert!(
        shown
            .iter()
            .all(|path| path.contains("languages/") && path.ends_with(".toml")),
        "{shown:?}"
    );

    // A program can be written in another language, and can have only that one.
    folder.package("app", "1.0.0", "language = \"de\"");
    assert_eq!(languages(&folder.load("app")), ["de", "de-AT", "en"]);
    fs::remove_dir_all(folder.at("app/languages")).unwrap();
    assert_eq!(languages(&folder.load("app")), ["de"]);
    folder.package("app", "1.0.0", "language = \"german\"");
    let checked = crate::check(&folder.load("app").project);
    let problem = &checked.diagnostics[0];
    assert_eq!(
        (problem.code, &*problem.message),
        ("language.unknown", "`german` isn't a language")
    );
    assert_eq!(problem.fixes[0].edits[0].text, "\"de\"");
}

#[test]
fn translations_of_packages_are_checked() {
    let folder = Folder::new("translations");
    folder.package("cards", "1.0.0", "");
    folder.package(
        "app",
        "1.0.0",
        "dependencies.cards = { path = \"../cards\" }",
    );
    folder.write(
        "cards/languages/de.toml",
        "\"Hello $name\" = \"Hallo $nmae\"\n",
    );
    folder.write("app/languages/de_AT.toml", "");
    folder.write("app/languages/fr.toml", "\"Save\" = \n");
    let loaded = folder.load("app");
    let checked = crate::check(&loaded.project);
    // The language of a package that it uses isn't one of the program.
    assert_eq!(
        checked
            .program
            .languages
            .iter()
            .map(|tag| tag.as_str())
            .collect::<Vec<_>>(),
        ["en", "fr"]
    );
    let found = checked.diagnostics.iter().map(|problem| {
        let path = &loaded.project.sources().file(problem.span.file).path;
        (path.rsplit('/').next().unwrap(), problem.code)
    });
    let mut found: Vec<_> = found.collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("de.toml", "language.hole"),
            ("de_AT.toml", "language.unknown"),
            ("fr.toml", "package.file"),
        ]
    );
    // What isn't text is a problem of the loader, and the rest goes on.
    fs::write(folder.at("app/languages/fr.toml"), b"\"Save\" = \"\xff\"").unwrap();
    assert_eq!(folder.load("app").diagnostics[0].code, "syntax.encoding");
}

/// Everything that checking says, with the files where it says it.
fn checked(loaded: &Loaded) -> Vec<(String, String)> {
    let diagnostics = crate::check(&loaded.project).diagnostics.into_iter();
    let shown = |file| loaded.project.sources().file(file).path.clone();
    diagnostics
        .map(|one| (shown(one.span.file), one.message))
        .collect()
}

/// Two pictures never share a name, or one would be shown in place of the other.
#[test]
fn a_folder_with_the_name_of_a_package() {
    let folder = Folder::new("same_name");
    folder.package("cups", "1.0.0", "");
    folder.write("cups/a.svg", "<svg/>");
    let code = "export const cup = asset(\"a.svg\")\n";
    folder.write("cups/src/cups.mos", code);
    folder.write("photos/a.svg", "<svg/>");
    let code = "import cups.{cup}\nexport const all = [cup, asset(\"cups/a.svg\")]\n";
    let uses = "[dependencies]\ncups = { path = \"../cups\" }";
    let names = |assets: &str, code: &str| {
        folder.package("site", "1.0.0", &format!("{assets}\n{uses}"));
        folder.write("site/src/site.mos", code);
        let loaded = folder.load("site");
        assert_eq!(codes(&loaded), []);
        let found = crate::check(&loaded.project);
        assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
        let mut names: Vec<_> = found.assets.into_iter().map(|asset| asset.name).collect();
        names.sort();
        names
    };
    let named = "[assets]\ncups = \"../photos\"";
    assert_eq!(names(named, code), ["cups/a.svg", "packages/cups/a.svg"]);
    // A folder of its own.
    folder.write("site/cups/a.svg", "<svg/>");
    assert_eq!(names("", code), ["cups/a.svg", "packages/cups/a.svg"]);
    fs::remove_dir_all(folder.at("site/cups")).unwrap();
    let code = code.replace("asset(\"cups/a.svg\")", "cup");
    assert_eq!(names("", &code), ["cups/a.svg"]);
}

#[test]
fn folders_outside_of_the_package() {
    let folder = Folder::new("assets");
    folder.package("site", "1.0.0", "[assets]\nguide = \"../docs/guide\"");
    folder.write("docs/guide/start.md", "Hello");
    folder.write("docs/guide/pictures/a.svg", "<svg/>");
    folder.write(
        "docs/guide/dishes.json",
        "[{ \"photo\": \"pictures/a.svg\" }]",
    );
    let code = "export struct Dish { photo: image }
export const text = asset.text(\"guide/start.md\")
export const names = asset.names(\"guide\")
export const inner = asset.names(\"guide/pictures\")
export const dishes: List<Dish> = asset.value(\"guide/dishes.json\")
export const picture = asset(\"guide/pictures/a.svg\")
";
    folder.write("site/src/site.mos", code);
    let loaded = folder.load("site");
    assert_eq!(codes(&loaded), []);
    assert_eq!(checked(&loaded), []);
    let found = crate::check(&loaded.project);
    // All of them are looked at again when they change.
    let mut seen: Vec<PathBuf> = found
        .seen
        .iter()
        .map(|one| one.place().to_owned())
        .collect();
    seen.sort();
    let guide = |path: &str| folder.at("docs/guide").join(path);
    let expected = [
        folder.at("docs/guide"),
        guide("dishes.json"),
        guide("pictures"),
        guide("pictures/a.svg"),
        guide("start.md"),
    ];
    assert_eq!(seen, expected);
    let [asset] = &found.assets[..] else {
        panic!("{:?}", found.assets);
    };
    assert_eq!(asset.name, "guide/pictures/a.svg");
    let place = loaded.project.place_of_asset(asset);
    assert_eq!(place, Some(guide("pictures/a.svg")));

    // What is wrong in there, and what isn't there.
    folder.write(
        "docs/guide/dishes.json",
        "[{ \"photo\": \"picture/a.svg\" }, { \"photo\": \"../a.svg\" }]",
    );
    folder.write("docs/a.svg", "<svg/>");
    folder.write("site/a.svg", "<svg/>");
    let code = code.replace("guide/start", "guide/begin");
    folder.write("site/src/site.mos", &code);
    let loaded = folder.load("site");
    let found = checked(&loaded);
    let messages: Vec<(bool, &str)> = found
        .iter()
        .map(|(file, message)| (file.ends_with("docs/guide/dishes.json"), &**message))
        .collect();
    let expected = [
        (false, "the package has no file `guide/begin.md`"),
        (true, "the package has no file `guide/picture/a.svg`"),
        (true, "an asset is a file inside of the package"),
    ];
    assert_eq!(messages, expected);
    // The place in the file is known to editors.
    let file = crate::check(&loaded.project).diagnostics[1].span.file;
    let place = fs::canonicalize(guide("dishes.json")).unwrap();
    assert_eq!(loaded.place(file), Some(&*place));
}

#[test]
fn mistakes_in_folders_outside_of_the_package() {
    let folder = Folder::new("assets-wrong");
    folder.write("docs/guide/start.md", "Hello");
    folder.write("docs/note.md", "Hello");
    folder.write("site/Pictures/a.svg", "<svg/>");
    let lines = "[assets]
none = \"../docs/gide\"
note = \"../docs/note.md\"
pictures = \"../docs\"
guide = \"../docs/guide\"";
    folder.package("site", "1.0.0", lines);
    let loaded = folder.load("site");
    let expected = [
        ("package.file", "there is no folder `../docs/gide`"),
        (
            "package.file",
            "`../docs/note.md` is a file, and not a folder",
        ),
        (
            "package.file",
            "the package has a `pictures` itself, so nobody could say which of the two is meant",
        ),
    ];
    assert_eq!(codes(&loaded), expected);

    // A package that others use has to stand alone.
    folder.package("site", "1.0.0", "[assets]\nguide = \"../docs/guide\"");
    assert_eq!(codes(&folder.load("site")), []);
    folder.package("app", "1.0.0", "dependencies.site = { path = \"../site\" }");
    let loaded = folder.load("app");
    let message = "a package that others use can't read files outside of its folder";
    assert_eq!(codes(&loaded), [("asset.outside", message)]);
}

#[test]
fn a_missing_source_folder() {
    let folder = Folder::new("source");
    folder.write("app/mosaic.toml", "name = \"app\"\nversion = \"1.0.0\"\n");
    folder.write("app/main.mos", "");
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [(
            "package.file",
            "there is no folder `src` with the modules of the package"
        )]
    );
    let edit = &loaded.diagnostics[0].fixes[0].edits[0];
    assert_eq!((edit.span.start, &*edit.text), (0, "source = \".\"\n"));
    folder.write(
        "app/mosaic.toml",
        "source = \".\"\nname = \"app\"\nversion = \"1.0.0\"\n",
    );
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    assert_eq!(modules(&loaded.project), ["main.mos"]);
}

#[test]
fn versions_from_repositories() {
    let folder = Folder::new("git");
    folder.release("charts", "1.0.0", "");
    folder.release("charts", "2.1.0", "");
    folder.release("charts", "2.3.0", "");
    folder.release("charts", "2.9.0", "");
    let on_newer = folder.on("charts", "2.3");
    folder.release("widgets", "0.4.0", &on_newer);
    let lines = folder.on("charts", "2.1") + &folder.on("widgets", "0.4");
    let old = format!(
        "dependencies.old_charts = {{ git = \"{}\", version = \"1\" }}",
        folder.url("charts")
    );
    folder.package("app", "1.0.0", &(lines + &old));

    // Offline there is nothing yet.
    let loaded = folder.load_offline("app");
    assert_eq!(loaded.diagnostics.len(), 3);
    assert!(
        loaded
            .diagnostics
            .iter()
            .all(|one| one.code == "package.version")
    );
    assert!(!folder.at("app/mosaic.lock").exists());

    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    // Not 2.9, which nobody asks for, and both majors side by side.
    assert_eq!(
        packages(&loaded),
        ["app 1.0.0", "charts 2.3.0", "widgets 0.4.0", "charts 1.0.0"]
    );
    assert_eq!(meaning(&loaded, 0, "charts"), "charts 2.3.0");
    assert_eq!(meaning(&loaded, 2, "charts"), "charts 2.3.0");
    assert_eq!(meaning(&loaded, 0, "old_charts"), "charts 1.0.0");
    let charts = loaded.packages[1].id;
    let text = loaded
        .project
        .files()
        .map(|file| loaded.project.sources().file(file));
    assert!(text.into_iter().any(|file| file.text.contains("\"2.3.0\"")));
    assert_eq!(loaded.project.package_name(charts), "charts");

    let lock = fs::read_to_string(folder.at("app/mosaic.lock")).unwrap();
    // 2.1.0 is there too, because what it asks for has to be known.
    assert_eq!(lock.matches("[[package]]").count(), 4, "{lock}");
    assert_eq!(loaded.lock.versions.len(), 4);

    // Now everything is there, and no repository is needed.
    fs::rename(folder.at("charts"), folder.at("moved")).unwrap();
    fs::rename(folder.at("widgets"), folder.at("moved_too")).unwrap();
    let again = folder.load_offline("app");
    assert_eq!(codes(&again), []);
    assert_eq!(packages(&again), packages(&loaded));
    // Also without the lock, which comes out the same.
    fs::remove_file(folder.at("app/mosaic.lock")).unwrap();
    assert_eq!(codes(&folder.load("app")), []);
    assert_eq!(
        fs::read_to_string(folder.at("app/mosaic.lock")).unwrap(),
        lock
    );
}

#[test]
fn the_lock_keeps_the_commit() {
    let folder = Folder::new("lock");
    folder.release("charts", "1.0.0", "");
    folder.package("app", "1.0.0", &folder.on("charts", "1"));
    let loaded = folder.load("app");
    let first = loaded.lock.versions[0].commit.clone();
    // Somebody moves the tag.
    folder.write(
        "charts/src/charts.mos",
        "export const version: string = \"after the move\"\n",
    );
    folder.commit("charts", &[]);
    folder.git("charts", &["tag", "--force", "v1.0.0"]);
    fs::remove_dir_all(folder.at("cache")).unwrap();
    let loaded = folder.load("app");
    let found = codes(&loaded);
    assert_eq!((found.len(), found[0].0), (1, "package.moved"));
    assert!(!loaded.diagnostics[0].is_error());
    assert_eq!(loaded.lock.versions[0].commit, first);
    let has = |loaded: &Loaded, text: &str| {
        let files = loaded
            .project
            .files()
            .map(|file| loaded.project.sources().file(file));
        files.into_iter().any(|file| file.text.contains(text))
    };
    assert!(has(&loaded, "\"1.0.0\"") && !has(&loaded, "\"after the move\""));

    // A wrong hash is an error, whether the files are in the cache or not.
    let lock = fs::read_to_string(folder.at("app/mosaic.lock")).unwrap();
    let wrong = lock.replace("sha256:", "sha256:0");
    for step in 0..2 {
        if step == 1 {
            fs::remove_dir_all(folder.at("cache")).unwrap();
        }
        fs::write(folder.at("app/mosaic.lock"), &wrong).unwrap();
        let loaded = folder.load("app");
        assert_eq!(
            codes(&loaded),
            [(
                "package.changed",
                "the files of `charts` 1.0.0 aren't the ones in `mosaic.lock`"
            )]
        );
        assert_eq!(
            loaded.project.sources().slice(loaded.diagnostics[0].span),
            "\"1\""
        );
        // It stays as it is until somebody decides.
        assert_eq!(
            fs::read_to_string(folder.at("app/mosaic.lock")).unwrap(),
            wrong
        );
    }

    // A commit that is gone.
    let gone = lock.replace(&first, &"12".repeat(20));
    fs::write(folder.at("app/mosaic.lock"), gone).unwrap();
    let loaded = folder.load("app");
    let expected = "the commit 121212121212 of `charts` 1.0.0 in `mosaic.lock` isn't in the repository any more";
    assert_eq!(codes(&loaded), [("package.version", expected)]);
}

#[test]
fn a_changed_cache_is_repaired() {
    let folder = Folder::new("repair");
    folder.release("charts", "1.0.0", "");
    folder.package("app", "1.0.0", &folder.on("charts", "1"));
    let loaded = folder.load("app");
    let file = loaded.packages[1].source.join("charts.mos");
    // The files are only for reading, so somebody has to take trouble.
    fs::remove_file(&file).unwrap();
    fs::write(&file, "changed").unwrap();
    let offline = folder.load_offline("app");
    assert_eq!(offline.diagnostics[0].code, "package.changed");
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    // Others may be reading the wrong files at this moment, so the right ones are somewhere else.
    let repaired = loaded.packages[1].source.join("charts.mos");
    assert!(fs::read_to_string(&repaired).unwrap().contains("1.0.0"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed");
    assert_eq!(codes(&folder.load_offline("app")), []);
}

#[test]
fn other_results_in_the_lock_survive() {
    let folder = Folder::new("survive");
    folder.release("charts", "1.0.0", "");
    folder.package("app", "1.0.0", "");
    let own = "[kernel.blur]\nbest = \"simd\" # measured\n";
    folder.write("app/mosaic.lock", own);
    folder.load("app");
    assert_eq!(
        fs::read_to_string(folder.at("app/mosaic.lock")).unwrap(),
        own
    );
    folder.package("app", "1.0.0", &folder.on("charts", "1"));
    folder.load("app");
    let lock = fs::read_to_string(folder.at("app/mosaic.lock")).unwrap();
    assert!(lock.contains(own) && lock.contains("[[package]]"), "{lock}");
    // A dependency that is gone leaves.
    folder.package("app", "1.0.0", "");
    folder.load("app");
    let lock = fs::read_to_string(folder.at("app/mosaic.lock")).unwrap();
    assert!(
        lock.contains(own) && !lock.contains("[[package]]"),
        "{lock}"
    );
}

#[test]
fn tags_that_are_missing_or_unclear() {
    let folder = Folder::new("tags");
    folder.package("charts", "2.0.0", "");
    folder.commit("charts", &["2.0", "v2.0.0", "1.4.0", "unrelated"]);
    folder.package("app", "1.0.0", &folder.on("charts", "2"));
    // Two tags for one commit are fine.
    assert_eq!(codes(&folder.load("app")), []);

    folder.package("app", "1.0.0", &folder.on("charts", "2.5"));
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [("package.version", "`charts` has no version 2.5.0")]
    );
    let error = &loaded.diagnostics[0];
    assert_eq!(error.notes, ["Its versions are 2.0.0, 1.4.0."]);
    assert_eq!(error.fixes[0].edits[0].text, "\"2.0.0\"");
    assert_eq!(loaded.project.sources().slice(error.span), "\"2.5\"");

    folder.commit("charts", &["3.0.0"]);
    folder.commit("charts", &[]);
    // With a message, it is an object of its own.
    folder.git("charts", &["tag", "--annotate", "v3", "--message", "three"]);
    folder.package("app", "1.0.0", &folder.on("charts", "3"));
    let loaded = folder.load("app");
    let expected = "it isn't clear what version 3.0.0 of `charts` is: the tags `3.0.0` and `v3` name different commits";
    assert_eq!(codes(&loaded), [("package.version", expected)]);

    folder.package("app", "1.0.0", &folder.on("nothing_there", "1"));
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [(
            "package.version",
            "version 1.0.0 of `nothing_there` can't be fetched"
        )]
    );
    assert!(loaded.diagnostics[0].notes[0].starts_with("`git` says: "));
}

#[test]
fn tags_with_messages() {
    let folder = Folder::new("annotated");
    folder.package("charts", "1.0.0", "");
    folder.commit("charts", &[]);
    folder.git(
        "charts",
        &["tag", "--annotate", "v1.0.0", "--message", "one"],
    );
    folder.package("app", "1.0.0", &folder.on("charts", "1"));
    assert_eq!(codes(&folder.load("app")), []);
}

#[test]
fn packages_inside_of_a_repository() {
    let folder = Folder::new("inside");
    folder.package("suite/parts", "0.1.0", "");
    folder.release(
        "suite",
        "1.0.0",
        "dependencies.parts = { path = \"parts\" }",
    );
    folder.package("app", "1.0.0", &folder.on("suite", "1"));
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    assert_eq!(
        packages(&loaded),
        ["app 1.0.0", "suite 1.0.0", "parts 0.1.0"]
    );
    assert_eq!(meaning(&loaded, 1, "parts"), "parts 0.1.0");

    // A path out of it could lead to anything on this computer.
    folder.package("secret", "1.0.0", "");
    let out = format!(
        "dependencies.secret = {{ path = \"{}../../../../../secret\" }}",
        ""
    );
    folder.release("suite", "1.1.0", &out);
    folder.package("app", "1.0.0", &folder.on("suite", "1.1"));
    let loaded = folder.load("app");
    assert_eq!(loaded.diagnostics.len(), 1, "{:?}", codes(&loaded));
    assert_eq!(loaded.diagnostics[0].code, "package.refused");
    assert_eq!(packages(&loaded), ["app 1.0.0", "suite 1.1.0"]);
}

#[test]
fn circles_between_repositories() {
    let folder = Folder::new("git-circle");
    folder.release("a", "1.0.0", &folder.on("b", "1"));
    folder.release("b", "1.0.0", &folder.on("a", "1"));
    folder.package("app", "1.0.0", &folder.on("a", "1"));
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [("package.cycle", "`a` depends on itself through `b`")]
    );
    assert_eq!(
        loaded.project.sources().slice(loaded.diagnostics[0].span),
        "a"
    );
}

#[test]
fn foreign_code_has_to_be_allowed() {
    let folder = Folder::new("foreign");
    folder.package("plain", "1.0.0", "");
    folder.package("clib", "1.0.0", "");
    let block = "extern c \"unistd.h\" {\n  func getpid() -> int\n}\n";
    folder.write("clib/src/clib.mos", block);
    // What a package in between allows doesn't count.
    let lines = "dependencies.clib = { path = \"../clib\", foreign = true }";
    folder.package("charts", "1.0.0", lines);
    let app = |clib: &str, charts: &str| {
        let lines = format!(
            "[dependencies]\nplain = {{ path = \"../plain\" }}\nclib = {{ path = \"../clib\"{clib} }}\n\n[dependencies.charts]\npath = \"../charts\"{charts}"
        );
        folder.package("app", "1.0.0", &lines);
        folder.load("app")
    };
    let loaded = app("", "");
    let message = |name: &str| {
        let message = format!("`{name}` brings foreign code, and `mosaic.toml` doesn't allow it");
        ("package.foreign".to_owned(), message)
    };
    let found = |loaded: &Loaded| -> Vec<(String, String)> {
        let codes = codes(loaded).into_iter();
        codes
            .map(|(code, message)| (code.into(), message.into()))
            .collect()
    };
    let mut both = found(&loaded);
    both.sort();
    assert_eq!(both, [message("charts"), message("clib")]);
    let mut first: Vec<(&str, &str)> = Vec::new();
    for one in &loaded.diagnostics {
        assert!(!one.is_error());
        // Nobody is asked by `mosaic fix`, so it leaves this.
        assert_eq!(one.fixes[0].status, FixStatus::Likely);
        first.push((&one.notes[0], &one.fixes[0].edits[0].text));
    }
    first.sort_unstable();
    assert_eq!(
        first,
        [
            ("It has `extern c \"unistd.h\"`.", ", foreign = true"),
            (
                "It needs `clib`, which has `extern c \"unistd.h\"`.",
                "\nforeign = true"
            ),
        ]
    );
    assert_eq!(found(&app(", foreign = true", "\nforeign = true")), []);
    let refused = app(", foreign = false", "\nforeign = true");
    assert_eq!(found(&refused), [message("clib")]);
    assert_eq!(refused.diagnostics[0].fixes[0].edits[0].text, "true");
    // Whoever builds a package itself has its code in front of them.
    assert_eq!(found(&folder.load("clib")), []);
    let block = "extern swift \"./clib.swift\" {\n  func pid() -> int\n}\n";
    folder.write("clib/src/clib.mos", block);
    let loaded = app("", "\nforeign = true");
    assert_eq!(found(&loaded), [message("clib")]);
    let note = &loaded.diagnostics[0].notes[0];
    assert_eq!(note, "It has `extern swift \"./clib.swift\"`.");
}

#[test]
fn mistakes_in_packages_of_others() {
    let folder = Folder::new("others");
    folder.release("bad", "1.0.0", "colour = 1");
    folder.release("asks", "1.0.0", &folder.on("bad", "7"));
    folder.package(
        "app",
        "1.0.0",
        &(folder.on("bad", "1") + &folder.on("asks", "1")),
    );
    let loaded = folder.load("app");
    assert_eq!(
        codes(&loaded),
        [
            (
                "package.file",
                "`bad 1.0.0` can't be used: in its `mosaic.toml`, `colour` has no meaning here"
            ),
            ("package.version", "`bad` has no version 7.0.0"),
        ]
    );
    assert_eq!(loaded.diagnostics[1].notes[1], "`asks 1.0.0` asks for it.");
    // They are shown in the file of the user.
    for error in &loaded.diagnostics {
        assert_eq!(
            loaded.place(error.span.file),
            Some(&*folder.at("app/mosaic.toml"))
        );
    }
}

#[test]
fn links_and_settings_change_nothing() {
    // Line endings that would be converted, a link out of the repository, and a file name with a space.
    let folder = Folder::new("exact");
    folder.package("charts", "1.0.0", "");
    folder.write("charts/.gitattributes", "*.txt text eol=crlf\n");
    folder.write("charts/data/a b.txt", "one\ntwo\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/passwd", folder.at("charts/data/link")).unwrap();
    folder.commit("charts", &["1.0.0"]);
    folder.package("app", "1.0.0", &folder.on("charts", "1"));
    let loaded = folder.load("app");
    assert_eq!(codes(&loaded), []);
    let data = loaded.packages[1].folder.join("data");
    assert_eq!(fs::read(data.join("a b.txt")).unwrap(), b"one\ntwo\n");
    assert!(!Path::exists(&data.join("link")) && fs::symlink_metadata(data.join("link")).is_err());
}

#[test]
fn the_examples_load() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "mos")
            || path.join("mosaic.toml").exists()
        {
            let loader = Loader {
                save_lock: false,
                offline: true,
                ..Loader::default()
            };
            let loaded = loader.load(&path);
            assert_eq!(codes(&loaded), [], "{}", path.display());
            assert!(!modules(&loaded.project).is_empty());
        }
    }
}

#[test]
fn the_whole_library_is_in_the_compiler() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let files = super::files::find(&root).unwrap();
    assert!(!files.is_empty());
    let project = Project::new();
    let inside: Vec<_> = project.files().collect();
    assert_eq!(inside.len(), files.len());
    for file in files {
        let id = project
            .find(&format!("std/{}", file.path))
            .unwrap_or_else(|| panic!("{} is missing", file.path));
        assert_eq!(
            &*project.sources().file(id).text,
            fs::read_to_string(&file.place).unwrap(),
            "{}",
            file.path
        );
        assert!(project.is_std(id));
    }
}
