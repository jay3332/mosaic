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
    let before = "[dependencies]\na = { # ours, {\n  # Where it is.\n  git = 'https://a.b/a', # for now\n\n  version = '1', # or later\n  # The end.\n} # a\n";
    assert_set(
        before,
        "a",
        &git("https://a.b/a", "2.1"),
        &before.replace("'1'", "\"2.1\""),
    );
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
        "[dependencies.a]\npath = \"../a\"\n\n[dependencies.b]\npath = \"b\"\n",
    );
    assert_set(
        "[dependencies.a]\npath = \"a\"\n\n[dependencies.b]\npath = \"b\"\n",
        "a",
        &git("https://a.b/a", "1.2"),
        "\n[dependencies.b]\npath = \"b\"\n\n[dependencies.a]\ngit = \"https://a.b/a\"\nversion = \"1.2\"\n",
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
        ("{a.path = \"a\", b.path = \"b\"}", "{b.path = \"b\"}"),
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

/// Each entry has a line, and what somebody wrote about it is above or behind it.
#[test]
fn braces_over_lines() {
    let new = path("../m");
    // From a to z, also at both ends.
    let lines =
        |lines: &str| format!("dependencies = {{ # Ours, {{\n{lines}}} # end\n\n[link.x]\n");
    let c = "  # The first one, which is large.\n  c = {\n    path = \"c\", # {\n  }, # c, and\n";
    let x = "  # The last one, {.\n  x = { path = \"x\" }";
    for (last, with_comma) in [
        (", # x }\n", ", # x }\n"),
        (" # x\n", ", # x\n"),
        ("\n", ",\n"),
    ] {
        let before = lines(&format!("{c}{x}{last}"));
        let entry = |name: &str| format!("  {name} = {{ path = \"../m\" }}");
        assert_set(
            &before,
            "a",
            &new,
            &lines(&format!("{},\n{c}{x}{last}", entry("a"))),
        );
        assert_set(
            &before,
            "m",
            &new,
            &lines(&format!("{c}{},\n{x}{last}", entry("m"))),
        );
        let end = if last.starts_with(',') { "," } else { "" };
        let after = lines(&format!("{c}{x}{with_comma}{}{end}\n", entry("z")));
        assert_set(&before, "z", &new, &after);
        // Comments with a line of their own stay, and the ones behind an entry go with it.
        let after = lines(&format!("  # The first one, which is large.\n{x}{last}"));
        assert_removed(&before, "c", &after);
        let after = if last.starts_with(',') {
            lines(&format!("{c}  # The last one, {{.\n"))
        } else {
            // Nor has the last one a comma now.
            lines(&format!("{c}  # The last one, {{.\n")).replace("}, # c", "} # c")
        };
        assert_removed(&before, "x", &after);
    }
    for (before, after) in [
        ("{\n}", "{\n  m = { path = \"../m\" },\n}"),
        (
            "{ # none, }\n  # yet\n  }",
            "{ # none, }\n  # yet\n  m = { path = \"../m\" },\n  }",
        ),
        (
            "{ a.path = \"a\", }",
            "{ a.path = \"a\", m = { path = \"../m\" }, }",
        ),
        (
            "{ a.path = \"a\", # a\n  }",
            "{ a.path = \"a\", m = { path = \"../m\" }, # a\n  }",
        ),
        (
            "{\n  a.path = \"a\" # a\n  , b.path = \"b\" }",
            "{\n  a.path = \"a\" # a\n  , b.path = \"b\", m = { path = \"../m\" } }",
        ),
        // In another order, at the end.
        (
            "{\n\tz.path = \"z\",\n\ta.path = \"a\"\n}",
            "{\n\tz.path = \"z\",\n\ta.path = \"a\",\n\tm = { path = \"../m\" }\n}",
        ),
    ] {
        let line = |braces: &str| format!("dependencies = {braces}\n");
        assert_set(&line(before), "m", &new, &line(after));
    }
    for (before, after) in [
        // The commas at the front.
        (
            "{ a.path = \"a\"\n, m.path = \"m\" # m\n, z.path = \"z\"\n}",
            "{ a.path = \"a\"\n, z.path = \"z\"\n}",
        ),
        (
            "{ a.path = \"a\"\n, m.path = \"m\" # m\n}",
            "{ a.path = \"a\"\n}",
        ),
        (
            "{ a.path = \"a\", # a\n  m.path = \"m\" }",
            "{ a.path = \"a\" # a\n  }",
        ),
        (
            "{ m.path = \"m\" # m\n , z.path = \"z\" }",
            "{ # m\n  z.path = \"z\" }",
        ),
        ("{ m.path = \"m\", }", "{ }"),
        ("{ a.path = \"a\", m.path = \"m\", }", "{ a.path = \"a\", }"),
        (
            "{\n  m.path = \"m\", z.path = \"z\",\n}",
            "{\n  z.path = \"z\",\n}",
        ),
        (
            "{\n  m.git = \"https://a.b/m\", # m\n  z.path = \"z\", # z\n  m.version = \"1\"\n}",
            "{\n  z.path = \"z\" # z\n}",
        ),
        // Both parts in one line, with something before and after it.
        (
            "{\n  z.path = \"z\",\n  m.git = \"https://a.b/m\", m.version = \"1\",\n  a.path = \"a\",\n}",
            "{\n  z.path = \"z\",\n  a.path = \"a\",\n}",
        ),
        (
            "{\n  z.path = \"z\",\n  m.git = \"https://a.b/m\",  m.version = \"1\" # m\n  # The end.\n}",
            "{\n  z.path = \"z\"\n  # The end.\n}",
        ),
    ] {
        let line = |braces: &str| format!("dependencies = {braces}\n");
        assert_removed(&line(before), "m", &line(after));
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

/// The same in one pair of braces, with commas and comments wherever they can be.
#[test]
fn every_way_to_write_them_in_braces() {
    let ways: [fn(&str) -> String; 5] = [
        |name| format!("{name} = {{ path = \"{name}\" }}"),
        |name| format!("{name} . path = '{name}'"),
        |name| {
            format!(
                "{name} = {{\n# {name}, {{\ngit = \"https://a.b/{name}\"\n,version = \"1.0\",}}"
            )
        },
        |name| format!("{name}.git = \"https://a.b/{name}\", {name}.version = '1.0'"),
        |name| {
            format!(
                "\"{name}\".version = \"1\"\n # {name} }}\n, {name}.git = \"https://a.b/{name}\""
            )
        },
    ];
    // Before the first one, between two, and after the last one.
    let gaps = [
        ("", ",", ""),
        (" ", ", ", " "),
        (" ", ", ", ", "),
        ("\n  ", ",\n  ", "\n"),
        ("\n  ", ", # x, }\n  ", ", # x\n"),
        (" # x {\n\n", "\n# x\n,", "# x\n# x\n"),
        ("\n\t", " # x\n\t, ", " }"),
        ("\n# x\n", ",\n\n# x\n", "\n,\n# x\n"),
    ];
    let mut count = 0;
    for names in [["a", "b", "c"], ["c", "a", "b"]] {
        for way in 0..125 {
            let ways = [ways[way % 5], ways[way / 5 % 5], ways[way / 25]];
            for (first, between, last) in gaps {
                let entries: Vec<_> = names
                    .iter()
                    .zip(ways)
                    .map(|(name, way)| way(name))
                    .collect();
                let last = last.trim_end_matches('}');
                let entries = entries.join(between);
                let text = format!(
                    "{TOP}dependencies = {{{first}{entries}{last}}} # x\n\n[link.x]\nstatic = true # yes\n"
                );
                assert_eq!(read_manifest(FileId(0), &text).1, [], "{text}");
                let assert_same = |changed: &str, name: &str| {
                    // Whatever isn't about this one. The ones at the end of its lines go with it.
                    let about = |text: &str, what: &str| {
                        text.lines()
                            .filter(|line| line.trim_start().starts_with(what))
                            .count()
                    };
                    for other in names.iter().filter(|other| **other != name) {
                        let what = format!("# {other}");
                        assert_eq!(
                            about(changed, &what),
                            about(&text, &what),
                            "{changed}\nwas\n{text}"
                        );
                    }
                    assert!(
                        about(changed, "# x") >= about(&text, "# x"),
                        "{changed}\nwas\n{text}"
                    );
                    assert!(changed.ends_with("} # x\n\n[link.x]\nstatic = true # yes\n"));
                };
                for name in ["a", "b", "c", "d"] {
                    for (source, version) in [path("../new"), git("https://a.b/new", "3.1")] {
                        let changed = set(&text, name, &source, &version);
                        assert!(changed.is_some(), "{name} in {text}");
                        assert_same(&changed.unwrap(), name);
                        count += 1;
                    }
                    let changed = remove(&text, name);
                    assert_eq!(changed.is_some(), name != "d", "{name} in {text}");
                    assert_same(&changed.unwrap_or_else(|| text.clone()), name);
                }
            }
        }
    }
    assert_eq!(count, 16_000);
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

/// It was allowed for this package, and not for another one that gets its name.
#[test]
fn foreign_code_stays_allowed() {
    let charts = |rest: &str| {
        format!("[dependencies]\ncharts = {{ git = \"https://a.b/charts\", version = {rest} }}\n")
    };
    let before = charts("\"2.1\", foreign = true");
    let newer = git("https://a.b/charts", "3.0");
    let after = charts("\"3.0\", foreign = true");
    assert_set(&before, "charts", &newer, &after);
    let other = "[dependencies]\ncharts = { git = \"https://c.d/charts\", version = \"2.1\" }\n";
    let source = git("https://c.d/charts", "2.1");
    assert_set(&before, "charts", &source, other);
    let folder = "[dependencies]\ncharts = { path = \"../charts\" }\n";
    assert_set(&before, "charts", &path("../charts"), folder);
    // Under a header of its own, too.
    let before = "[dependencies.charts]\npath = \"../a\"\nforeign = true\n";
    let changed = set(&format!("{TOP}{before}"), "charts", &path("../b").0, "").unwrap();
    assert!(!changed.contains("foreign"), "{changed}");
    assert!(changed.contains("../b"), "{changed}");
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
