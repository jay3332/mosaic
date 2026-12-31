//! Adding, removing and updating, with real repositories.

use std::path::Path;
use std::time::{Duration, SystemTime};
use std::{fs, thread};

use mosaic_base::{FileId, SourceMap};

use super::settings::Texts;
use super::stores::Folder;
use crate::manifest::{Source, is_address, read_manifest};
use crate::toml::quote;
use crate::{Changed, NotChanged, Place, Resolver, Sources, Store, Version};

pub(super) const APP: &str = "name = \"app\"\nversion = \"1.0.0\"\n\n[dependencies]\n";

impl Folder {
    /// Commits a package with this in its `mosaic.toml` after the version.
    pub fn release(&self, name: &str, version: &str, more: &str) {
        let text = format!("name = \"{name}\"\nversion = \"{version}\"\n{more}");
        self.write(&format!("{name}/mosaic.toml"), &text);
        self.commit(name, &[&format!("v{version}")]);
    }

    pub fn app(&self, dependencies: &str) {
        self.write("app/mosaic.toml", &format!("{APP}{dependencies}"));
    }

    /// What stands under `[dependencies]` now.
    pub fn dependencies(&self) -> String {
        let text = fs::read_to_string(self.at("app/mosaic.toml")).unwrap();
        text.strip_prefix(APP).unwrap().to_owned()
    }

    pub fn lock(&self) -> String {
        fs::read_to_string(self.at("app/mosaic.lock")).unwrap_or_default()
    }

    pub fn resolver(&self) -> Resolver {
        Resolver {
            store: self.store(),
            save_lock: true,
        }
    }

    pub fn add(&self, what: &str, name: Option<&str>) -> Result<Changed, NotChanged> {
        let place = Place::parse(what).unwrap();
        self.resolver()
            .add(&self.at("app"), &place, name, &mut texts())
    }

    pub fn remove(&self, names: &[&str]) -> Result<Changed, NotChanged> {
        self.resolver().remove(&self.at("app"), names, &mut texts())
    }

    pub fn update(&self, names: &[&str], newest: bool) -> Result<Changed, NotChanged> {
        self.resolver()
            .update(&self.at("app"), names, newest, &mut texts())
    }
}

pub(super) fn texts() -> Texts {
    Texts(SourceMap::new())
}

/// The changes as `charts 1.0.0 → 1.2.0 (2.0.0)`.
#[track_caller]
fn show(changed: Result<Changed, NotChanged>) -> Vec<String> {
    let changed = changed.unwrap();
    assert_eq!(changed.packages.diagnostics, []);
    let show = |source: Option<Source>| match source {
        None => "-".to_owned(),
        Some(Source::Path { path, .. }) => path,
        Some(Source::Git { version, .. }) => version.to_string(),
    };
    let changes = changed.changes.into_iter().map(|change| {
        let newer = change.newer.map(|version| format!(" ({version})"));
        format!(
            "{} {} → {}{}",
            change.name,
            show(change.before),
            show(change.after),
            newer.unwrap_or_default()
        )
    });
    changes.collect()
}

#[track_caller]
fn why(changed: Result<Changed, NotChanged>) -> String {
    match changed.unwrap_err() {
        NotChanged::Name(message) | NotChanged::Asked(message) | NotChanged::Because(message) => {
            message
        }
        NotChanged::Mistakes(mistakes) => {
            let messages: Vec<&str> = mistakes.iter().map(|one| &*one.message).collect();
            messages.join("; ")
        }
    }
}

#[test]
fn places() {
    let repository = |url: &str, version: Option<&str>| {
        let (url, version) = (url.to_owned(), version.map(str::to_owned));
        Ok(Place::Repository { url, version })
    };
    for (written, expected) in [
        ("https://a.b/c", repository("https://a.b/c", None)),
        (
            "https://a.b/c@2.1",
            repository("https://a.b/c", Some("2.1")),
        ),
        ("https://me@a.b/c", repository("https://me@a.b/c", None)),
        (
            " github.com/ana/charts@v2 ",
            repository("https://github.com/ana/charts", Some("2")),
        ),
        (
            "git@github.com:ana/charts",
            repository("git@github.com:ana/charts", None),
        ),
        (
            "git@github.com:ana/charts@1.0.2",
            repository("git@github.com:ana/charts", Some("1.0.2")),
        ),
        (
            "ssh://git@10.0.0.1/c",
            repository("ssh://git@10.0.0.1/c", None),
        ),
        ("../charts", Ok(Place::Folder("../charts".into()))),
        ("./charts@2", Ok(Place::Folder("./charts@2".into()))),
        ("src", Ok(Place::Folder("src".into()))),
    ] {
        assert_eq!(Place::parse(written), expected, "{written}");
    }
    for written in [
        "",
        "charts",
        "charts@2",
        "ana/charts",
        "ext::sh -c x",
        "--upload-pack=x",
        "-a.b/c",
        "https://-oProxyCommand=x/c",
        "ssh://me@-oProxyCommand=x/c",
        "-x@a:c",
        "me@-x:c",
    ] {
        assert!(Place::parse(written).is_err(), "{written}");
        assert!(!is_address(written), "{written}");
    }
    // The repository may well be there, so this isn't about its address.
    for version in ["2.1.0-beta", "latest", "^2", "1.0.0.0", "", "main"] {
        let expected = format!(
            "`@{version}` isn't a version such as `@2`, `@2.1` or `@2.1.0`. Without one, the newest is taken"
        );
        for address in ["github.com/ana/charts", "https://a.b/c", "git@a.b:x/charts"] {
            let written = format!("{address}@{version}");
            assert_eq!(Place::parse(&written), Err(expected.clone()), "{written}");
        }
    }
    // `git` reads a line break from these, and whoever knows the passwords would be asked for those of `b.c`.
    for written in [
        "https://%0dhost=b.c%0D@d.e/x",
        "https://ana%0ahost=b.c@d.e/x",
        "https://ana%00@d.e/x",
        "https://d.e/x%0Dhost=b.c",
        "https://d.e/x%1f",
        "https://d.e/x%7Fy",
    ] {
        assert!(!is_address(written), "{written}");
        assert!(Place::parse(written).is_err(), "{written}");
    }
    // Only names of computers are a danger, not those of folders.
    assert!(is_address("https://a.b/-c@-d"));
    // They go to `ssh`, and from there to other programs, which may ask a shell.
    for host in [
        "h$(touch${IFS}x)",
        "h`id`",
        "h;x",
        "a%b",
        "h'x",
        "h&x",
        "$x@h",
        "a\\b",
        // `git` turns these into other signs for `ssh`.
        "%24%28id%29@h",
    ] {
        let url = format!("ssh://{host}/x/y");
        assert!(!is_address(&url), "{url}");
        assert!(!is_address(&format!("git@{host}:x/y")), "{host}");
    }
    for url in [
        "ssh://git@git.a-b.example_1:2222/x",
        "https://[::1]:8080/x",
        "https://ana%40b.c:d%21e@a.b/x",
        "https://münchen.example/x",
        "ssh://ana%40b.c@git.b.c:29418/x",
        "git@a.b:~ana/x$y",
        "file:///home/ana/x",
        "file:///C:/Users/ana/x",
        "file:///home//ana%2fx",
        "https://a.b/100%25/é%20%7e%",
    ] {
        assert!(is_address(url), "{url}");
    }
    assert!(!is_address("https:///x"));
}

/// Where somebody else could have written what comes, or where looking tells another computer who the user is.
#[test]
fn addresses_of_others() {
    let on_the_way = |url: &str, better: &str| {
        format!("anybody on the way can change what comes from `{url}`, so write `{better}`")
    };
    let far = |url: &str, better: &str| {
        format!("`{url}` leads to another computer, so write `{better}` for a folder on this one")
    };
    for (url, better, message) in [
        (
            "http://github.com/ana/charts",
            "https://github.com/ana/charts",
            &on_the_way as &dyn Fn(&str, &str) -> String,
        ),
        ("HTTP://a.b/c", "https://a.b/c", &on_the_way),
        ("git://a.b/c.git", "https://a.b/c.git", &on_the_way),
        // The port is one for the other protocol.
        ("http://a.b:8080/c", "https://a.b/c", &on_the_way),
        ("http://[::1]:3000/c", "https://[::1]/c", &on_the_way),
        ("http://[::1]/c", "https://[::1]/c", &on_the_way),
        ("git://a.b:9418/c", "https://a.b/c", &on_the_way),
        ("file://server/x", "file:///server/x", &far),
        ("file://localhost/x", "file:///localhost/x", &far),
        ("file://home/ana/x", "file:///home/ana/x", &far),
        ("file:////server/x", "file:///server/x", &far),
        ("file://C:/x", "file:///C:/x", &far),
        (r"file://\\server\x", r"file:///server\x", &far),
        (r"file:///\server/x", "file:///server/x", &far),
    ] {
        let message = message(url, better);
        assert!(!is_address(url) && is_address(better), "{url}");
        assert_eq!(Place::parse(url), Err(message.clone()));
        assert_eq!(Place::parse(&format!("{url}@2.1")), Err(message.clone()));
        let write = |url: &str| format!("{APP}x = {{ git = {}, version = \"1\" }}\n", quote(url));
        let text = write(url);
        let (_, errors) = read_manifest(FileId(0), &text);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            super::show(&text, &errors[0]),
            (quote(url), message, Some(write(better)))
        );
    }
    // Nothing better is known for these, also because `git` reads `%2f` as `/`.
    for url in [
        "file://",
        "file:///",
        "file:///%2Fserver/x",
        "file://%2fhome/x",
        "file:///%5cserver/x",
        "file:///??/UNC/server/x",
        "file:///%3F%3f/UNC/server/x",
        "http://-oProxyCommand=x/c",
        "http:///x",
        "ftp://a.b/c",
        "HTTPS://a.b/c",
    ] {
        assert!(!is_address(url), "{url}");
        let expected = format!(
            "`{url}` is neither a folder nor the address of a repository, such as `https://github.com/ana/charts`"
        );
        assert_eq!(Place::parse(url), Err(expected));
    }
    let message = Place::parse("http://ana:s3cret@a.b/c").unwrap_err();
    assert_eq!(message, on_the_way("http://a.b/c", "https://a.b/c"));
}

/// The same for what other packages ask for, and nobody even looks there.
#[test]
fn packages_that_lead_to_others() {
    let folder = Folder::new("others");
    let charts = |version: &str, url: &str| {
        let line = format!("base = {{ git = \"{url}\", version = \"1\" }}\n");
        folder.release("charts", version, &format!("[dependencies]\n{line}"));
        let charts = folder.url("charts");
        folder.app(&format!(
            "charts = {{ git = \"{charts}\", version = \"{version}\" }}\n"
        ));
        folder.check()
    };
    for (version, url, expected) in [
        (
            "1.0.0",
            "http://a.b/c",
            "anybody on the way can change what comes from `http://a.b/c`, so write `https://a.b/c`",
        ),
        (
            "1.1.0",
            "file://server/x",
            "`file://server/x` leads to another computer, so write `file:///server/x` for a folder on this one",
        ),
    ] {
        let found = charts(version, url);
        let expected =
            format!("`charts {version}` can't be used: in its `mosaic.toml`, {expected}");
        assert_eq!(super::locks::messages(&found), [expected]);
    }
}

/// The version is what changes, and not how somebody has written the rest.
#[test]
fn another_spelling_of_the_same_address() {
    let folder = Folder::new("spelling");
    for version in ["1.0.0", "1.1.0"] {
        folder.release("charts", version, "");
    }
    let url = folder.url("charts");
    let section = |version: &str| {
        format!(
            "[dependencies.charts]\n# our fork, see 12\ngit = \"{url}/\"\nversion = \"{version}\" # tried\n\n[link.x]\n"
        )
    };
    folder.write("app/mosaic.toml", &format!("{APP}{}", section("1.0")));
    folder.add(&format!("{url}@1.1"), None).unwrap();
    let text = fs::read_to_string(folder.at("app/mosaic.toml")).unwrap();
    assert_eq!(text, format!("{APP}{}", section("1.1")));
}

/// Both files are for everybody who gets the sources, and messages end up in logs.
#[test]
fn addresses_with_passwords() {
    let folder = Folder::new("password");
    folder.app("");
    for address in [
        "https://ana:s3cret@127.0.0.1:1/x",
        "ssh://ana:s3cret@a.b/x@2",
        // Some servers take a token in the place of a name.
        "https://ghp_s3cret0123456789abcdefABCDEF01234567@127.0.0.1:1/x",
        "https://0123456789abcdef0123s3cret0123456789abcd@127.0.0.1:1/x",
    ] {
        let message = why(folder.add(address, None));
        assert!(
            message.contains("password") && !message.contains("s3cret"),
            "{message}"
        );
    }
    assert_eq!(folder.dependencies(), "");
    for name in [
        "t0ken",
        "the-owner-of-a-long-name",
        "maximiliane.long%40example.com",
    ] {
        let message = why(folder.add(&format!("https://{name}@127.0.0.1:1/x"), None));
        assert!(
            message.starts_with("`https://127.0.0.1:1/x` can't be used")
                && !message.contains("password"),
            "{message}"
        );
    }

    // One that is there already works, but somebody should know.
    let line = "x = { git = \"https://ana:s3cret@127.0.0.1:1/x\", version = \"1\" }\n";
    folder.app(line);
    let found = folder.check();
    let warnings: Vec<&str> = found
        .diagnostics
        .iter()
        .filter(|one| !one.is_error())
        .map(|one| &*one.message)
        .collect();
    let expected = "the address of `x` has a password in it, which everybody can read";
    assert_eq!(warnings, [expected]);
    let shown = format!("{:?}", found.diagnostics);
    assert!(!shown.contains("s3cret"), "{shown}");
    // It isn't a reason to refuse other changes.
    folder.remove(&["x"]).unwrap();
}

#[test]
fn adding() {
    let folder = Folder::new("adding");
    for version in ["1.0.0", "1.2.0", "2.0.0", "2.0.1", "10.0.0"] {
        folder.release("charts", version, "");
    }
    folder.app("");
    let url = folder.url("charts");

    // The newest one, and the newest that begins as somebody wants it.
    assert_eq!(show(folder.add(&url, None)), ["charts - → 10.0.0"]);
    let line = |name: &str, version: &str| {
        format!("{name} = {{ git = \"{url}\", version = \"{version}\" }}\n")
    };
    assert_eq!(folder.dependencies(), line("charts", "10.0"));
    assert!(
        folder.lock().contains("version = \"10.0.0\""),
        "{}",
        folder.lock()
    );
    assert_eq!(
        show(folder.add(&format!("{url}@2"), Some("old"))),
        ["old - → 2.0.1"]
    );
    assert_eq!(
        folder.dependencies(),
        line("charts", "10.0") + &line("old", "2.0.1")
    );

    // Again: only the version changes, whatever the name is.
    assert_eq!(
        show(folder.add(&format!("{url}/@2.0.0"), None)),
        ["old 2.0.1 → 2.0.0"]
    );
    assert_eq!(show(folder.add(&url, None)), [""; 0]);

    // The name of the package is taken, or there is no such version.
    let before = folder.dependencies();
    assert_eq!(
        why(folder.add(&format!("{url}@1"), None)),
        "there is another dependency `charts`, so this one needs another name"
    );
    assert_eq!(
        why(folder.add(&format!("{url}@1.1"), Some("x"))),
        format!("`{url}` can't be used: it has no version 1.1, but 10.0, 2.0.1, 2.0, 1.2, 1.0")
    );
    assert_eq!(
        why(folder.add(&url, Some("Charts"))),
        "imports can't use the name `Charts`"
    );
    assert_eq!(folder.dependencies(), before);
}

#[test]
fn adding_folders() {
    let folder = Folder::new("adding-folders");
    folder.write(
        "libs/shared/mosaic.toml",
        "name = \"match\"\nversion = \"1.0.0\"\n",
    );
    folder.write("empty/x", "");
    folder.app("");
    let place = folder.at("libs/shared");
    let place = place.to_str().unwrap();
    assert_eq!(
        why(folder.add(place, None)),
        "the package is called `match`, which imports can't use, so it needs another name"
    );
    assert_eq!(
        why(folder.add(place, Some("std"))),
        "`std` is the standard library, so this one needs another name"
    );
    assert_eq!(
        show(folder.add(place, Some("shared"))),
        ["shared - → ../libs/shared"]
    );
    assert_eq!(
        folder.dependencies(),
        "shared = { path = \"../libs/shared\" }\n"
    );
    // A path has no version, so there is nothing to lock.
    assert_eq!(folder.lock(), "");

    let app = folder.at("app");
    assert_eq!(
        why(folder.add(app.to_str().unwrap(), None)),
        "a package can't depend on itself"
    );
    let empty = folder.at("empty");
    let empty = empty.to_str().unwrap();
    assert_eq!(
        why(folder.add(empty, None)),
        format!("`{empty}` has no `mosaic.toml`, so it isn't a package")
    );
}

/// What can't be used changes nothing.
#[test]
fn adding_something_broken() {
    let folder = Folder::new("adding-broken");
    folder.release("base", "1.0.0", "");
    let base = folder.url("base");
    folder.release(
        "charts",
        "1.0.0",
        &format!("[dependencies]\nbase = {{ git = \"{base}\", version = \"1\" }}\n"),
    );
    folder.release(
        "charts",
        "1.1.0",
        &format!("[dependencies]\nbase = {{ git = \"{base}\", version = \"7\" }}\n"),
    );
    folder.release("charts", "1.2.0", "[dependencies\n");
    folder.app("# Nothing yet.\n");
    let charts = folder.url("charts");
    assert_eq!(
        why(folder.add(&format!("{charts}@1.1"), None)),
        "`base` has no version 7.0.0"
    );
    let message = why(folder.add(&charts, None));
    assert_eq!(
        message,
        format!(
            "`{charts}` can't be used: in its `mosaic.toml`, expected `]` at the end of the header"
        )
    );
    assert_eq!(folder.dependencies(), "# Nothing yet.\n");
    assert_eq!(folder.lock(), "");

    // Updating doesn't go there either.
    assert_eq!(
        show(folder.add(&format!("{charts}@1.0"), None)),
        ["charts - → 1.0.0"]
    );
    let (before, lock) = (folder.dependencies(), folder.lock());
    assert!(why(folder.update(&[], false)).starts_with("`charts 1.2.0` can't be used"));
    assert_eq!((folder.dependencies(), folder.lock()), (before, lock));

    // A repository without versions, and none at all.
    folder.write("plain/mosaic.toml", APP);
    folder.commit("plain", &[]);
    let plain = folder.url("plain");
    assert_eq!(
        why(folder.add(&plain, None)),
        format!("`{plain}` can't be used: it has no tags such as `v1.0.0`, which name versions")
    );
    assert!(why(folder.add(&folder.url("nowhere"), None)).contains("can't be used: `git` says: "));
}

/// Whoever adds a package reads what is wrong with it, and not a book.
#[test]
fn a_stranger_who_talks_too_much() {
    let folder = Folder::new("talks");
    let long = "x\\u001b".repeat(1000);
    folder.release("charts", "1.0.0", &format!("\"{long}\" = 1\n"));
    folder.release(
        "charts",
        "2.0.0",
        &format!(
            "[dependencies]\n{} = {{ git = \"{}\", version = \"9\" }}\n",
            "x".repeat(10_000),
            folder.url("charts")
        ),
    );
    folder.app("");
    for (version, begin) in [("1", "`file://"), ("2", "`xxxxx")] {
        let message = why(folder.add(&format!("{}@{version}", folder.url("charts")), None));
        assert!(message.starts_with(begin), "{message}");
        assert!(message.len() < 1000, "{} letters", message.len());
        assert!(!message.contains(char::is_control));
    }
}

#[test]
fn removing() {
    let folder = Folder::new("removing");
    folder.release("base", "1.0.0", "");
    let base = folder.url("base");
    folder.release(
        "charts",
        "1.0.0",
        &format!("[dependencies]\nbase = {{ git = \"{base}\", version = \"1\" }}\n"),
    );
    folder.app("");
    folder.add(&folder.url("charts"), None).unwrap();
    folder.add(&base, None).unwrap();
    assert_eq!(folder.lock().matches("[[package]]").count(), 2);
    let both = folder.dependencies();
    folder.app(&format!("{both}gone = {{ path = \"../gone\" }}\n"));

    assert_eq!(
        why(folder.remove(&["base", "chart"])),
        "there is no dependency `chart`, but `charts`"
    );
    assert_eq!(
        why(folder.remove(&["nothing"])),
        "there is no dependency `nothing`, only `base`, `charts`, `gone`"
    );
    // The folder that isn't there is no reason to keep the others.
    let changed = folder.remove(&["base", "charts"]).unwrap();
    assert_eq!(changed.changes.len(), 2);
    assert_eq!(changed.packages.diagnostics.len(), 1);
    assert_eq!(folder.dependencies(), "gone = { path = \"../gone\" }\n");
    // It may need the same versions, so the lock keeps them.
    assert_eq!(folder.lock().matches("[[package]]").count(), 2);
    // No network is needed.
    let mut resolver = folder.resolver();
    resolver.store.offline = true;
    let changed = resolver.remove(&folder.at("app"), &["gone"], &mut texts());
    assert_eq!(show(changed), ["gone ../gone → -"]);
    assert_eq!(folder.dependencies(), "");
    assert_eq!(folder.lock().matches("[[package]]").count(), 0);
    assert_eq!(
        why(folder.remove(&["gone"])),
        "there is no dependency `gone`, and also no other"
    );
}

/// All commands with a table over several lines, in the program and in a package that it depends on.
#[test]
fn changes_in_braces_over_lines() {
    let folder = Folder::new("lines");
    let base = folder.url("base");
    for version in ["1.0.0", "1.2.0"] {
        folder.release("base", version, "");
        folder.release("icons", version, "");
        let table = format!(
            "dependencies = {{\n  base = {{\n    git = \"{base}\", # Ours.\n    version = \"1\",\n  }},\n}}\n"
        );
        folder.release("charts", version, &table);
    }
    let (charts, icons) = (folder.url("charts"), folder.url("icons"));
    let icons_at = |version: &str| {
        format!(
            "icons = {{\n  # Small ones, {{.\n  git = \"{icons}\", # Theirs.\n  version = \"{version}\", # At least.\n}} # end\n"
        )
    };
    folder.app(&icons_at("1"));
    assert_eq!(folder.check().diagnostics, []);
    assert_eq!(show(folder.update(&[], false)), ["icons 1.0.0 → 1.2.0"]);
    assert_eq!(folder.dependencies(), icons_at("1.2"));
    folder.add(&format!("{charts}@1.0"), None).unwrap();
    let line = format!("charts = {{ git = \"{charts}\", version = \"1.0\" }}\n");
    assert_eq!(folder.dependencies(), line + &icons_at("1.2"));
    assert_eq!(folder.lock().matches("[[package]]").count(), 3);
    folder.remove(&["charts"]).unwrap();
    assert_eq!(folder.dependencies(), icons_at("1.2"));
    folder.remove(&["icons"]).unwrap();
    assert_eq!(folder.dependencies(), "");
}

#[test]
fn updating() {
    let folder = Folder::new("updating");
    for version in ["1.0.0", "1.2.0"] {
        folder.release("charts", version, "");
        folder.release("icons", version, "");
    }
    let (charts, icons) = (folder.url("charts"), folder.url("icons"));
    folder.write(
        "shared/mosaic.toml",
        "name = \"shared\"\nversion = \"1.0.0\"\n",
    );
    folder.app(&format!(
        "charts = {{ git = \"{charts}\", version = \"1\" }} # Draws.\nicons = {{ git = \"{icons}\", version = \"1.0\" }}\nshared = {{ path = \"../shared\" }}\n"
    ));
    assert_eq!(
        show(folder.update(&["icons"], false)),
        ["icons 1.0.0 → 1.2.0"]
    );
    folder.release("charts", "2.0.0", "");
    assert_eq!(
        show(folder.update(&[], false)),
        ["charts 1.0.0 → 1.2.0 (2.0.0)"]
    );
    // Nothing changes, but there is something to say.
    assert_eq!(
        show(folder.update(&[], false)),
        ["charts 1.2.0 → 1.2.0 (2.0.0)"]
    );
    assert_eq!(
        show(folder.update(&["charts"], true)),
        ["charts 1.2.0 → 2.0.0"]
    );
    assert_eq!(show(folder.update(&[], true)), [""; 0]);
    assert_eq!(
        folder.dependencies(),
        format!(
            "charts = {{ git = \"{charts}\", version = \"2.0\" }} # Draws.\nicons = {{ git = \"{icons}\", version = \"1.2\" }}\nshared = {{ path = \"../shared\" }}\n"
        )
    );
    assert!(folder.lock().contains("version = \"2.0.0\""));
    assert!(!folder.lock().contains("version = \"1.0.0\""));
    assert_eq!(
        why(folder.update(&["shared"], false)),
        "`shared` is a folder, which has no versions"
    );

    let mut resolver = folder.resolver();
    resolver.store.offline = true;
    let changed = resolver.update(&folder.at("app"), &["icons"], false, &mut texts());
    assert!(why(changed).ends_with("nothing is fetched while offline"));
}

/// Changes the file while packages are being found.
struct Meddler<'a>(&'a Folder, u32);

impl Sources for Meddler<'_> {
    fn add(&mut self, _: &Path, _: &str, text: &str) -> FileId {
        if self.1 > 0 && text.contains("shared") {
            self.1 -= 1;
            self.0.app(&format!("# {}\n", self.1));
        }
        FileId(0)
    }
}

#[test]
fn somebody_else_changes_the_file() {
    let folder = Folder::new("meddler");
    folder.write(
        "shared/mosaic.toml",
        "name = \"shared\"\nversion = \"1.0.0\"\n",
    );
    folder.app("");
    let place = Place::Folder(folder.at("shared"));
    let add = |times| {
        folder.resolver().add(
            &folder.at("app"),
            &place,
            None,
            &mut Meddler(&folder, times),
        )
    };
    add(2).unwrap();
    assert_eq!(
        folder.dependencies(),
        "# 0\nshared = { path = \"../shared\" }\n"
    );
    folder.app("");
    assert_eq!(why(add(u32::MAX)), "`mosaic.toml` keeps changing");
}

/// As a script does it, or an agent that adds everything that it needs. Whoever says that it's done has to be right.
#[test]
fn several_changes_at_once() {
    let folder = Folder::new("several");
    for number in 0..16 {
        let text = format!("name = \"p{number}\"\nversion = \"1.0.0\"\n");
        folder.write(&format!("p{number}/mosaic.toml"), &text);
    }
    folder.release("charts", "1.0.0", "");
    let charts = folder.url("charts");
    for _ in 0..5 {
        folder.app("");
        let _ = fs::remove_file(folder.at("app/mosaic.lock"));
        thread::scope(|scope| {
            for number in 0..16 {
                let folder = &folder;
                scope.spawn(move || {
                    let place = folder.at(&format!("p{number}"));
                    folder.add(place.to_str().unwrap(), None).unwrap();
                });
            }
            scope.spawn(|| folder.add(&charts, None).unwrap());
        });
        assert_eq!(folder.dependencies().lines().count(), 17);
        assert_eq!(folder.lock().matches("[[package]]").count(), 1);
    }
}

/// A new file takes the place of the old one, and only what is in it is another.
#[test]
#[cfg(unix)]
fn who_may_read_and_write_the_file() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
    let folder = Folder::new("rights");
    folder.write(
        "shared/mosaic.toml",
        "name = \"shared\"\nversion = \"1.0.0\"\n",
    );
    let place = folder.at("app/mosaic.toml");
    let shared = folder.at("shared");
    let shared = shared.to_str().unwrap();
    for mode in [0o600, 0o664] {
        folder.app("");
        fs::set_permissions(&place, fs::Permissions::from_mode(mode)).unwrap();
        // Only possible for root, as after `sudo mosaic add`.
        let is_root = chown(&place, Some(1234), Some(1234)).is_ok();
        folder.add(shared, None).unwrap();
        let about = fs::metadata(&place).unwrap();
        assert_eq!(about.permissions().mode() & 0o777, mode);
        assert!(!is_root || (about.uid(), about.gid()) == (1234, 1234));
        fs::remove_file(&place).unwrap();
    }
    folder.app("");
    fs::set_permissions(&place, fs::Permissions::from_mode(0o444)).unwrap();
    let message = why(folder.add(shared, None));
    assert!(
        message.starts_with("`mosaic.toml` can't be written: "),
        "{message}"
    );
    assert_eq!(folder.dependencies(), "");
}

/// Somebody was stopped between writing the new file and moving it to its place.
#[test]
fn unfinished_files() {
    let folder = Folder::new("unfinished");
    folder.release("charts", "1.0.0", "");
    folder.app("");
    let old = "mosaic.toml.787-0-18f3.new";
    let others = [
        // Of somebody who is at it now.
        "mosaic.toml.788-0-18f4.new",
        "mosaic.toml.new",
        "notes.787-0-18f3.new",
    ];
    for name in [&[old][..], &others].concat() {
        folder.write(&format!("app/{name}"), "");
        if name != others[0] {
            let long_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
            let file = fs::File::options()
                .write(true)
                .open(folder.at("app").join(name));
            file.unwrap().set_modified(long_ago).unwrap();
        }
    }
    folder.add(&folder.url("charts"), None).unwrap();
    let names = fs::read_dir(folder.at("app")).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names.collect();
    names.sort();
    let expected = [
        "mosaic.lock",
        "mosaic.toml",
        others[0],
        others[1],
        others[2],
    ];
    assert_eq!(names, expected);
}

/// `mosaic.toml` can only have Unicode.
#[test]
#[cfg(target_os = "linux")]
fn folders_with_other_names() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let folder = Folder::new("unicode");
    folder.app("");
    let other = folder.at("").join(OsStr::from_bytes(b"caf\xe9"));
    fs::create_dir(&other).unwrap();
    fs::write(
        other.join("mosaic.toml"),
        "name = \"cafe\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    let place = Place::Folder(other);
    let added = folder
        .resolver()
        .add(&folder.at("app"), &place, None, &mut texts());
    let message = why(added);
    let expected = "has a name that isn't Unicode, which `mosaic.toml` can't have";
    assert!(message.ends_with(expected), "{message}");
}

/// A link stays one, and what it leads to is changed.
#[cfg(unix)]
#[test]
fn a_linked_file() {
    let folder = Folder::new("linked");
    folder.write(
        "shared/mosaic.toml",
        "name = \"shared\"\nversion = \"1.0.0\"\n",
    );
    folder.write("real/mosaic.toml", APP);
    fs::create_dir_all(folder.at("app")).unwrap();
    std::os::unix::fs::symlink("../real/mosaic.toml", folder.at("app/mosaic.toml")).unwrap();
    folder
        .add(folder.at("shared").to_str().unwrap(), None)
        .unwrap();
    assert!(folder.at("app/mosaic.toml").is_symlink());
    let text = fs::read_to_string(folder.at("real/mosaic.toml")).unwrap();
    assert!(text.ends_with("shared = { path = \"../shared\" }\n"));
}

#[test]
fn versions_from_a_repository() {
    let folder = Folder::new("versions");
    folder.release("charts", "1.0.0", "");
    folder.commit("charts", &["2.1", "v2.0.0", "nightly", "v3.0.0-beta"]);
    let store: Store = folder.store();
    let versions = store.versions(&folder.url("charts")).unwrap();
    assert_eq!(
        versions,
        [
            Version::new(1, 0, 0),
            Version::new(2, 0, 0),
            Version::new(2, 1, 0)
        ]
    );
}

/// Two people, or an agent with two terminals: what one adds must still be there after the other one.
#[test]
fn many_at_once_lose_nothing() {
    let folder = Folder::new("many-at-once");
    folder.app("");
    let names: Vec<String> = (0..12).map(|i| format!("part{i:02}")).collect();
    for name in &names {
        let text = format!("name = \"{name}\"\nversion = \"1.0.0\"\n");
        folder.write(&format!("{name}/mosaic.toml"), &text);
    }
    std::thread::scope(|scope| {
        for name in &names {
            let folder = &folder;
            scope.spawn(move || {
                let place = Place::Folder(folder.at(name));
                let resolver = folder.resolver();
                let changed = resolver.add(&folder.at("app"), &place, None, &mut texts());
                assert_eq!(show(changed), [format!("{name} - → ../{name}")]);
            });
        }
    });
    let written = folder.dependencies();
    for name in &names {
        assert!(written.contains(&format!("{name} = ")), "{name}: {written}");
    }
}
