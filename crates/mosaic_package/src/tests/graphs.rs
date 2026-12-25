//! Programs with many packages, or with ones that are made to be hard.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use super::changes::texts;
use super::locks::messages;
use super::stores::Folder;
use crate::Packages;

impl Folder {
    /// Packages `p0`, `p1` and so on, each with paths to others.
    fn chain(&self, count: usize, to: impl Fn(usize) -> Vec<usize>) {
        for at in 0..count {
            let mut text = format!("name = \"p{at}\"\nversion = \"1.0.0\"\n[dependencies]\n");
            for other in to(at) {
                text += &format!("p{other} = {{ path = \"../p{other}\" }}\n");
            }
            self.write(&format!("p{at}/mosaic.toml"), &text);
        }
    }

    fn packages(&self, name: &str) -> Packages {
        self.resolver().packages(&self.at(name), &mut texts())
    }
}

/// Each way back is a circle, so there are more of them than of anything else, and one is enough to know.
#[test]
fn packages_that_all_depend_on_each_other() {
    let folder = Folder::new("circles");
    folder.chain(120, |at| (0..120).filter(|other| *other != at).collect());
    let start = Instant::now();
    let found = folder.packages("p0");
    assert!(start.elapsed() < Duration::from_secs(20));
    let errors = &found.diagnostics;
    assert!((1..=10).contains(&errors.len()), "{}", errors.len());
    for error in errors {
        assert_eq!(error.code, "package.cycle");
        let notes: usize = error.notes.iter().map(String::len).sum();
        assert!(notes < 1000, "{notes}");
    }
}

/// A small repository can have thousands of packages, each with thousands of dependencies that lead nowhere.
#[test]
fn more_dependencies_than_anybody_has() {
    let folder = Folder::new("nowhere");
    let start = Instant::now();
    let inner = |at: usize, line: &dyn Fn(usize) -> String| {
        let lines: String = (0..8000).map(line).collect();
        let text = format!("name = \"p{at}\"\nversion = \"1.0.0\"\n[dependencies]\n{lines}");
        folder.write(&format!("charts/p{at}/mosaic.toml"), &text);
    };
    let paths: String = (0..7)
        .map(|at| format!("p{at} = {{ path = \"p{at}\" }}\n"))
        .collect();
    let url = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{url}\", version = \"1\" }}\n"
    ));

    for at in 0..7 {
        inner(at, &|n| format!("a{n} = {{ path = \"x{at}-{n}\" }}\n"));
    }
    folder.release("charts", "1.0.0", &format!("[dependencies]\n{paths}"));
    let found = folder.check();
    assert_eq!(found.diagnostics.len(), 10, "{:?}", messages(&found)[0]);
    assert!(start.elapsed() < Duration::from_secs(20));

    // All of them are there, but nobody has so many.
    for at in 0..7 {
        inner(at, &|n| format!("a{n} = {{ path = \"../p0\" }}\n"));
    }
    folder.release("charts", "1.0.1", &format!("[dependencies]\n{paths}"));
    folder.app(&format!(
        "charts = {{ git = \"{url}\", version = \"1.0.1\" }}\n"
    ));
    let too_many = "the program has too many dependencies";
    let found = messages(&folder.check()).join("\n");
    let expected = format!("`charts 1.0.1` can't be used: {too_many}");
    assert!(found.starts_with(&expected), "{found}");
    // The same in a project of a stranger.
    let found = messages(&folder.packages("charts")).join("\n");
    assert!(found.starts_with(too_many), "{found}");
}

/// Each address of a server that says nothing takes two minutes, and a package can name thousands of them.
#[test]
fn many_repositories_that_fail() {
    let folder = Folder::new("fail");
    let lines = |count: usize| -> String {
        let line = |n| {
            format!(
                "a{n} = {{ git = \"{}{n}\", version = \"1\" }}\n",
                folder.url("x")
            )
        };
        (0..count).map(line).collect()
    };
    folder.app(&lines(60));
    let found = folder.check();
    let found = messages(&found);
    assert_eq!(found.len(), 60);
    let (tried, others) = found.split_at(40);
    for message in tried {
        assert!(message.ends_with("can't be fetched"), "{message}");
    }
    for (message, n) in others.iter().zip(40..) {
        let why = "because too many others can't be used";
        let expected = format!("nobody asked for version 1.0.0 of `a{n}`, {why}");
        assert_eq!(*message, expected);
    }
}

/// The language server finds packages in a thread with a small stack.
#[test]
fn a_long_chain_of_packages() {
    let folder = Folder::new("chain");
    folder.chain(3000, |at| vec![(at + 1).min(2999)]);
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(512 << 10);
        let found = thread.spawn_scoped(scope, || folder.packages("p0"));
        let found = found.unwrap().join().unwrap();
        assert_eq!(found.list.len(), 3000);
        assert_eq!(found.diagnostics.len(), 1);
        let names = found.list.iter().map(|one| one.manifest.name.clone());
        assert!(names.eq((0..3000).map(|at| format!("p{at}"))));
    });
}

/// What such a path leads to would become a part of the program, and a message about it would tell what is there.
#[test]
fn paths_out_of_a_repository() {
    let folder = Folder::new("native");
    let charts = |link: &str| {
        folder.release(
            "charts",
            "1.0.0",
            &format!("[dependencies]\ninner = {{ path = \"inner\" }}\n{link}"),
        );
        folder.write(
            "charts/inner/mosaic.toml",
            "name = \"inner\"\nversion = \"1.0.0\"\n[link.z]\nsources = [\"../native/z.c\", 'src\\..\\z.c']\ninclude = [\".\"]\n",
        );
        folder.commit("charts", &["v1.0.0"]);
        fs::remove_dir_all(folder.at("cache")).ok();
        fs::remove_file(folder.at("app/mosaic.lock")).ok();
        let url = folder.url("charts");
        folder.app(&format!(
            "charts = {{ git = \"{url}\", version = \"1\" }}\n"
        ));
        folder.check()
    };
    for (key, path) in [
        ("sources", "../../../../secret"),
        ("sources", "native/../../x.c"),
        ("include", "/"),
        ("linux.include", "/etc"),
        ("windows.folders", "C:/"),
        ("folders", "..\\\\x"),
    ] {
        let found = charts(&format!("[link.z]\n{key} = [\"{path}\"]\n"));
        let path = path.replace("\\\\", "\\");
        let expected =
            format!("`charts 1.0.0` can't be used: its path `{path}` leads out of the repository");
        assert_eq!(messages(&found), [expected], "{key}");
    }
    for path in ["../charts", "../../../../../..", "inner/../../x"] {
        let found = charts(&format!("out = {{ path = \"{path}\" }}\n"));
        let expected =
            format!("`charts 1.0.0` can't be used: its path `{path}` leads out of the repository");
        assert_eq!(messages(&found), [expected]);
    }
    // The file itself can't say that.
    let found = charts("out = { path = \"/\" }\n");
    let relative = "the path of a dependency is relative to the package";
    let expected = format!("`charts 1.0.0` can't be used: in its `mosaic.toml`, {relative}");
    assert_eq!(messages(&found), [expected]);
    let found = charts("[link.z]\nsources = [\"native/z.c\"]\n");
    assert_eq!(messages(&found), [""; 0]);
    // In a package of the user, it is up to the user.
    folder.app("[link.z]\nsources = [\"../native/z.c\"]\ninclude = [\"/usr/include/z\"]\n");
    assert_eq!(messages(&folder.check()), [""; 0]);
}

/// Then a `Dot` isn't a `Dot`, and the message about that can't say why.
#[test]
fn one_repository_under_two_addresses() {
    let folder = Folder::new("twins");
    let version = |url: &str| format!("{{ git = \"{url}\", version = \"1\" }}\n");
    folder.release("kinds", "1.0.0", "");
    let (here, there) = (
        folder.url("kinds"),
        folder.url("kinds").replace("/kinds", "/./kinds"),
    );
    let paint = format!("[dependencies]\nkinds = {}", version(&there));
    folder.release("paint", "1.0.0", &paint);
    let paint = format!("paint = {}", version(&folder.url("paint")));

    folder.app(&format!("kinds = {}{paint}", version(&here)));
    let found = folder.check();
    let expected =
        "another address leads to the repository of `kinds`, too, so its types are there twice";
    assert_eq!(messages(&found), [expected]);
    let warning = &found.diagnostics[0];
    assert!(!warning.is_error());
    assert_eq!(
        warning.notes[0],
        format!("It is `{there}`, and `paint 1.0.0` asks for it.")
    );
    // Once is enough, and the user can change nothing if both are somewhere else.
    folder.app(&format!("a = {}b = {}", version(&here), version(&there)));
    assert_eq!(folder.check().diagnostics.len(), 1);
    folder.app(&paint);
    assert_eq!(messages(&folder.check()), [""; 0]);
}
