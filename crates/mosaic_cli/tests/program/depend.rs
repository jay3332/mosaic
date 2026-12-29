//! Commands that change dependencies: `add`, `remove` and `update`. Those of `mosaic_tools` try repositories.

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

/// Two packages next to each other.
fn folder() -> Folder {
    Folder::new(&[
        ("small/mosaic.toml", MANIFEST),
        ("small/src/main.mos", "const a = 1\n"),
        (
            "my charts/mosaic.toml",
            "name = \"charts\"\nversion = \"2.0.0\"\n",
        ),
        ("my charts/src/bars.mos", "export const width = 1\n"),
        (
            ".list/sea.toml",
            "about = \"Maps of the sea\"\ngit = \"https://github.com/ana/sea\"\n",
        ),
    ])
}

#[test]
fn add_and_remove_a_folder() {
    let folder = folder();
    let text = folder.run(&["add", "my charts", "--in", "small"]).ended(0);
    assert_eq!(
        text,
        "added charts from ../my charts\n\nModules to import: charts.bars\n"
    );
    let with = format!("{MANIFEST}\n[dependencies]\ncharts = {{ path = \"../my charts\" }}\n");
    assert_eq!(folder.read("small/mosaic.toml"), with);
    folder.write(
        "small/src/main.mos",
        "import charts.bars.{width}\n\nexport const a = width\n",
    );
    folder.run(&["check", "small"]).ended(0);

    // With another name. The place is seen from here, and the package can be any folder in it.
    let json = folder
        .run(&[
            "add",
            "my charts",
            "--name=other",
            "--in=small/src",
            "--json",
        ])
        .json(0);
    let first = &json.at("changes").and_then(Json::as_arr).unwrap()[0];
    let text = |name: &str| first.at(name).and_then(Json::as_str);
    assert_eq!(
        (text("name"), text("change"), text("path")),
        (Some("other"), Some("added"), Some("../my charts"))
    );

    let text = folder
        .run(&["remove", "--in", "small", "other", "charts"])
        .ended(0);
    assert_eq!(text, "removed charts\nremoved other\n");
    let text = folder.run(&["check", "small"]).ended(1);
    assert!(text.contains("import.unknown_module"), "{text}");
}

#[test]
fn nothing_to_update() {
    let folder = folder();
    folder.run(&["add", "my charts", "--in", "small"]).ended(0);
    let text = folder
        .run(&["update", "--newest", "--in", "small"])
        .ended(0);
    assert_eq!(text, "nothing to change in small\n");
    let text = folder.run(&["update", "charts", "--in", "small"]).ended(2);
    assert!(text.contains("which has no versions"), "{text}");
}

#[test]
fn what_is_missing_is_said() {
    let folder = folder();
    // This folder isn't a package.
    let text = folder.run(&["add", "my charts"]).ended(2);
    assert!(text.contains("--in <folder>"), "{text}");
    let text = folder.run(&["remove"]).ended(2);
    assert!(text.contains("mosaic remove charts"), "{text}");
    let text = folder.run(&["add", "button", "--in", "small"]).ended(2);
    assert!(text.contains("mosaic docs button"), "{text}");
    let text = folder
        .run(&["add", ".", "--name", "a b", "--in", "small"])
        .ended(2);
    assert!(text.contains("`--name <name>`"), "{text}");
    let text = folder.run(&["upgrade"]).ended(2);
    assert!(text.contains("mosaic update"), "{text}");
    assert_eq!(folder.read("small/mosaic.toml"), MANIFEST);
}

/// The names of dependencies are completed.
#[test]
fn completions_know_the_dependencies() {
    let folder = folder();
    folder.run(&["add", "my charts", "--in", "small"]).ended(0);
    let mut command = folder.command(&["__complete", "remove", "c"]);
    let output = command
        .current_dir(folder.path().join("small"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "charts\n");
}

#[test]
fn search_finds_packages() {
    let folder = Folder::new(&[
        (
            ".list/charts.toml",
            "about = \"Line and bar charts\"\ngit = \"https://github.com/ana/charts\"\nwords = [\"plot\"]\n",
        ),
        (
            ".list/sea.toml",
            "about = \"Maps of the sea\"\ngit = \"https://github.com/ana/sea\"\n",
        ),
    ]);
    let search = |words: &[&str]| {
        let arguments: Vec<&str> = ["search"].iter().chain(words).copied().collect();
        folder.run(&arguments)
    };
    assert_eq!(
        search(&["plot"]).ended(0),
        "charts  Line and bar charts (github.com/ana/charts)\n\nmosaic add charts adds the first one.\n"
    );
    let json = search(&["--json"]).json(0);
    let all = json.at("packages").and_then(Json::as_arr).unwrap();
    let names: Vec<_> = all
        .iter()
        .map(|one| one.at("name").and_then(Json::as_str))
        .collect();
    assert_eq!(names, [Some("charts"), Some("sea")]);
    assert_eq!(
        search(&["chrats"]).ended(0),
        "no package has to do with `chrats`\nThere is charts.\n"
    );
    folder.write(".list/wrong.toml", "about = 1\n");
    let text = search(&["sea"]).ended(1);
    assert!(
        text.contains("wrong.toml: `about` is missing, or isn't a text"),
        "{text}"
    );
}
