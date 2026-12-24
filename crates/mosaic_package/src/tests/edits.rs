//! Changing the text of `mosaic.toml`.

use mosaic_base::FileId;

use crate::Version;
use crate::edit::{nowhere, remove, set, short};
use crate::manifest::{Source, read_manifest};

const TOP: &str = "name = \"app\"\nversion = \"1.0.0\"\n";

fn git(url: &str, version: &str) -> (Source, String) {
    let source = Source::Git {
        url: url.into(),
        version: Version::parse_short(version).unwrap(),
        span: nowhere(),
    };
    (source, version.into())
}

fn path(path: &str) -> (Source, String) {
    let (path, span) = (path.into(), nowhere());
    (Source::Path { path, span }, String::new())
}

/// What comes after the first two lines.
#[track_caller]
fn assert_set(before: &str, name: &str, (source, version): &(Source, String), after: &str) {
    let changed = set(&format!("{TOP}{before}"), name, source, version);
    assert_eq!(changed.as_deref(), Some(&*format!("{TOP}{after}")));
    // What a system with other line breaks writes stays like that.
    let other = |text: &str| format!("{TOP}{text}").replace('\n', "\r\n");
    let changed = set(&other(before), name, source, version);
    assert_eq!(changed, Some(other(after)));
}

#[track_caller]
fn assert_removed(before: &str, name: &str, after: &str) {
    let changed = remove(&format!("{TOP}{before}"), name);
    assert_eq!(changed.as_deref(), Some(&*format!("{TOP}{after}")));
    let other = |text: &str| format!("{TOP}{text}").replace('\n', "\r\n");
    assert_eq!(remove(&other(before), name), Some(other(after)));
}

#[test]
fn a_first_dependency() {
    let charts = git("https://a.b/charts", "2.1");
    let line = "charts = { git = \"https://a.b/charts\", version = \"2.1\" }\n";
    assert_set("", "charts", &charts, &format!("\n[dependencies]\n{line}"));
    assert_set(
        "\n[link.x]\nstatic = true\n",
        "charts",
        &charts,
        &format!("\n[link.x]\nstatic = true\n\n[dependencies]\n{line}"),
    );
    assert_set(
        "[dependencies] # none yet\n\n[link.x]\n",
        "charts",
        &charts,
        &format!("[dependencies] # none yet\n{line}\n[link.x]\n"),
    );
    assert_set(
        "dependencies = {}\n",
        "a",
        &path("../a"),
        "dependencies = { a = { path = \"../a\" }}\n",
    );
    // Without a line break at the end.
    let (source, version) = &charts;
    let changed = set(TOP.trim_end(), "charts", source, version);
    assert_eq!(changed, Some(format!("{TOP}\n[dependencies]\n{line}")));
}

#[test]
fn next_to_others() {
    let new = path("../m");
    // From a to z, with what is written about them.
    assert_set(
        "[dependencies]\n# The first one.\na = { path = \"a\" } # here\n\n# The last one.\nz = { path = \"z\" }\n\n[link.x]\n",
        "m",
        &new,
        "[dependencies]\n# The first one.\na = { path = \"a\" } # here\nm = { path = \"../m\" }\n\n# The last one.\nz = { path = \"z\" }\n\n[link.x]\n",
    );
    // In another order, at the end.
    assert_set(
        "[dependencies]\nz = { path = \"z\" }\na = { path = \"a\" }\n",
        "m",
        &new,
        "[dependencies]\nz = { path = \"z\" }\na = { path = \"a\" }\nm = { path = \"../m\" }\n",
    );
    // With dots, and with headers.
    assert_set(
        "[dependencies]\na.git = \"https://a.b/a\"\na.version = \"1\"\n[dependencies.z]\npath = \"z\"\n",
        "m",
        &new,
        "[dependencies]\na.git = \"https://a.b/a\"\na.version = \"1\"\nm = { path = \"../m\" }\n[dependencies.z]\npath = \"z\"\n",
    );
    assert_set(
        "\n[dependencies.a]\npath = \"a\"\n\n[link.x]\n",
        "m",
        &git("https://a.b/m", "1.2.3"),
        "\n[dependencies.a]\npath = \"a\"\n\n[dependencies.m]\ngit = \"https://a.b/m\"\nversion = \"1.2.3\"\n\n[link.x]\n",
    );
    assert_set(
        "dependencies.a.path = \"a\"\nsource = \"src\"\n",
        "m",
        &new,
        "dependencies.a.path = \"a\"\ndependencies.m = { path = \"../m\" }\nsource = \"src\"\n",
    );
    assert_set(
        "dependencies = { a = { path = \"a\" } }\n",
        "m",
        &new,
        "dependencies = { a = { path = \"a\" }, m = { path = \"../m\" } }\n",
    );
    assert_set(
        "dependencies = {a = {path = \"a\"}}\n",
        "m",
        &new,
        "dependencies = {a = {path = \"a\"}, m = { path = \"../m\" }}\n",
    );
}

#[test]
fn another_version() {
    let charts = git("https://a.b/charts", "2.3");
    for before in [
        "[dependencies]\ncharts={version='1',git=\"https://a.b/charts\"}# old\n",
        "[dependencies.charts]\ngit = \"https://a.b/charts\"\n# The least that will do.\nversion = '1'\n",
        "[dependencies]\ncharts.version = '1'\ncharts.git = 'https://a.b/charts'\n",
        "dependencies = { charts = { git = 'https://a.b/charts', version = '1' } }\n",
        "dependencies.charts = { git = 'https://a.b/charts', version = '1' }\n",
    ] {
        assert_set(before, "charts", &charts, &before.replace("'1'", "\"2.3\""));
    }
}

#[test]
fn from_another_place() {
    let new = path("../a");
    assert_set(
        "[dependencies]\na = { git = \"https://a.b/a\", version = \"1\" } # mine\nb = { path = \"b\" }\n",
        "a",
        &new,
        "[dependencies]\na = { path = \"../a\" } # mine\nb = { path = \"b\" }\n",
    );
    assert_set(
        "[dependencies]\na.git = \"https://a.b/a\"\na.version = \"1\"\nb = { path = \"b\" }\n",
        "a",
        &new,
        "[dependencies]\na = { path = \"../a\" }\nb = { path = \"b\" }\n",
    );
    assert_set(
        "[dependencies.a]\npath = \"a\"\n\n[dependencies.b]\npath = \"b\"\n",
        "a",
        &new,
        "\n[dependencies.b]\npath = \"b\"\n\n[dependencies.a]\npath = \"../a\"\n",
    );
}

#[test]
fn removing() {
    assert_removed(
        "[dependencies]\na = { path = \"a\" } # gone\n# About b.\nb = { path = \"b\" }\n",
        "a",
        "[dependencies]\n# About b.\nb = { path = \"b\" }\n",
    );
    assert_removed(
        "[dependencies]\na.git = \"https://a.b/a\"\nb.path = \"b\"\na.version = \"1\"\n",
        "a",
        "[dependencies]\nb.path = \"b\"\n",
    );
    assert_removed(
        "\n[dependencies.a]\npath = \"a\"\n\n[dependencies.b]\npath = \"b\"\n",
        "a",
        "\n[dependencies.b]\npath = \"b\"\n",
    );
    assert_removed(
        "\n[dependencies.a]\npath = \"a\"\n\n[dependencies.b]\npath = \"b\"\n",
        "b",
        "\n[dependencies.a]\npath = \"a\"\n",
    );
    for (before, after) in [
        (
            "{ a = { path = \"a\" }, b.path = \"b\" }",
            "{ b.path = \"b\" }",
        ),
        (
            "{ b.path = \"b\", a = { path = \"a\" } }",
            "{ b.path = \"b\" }",
        ),
        (
            "{ b.path = \"b\", a.path = \"a\", c.path = \"c\" }",
            "{ b.path = \"b\", c.path = \"c\" }",
        ),
        ("{ a.git = \"https://a.b/a\", a.version = \"1\" }", "{ }"),
        (
            "{ a.git = \"https://a.b/a\", b.path = \"b\", a.version = \"1\" }",
            "{ b.path = \"b\" }",
        ),
    ] {
        assert_removed(
            &format!("dependencies = {before}\n"),
            "a",
            &format!("dependencies = {after}\n"),
        );
    }
}

/// Rather nothing than something wrong.
#[test]
fn what_cant_be_changed() {
    let (source, version) = &path("../a");
    for (text, name) in [
        // Mistakes that are there already.
        ("[dependencies]\nb = 1\n", "a"),
        ("[dependencies\n", "a"),
        // A name that imports can't have.
        ("", "Not good"),
        ("", "a.b"),
    ] {
        let text = format!("{TOP}{text}");
        assert_eq!(set(&text, name, source, version), None, "{text}");
    }
    assert_eq!(remove(TOP, "a"), None);
    assert_eq!(
        remove(
            &format!("{TOP}[dependencies]\na = {{ path = \"a\" }}\nb = 1\n"),
            "a"
        ),
        None
    );
}

/// All ways to write three dependencies, in all orders, with everything that can be done to them.
#[test]
fn every_way_to_write_them() {
    let ways: [fn(&str) -> String; 5] = [
        |name| format!("{name} = {{ path = \"{name}\" }} # {name}\n"),
        |name| format!("{name}.path = '{name}' # {name}\n"),
        |name| {
            format!("# {name}\n{name} = {{ git = \"https://a.b/{name}\", version = \"1.0\" }}\n\n")
        },
        |name| format!("{name}.git = \"https://a.b/{name}\"\n{name}.version = '1.0'\n"),
        |name| {
            format!(
                "\n[dependencies.{name}]\nversion = \"1\" # one\ngit = \"https://a.b/{name}\"\n"
            )
        },
    ];
    let mut count = 0;
    for names in [["a", "b", "c"], ["c", "a", "b"], ["b", "c", "a"]] {
        for way in 0..125 {
            let ways = [ways[way % 5], ways[way / 5 % 5], ways[way / 25]];
            // After a header of its own, nothing else belongs to `[dependencies]`.
            let is_header = |way: usize| way == 4;
            if is_header(way % 5) && !is_header(way / 5 % 5)
                || is_header(way / 5 % 5) && !is_header(way / 25)
            {
                continue;
            }
            let mut text = format!("{TOP}[dependencies]\n");
            for (name, way) in names.iter().zip(ways) {
                text += &way(name);
            }
            text += "\n[link.x]\nstatic = true # yes\n";
            assert_eq!(read_manifest(FileId(0), &text).1, [], "{text}");
            for name in ["a", "b", "c", "d"] {
                for (source, version) in [
                    path("../new"),
                    git("https://a.b/new", "3.1"),
                    git("https://a.b/a", "1.9"),
                ] {
                    let changed = set(&text, name, &source, &version);
                    assert!(changed.is_some(), "{name} in {text}");
                    assert_comments_stay(&text, &changed.unwrap(), name);
                    count += 1;
                }
                let changed = remove(&text, name);
                assert_eq!(changed.is_some(), name != "d", "{name} in {text}");
                assert_comments_stay(&text, &changed.unwrap_or_else(|| text.clone()), name);
                count += 1;
            }
        }
    }
    assert!(count > 2000, "{count}");
}

/// What is written about the other dependencies, and everything after them, is there as before.
#[track_caller]
fn assert_comments_stay(before: &str, after: &str, name: &str) {
    for line in before.lines().filter(|line| line.contains('#')) {
        let is_about = |name: &str| line.contains(&format!("# {name}"));
        if !is_about(name) && !line.contains("# one") {
            assert!(
                after.contains(line),
                "{line} in\n{after}\nwhich was\n{before}"
            );
        }
    }
    assert!(after.contains("\n[link.x]\nstatic = true # yes\n"));
}

#[test]
fn how_versions_are_written() {
    for (version, written) in [
        ("2.1.0", "2.1"),
        ("2.0.0", "2.0"),
        ("2.1.3", "2.1.3"),
        ("0.0.1", "0.0.1"),
    ] {
        assert_eq!(short(Version::parse(version).unwrap()), written);
    }
}
