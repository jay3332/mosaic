//! `mosaic build`.

use std::fs;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

const APP: &str = "app Small {\n  targets { web, terminal }\n  window Main { Hello() }\n}\ncomponent Hello {\n  \"Hello\"\n}\n";

#[test]
fn makes_a_page() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["build"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let first = ran.out.lines().next().expect("a line");
    assert!(first.starts_with("web dist/web, "), "{first}");
    assert!(ran.out.contains("Left out `terminal`"), "{}", ran.out);
    assert!(folder.read("dist/web/index.html").contains("app.js"));
    assert!(!folder.path().join("dist/web/app.js.map").exists());
    let ran = folder.run(&["build", "--develop"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(folder.path().join("dist/web/app.js.map").exists());
}

#[test]
fn answers_programs() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["build", "-t", "web", "-o", "site", "--json"]);
    let answer = Json::parse(&ran.out).expect("JSON");
    let made = &answer.get("built").and_then(Json::as_arr).expect("a list")[0];
    assert_eq!(made.get("folder").and_then(Json::as_str), Some("site"));
    let files = made.get("files").and_then(Json::as_arr).expect("a list");
    for file in files {
        let path = file.get("path").and_then(Json::as_str).expect("a path");
        let size = file.get("size").and_then(Json::as_f64).expect("a size");
        let there = fs::metadata(folder.path().join("site").join(path)).expect("the file");
        assert_eq!(there.len() as f64, size, "{path}");
    }
}

#[test]
fn takes_files_along() {
    let main = "app Small {\n  window Main { Hello() }\n}\nextern js \"./ui/twice.js\" {\n  pure func twice(text: string) -> string\n}\n\
                component Hello {\n  Image(asset(\"a b.svg\"), label: twice(\"Dot\"))\n}\n";
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", main),
        ("a b.svg", picture),
        ("ui/twice.js", "export const twice = text => text + text;\n"),
    ]);
    let ran = folder.run(&["build"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert_eq!(folder.read("dist/web/assets/a b.svg"), picture);
    assert!(
        folder
            .read("dist/web/ui/twice.js")
            .contains("export const twice")
    );
}

#[test]
fn leaves_the_last_one_when_something_is_wrong() {
    let folder = Folder::package(APP);
    assert_eq!(folder.run(&["build"]).code, Some(0));
    let before = folder.read("dist/web/app.js");
    folder.write("src/main.mos", APP.replace("\"Hello\"", "Text(1 + true)"));
    let ran = folder.run(&["build"]);
    assert_eq!(ran.code, Some(1));
    assert!(ran.out.contains("src/main.mos:6"), "{}", ran.out);
    assert_eq!(folder.read("dist/web/app.js"), before);
    assert_eq!(
        fs::read_dir(folder.path().join("dist"))
            .expect("the folder")
            .count(),
        1
    );
}

#[test]
fn says_what_is_in_the_way() {
    let folder = Folder::package(APP);
    folder.write("mine/thesis.txt", "years");
    for (words, message) in [
        (
            &["build", "-o", "mine", "-t", "web"][..],
            "`mine` has files that no build has made",
        ),
        (
            &["build", "-o", "src/main.mos", "-t", "web"],
            "`src/main.mos` is a file, and the result needs a folder",
        ),
    ] {
        let ran = folder.run(words);
        assert_eq!(ran.code, Some(2), "{words:?}: {}", ran.err);
        assert!(ran.err.contains(message), "{words:?}: {}", ran.err);
    }
    assert_eq!(folder.read("mine/thesis.txt"), "years");
    folder.write("src/main.mos", APP.replace("web, ", ""));
    let ran = folder.run(&["build", "-t", "web"]);
    assert!(
        ran.err.contains("the app isn't made for `web`"),
        "{}",
        ran.err
    );
    assert_eq!(ran.code, Some(2));
    folder.write("src/main.mos", format!("{APP}extern js \"marked\" version \"18\" {{\n  pure func parse(text: string) -> string\n}}\n").replace("\"Hello\"", "Text(parse(\"a\"))"));
    let ran = folder.run(&["build", "-t", "web"]);
    assert!(
        ran.err.contains("the program uses `marked`"),
        "{}{}",
        ran.out,
        ran.err
    );
}
