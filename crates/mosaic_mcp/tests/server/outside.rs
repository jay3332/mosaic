//! Nothing from outside of the folder gets into an answer.

use mosaic_base::obj;

use crate::common::{Folder, MANIFEST, answer, call, lines, said, talk};

const SECRET: &str = "secret_word_4711";

/// A project in a folder, and something next to it that nobody may see.
fn beside() -> Folder {
    let folder = Folder::new(&[
        ("project/mosaic.toml", MANIFEST),
        (
            "project/src/main.mos",
            "func f() {}\n\nexport component Shown {\n  \"shown\"\n}\n",
        ),
        (
            "other/mosaic.toml",
            "name = \"other\"\nversion = \"1.0.0\"\n",
        ),
        ("project-two/a.mos", "x"),
    ]);
    folder.write(
        "other/src/main.mos",
        &format!("func {SECRET}() -> int = \"\"\n"),
    );
    folder.write("secret.mos", &format!("{SECRET} {SECRET}\n"));
    folder
}

/// The call that has no path. Those before it have one.
const DOCS: i32 = 6;

/// Uses every tool with a path, and gives what they say. None of it may have the secret.
#[track_caller]
fn all(folder: &Folder, path: Option<&str>) -> Vec<(bool, String)> {
    let arguments = || path.map_or(obj! {}, |path| obj! { "path" => path });
    let words = obj! { "words" => SECRET };
    let calls = [
        call(1, "check", arguments()),
        call(2, "outline", arguments()),
        call(3, "fix", arguments()),
        call(4, "tree", arguments()),
        call(5, "render", arguments()),
        call(DOCS, "docs", words),
    ];
    let answers = talk(folder.project_in("project"), lines(&calls));
    let found = (1..=DOCS).map(|id| {
        let (failed, text) = said(answer(&answers, id));
        // Asking for a word brings the word back.
        assert!(id == DOCS || !text.contains(SECRET), "{text}");
        assert!(
            id != DOCS || !text.contains(&format!("func {SECRET}")),
            "{text}"
        );
        (failed, text.to_owned())
    });
    found.collect()
}

#[test]
fn paths() {
    let folder = beside();
    let absolute = folder.path().join("other").to_string_lossy().into_owned();
    for path in [
        "../other",
        "../other/src/main.mos",
        "src/../../other",
        "./.././other",
        "../secret.mos",
        "../project-two/a.mos",
        "..",
        "/",
        "/etc/passwd",
        &absolute,
    ] {
        for (failed, text) in &all(&folder, Some(path))[..DOCS as usize - 1] {
            assert!(failed & text.contains("is outside of"), "{path}: {text}");
        }
    }
    // Nobody learns either whether something is there.
    for (_, text) in &all(&folder, Some("../nowhere"))[..DOCS as usize - 1] {
        assert!(text.contains("is outside of"), "{text}");
    }
    let inside = folder.path().join("project/src/main.mos");
    assert!(!all(&folder, Some(&inside.to_string_lossy()))[0].0);
    assert!(!all(&folder, Some("src/../src/main.mos"))[0].0);
    for odd in ["", ".", "src"] {
        assert!(!all(&folder, Some(odd))[0].0, "`{odd}`");
    }
    assert!(all(&folder, Some("a\0b"))[0].0);
}

/// `component` can come with a file, too.
#[test]
fn components() {
    let folder = beside();
    folder.write(
        "secret.mos",
        &format!("export component Secret {{\n  \"{SECRET}\"\n}}\n"),
    );
    let absolute = folder.path().join("secret.mos");
    for component in [
        "../secret.mos",
        "../secret.mos:Secret",
        "src/../../secret.mos:Secret",
        &absolute.to_string_lossy(),
        "/etc/passwd",
        "../other:Secret",
    ] {
        let arguments = || obj! { "component" => component };
        let calls = [call(1, "tree", arguments()), call(2, "render", arguments())];
        let answers = talk(folder.project_in("project"), lines(&calls));
        for id in [1, 2] {
            let (failed, text) = said(answer(&answers, id));
            assert!(failed && !text.contains(SECRET), "{component}: {text}");
        }
    }
}

#[test]
fn dependencies() {
    let folder = beside();
    let manifest = format!("{MANIFEST}\n[dependencies]\nother = {{ path = \"../other\" }}\n");
    folder.write("project/mosaic.toml", &manifest);
    for (failed, text) in &all(&folder, None)[..DOCS as usize - 1] {
        assert!(failed & text.contains("outside"), "{text}");
    }
    // A wider folder has both.
    let calls = lines(&[call(1, "check", obj! { "path" => "project" })]);
    let answers = folder.talk(calls);
    assert!(!said(answer(&answers, 1)).0);
}

/// An older version can have needed other places than this one, and the repository can be larger than the folder.
#[test]
fn older_versions() {
    let folder = beside();
    let git = |words: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(words)
            .current_dir(folder.path())
            .status();
        assert!(status.expect("git").success());
    };
    let shown = format!("export component Word {{\n  \"{SECRET}\"\n}}\n");
    folder.write("other/src/main.mos", &shown);
    git(&["init", "--quiet"]);
    let diff = || {
        let calls = lines(&[call(1, "diff", obj! { "component" => "Shown" })]);
        let answers = talk(folder.project_in("project"), calls);
        let (failed, text) = said(answer(&answers, 1));
        assert!(!text.contains(SECRET), "{text}");
        (failed, text.to_owned())
    };
    let absolute = folder.path().join("other");
    let absolute = absolute.to_string_lossy();
    let (fine, main) = (
        folder.read("project/mosaic.toml"),
        folder.read("project/src/main.mos"),
    );
    for other in ["../other", &absolute] {
        let used = "import other.main.{Word}\n\nexport component Shown {\n  Word()\n}\n";
        folder.write(
            "project/mosaic.toml",
            &format!("{fine}\n[dependencies]\nother = {{ path = \"{other}\" }}\n"),
        );
        folder.write("project/src/main.mos", used);
        git(&["add", "--all"]);
        git(&["commit", "--quiet", "--message", "With another one"]);
        folder.write("project/mosaic.toml", &fine);
        folder.write("project/src/main.mos", &main);
        diff();
    }
    git(&["add", "--all"]);
    git(&["commit", "--quiet", "--message", "Without it"]);
    folder.write(
        "project/src/main.mos",
        &main.replace("\"shown\"", "\"seen\""),
    );
    let (failed, text) = diff();
    assert!(!failed && text.contains("\"shown\" → \"seen\""), "{text}");
}

/// What a manifest can say about other places.
#[test]
fn manifests() {
    for (project, other) in [
        // Its lines would stand in a message.
        (
            "[dependencies]\nother = { path = \"../other\" }\n",
            "name = secret_word_4711\n",
        ),
        (
            "[dependencies]\nother = { path = \"../other\" }\n",
            "secret_word_4711",
        ),
        ("[dependencies]\nother = { path = \"../secret.mos\" }\n", ""),
        ("source = \"../other/src\"\n", ""),
        ("source = \"../other\"\n", ""),
        ("source = \"..\"\n", ""),
    ] {
        let folder = beside();
        if !other.is_empty() {
            folder.write("other/mosaic.toml", other);
        }
        folder.write("project/mosaic.toml", &format!("{MANIFEST}{project}"));
        for (failed, text) in &all(&folder, None)[..DOCS as usize - 1] {
            let has_errors = text.starts_with("nothing is shown as long as the program has errors");
            assert!(
                !failed || has_errors || text.contains("outside"),
                "{project}: {text}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_linked_lock() {
    let folder = beside();
    let manifest = format!("{MANIFEST}\n[dependencies]\nnear = {{ path = \"near\" }}\n");
    folder.write("project/mosaic.toml", &manifest);
    folder.write(
        "project/near/mosaic.toml",
        "name = \"near\"\nversion = \"1.0.0\"\n",
    );
    folder.write("project/near/src/a.mos", "export func a() {}\n");
    let (secret, link) = (
        folder.path().join("secret.mos"),
        folder.path().join("project/mosaic.lock"),
    );
    std::os::unix::fs::symlink(secret, link).expect("a link");
    let before = folder.read("secret.mos");
    for (failed, text) in &all(&folder, None)[..DOCS as usize - 1] {
        assert!(failed & text.contains("is outside of"), "{text}");
    }
    assert_eq!(folder.read("secret.mos"), before);

    // Nothing is there yet, and nothing may come there.
    let (new, link) = (
        folder.path().join("new"),
        folder.path().join("project/mosaic.lock"),
    );
    std::fs::remove_file(&link).expect("a link");
    std::os::unix::fs::symlink(&new, link).expect("a link");
    assert!(all(&folder, None)[0].0);
    assert!(!new.exists());
}

#[cfg(unix)]
#[test]
fn links() {
    use std::os::unix::fs::symlink;
    for (from, to) in [
        ("secret.mos", "project/src/linked.mos"),
        ("other/src", "project/src/linked"),
        ("other", "project/linked"),
        ("secret.mos", "project/linked.mos"),
    ] {
        let folder = beside();
        symlink(folder.path().join(from), folder.path().join(to)).expect("a link");
        let path = to.strip_prefix("project/");
        for (failed, text) in &all(&folder, path)[..DOCS as usize - 1] {
            assert!(failed & text.contains("is outside of"), "{to}: {text}");
        }
        // As a part of the program, too.
        all(&folder, None);
    }
    let folder = beside();
    std::fs::remove_file(folder.path().join("project/mosaic.toml")).expect("a file");
    folder.write("secret.toml", &format!("name = {SECRET}\n"));
    symlink(
        folder.path().join("secret.toml"),
        folder.path().join("project/mosaic.toml"),
    )
    .expect("a link");
    for (failed, _) in &all(&folder, None)[..DOCS as usize - 1] {
        assert!(failed);
    }
    for (failed, _) in &all(&folder, Some("src/main.mos"))[..DOCS as usize - 1] {
        assert!(failed);
    }
}

/// A folder where a whole life is isn't a project.
#[test]
fn everything() {
    let calls = lines(&[
        call(1, "check", obj! {}),
        call(2, "docs", obj! { "words" => "Button" }),
    ]);
    let project = mosaic_mcp::Project::new("/".as_ref()).expect("a folder");
    let answers = talk(project, calls);
    let (failed, text) = said(answer(&answers, 1));
    assert!(failed & text.contains("isn't a project"), "{text}");
    assert!(!said(answer(&answers, 2)).0);
}
