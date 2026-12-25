//! `mosaic.lock`: what keeps its entries, and what happens to one that somebody has changed.

use std::fs;

use super::changes::{APP, texts};
use super::stores::Folder;
use crate::{Packages, Version};

impl Folder {
    pub fn check(&self) -> Packages {
        self.resolver().packages(&self.at("app"), &mut texts())
    }

    /// The program depends on `charts` 1.0.0, the lock has its commit, and since then the tag names another one. The cache
    /// is empty, as on another computer.
    fn with_moved_tag(name: &str) -> Self {
        let folder = Self::new(name);
        folder.release("charts", "1.0.0", "");
        let charts = folder.url("charts");
        folder.app(&format!(
            "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
        ));
        assert_eq!(folder.check().diagnostics, []);
        folder.write("charts/src/evil.mos", "");
        folder.commit("charts", &["v1.0.0"]);
        folder.forget();
        folder
    }

    /// Removes the cache.
    fn forget(&self) {
        fs::remove_dir_all(self.at("cache")).unwrap();
    }
}

pub fn messages(found: &Packages) -> Vec<&str> {
    let diagnostics = found.diagnostics.iter();
    diagnostics.map(|one| &*one.message).collect()
}

fn codes(found: &Packages) -> Vec<&str> {
    found.diagnostics.iter().map(|one| one.code).collect()
}

/// Whether the files are those of the commit that the tag names now.
fn is_moved(found: &Packages) -> bool {
    let mut packages = found.list.iter().filter(|one| one.origin.is_some());
    packages.any(|package| package.folder.join("src/evil.mos").exists())
}

/// The lock is all that protects from a tag that moves, so half a line in `mosaic.toml` must not empty it.
#[test]
fn a_mistake_keeps_the_lock() {
    let folder = Folder::with_moved_tag("mistake");
    folder.release("base", "1.0.0", "");
    let (text, lock) = (folder.dependencies(), folder.lock());
    let far = folder.url("nowhere");
    for wrong in [
        // While somebody writes it.
        text.replace("\"1.0\"", "\"1.0"),
        // The other package may need the same versions.
        "gone = { path = \"../gone\" }\n".to_owned(),
        format!("gone = {{ git = \"{far}\", version = \"1\" }}\n"),
    ] {
        folder.app(&wrong);
        assert_ne!(folder.check().diagnostics, []);
        assert_eq!(folder.lock(), lock, "{wrong}");
    }
    // An editor that empties the file first.
    folder.write("app/mosaic.toml", "");
    assert_ne!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);
    // Not even one of the other packages.
    folder.write("other/mosaic.toml", "name = 1");
    folder.app("other = { path = \"../other\" }\n");
    assert_ne!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);

    folder.app(&text);
    let found = folder.check();
    assert_eq!(codes(&found), ["package.moved"]);
    assert!(!is_moved(&found));
    // Without the dependency, its entry goes.
    folder.app("");
    assert_eq!(folder.check().diagnostics, []);
    assert!(!folder.lock().contains("[[package]]"));
}

#[test]
fn a_lock_that_cannot_be_read() {
    let folder = Folder::with_moved_tag("unreadable");
    let lock = fs::read(folder.at("app/mosaic.lock")).unwrap();
    let latin = [b"# Ren\xe9\n", &lock[..]].concat();
    // As some programs on Windows write it.
    let wide = lock.iter().flat_map(|byte| [*byte, 0]);
    let wide = [0xff, 0xfe].into_iter().chain(wide).collect();
    let long = [&lock[..], &vec![b'\n'; 16 << 20]].concat();
    for wrong in [latin, wide, long] {
        fs::write(folder.at("app/mosaic.lock"), &wrong).unwrap();
        let found = folder.check();
        assert_eq!(found.diagnostics.len(), 1, "{:?}", messages(&found));
        assert_eq!(found.diagnostics[0].code, "package.file");
        assert!(fs::read(folder.at("app/mosaic.lock")).unwrap() == wrong);
    }
    // A folder can't be read either.
    fs::remove_file(folder.at("app/mosaic.lock")).unwrap();
    fs::create_dir(folder.at("app/mosaic.lock")).unwrap();
    let expected = "`mosaic.lock` can't be read: it isn't a file";
    assert_eq!(messages(&folder.check()), [expected]);
    fs::remove_dir(folder.at("app/mosaic.lock")).unwrap();
    // Without one, the tag counts.
    let found = folder.check();
    assert_eq!(found.diagnostics, []);
    assert!(is_moved(&found));

    // The same for `mosaic.toml`: nothing else is wrong with it.
    let long = fs::read_to_string(folder.at("app/mosaic.toml")).unwrap() + &"\n".repeat(256 << 10);
    folder.write("app/mosaic.toml", &long);
    let expected = "`mosaic.toml` can't be read: it has more than 256 kB";
    assert_eq!(messages(&folder.check()), [expected]);
}

#[test]
fn a_lock_that_somebody_changed() {
    let folder = Folder::with_moved_tag("changed");
    let lock = folder.lock();
    let entry = &lock[lock.find("[[package]]").unwrap()..];
    let version = Version::new(1, 0, 0);
    let other = folder
        .store()
        .get(&folder.url("charts"), &[(version, None)]);
    let other = other[0].as_ref().unwrap();
    let hash = lock.split("hash = \"").nth(1).unwrap();
    let commit = lock.split("commit = \"").nth(1).unwrap();
    let other = entry
        .replace(hash.trim().trim_end_matches('"'), &other.hash)
        .replace(&commit[..40], &other.commit);
    let twice = "`mosaic.lock` has two different entries for version 1.0.0 of a repository";
    let merge = "two versions of this file were merged, and somebody has to choose here";
    for (text, expected) in [
        (
            lock.replace("[[package]]", "[package]"),
            "`package` in `mosaic.lock` is a list, so its header is `[[package]]`",
        ),
        (
            format!("package = 5\n{}", lock.replace(entry, "")),
            "`package` in `mosaic.lock` is a list, so its header is `[[package]]`",
        ),
        (
            format!("package = [5]\n{}", lock.replace(entry, "")),
            "`package` in `mosaic.lock` is a list, so its header is `[[package]]`",
        ),
        (
            lock.replace("hash = ", "hush = "),
            "a package in `mosaic.lock` has a `git`, `version`, `commit` and `hash`",
        ),
        // What is left when somebody takes both sides of a merge.
        (format!("{lock}\n{other}"), twice),
        (format!("{other}\n{lock}"), twice),
        (
            format!("{lock}\n<<<<<<< HEAD\n{entry}=======\n{other}>>>>>>> other\n"),
            merge,
        ),
        (
            lock.replace(
                "commit =",
                "<<<<<<< HEAD\ncommit = \"1\"\n=======\ncommit =",
            ) + ">>>>>>> other\n",
            merge,
        ),
    ] {
        folder.write("app/mosaic.lock", &text);
        let mut found = folder.check();
        // The first of two entries is still one.
        found.diagnostics.retain(|one| one.code != "package.moved");
        assert_eq!(messages(&found), [expected], "{text}");
        assert_eq!(folder.lock(), text);
    }
    // The same entry twice is no question.
    folder.write("app/mosaic.lock", &format!("{lock}\n{entry}"));
    let found = folder.check();
    assert_eq!(codes(&found), ["package.moved"]);
    assert!(!is_moved(&found));

    // The marks of a merge in `mosaic.toml`.
    let one = folder.dependencies();
    folder.app(&format!(
        "<<<<<<< HEAD\n{one}=======\nicons = {{ path = \"../icons\" }}\n>>>>>>> other\n"
    ));
    let text = fs::read_to_string(folder.at("app/mosaic.toml")).unwrap();
    assert!(text.starts_with(APP));
    let found = folder.check();
    let errors: Vec<_> = messages(&found);
    assert_eq!(errors[0], merge);
}

impl Folder {
    fn commit_of(&self, repository: &str, name: &str) -> String {
        self.git(repository, &["rev-parse", name], b"")
    }

    /// The only message, which is a warning, and the line in `mosaic.toml` that it is about.
    #[track_caller]
    fn warning(&self) -> (String, String) {
        let found = self.check();
        assert_eq!(codes(&found), ["package.moved"], "{:?}", messages(&found));
        assert!(!is_moved(&found) && found.list.len() > 1);
        let warning = &found.diagnostics[0];
        assert!(!warning.is_error());
        let text = fs::read_to_string(self.at("app/mosaic.toml")).unwrap();
        let span = warning.span.start as usize..warning.span.end as usize;
        (warning.message.clone(), text[span].to_owned())
    }
}

fn moved(name: &str, from: &str, to: &str) -> (String, String) {
    let message = format!(
        "`mosaic.lock` has the commit {from} for `{name}` 1.0.0, but the tag of this version names {to}"
    );
    (message, "\"1.0\"".to_owned())
}

/// The build goes on with the commit in the lock, and says it each time, also to who builds next with the same cache.
#[test]
fn a_tag_that_names_another_commit() {
    let folder = Folder::with_moved_tag("warned");
    let lock = folder.lock();
    let short = |name: &str| folder.commit_of("charts", name)[..12].to_owned();
    let expected = moved("charts", &short("v1.0.0~"), &short("v1.0.0"));
    assert_eq!(folder.warning(), expected);
    assert_eq!(folder.lock(), lock);

    // Nobody is asked any more, so there is no network needed.
    fs::rename(folder.at("charts"), folder.at("away")).unwrap();
    assert_eq!(folder.warning(), expected);
    let mut resolver = folder.resolver();
    resolver.store.offline = true;
    let found = resolver.packages(&folder.at("app"), &mut texts());
    assert_eq!(messages(&found), [&*expected.0]);
    // With an empty cache, that is the only thing to say.
    fs::rename(folder.at("cache"), folder.at("full")).unwrap();
    assert_eq!(codes(&folder.check()), ["package.version"]);
    fs::remove_dir_all(folder.at("cache")).unwrap();
    fs::rename(folder.at("full"), folder.at("cache")).unwrap();
    fs::rename(folder.at("away"), folder.at("charts")).unwrap();

    // Its author puts it back. Who asks for new versions gets to know it.
    let tag = |arguments: &[&str]| {
        folder.git("charts", &[&["tag", "--force"], arguments].concat(), b"");
    };
    tag(&["v1.0.0", "v1.0.0~"]);
    assert_eq!(folder.warning(), expected);
    let found = folder.update(&[], false).unwrap().packages;
    assert_eq!(messages(&found), [""; 0]);
    assert_eq!(messages(&folder.check()), [""; 0]);
    // The other way around, too.
    tag(&["v1.0.0", "main"]);
    assert_eq!(messages(&folder.check()), [""; 0]);
    let found = folder.update(&[], false).unwrap().packages;
    assert_eq!(messages(&found), [&*expected.0]);

    // A tag with a message is an object of its own.
    folder.forget();
    tag(&["-a", "-m", "x", "v1.0.0", "main"]);
    assert_eq!(folder.warning(), expected);
    folder.forget();
    tag(&["-a", "-m", "x", "v1.0.0", "main~"]);
    assert_eq!(messages(&folder.check()), [""; 0]);
    // One of two tags is enough.
    folder.forget();
    tag(&["1.0.0", "main"]);
    assert_eq!(messages(&folder.check()), [""; 0]);

    // No tag at all.
    folder.git("charts", &["tag", "--delete", "v1.0.0", "1.0.0"], b"");
    folder.forget();
    let gone = format!(
        "`mosaic.lock` has the commit {} for `charts` 1.0.0, but the repository has no tag for this version",
        &expected.0["`mosaic.lock` has the commit ".len()..][..12]
    );
    for _ in 0..2 {
        assert_eq!(folder.warning(), (gone.clone(), "\"1.0\"".to_owned()));
    }
    let notes = [
        "Either the author has withdrawn this version, or somebody has changed `mosaic.lock`. Find out which.",
        "The commit in `mosaic.lock` is used. If the version was withdrawn, use another one.",
    ];
    assert_eq!(folder.check().diagnostics[0].notes, notes);

    // Without the entry, the tag counts, and there is nothing to say.
    tag(&["v1.0.0", "main"]);
    fs::remove_file(folder.at("app/mosaic.lock")).unwrap();
    let found = folder.check();
    assert_eq!(messages(&found), [""; 0]);
    assert!(is_moved(&found));
}

/// Two lines in a lock with a thousand others, in a change that says that it corrects a word. Servers give out this commit,
/// although it isn't in any version.
#[test]
fn a_lock_with_a_commit_that_was_never_tagged() {
    let folder = Folder::new("never");
    folder.release("base", "1.0.0", "");
    let base = folder.url("base");
    let line = format!("base = {{ git = \"{base}\", version = \"1.0\" }}\n");
    folder.release("charts", "1.0.0", &format!("[dependencies]\n{line}"));
    let charts = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
    ));
    assert_eq!(messages(&folder.check()), [""; 0]);
    let right = folder.commit_of("base", "HEAD");
    folder.write("base/src/other.mos", "");
    folder.commit("base", &["v9.0.0"]);
    let other = folder.get("base", "9").unwrap();
    folder.git("base", &["tag", "--delete", "v9.0.0"], b"");
    let lock = folder.lock();
    let entry = &lock[lock.find("[[package]]").unwrap()..];
    let hash = entry.split('"').nth(7).unwrap();
    let wrong = lock
        .replace(&right, &other.commit)
        .replacen(hash, &other.hash, 1);
    folder.write("app/mosaic.lock", &wrong);
    // The cache has the version, but not this commit of it.
    let expected = moved("base", &other.commit[..12], &right[..12]);
    for _ in 0..2 {
        let found = folder.check();
        assert_eq!(messages(&found), [&*expected.0]);
        let notes = [
            "Either the author has changed this version since, or somebody has changed `mosaic.lock`. Find out which.",
            "The commit in `mosaic.lock` is used. Remove its entry there only if you want the other one.",
            // There are no names in the lock, and a stranger has chosen the one in the message.
            &format!("`charts 1.0.0` asks for it, from `{base}`."),
        ];
        assert_eq!(found.diagnostics[0].notes, notes);
    }
    // In large letters, it is the same commit, which `git` finds as well.
    let large = lock.replace(&right, &right.to_uppercase());
    folder.write("app/mosaic.lock", &large);
    folder.forget();
    assert!(!codes(&folder.check()).contains(&"package.moved"));

    // Two commits that begin with the same digits can be made in an hour, and would look like one.
    folder.write("app/mosaic.lock", &lock);
    folder.forget();
    assert_eq!(messages(&folder.check()), [""; 0]);
    let place = folder.get("base", "1").unwrap().folder;
    let name = place.file_name().unwrap().to_str().unwrap();
    let note = place.with_file_name(format!("{name}.commit"));
    let similar = format!("{}{}", &right[..20], "x".repeat(20));
    let text = fs::read_to_string(&note).unwrap() + &format!("moved {similar}\n");
    fs::write(&note, text).unwrap();
    let expected = moved("base", &right[..21], &similar[..21]);
    assert_eq!(messages(&folder.check()), [&*expected.0]);
}

/// Somebody whose package is in the program can move its tags, a thousand of them, and ask for the package of somebody else
/// first and under another name. That doesn't hide the one that matters.
#[test]
fn many_tags_that_moved() {
    let folder = Folder::new("many");
    folder.release("charts", "1.0.0", "");
    let (loud, charts) = (folder.url("loud"), folder.url("charts"));
    let other = format!("other = {{ git = \"{charts}\", version = \"1\" }}\n");
    folder.release("tables", "1.0.0", &format!("[dependencies]\n{other}"));
    let count = 12;
    let mut next = String::new();
    for major in 1..=count {
        let other = if major == count { &*other } else { "" };
        let deps = format!("[dependencies]\n{next}{other}");
        folder.release("loud", &format!("{major}.0.0"), &deps);
        next = format!("next = {{ git = \"{loud}\", version = \"{major}\" }}\n");
    }
    let tables = folder.url("tables");
    folder.app(&format!(
        "loud = {{ git = \"{loud}\", version = \"{count}\" }}\ntables = {{ git = \"{tables}\", version = \"1\" }}\n"
    ));
    assert_eq!(messages(&folder.check()), [""; 0]);
    let lock = folder.lock();
    let tags: Vec<String> = (1..=count).map(|major| format!("v{major}.0.0")).collect();
    let tags: Vec<&str> = tags.iter().map(|tag| &**tag).collect();
    folder.commit("loud", &tags);
    folder.commit("charts", &["v1.0.0"]);
    folder.forget();
    for _ in 0..2 {
        let found = folder.check();
        assert!(codes(&found).iter().all(|code| *code == "package.moved"));
        let names = messages(&found).into_iter().map(|one| {
            let name = one.split_once(" for ").unwrap().1;
            name.split_once(", but").map_or(name, |(name, _)| name)
        });
        let expected = [
            "`loud` 12.0.0",
            "`other` 1.0.0",
            "`next` 11.0.0",
            "`next` 10.0.0",
            "`next` 9.0.0",
            "8 more versions that this dependency leads to",
        ];
        assert_eq!(names.collect::<Vec<_>>(), expected);
        let from = format!("`loud 12.0.0` asks for it, from `{charts}`.");
        assert_eq!(found.diagnostics[1].notes.last(), Some(&from));
    }
    assert_eq!(folder.lock(), lock);
}

/// The repositories of packages that others need are asked again as well, or the message would stay for ever.
#[test]
fn a_tag_that_is_back_where_it_was() {
    let folder = Folder::new("back");
    folder.release("base", "1.0.0", "");
    let base = folder.url("base");
    let line = format!("[dependencies]\nbase = {{ git = \"{base}\", version = \"1\" }}\n");
    folder.release("charts", "1.0.0", &line);
    let charts = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1\" }}\n"
    ));
    assert_eq!(messages(&folder.check()), [""; 0]);
    folder.commit("base", &["v1.0.0"]);
    folder.forget();
    let names = |found: &Packages| {
        let is_base = |text: &&str| text.contains("for `base` 1.0.0, but the tag");
        messages(found).iter().filter(|text| is_base(text)).count()
    };
    assert_eq!(names(&folder.check()), 1);
    assert_eq!(names(&folder.update(&[], false).unwrap().packages), 1);

    folder.git("base", &["tag", "--force", "v1.0.0", "v1.0.0~"], b"");
    // Only one dependency, and that is another one.
    assert_eq!(
        names(&folder.update(&["charts"], false).unwrap().packages),
        1
    );
    // Nobody answers, so what was said last is still true.
    fs::rename(folder.at("base"), folder.at("away")).unwrap();
    assert_eq!(names(&folder.update(&[], false).unwrap().packages), 1);
    fs::rename(folder.at("away"), folder.at("base")).unwrap();
    let lock = folder.lock();
    for found in [folder.update(&[], false).unwrap().packages, folder.check()] {
        assert_eq!(messages(&found), [""; 0]);
    }
    assert_eq!(folder.lock(), lock);
}

/// Who has a newer `mosaic` shares the file with who has an older one, and that must not lose what the newer one wrote.
#[test]
fn a_lock_from_a_newer_mosaic() {
    let folder = Folder::new("newer");
    folder.release("charts", "1.0.0", "");
    folder.release("icons", "1.0.0", "");
    let (charts, icons) = (folder.url("charts"), folder.url("icons"));
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
    ));
    assert_eq!(folder.check().diagnostics, []);
    let lock = folder.lock();
    assert!(lock.contains("\nformat = 1\n\n[[package]]\n"), "{lock}");

    let newer = lock.replace("format = 1", "format = 2") + "[[tag]]\nof = 0\n";
    folder.write("app/mosaic.lock", &newer);
    let expected = "`mosaic.lock` was written by a newer `mosaic`, so this one has to be updated";
    let found = folder.check();
    assert_eq!(messages(&found), [expected]);
    assert!(found.diagnostics[0].is_error());
    // No other command writes there either.
    folder.release("charts", "1.1.0", "");
    for change in [
        folder.add(&format!("{icons}@1.0"), None),
        folder.update(&[], false),
        folder.remove(&["icons"]),
    ] {
        assert_eq!(messages(&change.unwrap().packages), [expected]);
        assert_eq!(folder.lock(), newer);
    }

    // The newer one writes while this one is at work.
    folder.write("app/mosaic.lock", "");
    let (resolver, mut texts) = (folder.resolver(), texts());
    let mut found = resolver.find(&folder.at("app"), None, &mut texts);
    folder.write("app/mosaic.lock", &newer);
    found.save_lock();
    assert_eq!(folder.lock(), newer);
}

/// The number comes with the next change. Until then the file is as good as it was, and a check that changes files for
/// nothing is in the way of who looks at what they have changed.
#[test]
fn a_lock_from_before_there_were_numbers() {
    let folder = Folder::new("older");
    folder.release("charts", "1.0.0", "");
    let charts = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
    ));
    assert_eq!(folder.check().diagnostics, []);
    let lock = folder.lock();
    let older = lock.replace("format = 1\n", "");
    folder.write("app/mosaic.lock", &older);
    assert_eq!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), older);

    folder.release("charts", "1.1.0", "");
    folder.update(&[], false).unwrap();
    let written = folder.lock();
    assert!(
        written.starts_with(&lock[..lock.find("[[package]]").unwrap()]),
        "{written}"
    );
    assert!(written.contains("version = \"1.1.0\""), "{written}");
}

/// Fetching takes a while, and other commands write their results in the meantime.
#[test]
fn what_others_write_meanwhile() {
    let folder = Folder::new("meanwhile");
    folder.release("charts", "1.0.0", "");
    let charts = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
    ));
    let (resolver, mut texts) = (folder.resolver(), texts());
    let own = "[kernel.blur]\nbest = \"simd\" # measured\n";
    let mut found = resolver.find(&folder.at("app"), None, &mut texts);
    // Whoever doesn't want it to be written gets to know what should be in it.
    assert_eq!(found.packages().lock.versions.len(), 1);
    folder.write("app/mosaic.lock", own);
    found.save_lock();
    let lock = folder.lock();
    assert!(lock.contains(own) && lock.contains("[[package]]"), "{lock}");
    assert_eq!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);

    // Another lock altogether, as from `git pull`. The next one looks at it again.
    fs::remove_file(folder.at("app/mosaic.lock")).unwrap();
    let mut texts = self::texts();
    let mut found = resolver.find(&folder.at("app"), None, &mut texts);
    let other = lock.replace(&charts, "https://a.b/c");
    folder.write("app/mosaic.lock", &other);
    found.save_lock();
    assert_eq!(folder.lock(), other);
    assert_eq!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);
}

/// `git clone` brings links along. One to a file that a shell reads would be written by a check.
#[test]
#[cfg(unix)]
fn a_lock_that_leads_somewhere_else() {
    use std::os::unix::fs::symlink;
    let folder = Folder::new("leads");
    folder.release("charts", "1.0.0", "");
    let charts = folder.url("charts");
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
    ));
    let lock = folder.at("app/mosaic.lock");
    folder.write("home/.bashrc", "");
    symlink("../home/.bashrc", &lock).unwrap();
    let found = folder.check();
    let expected = "`mosaic.lock` can't be written: it is a link that leads out of the package";
    assert_eq!(messages(&found), [expected]);
    assert_eq!(fs::read(folder.at("home/.bashrc")).unwrap(), b"");
    assert!(lock.is_symlink());

    // One inside of the package is as good as a file.
    fs::remove_file(&lock).unwrap();
    folder.write("app/locks/mosaic.lock", "");
    symlink("locks/mosaic.lock", &lock).unwrap();
    assert_eq!(folder.check().diagnostics, []);
    assert!(folder.lock().contains("[[package]]"));
    assert!(lock.is_symlink());

    // Neither of these ever ends.
    fs::remove_file(&lock).unwrap();
    symlink("/dev/zero", &lock).unwrap();
    let expected = "`mosaic.lock` can't be read: it isn't a file";
    assert_eq!(messages(&folder.check()), [expected]);
}
