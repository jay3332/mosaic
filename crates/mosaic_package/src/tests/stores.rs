//! Versions from real repositories: what is kept, what is refused, and what happens to several at once.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, thread};

use crate::lock::LockedVersion;
use crate::store::{Room, hash_files};
use crate::{Files, Moved, Needed, Problem, Store, Version, canonical};

/// A folder that is removed at the end.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        // Two tests can take the same word.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic-store-{}-{number}-{name}", std::process::id());
        let folder = env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(canonical(&folder).unwrap())
    }

    pub fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    pub fn write(&self, path: &str, text: &str) {
        let place = self.at(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }

    /// Runs `git` in a repository without settings of the user, with something to read.
    pub fn git(&self, repository: &str, arguments: &[&str], input: &[u8]) -> String {
        let settings = self.at("no-settings");
        fs::write(&settings, "").unwrap();
        let mut child = Command::new("git")
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "init.defaultBranch=main", "-C"])
            .arg(self.at(repository))
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", &settings)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {errors}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// Commits everything in a folder, and puts tags on it.
    pub fn commit(&self, repository: &str, tags: &[&str]) {
        if !self.at(repository).join(".git").exists() {
            self.git(repository, &["init", "--quiet"], b"");
        }
        self.git(repository, &["add", "--all"], b"");
        let commit = ["commit", "--quiet", "--allow-empty", "--message", "x"];
        self.git(repository, &commit, b"");
        for tag in tags {
            self.git(repository, &["tag", "--force", tag], b"");
        }
    }

    /// Commits a tree that no `git add` would make: each entry has a mode, a path without folders, and a content.
    fn commit_tree(&self, repository: &str, tag: &str, entries: &[(&str, &str, &str)]) {
        if !self.at(repository).exists() {
            fs::create_dir_all(self.at(repository)).unwrap();
            self.git(repository, &["init", "--quiet"], b"");
        }
        let mut list = Vec::new();
        for (mode, path, content) in entries {
            let (kind, object) = match *mode {
                "160000" => ("commit", "1".repeat(40)),
                "040000" => ("tree", (*content).to_owned()),
                _ => {
                    let input = ["hash-object", "-w", "--stdin"];
                    ("blob", self.git(repository, &input, content.as_bytes()))
                }
            };
            list.extend(format!("{mode} {kind} {object}\t{path}\0").bytes());
        }
        let tree = self.git(repository, &["mktree", "-z", "--missing"], &list);
        let commit = self.git(repository, &["commit-tree", &tree, "-m", "x"], b"");
        self.git(repository, &["tag", "--force", tag, &commit], b"");
    }

    /// `file:///tmp/x`, and `file:///C:/x` on Windows.
    pub fn url(&self, repository: &str) -> String {
        let path = self.at(repository).to_string_lossy().replace('\\', "/");
        let slash = if path.starts_with('/') { "" } else { "/" };
        format!("file://{slash}{path}")
    }

    pub fn store(&self) -> Store {
        Store {
            cache: self.at("cache"),
            offline: false,
            files: None,
        }
    }

    pub fn get(&self, repository: &str, version: &str) -> Result<Files, Problem> {
        let version = Version::parse_short(version).unwrap();
        let mut files = self.store().get(&self.url(repository), &[(version, None)]);
        files.remove(0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const V1: Version = Version::new(1, 0, 0);

fn lock(files: &Files) -> LockedVersion {
    LockedVersion {
        git: String::new(),
        version: V1,
        commit: files.commit.clone(),
        hash: files.hash.clone(),
    }
}

/// Every file below a folder.
fn paths(folder: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                let path = path.strip_prefix(folder).unwrap();
                found.push(path.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn several_versions_together() {
    let folder = Folder::new("together");
    for version in ["1.0.0", "1.1.0", "2.0.0"] {
        folder.write("charts/version.txt", version);
        folder.commit("charts", &[&format!("v{version}")]);
    }
    let v = |text: &str| Version::parse_short(text).unwrap();
    let needed = ["1.0.0", "2", "3", "1.1"].map(|version| (v(version), None));
    let files = folder.store().get(&folder.url("charts"), &needed);
    for (at, expected) in [(0, "1.0.0"), (1, "2.0.0"), (3, "1.1.0")] {
        let folder = &files[at].as_ref().unwrap().folder;
        assert_eq!(
            fs::read_to_string(folder.join("version.txt")).unwrap(),
            expected
        );
    }
    // One that isn't there doesn't disturb the others.
    let all = vec![v("1"), v("1.1"), v("2")];
    assert_eq!(files[2], Err(Problem::NoTag(all.clone().into())));
    assert_eq!(folder.store().versions(&folder.url("charts")), Ok(all));

    // By commit, whether a tag names them or not.
    let locked = [0, 1].map(|at| lock(files[at].as_ref().unwrap()));
    folder.git("charts", &["tag", "--delete", "v1.0.0"], b"");
    fs::remove_dir_all(folder.at("cache")).unwrap();
    let needed = [(V1, Some(&locked[0])), (v("2"), Some(&locked[1]))];
    let again = folder.store().get(&folder.url("charts"), &needed);
    let mut expected = files[..2].to_vec();
    expected[0].as_mut().unwrap().moved = Some(Moved::Gone);
    assert_eq!(again, expected);
    // What isn't finished is gone.
    assert_eq!(paths(&folder.at("cache/packages/work")), ["lock"]);
}

#[test]
fn a_hash_is_of_what_is_there() {
    let folder = Folder::new("hash");
    folder.write("charts/b/two.txt", "2");
    folder.write("charts/b.txt", "1");
    folder.write("charts/a é.txt", "3");
    folder.commit("charts", &["1.0.0"]);
    let files = folder.get("charts", "1").unwrap();
    assert_eq!(paths(&files.folder), ["a é.txt", "b.txt", "b/two.txt"]);
    assert_eq!(hash_files(&files.folder).unwrap(), files.hash);
    // It never changes, or everybody's locks would be wrong.
    assert_eq!(
        files.hash,
        "sha256:2835507aa7c8f93c5c0f652257bfd3d3545f7fc6217642346a6580a624908f35"
    );
}

/// A `mosaic.toml` can name 5,000 versions that aren't there, and a repository have half a million that are. With a list for
/// each error, this took all memory.
#[test]
fn many_versions_that_are_not_there() {
    let folder = Folder::new("not-there");
    folder.write("charts/a.mos", "");
    folder.commit("charts", &["1.0.0", "2.0.0"]);
    let needed = [1, 2].map(|patch| (Version::new(3, 0, patch), None));
    let found = folder.store().get(&folder.url("charts"), &needed);
    let [Err(Problem::NoTag(one)), Err(Problem::NoTag(other))] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(one.len(), 2);
    assert!(Arc::ptr_eq(one, other));
}

/// Whoever finds another address with the same digits could put other files there. That takes 2^48 tries for 12 digits,
/// which is an afternoon for a graphics card.
#[test]
fn folders_of_repositories_never_meet() {
    let folder = Folder::new("meet");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &["1.0.0"]);
    let files = folder.get("charts", "1").unwrap();
    let name = files.folder.parent().unwrap().file_name().unwrap();
    let digits = name.to_str().unwrap().strip_prefix("charts-").unwrap();
    assert!(digits.len() >= 32, "{digits}");
}

#[test]
fn hidden_files_links_and_repositories_are_left_out() {
    let folder = Folder::new("left-out");
    folder.commit_tree(
        "charts",
        "1.0.0",
        &[
            ("100644", ".gitmodules", "[submodule \"x\"]"),
            ("100644", ".envrc", "rm -rf ~"),
            ("120000", "link", "/etc/passwd"),
            ("100755", "run.sh", "echo"),
            ("160000", "inner", ""),
            ("100644", "mosaic.toml", ""),
        ],
    );
    let files = folder.get("charts", "1").unwrap();
    assert_eq!(paths(&files.folder), ["mosaic.toml", "run.sh"]);
    assert!(fs::symlink_metadata(files.folder.join("link")).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Nobody can run it or change it by accident.
        let mode = fs::metadata(files.folder.join("run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o333, 0);
    }
}

#[test]
fn names_that_mean_something_else_elsewhere() {
    let folder = Folder::new("names");
    let long = "x".repeat(161);
    for (path, expected) in [
        ("a:b", "the name of its file `a:b` doesn't work on Windows"),
        (
            "a\\..\\..\\b",
            "the name of its file `a\\..\\..\\b` doesn't work on Windows",
        ),
        (
            "C:\\x",
            "the name of its file `C:\\x` doesn't work on Windows",
        ),
        (
            "what?",
            "the name of its file `what?` doesn't work on Windows",
        ),
        (
            "dot.",
            "the name of its file `dot.` doesn't work on Windows",
        ),
        (
            "space ",
            "the name of its file `space ` doesn't work on Windows",
        ),
        (
            "a\nb",
            "the name of its file `a\\nb` doesn't work on Windows",
        ),
        (
            "\u{1b}[31mred",
            "the name of its file `\\u{1b}[31mred` doesn't work on Windows",
        ),
        (
            "aux",
            "the name of its file `aux` is the one of a device on Windows",
        ),
        (
            "Aux.tar.gz",
            "the name of its file `Aux.tar.gz` is the one of a device on Windows",
        ),
        (
            "COM1.txt",
            "the name of its file `COM1.txt` is the one of a device on Windows",
        ),
        (
            "lpt²",
            "the name of its file `lpt²` is the one of a device on Windows",
        ),
        (&*long, "has more than 160 bytes"),
    ] {
        folder.commit_tree("bad", "1.0.0", &[("100644", path, "")]);
        let _ = fs::remove_dir_all(folder.at("cache"));
        match folder.get("bad", "1") {
            Err(Problem::Refused(why)) => assert!(why.ends_with(expected), "{path:?}: {why}"),
            other => panic!("{path:?}: {other:?}"),
        }
        assert_eq!(paths(&folder.at("cache/packages/work")), ["lock"]);
    }
    // These only look like it.
    let fine = [
        "auxiliary",
        "com",
        "com10",
        "com1x.txt",
        "console",
        "nul_",
        "a.con",
    ];
    let entries: Vec<_> = fine.iter().map(|name| ("100644", *name, "")).collect();
    folder.commit_tree("good", "1.0.0", &entries);
    assert_eq!(
        paths(&folder.get("good", "1").unwrap().folder).len(),
        fine.len()
    );
}

#[test]
fn names_that_are_the_same_elsewhere() {
    let folder = Folder::new("same");
    let inner = |name: &str| {
        folder.commit_tree("inner", "1.0.0", &[("100644", name, name)]);
        folder.git("inner", &["rev-parse", "1.0.0^{tree}"], b"")
    };
    let (one, two) = (inner("one"), inner("two"));
    for (entries, expected) in [
        (
            vec![("100644", "Read", ""), ("100644", "read", "")],
            "`Read` and `read`",
        ),
        (
            vec![("100644", "É", ""), ("100644", "é", "")],
            "`É` and `é` differ only in upper and lower case",
        ),
        // The same letter in two ways, which looks the same everywhere.
        (
            vec![("100644", "e\u{301}", ""), ("100644", "é", "")],
            "`e\\u{301}` and `é` differ only in how Unicode writes an accent",
        ),
        (
            vec![
                ("100644", "O\u{323}\u{301}", ""),
                ("100644", "ó\u{323}", ""),
            ],
            "`O\\u{323}\\u{301}` and `ó\\u{323}` differ only in how Unicode writes an accent",
        ),
        (
            vec![
                ("040000", "\u{1112}\u{1161}\u{11ab}", &*one),
                ("040000", "한", &*two),
            ],
            "`\u{1112}\u{1161}\u{11ab}` and `한` differ only in how",
        ),
        // macOS compares what is left when all letters are in upper case.
        (
            vec![("100644", "Maß", ""), ("100644", "mass", "")],
            "`Maß` and `mass` are the same in upper case",
        ),
        (
            vec![("100644", "ﬁn", ""), ("100644", "fin", "")],
            "`fin` and `ﬁn` are the same in upper case",
        ),
        (
            vec![("100644", "ος", ""), ("100644", "οσ", "")],
            "`ος` and `οσ` are the same in upper case",
        ),
        // Folders that would become one.
        (
            vec![("040000", "Src", &*one), ("040000", "src", &*two)],
            "`Src` and `src`",
        ),
        (
            vec![("100644", "SRC", ""), ("040000", "src", &*two)],
            "`SRC` and `src`",
        ),
    ] {
        // Objects of the inner trees have to be there.
        let _ = fs::remove_dir_all(folder.at("cache"));
        folder.commit_tree("inner", "2.0.0", &entries);
        match folder.get("inner", "2") {
            Err(Problem::Refused(why)) => assert!(why.starts_with(expected), "{why}"),
            other => panic!("{expected}: {other:?}"),
        }
    }
    // These are different everywhere.
    let fine = [
        "e",
        "é",
        "è",
        "ẹ",
        "ẹ\u{301}",
        "ñ",
        "n",
        "ọ",
        "か",
        "が",
        "한",
        "하",
        "ß",
        "s",
        "ı",
        "i",
        "σ",
    ];
    let entries: Vec<_> = fine.iter().map(|name| ("100644", *name, "")).collect();
    folder.commit_tree("inner", "3.0.0", &entries);
    let found = folder.get("inner", "3").unwrap();
    assert_eq!(paths(&found.folder).len(), fine.len());
}

#[test]
fn a_repository_that_never_ends() {
    // Ten trees, each with ten times the one before: 10,000,000,000 files, and nearly nothing to send. The same with what
    // is left out, and with folders that have nothing in them.
    let link = ("120000", "x", "/");
    for (name, leaf, expected) in [
        ("files", Some(("100644", "x", "")), "20000 files"),
        (
            "hidden",
            Some(("100644", ".x", "")),
            "80000 files and folders",
        ),
        ("links", Some(link), "80000 files and folders"),
        ("empty", None, "80000 files and folders"),
    ] {
        let folder = Folder::new(&format!("bomb-{name}"));
        folder.commit_tree("bomb", "0.0.1", leaf.as_slice());
        let mut inner = folder.git("bomb", &["rev-parse", "0.0.1^{tree}"], b"");
        for _ in 0..10 {
            let names: Vec<String> = (0..10).map(|n| format!("n{n}")).collect();
            let entries: Vec<_> = names
                .iter()
                .map(|name| ("040000", &**name, &*inner))
                .collect();
            folder.commit_tree("bomb", "1.0.0", &entries);
            inner = folder.git("bomb", &["rev-parse", "1.0.0^{tree}"], b"");
        }
        let start = Instant::now();
        let expected = format!("it has more than {expected}");
        assert_eq!(folder.get("bomb", "1"), Err(Problem::Refused(expected)));
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}

/// All limits hold for each version, and a repository can have any number of them.
#[test]
fn many_versions_of_the_same() {
    let folder = Folder::new("zeros");
    folder.write("zeros/a", &"0".repeat(1 << 20));
    let versions: Vec<String> = (0..6).map(|n| format!("1.{n}.0")).collect();
    let names: Vec<&str> = versions.iter().map(|name| &**name).collect();
    folder.commit("zeros", &names);
    let needed: Vec<Needed> = (0..6).map(|n| (Version::new(1, n, 0), None)).collect();
    let url = folder.url("zeros");
    let refused = |why: &str| Err(Problem::Refused(why.to_owned()));
    // The second time they are in the cache. They count all the same, or it would grow with every check.
    for _ in 0..2 {
        let found = folder
            .store()
            .get_within(&url, &needed, &Room::new(100, 3 << 20));
        assert_eq!(
            found.iter().filter(|files| files.is_ok()).count(),
            2,
            "{found:?}"
        );
        let expected = "the packages of the program are too large together";
        assert_eq!(found[2], refused(expected));
    }
    let _ = fs::remove_dir_all(folder.at("cache"));
    for _ in 0..2 {
        let found = folder
            .store()
            .get_within(&url, &needed, &Room::new(3, 1 << 40));
        assert_eq!(
            found.iter().filter(|files| files.is_ok()).count(),
            3,
            "{found:?}"
        );
        let expected = "the program has too many packages";
        assert_eq!(found[3], refused(expected));
    }
}

/// 300 kB that become 150,000 folders with 2,000 files.
#[test]
fn a_repository_with_long_ways() {
    let folder = Folder::new("ways");
    folder.commit_tree("ways", "0.0.1", &[("100644", "x", "")]);
    let mut inner = folder.git("ways", &["rev-parse", "0.0.1^{tree}"], b"");
    for _ in 0..75 {
        folder.commit_tree("ways", "0.0.1", &[("040000", "d", &inner)]);
        inner = folder.git("ways", &["rev-parse", "0.0.1^{tree}"], b"");
    }
    let names: Vec<String> = (0..2000).map(|n| format!("n{n}")).collect();
    let entries: Vec<_> = names
        .iter()
        .map(|name| ("040000", &**name, &*inner))
        .collect();
    folder.commit_tree("ways", "1.0.0", &entries);
    let expected = "it has more than 80000 files and folders".to_owned();
    assert_eq!(folder.get("ways", "1"), Err(Problem::Refused(expected)));
}

#[test]
fn files_that_are_too_large() {
    let folder = Folder::new("large");
    fs::create_dir_all(folder.at("large")).unwrap();
    // Zeros, which are nothing to send but would fill the disk.
    for name in ["a", "b", "c"] {
        let file = fs::File::create(folder.at("large").join(name)).unwrap();
        file.set_len(100 << 20).unwrap();
    }
    folder.commit("large", &["1.0.0"]);
    let expected = "its files have more than 256 MB".to_owned();
    assert_eq!(folder.get("large", "1"), Err(Problem::Refused(expected)));
}

#[test]
fn a_tag_on_something_else() {
    let folder = Folder::new("no-commit");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &[]);
    let object = folder.git("charts", &["rev-parse", "HEAD:a.txt"], b"");
    folder.git("charts", &["tag", "1.0.0", &object], b"");
    let expected = "its tag `1.0.0` doesn't name a commit".to_owned();
    assert_eq!(folder.get("charts", "1"), Err(Problem::Refused(expected)));
}

#[test]
fn repositories_with_long_names() {
    let folder = Folder::new("sha256");
    folder.write("charts/a.txt", "1");
    fs::create_dir_all(folder.at("charts")).unwrap();
    folder.git(
        "charts",
        &["init", "--quiet", "--object-format=sha256"],
        b"",
    );
    folder.commit("charts", &["1.0.0"]);
    let files = folder.get("charts", "1").unwrap();
    assert_eq!(files.commit.len(), 64);
    let locked = lock(&files);
    fs::remove_dir_all(folder.at("cache")).unwrap();
    let again = folder
        .store()
        .get(&folder.url("charts"), &[(V1, Some(&locked))]);
    assert_eq!(again, [Ok(files)]);
}

#[test]
fn files_are_only_read_again_when_they_look_different() {
    let folder = Folder::new("stamp");
    folder.write("charts/a.txt", "1");
    folder.write("charts/b/c.txt", "2");
    folder.commit("charts", &["1.0.0"]);
    let files = folder.get("charts", "1").unwrap();
    let offline = Store {
        offline: true,
        ..folder.store()
    };
    let look = || offline.get(&folder.url("charts"), &[(V1, None)]).remove(0);
    let place = files.folder.join("b/c.txt");
    let times = fs::File::open(&place)
        .unwrap()
        .metadata()
        .unwrap()
        .modified()
        .unwrap();
    let rewrite = |text: &str, time: SystemTime| {
        fs::remove_file(&place).unwrap();
        fs::write(&place, text).unwrap();
        let file = fs::File::options().write(true).open(&place).unwrap();
        file.set_modified(time).unwrap();
    };

    // The same content with another time, as in a copy of the cache: that is fine, and noted.
    rewrite("2", times + Duration::from_secs(5));
    let notes = || {
        let entries = fs::read_dir(files.folder.parent().unwrap()).unwrap();
        let mut notes = entries.map(|entry| entry.unwrap().path());
        let note = notes.find(|path| path.extension().is_some_and(|e| e == "commit"));
        fs::read_to_string(note.unwrap()).unwrap()
    };
    let before = notes();
    assert_eq!(look(), Ok(files.clone()));
    assert_ne!(notes(), before);
    let before = notes();
    assert_eq!(look(), Ok(files.clone()));
    assert_eq!(notes(), before);

    // Other files, and files that were added, taken away or replaced.
    rewrite("3", times);
    let changed = look();
    assert_eq!(changed, Err(Problem::Offline));
    let locked = lock(&files);
    let found = offline.get(&folder.url("charts"), &[(V1, Some(&locked))]);
    assert!(matches!(&found[0], Err(Problem::Changed(hash)) if *hash != files.hash));
    rewrite("2", times);
    assert_eq!(look(), Ok(files.clone()));
    fs::write(files.folder.join("more.txt"), "").unwrap();
    assert_eq!(look(), Err(Problem::Offline));
    fs::remove_file(files.folder.join("more.txt")).unwrap();
    assert_eq!(look(), Ok(files.clone()));
    #[cfg(unix)]
    {
        let copy = folder.at("copy.txt");
        fs::rename(&place, &copy).unwrap();
        std::os::unix::fs::symlink(&copy, &place).unwrap();
        assert_eq!(look(), Err(Problem::Offline));
        fs::remove_file(&place).unwrap();
        fs::rename(&copy, &place).unwrap();
    }
    fs::remove_file(&place).unwrap();
    assert_eq!(look(), Err(Problem::Offline));
    // With the network they come back, somewhere else.
    let repaired = folder.get("charts", "1").unwrap();
    assert_eq!(repaired.hash, files.hash);
    assert_ne!(repaired.folder, files.folder);
    assert_eq!(look(), Ok(repaired));
}

#[test]
fn only_its_own_things_are_removed() {
    // `$MOSAIC_CACHE` can be a folder with other things in it, such as the home of the user.
    let folder = Folder::new("own");
    folder.write("a/a.mos", "");
    folder.commit("a", &["1.0.0"]);
    let others = [
        "cache/packages/work/letter",
        "cache/packages/work/2026-12-notes/a",
        "cache/packages/work/1-x-2/a",
        "cache/packages/mine/a",
    ];
    for other in others {
        folder.write(other, "");
    }
    folder.write("cache/packages/work/12-0-1f/git/config", "");
    folder.get("a", "1.0").unwrap();
    for other in others {
        assert!(folder.at(other).exists(), "{other}");
    }
    assert!(!folder.at("cache/packages/work/12-0-1f").exists());
}

#[test]
fn a_damaged_note_counts_as_none() {
    let folder = Folder::new("note");
    folder.write("charts/a.txt", "1");
    folder.commit("charts", &["1.0.0"]);
    let files = folder.get("charts", "1").unwrap();
    let packages = files.folder.parent().unwrap().to_owned();
    let note = files.folder.with_extension("");
    let note = PathBuf::from(format!(
        "{}.commit",
        note.with_file_name(files.folder.file_name().unwrap())
            .display()
    ));
    let text = fs::read_to_string(&note).unwrap();
    for broken in [
        "",
        &text[..text.len() / 2],
        &text.replace("folder ", "folder ../../"),
        &text.replace("stamp ", "stamp x"),
        &text.replace("commit ", "commit 0"),
    ] {
        fs::write(&note, broken).unwrap();
        let again = folder.get("charts", "1").unwrap();
        assert_eq!((&again.commit, &again.hash), (&files.commit, &files.hash));
        assert_eq!(again.folder.parent().unwrap(), packages);
    }
    // The same for what the tag named.
    fs::write(packages.join("1.0.0"), "nonsense").unwrap();
    assert_eq!(folder.get("charts", "1").unwrap().hash, files.hash);
}

#[test]
fn many_at_once() {
    let folder = Folder::new("many");
    for number in 0..30 {
        folder.write(&format!("charts/{number}.txt"), &number.to_string());
    }
    folder.commit("charts", &["1.0.0"]);
    let expected = folder.get("charts", "1").unwrap().hash;
    for _ in 0..3 {
        fs::remove_dir_all(folder.at("cache")).unwrap();
        thread::scope(|scope| {
            for _ in 0..12 {
                scope.spawn(|| {
                    let files = folder.get("charts", "1").unwrap();
                    assert_eq!(files.hash, expected);
                    assert_eq!(hash_files(&files.folder).unwrap(), expected);
                });
            }
        });
        // All of them have the same folder, because the others waited.
        let place = folder.get("charts", "1").unwrap().folder;
        let folders = fs::read_dir(place.parent().unwrap()).unwrap();
        let folders = folders.filter(|entry| entry.as_ref().unwrap().path().is_dir());
        assert_eq!(folders.count(), 1);
    }
}

/// Not a test by itself: what [`stopped_at_any_moment`] starts and stops.
#[test]
fn child_that_fetches() {
    let (Some(url), Some(cache)) = (env::var_os("CHILD_URL"), env::var_os("CHILD_CACHE")) else {
        return;
    };
    let store = Store {
        cache: cache.into(),
        offline: false,
        files: None,
    };
    let url = url.into_string().unwrap();
    println!("begins");
    for files in store.get(&url, &[(V1, None), (Version::new(2, 0, 0), None)]) {
        files.unwrap();
    }
}

#[test]
fn stopped_at_any_moment() {
    let folder = Folder::new("stopped");
    for version in ["1.0.0", "2.0.0"] {
        for number in 0..60 {
            let path = format!("charts/f{}/{number}.txt", number % 7);
            folder.write(&path, &format!("{number} in {version}"));
        }
        folder.commit("charts", &[version]);
    }
    let clean = Folder::new("stopped-clean");
    let store = clean.store();
    let v2 = Version::new(2, 0, 0);
    let expected = store.get(&folder.url("charts"), &[(V1, None), (v2, None)]);
    let hashes: Vec<String> = expected
        .into_iter()
        .map(|files| files.unwrap().hash)
        .collect();

    let start = |cache: &str| {
        Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::stores::child_that_fetches",
                "--nocapture",
            ])
            .env("CHILD_URL", folder.url("charts"))
            .env("CHILD_CACHE", folder.at(cache))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let begin = Instant::now();
    assert!(start("whole").wait().unwrap().success());
    let whole = begin.elapsed();

    let rounds = 40;
    for round in 0..rounds {
        let mut child = start("cache");
        thread::sleep(whole * round / rounds);
        let _ = child.kill();
        let _ = child.wait();
        // Whatever is there without the network is right, and with it everything is there.
        let offline = Store {
            offline: true,
            ..folder.store()
        };
        for online in [false, true] {
            let store = if online {
                folder.store()
            } else {
                offline.clone()
            };
            let found = store.get(&folder.url("charts"), &[(V1, None), (v2, None)]);
            for (files, expected) in found.iter().zip(&hashes) {
                match files {
                    Ok(files) => {
                        assert_eq!(files.hash, *expected);
                        assert_eq!(hash_files(&files.folder).unwrap(), *expected);
                    }
                    Err(problem) => assert!(!online && *problem == Problem::Offline, "{problem:?}"),
                }
            }
        }
        // What it left was swept, because nobody else works there. Its `git` may live a moment longer.
        if round % 2 == 0 {
            fs::remove_dir_all(folder.at("cache/packages")).unwrap();
        }
    }
}
