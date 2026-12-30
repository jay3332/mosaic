//! Commands that write files: `new`, `fmt` and `fix`.

use crate::left_out::left_out;
use std::fs;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

#[test]
fn new_packages_have_no_problems() {
    let folder = Folder::new(&[]);
    for template in [
        "app",
        "bare",
        "phone",
        "dashboard",
        "site",
        "terminal",
        "tool",
        "game",
        "library",
    ] {
        let name = format!("my {template}");
        let text = folder.run(&["new", &name, "--template", template]).ended(0);
        assert!(text.contains(&format!("cd \"{name}\"")), "{text}");
        folder.run(&["fmt", "--check", &name]).ended(0);
        let text = folder.run(&["check", &name]).ended(0);
        assert!(text.starts_with("no problems"), "{text}");
        // It isn't made again.
        let text = folder.run(&["new", &name]).ended(2);
        assert!(text.contains("isn't empty"), "{text}");
    }
    let json = folder.run(&["new", "--json", "deep/inside"]).json(0);
    assert_eq!(json.at("name").and_then(Json::as_str), Some("inside"));
    let ignored = folder.read("deep/inside/.gitignore");
    assert_eq!(ignored, "/dist/\n/audit.json\n");
    // In the folder where one is.
    let here = Folder::new(&[(".gitignore", "notes\n")]);
    let text = here.run(&["new", "."]).ended(0);
    assert!(!text.contains("cd "), "{text}");
    assert_eq!(here.read(".gitignore"), "notes\n");
    here.run(&["check"]).ended(0);
}

#[test]
fn new_where_nothing_can_be_written() {
    let folder = Folder::new(&[("file", "")]);
    let text = folder.run(&["new", "file/app"]).ended(3);
    assert!(text.contains("can't be"), "{text}");
}

#[test]
fn fmt_formats_what_it_is_given() {
    let folder = Folder::package("const  a=1\n");
    folder.write("src/deep/b.mos", "const b = 1\n");
    folder.write("src/deep/c.mos", "const c   = 1\n");
    folder.write("note.txt", "const  a=1\n");
    let text = folder.run(&["fmt", "--check"]).ended(1);
    assert!(
        text.contains("src/main.mos") && text.contains("src/deep/c.mos"),
        "{text}"
    );
    assert!(!text.contains("b.mos"), "{text}");
    assert_eq!(folder.read("src/main.mos"), "const  a=1\n");

    folder.run(&["fmt", "src/deep/c.mos"]).ended(0);
    assert_eq!(folder.read("src/deep/c.mos"), "const c = 1\n");
    assert_eq!(folder.read("src/main.mos"), "const  a=1\n");
    folder.run(&["fmt", "."]).ended(0);
    assert_eq!(folder.read("src/main.mos"), "const a = 1\n");
    assert_eq!(folder.read("note.txt"), "const  a=1\n");
    folder.run(&["fmt", "--check"]).ended(0);
    let text = folder.run(&["fmt", "nothing"]).ended(2);
    assert!(text.contains("`nothing`"), "{text}");
}

#[test]
fn fmt_reads_standard_input() {
    let folder = Folder::new(&[]);
    let formatted = "const größe = 1\nconst b = 2\n";
    assert_eq!(
        folder
            .run_with(&["fmt", "-"], "const  größe=1\nconst b  = 2")
            .ended(0),
        formatted
    );
    let windows = folder
        .run_with(&["fmt", "-"], "const  größe=1\r\nconst b  = 2")
        .ended(0);
    assert_eq!(windows, formatted.replace('\n', "\r\n"));
    assert_eq!(
        folder.run_with(&["fmt", "-"], formatted).ended(0),
        formatted
    );
    assert_eq!(folder.run_with(&["fmt", "-"], "").ended(0), "");
    folder
        .run_with(&["fmt", "--check", "-"], formatted)
        .ended(0);
    folder
        .run_with(&["fmt", "--check", "-"], "const  a = 1\n")
        .ended(1);
    // An editor puts standard output into the file, so nothing else may be there.
    for input in [&b"const = = 1\n"[..], b"const a = \"\xff\"\n"] {
        let ran = folder.run_with(&["fmt", "-"], input);
        assert_eq!((ran.code, ran.out.as_str()), (Some(1), ""), "{ran:?}");
        assert!(ran.err.starts_with("error: "), "{ran:?}");
    }
}

#[test]
fn files_keep_their_line_endings_and_broken_ones_stay() {
    let folder = Folder::package("const  a=1\r\nconst b=2\r\n");
    folder.write("src/broken.mos", "const = = 1\n");
    folder.write("src/old.mos", b"const  a = \"\xf6\"\n");
    let text = folder.run(&["fmt"]).ended(1);
    assert!(text.contains("src/broken.mos:1:7"), "{text}");
    assert!(text.contains("src/old.mos"), "{text}");
    assert_eq!(
        folder.read("src/main.mos"),
        "const a = 1\r\nconst b = 2\r\n"
    );
    assert_eq!(folder.read("src/broken.mos"), "const = = 1\n");
    assert_eq!(
        fs::read(folder.path().join("src/old.mos")).unwrap(),
        b"const  a = \"\xf6\"\n"
    );
}

#[test]
fn fix_makes_what_is_certain() {
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        (
            "src/a.mos",
            "import b.{two, three}\r\n\r\nexport const four = two + two\r\n",
        ),
        (
            "src/b.mos",
            "export const two = 2\nexport const three = 3\n",
        ),
    ]);
    let before = folder.run(&["check"]).ended(0);
    assert!(before.contains("three"), "{before}");
    let text = folder.run(&["fix"]).ended(0);
    assert!(text.contains("src/a.mos"), "{text}");
    assert_eq!(
        folder.read("src/a.mos"),
        "import b.{two}\r\n\r\nexport const four = two + two\r\n"
    );
    assert_eq!(
        folder.run(&["check"]).ended(0),
        "no problems in small, 2 files\n"
    );
    // Nothing is left to do.
    let json = folder.run(&["fix", "--json"]).json(0);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(true));
}

#[test]
fn fix_leaves_what_a_person_has_to_decide() {
    let text = "export const kilometers = 1\nexport const b = kilometer + 1\n";
    let folder = Folder::package(text);
    let answer = folder.run(&["fix"]).ended(1);
    assert!(answer.contains("name.unknown"), "{answer}");
    assert_eq!(folder.read("src/main.mos"), text);
    folder.run(&["fix", "--all"]).ended(0);
    assert_eq!(
        folder.read("src/main.mos"),
        text.replace("kilometer +", "kilometers +")
    );
}

/// A folder that nobody may write to keeps its files, and the message says so.
#[cfg(unix)]
#[test]
fn a_folder_that_is_only_for_reading() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::package("const  a=1\n");
    let source = folder.path().join("src");
    fs::set_permissions(source.join("main.mos"), PermissionsExt::from_mode(0o444)).unwrap();
    fs::set_permissions(&source, PermissionsExt::from_mode(0o555)).unwrap();
    let can_write = fs::write(source.join("try"), "").is_ok();
    let ran = folder.run(&["fmt"]);
    let names: Vec<_> = fs::read_dir(&source)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    fs::set_permissions(&source, PermissionsExt::from_mode(0o755)).unwrap();
    if can_write {
        return left_out("administrators can write everywhere");
    }
    assert_eq!(ran.code, Some(3), "{ran:?}");
    assert!(
        ran.out.contains("`src/main.mos` can't be written"),
        "{ran:?}"
    );
    assert_eq!(names, ["main.mos"], "nothing else is left behind");
    assert_eq!(folder.read("src/main.mos"), "const  a=1\n");
}
