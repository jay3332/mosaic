//! Commands that change dependencies: `add`, `remove` and `update`. Those of `mosaic_tools` try repositories.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::{fs, thread};

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST, Ran};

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

/// Puts a package with one module into a repository of its own, and into the list `own`.
fn publish(folder: &Folder, name: &str, module: &str) {
    folder.write(
        &format!("{name}/mosaic.toml"),
        format!("name = \"{name}\"\nversion = \"1.0.0\"\n"),
    );
    folder.write(&format!("{name}/src/{name}.mos"), module);
    for words in [
        &["init", "--quiet"][..],
        &["add", "--all"],
        &["commit", "--quiet", "--message", "x"],
        &["tag", "v1.0.0"],
    ] {
        let output = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(words)
            .current_dir(folder.path().join(name))
            .output()
            .expect("git");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{words:?}: {errors}");
    }
    // The path has letters that an address can't have.
    let path = folder.path().join(name);
    let path = path.to_string_lossy().replace('\\', "/");
    let mut url = format!("file://{}", if path.starts_with('/') { "" } else { "/" });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:._-~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url += &format!("%{byte:02X}");
        }
    }
    folder.write(
        &format!("own/packages/{name}.toml"),
        format!("about = \"About {name}\"\ngit = \"{url}\"\n"),
    );
}

/// From repositories to the files of a list, and from there to a program after the repositories are gone.
#[test]
fn a_list_as_files() {
    let folder = folder();
    publish(&folder, "charts", "export const width = 1\n");
    publish(
        &folder,
        "wrong",
        "export const width = 1\nexport const a = b\n",
    );
    let run = |cache: &str, words: &[&str]| {
        let mut command = folder.command(words);
        command
            .env("MOSAIC_CACHE", folder.path().join(cache))
            .env("MOSAIC_PACKAGES", folder.path().join("files"));
        Ran::of(command.output().expect("the program starts"))
    };
    // Not every repository is for everybody.
    let publish = ["publish-list", "own", "files"];
    let text = run("job", &publish).ended(0);
    assert!(
        text.contains("charts: only repositories at an `https://` address"),
        "{text}"
    );

    let publish = [&publish[..], &["--any-address", "--json"]].concat();
    let json = run("job", &publish).json(0);
    let all = |name: &str| json.at(name).and_then(Json::as_arr).unwrap().to_vec();
    let text = |json: &Json, name: &str| json.at(name).and_then(Json::as_str).unwrap().to_owned();
    assert_eq!(all("added").len(), 1);
    assert_eq!(text(&all("added")[0], "name"), "charts");
    let told = text(&all("told")[0], "message");
    assert!(
        told.contains("`mosaic check` finds in src/wrong.mos:2: "),
        "{told}"
    );
    let nothing = run("job", &publish).json(0);
    assert_eq!(nothing.at("number"), Some(&Json::Null));

    fs::rename(folder.path().join("charts"), folder.path().join("gone")).unwrap();
    let text = run("new", &["search", "charts"]).ended(0);
    assert!(
        text.starts_with("charts  About charts (1.0.0, file:///"),
        "{text}"
    );
    let text = run("new", &["add", "charts", "--in", "small"]).ended(0);
    assert!(
        text.starts_with("added charts 1.0.0 from file:///"),
        "{text}"
    );
    folder.write(
        "small/src/main.mos",
        "import charts.{width}\n\nexport const a = width\n",
    );
    run("new", &["check", "small"]).ended(0);
    // Another computer has only the lock.
    let lock = folder.read("small/mosaic.lock");
    run("other", &["check", "small"]).ended(0);
    assert_eq!(folder.read("small/mosaic.lock"), lock);
}

/// Whoever searches, adds or builds learns what to do when the server of a list has a problem.
#[test]
fn a_list_from_a_broken_server() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut part = [0];
                if stream.read_exact(&mut part).is_err() {
                    break;
                }
                head.extend(part);
            }
            let _ = stream.write_all(b"HTTP/1.1 503 No\r\nConnection: close\r\n\r\n");
        }
    });
    let folder = folder();
    let run = |words: &[&str]| {
        let mut command = folder.command(words);
        command
            .env("MOSAIC_CACHE", folder.path().join("empty"))
            .env("MOSAIC_PACKAGES", &address);
        Ran::of(command.output().expect("the program starts"))
    };
    for words in [
        &["search", "charts"][..],
        &["add", "charts", "--in", "small"],
    ] {
        let text = run(words).ended(3);
        assert!(text.contains("has the answer 503"), "{text}");
        assert!(text.contains("Try it again in some minutes"), "{text}");
    }
    let gone = "file:///nowhere/charts";
    let lines = format!("\n[dependencies]\ncharts = {{ git = \"{gone}\", version = \"1.0\" }}\n");
    folder.write("small/mosaic.toml", &format!("{MANIFEST}{lines}"));
    let json = run(&["check", "small", "--json"]).json(1);
    let text = json.to_string();
    assert!(
        text.contains("The list of packages didn't have it either"),
        "{text}"
    );
    assert!(text.contains("Try it again in some minutes"), "{text}");
}

/// The command for a list has a help of its own, and isn't in the one for everybody.
#[test]
fn the_command_for_a_list_is_hidden() {
    let folder = folder();
    let text = folder.run(&["publish-list", "--help"]).ended(0);
    assert!(
        text.contains("mosaic publish-list [options] <list> <files>"),
        "{text}"
    );
    let text = folder.run(&["help"]).ended(0);
    assert!(!text.contains("publish-list"), "{text}");
    folder.run(&["publish-list", "own"]).ended(2);
}
