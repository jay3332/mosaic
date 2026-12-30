//! The list where packages are found by name.

use std::fs;

use mosaic_base::json::Json;

use super::stores::Folder;
use crate::{List, Listed, Problem, Store};

const CHARTS: &str = "about = \"Line, bar and pie charts\"\ngit = \"https://github.com/ana/charts\"\nwords = [\"graph\", \"plot\"]\n";
const MAPS: &str =
    "about = \"Maps with streets, and charts of the sea\"\ngit = \"https://github.com/ana/maps\"\n";

fn folder() -> Folder {
    let folder = Folder::new("list");
    folder.write("list/README.md", "How to add a package.\n");
    folder.write("list/packages/charts.toml", CHARTS);
    folder.write("list/packages/maps.toml", MAPS);
    folder
}

fn found(list: &List, words: &str) -> Vec<String> {
    let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
    let found = list.search(&words).into_iter();
    found.map(|package| package.name.clone()).collect()
}

#[test]
fn packages_are_found_by_what_they_say() {
    let folder = folder();
    let list = List::read(&folder.at("list")).unwrap();
    assert_eq!(list.mistakes, []);
    for (words, names) in [
        ("charts", &["charts", "maps"][..]),
        ("CHART", &["charts", "maps"]),
        ("plot", &["charts"]),
        ("streets charts", &["maps"]),
        ("", &["charts", "maps"]),
        // A part in the middle of a word means nothing.
        ("treets", &[]),
        ("charts nothing", &[]),
    ] {
        assert_eq!(found(&list, words), names, "{words}");
    }
    assert_eq!(list.closest("chrats"), Some("charts"));
    let maps = list.get("maps").unwrap();
    assert_eq!(maps.git, "https://github.com/ana/maps");
    assert_eq!(maps.license, None);
}

/// `site/test/packages.test.mjs` reads the same file, so that the page and the command agree.
#[test]
fn the_order_of_what_is_found() {
    let cases = Json::parse(include_str!("search.json")).unwrap();
    let all = |of: &Json, name: &str| of.at(name).and_then(Json::as_arr).unwrap().to_vec();
    let text = |of: &Json, name: &str| of.at(name).and_then(Json::as_str).unwrap().to_owned();
    let texts = |of: &Json, name: &str| -> Vec<String> {
        let texts = all(of, name);
        texts
            .iter()
            .map(|one| one.as_str().unwrap().to_owned())
            .collect()
    };
    let packages = all(&cases, "packages");
    let packages = packages.iter().map(|one| Listed {
        name: text(one, "name"),
        about: text(one, "about"),
        git: String::new(),
        words: texts(one, "words"),
        license: None,
        version: None,
        withdrawn: Vec::new(),
    });
    let list = List {
        packages: packages.collect(),
        mistakes: Vec::new(),
    };
    for case in all(&cases, "searches") {
        let words = text(&case, "words");
        assert_eq!(found(&list, &words), texts(&case, "found"), "{words:?}");
    }
}

#[test]
fn mistakes_in_a_list() {
    let folder = folder();
    for (name, text) in [
        ("Big", CHARTS),
        ("empty", ""),
        ("folder", "about = \"x\"\ngit = \"../charts\"\n"),
        ("more", &format!("{CHARTS}version = \"1.0.0\"\n")),
        (
            "password",
            "about = \"x\"\ngit = \"https://ana:secret@github.com/ana/charts\"\n",
        ),
        ("syntax", "about = \n"),
        (
            "two_lines",
            "about = \"a\\nb\"\ngit = \"https://github.com/ana/charts\"\n",
        ),
        (
            "words",
            "about = \"x\"\ngit = \"https://github.com/ana/charts\"\nwords = \"a\"\n",
        ),
    ] {
        folder.write(&format!("list/packages/{name}.toml"), text);
    }
    let list = List::read(&folder.at("list")).unwrap();
    assert_eq!(found(&list, ""), ["charts", "maps"]);
    let wrong: Vec<&str> = list.mistakes.iter().map(|(file, _)| &**file).collect();
    let expected = [
        "Big",
        "empty",
        "folder",
        "more",
        "password",
        "syntax",
        "two_lines",
        "words",
    ];
    assert_eq!(wrong, expected.map(|name| format!("{name}.toml")));
}

/// It has a file of its own, which a `mosaic` from before skips. A mistake in it takes nothing else away.
#[test]
fn the_license_of_a_package() {
    let folder = folder();
    folder.write("list/packages/maps.license", "MIT OR Apache-2.0\n");
    for (text, expected) in [
        ("MIT", Some("MIT")),
        ("", None),
        ("<b>MIT</b>", None),
        ("MIT\nand more", None),
        (&"M".repeat(61), None),
    ] {
        folder.write("list/packages/charts.license", text);
        let list = List::read(&folder.at("list")).unwrap();
        assert_eq!(found(&list, ""), ["charts", "maps"]);
        assert_eq!(list.get("charts").unwrap().license.as_deref(), expected);
        let maps = list.get("maps").unwrap();
        assert_eq!(maps.license.as_deref(), Some("MIT OR Apache-2.0"));
        let wrong: Vec<&str> = list.mistakes.iter().map(|(file, _)| &**file).collect();
        let wrong_ones = &["charts.license"][usize::from(expected.is_some())..];
        assert_eq!(wrong, wrong_ones, "{text}");
    }
    folder.write("list/packages/charts.license", "MIT");
    folder.commit("list", &[]);
    let list = folder.store().list(&folder.url("list")).unwrap();
    assert_eq!(list.get("charts").unwrap().license.as_deref(), Some("MIT"));
}

/// It is fetched once, asked again after a while, and is still there without a network.
#[test]
fn a_list_from_a_repository() {
    let folder = folder();
    folder.commit("list", &[]);
    let (url, store) = (folder.url("list"), folder.store());
    let offline = Store {
        offline: true,
        ..store.clone()
    };
    assert_eq!(offline.list(&url).unwrap_err(), Problem::Offline);
    assert_eq!(
        found(&store.list(&url).unwrap(), "charts"),
        ["charts", "maps"]
    );

    // Something new isn't seen at once.
    let new = MAPS.replace("maps", "sounds").replace("Maps", "Sounds");
    folder.write("list/packages/sounds.toml", &new);
    folder.commit("list", &[]);
    assert_eq!(store.list(&url).unwrap().packages.len(), 2);
    let lists = fs::read_dir(store.cache.join("lists")).unwrap();
    let place = lists.flatten().next().unwrap().path();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let note = fs::File::options().write(true).open(place.join("newest"));
    note.unwrap().set_modified(old).unwrap();
    assert_eq!(offline.list(&url).unwrap().packages.len(), 2);
    assert_eq!(store.list(&url).unwrap().packages.len(), 3);
    // The one from before is gone: a folder and the note are left.
    assert_eq!(fs::read_dir(&place).unwrap().count(), 2);

    // What was there last is better than nothing.
    let note = fs::File::options().write(true).open(place.join("newest"));
    note.unwrap().set_modified(old).unwrap();
    fs::rename(folder.at("list"), folder.at("gone")).unwrap();
    assert_eq!(store.list(&url).unwrap().packages.len(), 3);
}
