//! The parts by themselves: the reader for TOML, manifests, versions, choosing, the lock, and hashes.

mod archives;
mod cache;
mod changes;
mod edits;
mod graphs;
mod lists;
mod locks;
mod served;
mod settings;
mod stores;

use crate::left_out::left_out;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::{Diagnostic, FileId};

use super::manifest::{EDITIONS, Source, Standards, Wcag, read_manifest, read_size};
use super::resolve::{Wanted, choose};
use super::toml::{Kind, Value};
use super::{lock, names, sha256, store, toml, version::Version};

const FILE: FileId = FileId(0);

/// The text at the place of an error, its message, and the text after its first fix.
fn show(text: &str, error: &Diagnostic) -> (String, String, Option<String>) {
    let at = |span: mosaic_base::Span| span.start as usize..span.end as usize;
    let fixed = error.fixes.first().map(|fix| {
        let mut text = text.to_owned();
        for edit in fix.edits.iter().rev() {
            text.replace_range(at(edit.span), &edit.text);
        }
        text
    });
    (
        text[at(error.span)].to_owned(),
        error.message.clone(),
        fixed,
    )
}

/// TOML as one line of JSON, as the tests of the format do.
fn plain(value: &Value) -> String {
    match &value.kind {
        Kind::Str(text) => format!("{text:?}"),
        Kind::Int(value) => value.to_string(),
        Kind::Float(value) => format!("{value:?}"),
        Kind::Bool(value) => value.to_string(),
        Kind::Array(items) => {
            format!(
                "[{}]",
                items.iter().map(plain).collect::<Vec<_>>().join(", ")
            )
        }
        Kind::Table(table) => plain_table(table),
    }
}

fn plain_table(table: &toml::Table) -> String {
    let entries = table
        .entries
        .iter()
        .map(|entry| format!("{}: {}", entry.key, plain(&entry.value)));
    format!("{{{}}}", entries.collect::<Vec<_>>().join(", "))
}

#[test]
fn toml_values() {
    for (text, expected) in [
        ("", "{}"),
        ("# only a comment", "{}"),
        ("a = 1\r\nb = -2 # two\n", "{a: 1, b: -2}"),
        (
            "a = 1_000\nb = 0xff\nc = 0b101\nd = 0o17\ne = +3",
            "{a: 1000, b: 255, c: 5, d: 15, e: 3}",
        ),
        (
            "a = 1.5\nb = 1e3\nc = -inf\nd = 6.02e+23",
            "{a: 1.5, b: 1000.0, c: -inf, d: 6.02e23}",
        ),
        ("a = true\nb = false", "{a: true, b: false}"),
        (
            r#"a = "x\ty\u00e9 \"z\" \\ \U0001F600""#,
            "{a: \"x\\tyé \\\"z\\\" \\\\ 😀\"}",
        ),
        (r"a = 'c:\new'", "{a: \"c:\\\\new\"}"),
        ("a = \"\"\"\nx\n  y\\\n     z\"\"\"", "{a: \"x\\n  yz\"}"),
        ("a = '''\nx'\\n'''", "{a: \"x'\\\\n\"}"),
        ("a = [1, [2, 3], # c\n 4,\n]", "{a: [1, [2, 3], 4]}"),
        ("a = { b = 1, c.d = \"x\" }", "{a: {b: 1, c: {d: \"x\"}}}"),
        ("a.b = 1\na.c = 2\n\"x y\" = 3", "{a: {b: 1, c: 2}, x y: 3}"),
        (
            "[a]\nb = 1\n[a.c]\nd = 2\n[e]",
            "{a: {b: 1, c: {d: 2}}, e: {}}",
        ),
        ("[a.b]\nc = 1\n[a]\nd = 2", "{a: {b: {c: 1}, d: 2}}"),
        (
            "[[p]]\na = 1\n[p.q]\nb = 2\n[[p]]\na = 3",
            "{p: [{a: 1, q: {b: 2}}, {a: 3}]}",
        ),
        ("\u{feff}a = {}", "{a: {}}"),
    ] {
        let (table, errors) = toml::read(FILE, text);
        assert_eq!(errors, [], "{text}");
        assert_eq!(plain_table(&table), expected, "{text}");
    }
}

#[test]
fn toml_mistakes() {
    for (text, place, message) in [
        ("a 1", "1", "expected `=` after the key"),
        ("a: 1", ":", "a key and its value are separated by `=`"),
        ("a = ", "", "expected a value"),
        ("a = 1 2", "2", "expected the end of the line"),
        ("a = src", "src", "`src` isn't a value"),
        ("a = 1.", "1.", "`1.` isn't a value"),
        ("a = 01", "01", "`01` isn't a value"),
        (
            "a = 2024-01-01",
            "2024-01-01",
            "dates and times can't be used here",
        ),
        ("a = \"x", "\"", "this is never closed: `\"` is missing"),
        ("a = [1, 2", "[", "this is never closed: `]` is missing"),
        ("a = { b = 1", "{", "this is never closed: `}` is missing"),
        (
            "a = { b: 1 }",
            ":",
            "a key and its value are separated by `=`",
        ),
        (
            "[a]\nb = 1\n[a.c\nd = 1\n[e]\nf = 1",
            "",
            "expected `]` at the end of the header",
        ),
        ("a = [1 2]", "2", "expected `,` or `]`"),
        ("a = \"\\q\"", "\\q", "this escape doesn't exist"),
        ("a = 1\na = 2", "a", "`a` already has a value"),
        ("[a]\n[a]", "a", "`a` already has a value"),
        ("a = 1\n[a.b]", "a", "`a` already has a value"),
        ("a = { b = 1 }\n[a]\nc = 2", "a", "`a` already has a value"),
        ("[a", "", "expected `]` at the end of the header"),
        ("= 1", "=", "expected a key"),
        // What `git` writes when it can't merge, and nothing about each of the lines.
        (
            "a = 1\n<<<<<<< HEAD\nb = 1\n=======\nb = 2\n>>>>>>> other\n",
            "<<<<<<< HEAD",
            "two versions of this file were merged, and somebody has to choose here",
        ),
    ] {
        let (_, errors) = toml::read(FILE, text);
        let found: Vec<_> = errors.iter().map(|error| show(text, error)).collect();
        assert_eq!(found.len(), 1, "{text}: {errors:?}");
        assert_eq!((&*found[0].0, &*found[0].1), (place, message), "{text}");
        assert_eq!(errors[0].code, "package.file");
    }
    // What comes after a mistake is read.
    let (table, errors) = toml::read(FILE, "a = ?\nb = 1\nc = [\n");
    assert_eq!(plain_table(&table), "{b: 1}");
    assert_eq!(errors.len(), 2);
    // Nobody knows which table these are in, and they aren't at the top.
    let (table, _) = toml::read(FILE, "a = 1\n[b\nc = 1\n[d]\ne = 1");
    assert_eq!(plain_table(&table), "{a: 1, d: {e: 1}}");
}

/// As TOML 1.1 has them.
#[test]
fn braces_over_lines() {
    for (text, expected) in [
        ("a = {\n}", "{a: {}}"),
        ("a = { # none, or \"}\"\r\n\r\n\t}\nb = 1", "{a: {}, b: 1}"),
        ("a = { b = 1, }", "{a: {b: 1}}"),
        (
            "a = {\n  b = 1, # one, }\n  c = 2\n}\nd = 3",
            "{a: {b: 1, c: 2}, d: 3}",
        ),
        ("a = { b = 1\n, c.d = 2 # {\n  ,}", "{a: {b: 1, c: {d: 2}}}"),
        (
            "[x]\na = {\r\n  b = {\r\n    c = [\r\n      { d = 1,\r\n },\r\n    ],\r\n  },\r\n}\r\n[y]",
            "{x: {a: {b: {c: [{d: 1}]}}}, y: {}}",
        ),
    ] {
        let (table, errors) = toml::read(FILE, text);
        assert_eq!(errors, [], "{text}");
        assert_eq!(plain_table(&table), expected, "{text}");
    }
    // Nothing else is different: what other versions of TOML refuse, and what only 1.1 has.
    for text in [
        "a = {,}",
        "a = {\n  ,\n}",
        "a = { b = 1,, c = 2 }",
        "a = {\n  b = 1,,\n}",
        "a = {\n  b\n  = 1\n}",
        "a = {\n  b = \n  1\n}",
        "a = {\n  b = 1,\n  b = 2,\n}",
        "a = {\n  b = 1,\n}\n[a.c]",
        "a = {\n} b = 1",
        "a = {\n  b = \"\n\",\n}",
        "a = {\n  [b]\n}",
        r#"a = "\e""#,
        r#"a = "\x41""#,
        "a = 07:32",
    ] {
        let (_, errors) = toml::read(FILE, text);
        assert!(!errors.is_empty(), "{text}");
        show(text, &errors[0]);
    }
}

/// Which brace is open is known only at the end of the file or at the next header. What comes after it is read all the
/// same, and nothing is said about lines that are right.
#[test]
fn mistakes_in_braces_over_lines() {
    let (open, comma) = (
        "this is never closed: `}` is missing",
        "expected `,` or `}`",
    );
    for (text, at, message, fixed, expected) in [
        // Somebody writes in the first line of these.
        ("a = { b = 1\nc = 2", 4, open, None, "{c: 2}"),
        (
            "a = { b = 1 # {\nc = { d = 2 }\n[e]",
            4,
            open,
            None,
            "{c: {d: 2}, e: {}}",
        ),
        (
            "a = { b = { c = 1 }\nd = {\n  e = 1,\n}",
            4,
            open,
            None,
            "{d: {e: 1}}",
        ),
        (
            "a = { b = { c = 1\nd = 2\n[e]",
            10,
            open,
            None,
            "{d: 2, e: {}}",
        ),
        ("a = {\n[b]\nc = 1", 4, open, None, "{b: {c: 1}}"),
        (
            "a = {\n  b = 1,\n\n  [b]\nc = 1",
            4,
            open,
            None,
            "{b: {c: 1}}",
        ),
        (
            "a = { b = 1,\n  c = 2\n  d = 3\n[e]",
            4,
            open,
            None,
            "{e: {}}",
        ),
        ("a = {\n  b = {\n    c = 1,\n[d]", 12, open, None, "{d: {}}"),
        // The brace in the last line isn't for `b`, although it is the next one.
        (
            "a = {\n  b = { c = 1\n  d = { e = 1 },\n}\n[f]",
            12,
            open,
            None,
            "{f: {}}",
        ),
        // Commas.
        (
            "a = { b = 1 c = 2 }",
            11,
            comma,
            Some("a = { b = 1, c = 2 }"),
            "{a: {b: 1, c: 2}}",
        ),
        (
            "a = {\n  b = 1 # one\n  c = 2\n  d = 3\n}\ne = 4",
            13,
            comma,
            Some("a = {\n  b = 1, # one\n  c = 2,\n  d = 3\n}\ne = 4"),
            "{a: {b: 1, c: 2, d: 3}, e: 4}",
        ),
        (
            "a = { b = 1\n      c = 2 }\nd = 3",
            11,
            comma,
            Some("a = { b = 1,\n      c = 2 }\nd = 3"),
            "{a: {b: 1, c: 2}, d: 3}",
        ),
        // Other mistakes in one of the lines.
        (
            "a = {\n  b = ?,\n  c = \"x,\n  d = 1,\n}\ne = 1",
            12,
            "expected a value",
            None,
            "{e: 1}",
        ),
        (
            "a = {\n  b = 1,\n  b = 2,\n  c = 3\n}\ne = 1",
            17,
            "`b` already has a value",
            None,
            "{e: 1}",
        ),
        (
            "a = {\n  b = 1 ? c = 2,\n  d = 1\n}\ne = 1",
            14,
            comma,
            None,
            "{e: 1}",
        ),
        (
            "a = {\n  b = { c = ? },\n  d = 1\n}\ne = 1",
            18,
            "expected a value",
            None,
            "{e: 1}",
        ),
        (
            "a = {\n  b = ?, }\n[c]",
            12,
            "expected a value",
            None,
            "{c: {}}",
        ),
    ] {
        let (table, errors) = toml::read(FILE, text);
        let found: Vec<_> = errors
            .iter()
            .map(|error| (error.span.start, &*error.message, show(text, error).2))
            .collect();
        assert_eq!(found, [(at, message, fixed.map(str::to_owned))], "{text}");
        assert_eq!(plain_table(&table), expected, "{text}");
    }
    // Two mistakes, and both are of use.
    let (table, errors) = toml::read(FILE, "a = { b = 1\nc = ?\nd = { e = 2\nf = 3");
    let places: Vec<_> = errors.iter().map(|error| error.span.start).collect();
    assert_eq!(
        (&*plain_table(&table), &*places),
        ("{f: 3}", &[4, 16, 22][..])
    );
}

/// Editors and other programs refuse these files, so they are mistakes here too. Most are like ones in the tests of the
/// format, <https://github.com/toml-lang/toml-test>.
#[test]
fn toml_that_others_refuse() {
    let texts = [
        "a = \"x\u{1}\"",
        "a = 'x\u{7f}'",
        "a = \"\"\"x\u{0}\"\"\"",
        "a = '''x\ry'''",
        "a = 1 # \u{8}",
        "a = 1\rb = 2",
        "\ra = 1",
    ];
    let tables = [
        // A table in braces is complete.
        "a = { b = 1 }\n[a.c]",
        "a = { b = 1 }\na.c = 2",
        "a.b = { c = 1 }\n[a.b.d]",
        "a = { b = { c = 1 }, b.d = 2 }",
        "a = [{ b = 1 }]\n[a.c]",
        // One that keys with dots have made has all its keys there, and so has one with a header.
        "a.b = 1\n[a]",
        "[a]\nb.c = 1\n[a.b]",
        "[a.b]\nc = 1\n[a]\nb.d = 2",
        // A list in brackets is complete.
        "a = []\n[[a]]",
        "a = [{ b = 1 }]\n[[a]]",
    ];
    let numbers = [
        "a = 1_e2", "a = 1e_2", "a = 1_.5", "a = 0b_1", "a = 0x_f", "a = 1__0", "a = 1_",
        "a = 0b12",
    ];
    let strings = [r#"a = """x"""""""#, "a = '''x''''''", r#"a = """x\ y""""#];
    for text in [&texts[..], &tables, &numbers, &strings].concat() {
        let (_, errors) = toml::read(FILE, text);
        assert_eq!(errors.len(), 1, "{text:?}: {errors:?}");
        show(text, &errors[0]);
    }
    // These look similar, and are right.
    for (text, expected) in [
        ("a.b = 1\n[a.c]\nd = 2", "{a: {b: 1, c: {d: 2}}}"),
        (
            "[a.b.c]\n[a.b]\nd = 1\n[a]\ne.f = 1",
            "{a: {b: {c: {}, d: 1}, e: {f: 1}}}",
        ),
        ("a = 0xf_f\nb = 1_0.0_1e0_1", "{a: 255, b: 100.1}"),
        (
            "a = \"\"\"x\"\"\"\"\"\nb = ''''x''''",
            "{a: \"x\\\"\\\"\", b: \"'x'\"}",
        ),
        // Only blanks, tabs and line breaks go away after the backslash.
        (
            "a = \"\"\"x\\ \t\r\n\n \u{3000}y\"\"\"",
            "{a: \"x\u{3000}y\"}",
        ),
    ] {
        let (table, errors) = toml::read(FILE, text);
        assert_eq!(errors, [], "{text}");
        let found: String = plain_table(&table).replace("\\u{3000}", "\u{3000}");
        assert_eq!(found, expected, "{text}");
    }
}

/// The language server reads in a thread with a small stack, and nothing catches the end of it.
#[test]
fn toml_has_an_end() {
    let parts = "a.".repeat(100_000);
    let inline = "{ a.a.a.a.a.a.a.a.a = ".repeat(2000);
    for text in [
        format!("a = {}", "[".repeat(100_000)),
        format!("{parts}a = 1"),
        format!("a = {{ {parts}a = 1 }}"),
        format!("[{parts}a]"),
        format!("[[{parts}a]]"),
        format!("a = {inline}"),
        "a = {\n".repeat(100_000),
        "a = {b = 1,\nb.".repeat(100_000),
        // As deep as it gets.
        format!(
            "[{0}a]\n{0}a = {1}{0}a = {2}",
            "a.".repeat(63),
            "{ ",
            "[".repeat(100)
        ),
    ] {
        let thread = thread::Builder::new().stack_size(256 << 10);
        let count = thread.spawn(move || toml::read(FILE, &text).1.len());
        assert_eq!(count.unwrap().join().unwrap(), 1);
    }
}

/// Every key is looked up, and a file of a stranger can have many.
#[test]
fn toml_with_many_keys() {
    let start = Instant::now();
    let keys: String = (0..100_000).map(|n| format!("k{n} = 1\n")).collect();
    let headers: String = (0..100_000).map(|n| format!("[link.l{n}]\n")).collect();
    let (table, errors) = toml::read(FILE, &(keys + &headers));
    assert_eq!((table.entries.len(), errors.len()), (100_001, 0));
    let links = table.get("link").unwrap().as_table().unwrap();
    assert!(links.get("l99999").is_some() && links.get("l100000").is_none());
    let (_, errors) = toml::read(FILE, &"a = 1\n".repeat(1000));
    assert_eq!(errors.len(), 999);
    // A lock can have 16 MB, and all of it can be one line.
    let line = format!("a = [{}]", "'',\"\",".repeat(400_000));
    assert_eq!(toml::read(FILE, &line).1, []);
    // The end of each of these is looked for.
    for line in [
        "a = { b = 1\n",
        "a = {\n",
        "a = { b = 1,\n",
        "a = [{ b = 1\n",
    ] {
        for other in ["", "c = 1\n", "[d]\n", "}\n", "c = 1\n}\n"] {
            let text = (line.to_owned() + &other.repeat(100)).repeat(4000 / (1 + other.len()));
            assert_ne!(toml::read(FILE, &text).1, []);
        }
    }
    // Much less, but computers can be busy.
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn toml_never_panics() {
    let mut seed = 12345_u64;
    let mut below = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) as usize % limit
    };
    let parts = [
        "a", "b", "[", "]", "[[", "{", "}", "=", " ", "\n", "\"", "'", "\"\"\"", "'''", "\\",
        "u00", ".", ",", "#", "1", "-", "é", "\r", "x = ", "true", "_", "0x", "e", "a = {",
        "b = 1", "}\n",
    ];
    for _ in 0..40_000 {
        let text: String = (0..below(16)).map(|_| parts[below(parts.len())]).collect();
        let (_, errors) = toml::read(FILE, &text);
        for error in &errors {
            show(&text, error);
        }
        read_manifest(FILE, &text);
        lock::Lock::read(FILE, &text);
    }
}

#[test]
fn quoted_text_reads_back() {
    for text in [
        "",
        "plain",
        "a \"b\" \\ c",
        "line\nbreak\ttab\r",
        "\u{1}é😀",
    ] {
        let (table, errors) = toml::read(FILE, &format!("a = {}", toml::quote(text)));
        assert_eq!(errors, []);
        assert_eq!(table.get("a").and_then(Value::as_str), Some(text));
    }
}

#[test]
fn a_whole_manifest() {
    let text = r#"
name = "mail"
version = "1.2.0"
source = "app"
language = "de"

[dependencies]
charts = { git = "https://github.com/ana/charts", version = "2.1" }
shared = { path = "../shared" }

[assets]
guide = "../docs/guide"
"the pictures" = "../pictures"

[link.sqlite3]
include = ["native"]
static = true

[link.sqlite3.linux]
folders = ["/usr/local/lib"]
static = false
"#;
    let (manifest, errors) = read_manifest(FILE, text);
    assert_eq!(errors, []);
    assert_eq!(manifest.name, "mail");
    assert_eq!(manifest.version, Version::new(1, 2, 0));
    assert_eq!(manifest.source, "app");
    let (language, at) = manifest.language.unwrap();
    let place = &text[at.start as usize..at.end as usize];
    assert_eq!((&*language, place), ("de", "\"de\""));
    let names: Vec<&str> = manifest.dependencies.iter().map(|one| &*one.name).collect();
    assert_eq!(names, ["charts", "shared"]);
    assert!(matches!(
        &manifest.dependencies[0].source,
        Source::Git { url, version, .. } if url == "https://github.com/ana/charts" && *version == Version::new(2, 1, 0)
    ));
    let folders = manifest.assets.iter().map(|one| (&*one.name, &*one.path));
    let folders: Vec<(&str, &str)> = folders.collect();
    let expected = [("guide", "../docs/guide"), ("the pictures", "../pictures")];
    assert_eq!(folders, expected);
    let link = &manifest.links[0];
    assert_eq!(link.library, "sqlite3");
    let (linux, web) = (link.for_target("linux"), link.for_target("web"));
    assert_eq!(
        (linux.is_static, &linux.folders[..]),
        (Some(false), &["/usr/local/lib".to_owned()][..])
    );
    assert_eq!(
        (web.is_static, &web.include[..]),
        (Some(true), &["native".to_owned()][..])
    );
    assert!(web.folders.is_empty());
}

/// In a file with data, dates and times are texts.
#[test]
fn moments_in_data() {
    let value = |text: &str| {
        let (table, errors) = toml::read_data(FILE, &format!("a = {text}\n"), "asset.content");
        match (table.get("a"), &errors[..]) {
            (Some(value), []) => plain(value),
            (_, [error, ..]) => format!("{}: {}", error.code, error.message),
            _ => String::new(),
        }
    };
    for (text, found) in [
        ("2026-12-25", "\"2026-12-25\""),
        ("09:30:00", "\"09:30:00\""),
        ("09:30", "\"09:30\""),
        ("2026-12-25T09:30:00Z", "\"2026-12-25T09:30:00Z\""),
        (
            "2026-12-25 09:30:00.5+01:00",
            "\"2026-12-25T09:30:00.5+01:00\"",
        ),
        ("[2026-12-25, 09:30:00]", "[\"2026-12-25\", \"09:30:00\"]"),
        ("2026-12-25 # Christmas", "\"2026-12-25\""),
        ("2026", "2026"),
        ("2026-12", "asset.content: `2026-12` isn't a value"),
        ("rice", "asset.content: `rice` isn't a value"),
    ] {
        assert_eq!(value(text), found, "{text}");
    }
    let (_, errors) = toml::read(FILE, "a = 2026-12-25\n");
    assert_eq!(errors[0].message, "dates and times can't be used here");
}

#[test]
fn mistakes_in_manifests() {
    const TOP: &str = "name = \"a\"\nversion = \"1.0.0\"\n";
    // The lines after the first two, the place and message of the only error, and the lines after its fix.
    for (lines, place, message, fixed) in [
        (
            "sources = \"src\"",
            "sources",
            "`sources` has no meaning here",
            Some("source = \"src\""),
        ),
        (
            "license = \"MIT\"",
            "license",
            "`license` has no meaning here",
            None,
        ),
        (
            "languages = \"de\"",
            "languages",
            "`languages` has no meaning here",
            Some("language = \"de\""),
        ),
        (
            "language = [\"de\"]",
            "[\"de\"]",
            "this should be a string, but it is a list",
            None,
        ),
        (
            "language = \"2027\"",
            "language",
            "`language` is the language of the texts, such as `\"de\"`",
            Some("edition = \"2027\""),
        ),
        (
            "edition = \"2027\"\nlanguage = \"2027\"",
            "language",
            "`language` is the language of the texts, such as `\"de\"`",
            None,
        ),
        (
            "edition = \"2028\"",
            "\"2028\"",
            "edition `2028` needs a newer `mosaic`",
            None,
        ),
        (
            "edition = 2027",
            "2027",
            "this should be a string, but it is a number",
            None,
        ),
        (
            "editions = \"2027\"",
            "editions",
            "`editions` has no meaning here",
            Some("edition = \"2027\""),
        ),
        (
            "renderer = \"cpu\"",
            "\"cpu\"",
            "there is no `cpu` here",
            Some("renderer = \"software\""),
        ),
        (
            "max_script = \"4 kg\"",
            "\"4 kg\"",
            "this should be a size, but it is `\"4 kg\"`",
            None,
        ),
        (
            "max_script = -1",
            "-1",
            "this should be a size, but it is `-1`",
            None,
        ),
        (
            "max_script = true",
            "true",
            "this should be a size, but it is `true`",
            None,
        ),
        (
            "[standards]\nwcag = \"AA\"",
            "\"AA\"",
            "there is no `AA` here",
            Some("[standards]\nwcag = \"2.2 AA\""),
        ),
        (
            "[standards]\nwcag = \"2.1 AAA\"",
            "\"2.1 AAA\"",
            "there is no `2.1 AAA` here",
            Some("[standards]\nwcag = \"2.1 AA\""),
        ),
        (
            "[standards]\nwcag = 2.2",
            "2.2",
            "this should be a string, but it is a number",
            None,
        ),
        (
            "[standards]\nlighthouse = 101",
            "101",
            "this should be a whole number from 1 to 100, but it is `101`",
            None,
        ),
        (
            "[standards]\nlighthouse = \"95\"",
            "\"95\"",
            "this should be a whole number from 1 to 100, but it is `\"95\"`",
            None,
        ),
        (
            "[standards]\nwcga = \"2.2 AA\"",
            "wcga",
            "`wcga` has no meaning here",
            Some("[standards]\nwcag = \"2.2 AA\""),
        ),
        (
            "standards = \"2.2 AA\"",
            "\"2.2 AA\"",
            "this should be a table such as `[standards]`, but it is a string",
            None,
        ),
        (
            "[publish]\nmaintainer = \"ada@example.com\"",
            "\"ada@example.com\"",
            "this should be a name with an address for mail",
            None,
        ),
        (
            "[publish]\ncategory = \"game\"",
            "\"game\"",
            "there is no `game` here",
            Some("[publish]\ncategory = \"games\""),
        ),
        (
            "[publish]\nsummary = \" \"",
            "\" \"",
            "this is empty; leave it out if there is nothing to say",
            None,
        ),
        (
            "[publish.permissions]\ncontact = \"To invite others.\"",
            "contact",
            "`contact` has no meaning here",
            Some("[publish.permissions]\ncontacts = \"To invite others.\""),
        ),
        (
            "[publish.permissions]\ncamera = \"To scan codes.\"",
            "camera",
            "the reason for `camera` is in the `app`",
            None,
        ),
        (
            "targets = [\"web\", \"ios\"]",
            "targets = [\"web\", \"ios\"]",
            "the targets stand in the `app`, not here",
            None,
        ),
        // That can't be read as TOML.
        (
            "targets = [.web]",
            "targets = [.web]",
            "the targets stand in the `app`, not here",
            None,
        ),
        (
            "targets = [\n  web,\n  .ios,\n]",
            "targets = [\n  web,\n  .ios,\n]",
            "the targets stand in the `app`, not here",
            None,
        ),
        (
            "targets = web",
            "targets = web",
            "the targets stand in the `app`, not here",
            None,
        ),
        (
            "source = \"../src\"",
            "\"../src\"",
            "the folder with the modules is inside of the package",
            None,
        ),
        (
            "assets.guide = \"/home/guide\"",
            "\"/home/guide\"",
            "the path of a folder is relative to the package",
            None,
        ),
        (
            "assets.\"docs/guide\" = \"../docs/guide\"",
            "\"docs/guide\"",
            "`docs/guide` can't be the name of a folder",
            None,
        ),
        (
            "assets = [\"../docs/guide\"]",
            "[\"../docs/guide\"]",
            "this should be a table such as `{ guide = \"../docs/guide\" }`, but it is a list",
            None,
        ),
        (
            "source = 1",
            "1",
            "this should be a string, but it is a number",
            None,
        ),
        (
            "dependencies.charts = \"2.1\"",
            "\"2.1\"",
            "`charts` needs a `path`, or `git` and `version`",
            None,
        ),
        (
            "dependencies.shared = \"../shared\"",
            "\"../shared\"",
            "`shared` needs a `path`, or `git` and `version`",
            Some("dependencies.shared = { path = \"../shared\" }"),
        ),
        (
            "dependencies.charts = { git = \"https://a.b/c\", version = \"^2.1\" }",
            "\"^2.1\"",
            "`^2.1` isn't a version such as `\"2.1\"`",
            Some("dependencies.charts = { git = \"https://a.b/c\", version = \"2.1\" }"),
        ),
        (
            "dependencies.charts = { git = \"https://a.b/c\", version = 2.1 }",
            "2.1",
            "a version is a string such as `\"2.1\"`, and this is a number",
            Some("dependencies.charts = { git = \"https://a.b/c\", version = \"2.1\" }"),
        ),
        (
            "dependencies.charts = { git = \"https://a.b/c\" }",
            "charts",
            "`charts` has no `version`",
            Some("dependencies.charts = { git = \"https://a.b/c\", version = \"1.0\" }"),
        ),
        // Others would read 2.10 as 2.1, which is an older version.
        (
            "dependencies.charts = { git = \"https://a.b/c\", version = 2.10 }",
            "2.10",
            "a version is a string such as `\"2.1\"`, and this is a number",
            Some("dependencies.charts = { git = \"https://a.b/c\", version = \"2.10\" }"),
        ),
        (
            "[dependencies.charts]\ngit = \"https://a.b/c\" # ours\n\n[link.z]",
            "charts",
            "`charts` has no `version`",
            Some(
                "[dependencies.charts]\ngit = \"https://a.b/c\" # ours\nversion = \"1.0\"\n\n[link.z]",
            ),
        ),
        (
            "[dependencies]\n  charts.git = \"https://a.b/c\"\r\n",
            "charts",
            "`charts` has no `version`",
            Some(
                "[dependencies]\n  charts.git = \"https://a.b/c\"\r\n  charts.version = \"1.0\"\r\n",
            ),
        ),
        (
            "dependencies = { charts.git = \"https://a.b/c\" }",
            "charts",
            "`charts` has no `version`",
            None,
        ),
        (
            "dependencies.charts = {\r\n\tgit = \"https://a.b/c\", # ours, {\r\n}",
            "charts",
            "`charts` has no `version`",
            Some(
                "dependencies.charts = {\r\n\tgit = \"https://a.b/c\", # ours, {\r\n\tversion = \"1.0\",\r\n}",
            ),
        ),
        (
            "dependencies.charts = {\n  git = \"https://a.b/c\" # ours\n}",
            "charts",
            "`charts` has no `version`",
            Some("dependencies.charts = {\n  git = \"https://a.b/c\", version = \"1.0\" # ours\n}"),
        ),
        (
            "dependencies = {\n  charts.git = \"https://a.b/c\",\n  b.path = \"../b\",\n}",
            "charts",
            "`charts` has no `version`",
            Some(
                "dependencies = {\n  charts.git = \"https://a.b/c\",\n  charts.version = \"1.0\",\n  b.path = \"../b\",\n}",
            ),
        ),
        (
            "dependencies = {\n  charts.git = \"https://a.b/c\" # {\n}",
            "charts",
            "`charts` has no `version`",
            None,
        ),
        (
            "dependencies.charts = { git = \"https://a.b/c\", branch = \"main\", version = \"1\" }",
            "branch",
            "a dependency has no `branch`, only a `version`",
            None,
        ),
        (
            "dependencies.charts = { git = \"ext::sh -c x\", version = \"1\" }",
            "\"ext::sh -c x\"",
            "`ext::sh -c x` isn't the address of a repository",
            None,
        ),
        (
            "dependencies.charts = { git = \"--upload-pack=x\", version = \"1\" }",
            "\"--upload-pack=x\"",
            "`--upload-pack=x` isn't the address of a repository",
            None,
        ),
        (
            "dependencies.charts = { path = \"../charts\", foreign = \"c\" }",
            "\"c\"",
            "this should be `true` or `false`, but it is a string",
            None,
        ),
        (
            "dependencies.My-Charts = { path = \"../charts\" }",
            "My-Charts",
            "imports can't use the name `My-Charts`",
            Some("dependencies.my_charts = { path = \"../charts\" }"),
        ),
        (
            "dependencies.std = { path = \"../std\" }",
            "std",
            "a dependency can't be called `std`, which is the standard library",
            None,
        ),
        (
            "dependencies.x = { path = \"../x\", git = \"https://a.b/c\" }",
            "\"https://a.b/c\"",
            "`x` has a `path` and a `git`, but it comes from one place",
            None,
        ),
        (
            "link.z.include = \"native\"",
            "\"native\"",
            "this should be a list of paths, but it is a string",
            Some("link.z.include = [\"native\"]"),
        ),
        (
            "link.z.linus.static = true",
            "linus",
            "`linus` has no meaning here",
            Some("link.z.linux.static = true"),
        ),
        (
            "link.z.static = 1",
            "1",
            "this should be `true` or `false`, but it is a number",
            None,
        ),
    ] {
        let text = format!("{TOP}{lines}");
        let (_, errors) = read_manifest(FILE, &text);
        assert_eq!(errors.len(), 1, "{lines}: {errors:?}");
        let (found, found_message, found_fix) = show(&text, &errors[0]);
        assert_eq!((&*found, &*found_message), (place, message), "{lines}");
        assert_eq!(
            found_fix,
            fixed.map(|fixed| format!("{TOP}{fixed}")),
            "{lines}"
        );
        if let Some(fixed) = found_fix {
            assert_eq!(read_manifest(FILE, &fixed).1, [], "{fixed}");
        }
    }
    // The keys at the top.
    for (text, place, message, fixed) in [
        (
            "version = \"1.0.0\"",
            "",
            "`name` is missing",
            Some("name = \"app\"\nversion = \"1.0.0\""),
        ),
        // Some editors put a mark in front, which has to stay there.
        (
            "\u{feff}version = \"1.0.0\"",
            "",
            "`name` is missing",
            Some("\u{feff}name = \"app\"\nversion = \"1.0.0\""),
        ),
        (
            "name = \"a\"",
            "",
            "`version` is missing",
            Some("version = \"0.1.0\"\nname = \"a\""),
        ),
        (
            "name = \"MyApp\"\nversion = \"1.0.0\"",
            "\"MyApp\"",
            "`MyApp` can't be the name of a package",
            Some("name = \"my_app\"\nversion = \"1.0.0\""),
        ),
        (
            "name = \"a\"\nversion = \"1.0\"",
            "\"1.0\"",
            "the version of a package has three numbers, such as `\"2.1.0\"`",
            Some("name = \"a\"\nversion = \"1.0.0\""),
        ),
        (
            "[package]\nname = \"a\"\nversion = \"1.0.0\"",
            "[package]",
            "`name` and `version` stand at the top, not in `[package]`",
            Some("\nname = \"a\"\nversion = \"1.0.0\""),
        ),
    ] {
        let (_, errors) = read_manifest(FILE, text);
        assert_eq!(errors.len(), 1, "{text}: {errors:?}");
        let found = show(text, &errors[0]);
        assert_eq!(
            found,
            (place.into(), message.into(), fixed.map(str::to_owned)),
            "{text}"
        );
    }
    // An empty file has everything missing.
    assert_eq!(read_manifest(FILE, "").1.len(), 2);
}

#[test]
fn versions_and_tags() {
    assert_eq!(Version::parse("2.1.0"), Some(Version::new(2, 1, 0)));
    for text in [
        "2.1",
        "2.1.0.0",
        "2.01.0",
        "2.1.x",
        "",
        "v2.1.0",
        "2.1.0-beta",
        "99999999999.0.0",
        "+1.0.0",
        "1..0",
    ] {
        assert_eq!(Version::parse(text), None, "{text}");
    }
    for tag in ["2.0.0", "v2.0.0", "2.0", "v2.0", "2", "v2"] {
        assert_eq!(Version::of_tag(tag), Some(Version::new(2, 0, 0)), "{tag}");
    }
    for tag in ["2.0.0-rc", "vv2", "release-2", "2.0.0.0", ""] {
        assert_eq!(Version::of_tag(tag), None, "{tag}");
    }
    assert!(Version::new(1, 10, 0) > Version::new(1, 9, 9));
}

#[test]
fn names_of_modules() {
    for name in ["main", "track_row", "a1", "component", "theme"] {
        assert!(names::is_module_name(name), "{name}");
    }
    for name in [
        "Main",
        "track-row",
        "1a",
        "let",
        "func",
        "_x",
        "",
        "a b",
        "a.b",
        "Überall",
    ] {
        assert!(!names::is_module_name(name), "{name}");
    }
}

#[test]
fn newest_version_asked_for() {
    let v = |text: &str| Version::parse_short(text).unwrap();
    let repo = |name: &str, version: &str| (name.to_owned(), v(version));
    let asks = BTreeMap::from([
        (repo("a", "1.0"), vec![repo("c", "1.2")]),
        (repo("b", "1.0"), vec![repo("c", "1.4"), repo("d", "1")]),
        // A version that isn't used in the end still has its say, as the specification wants it.
        (repo("c", "1.2"), vec![repo("d", "1.7")]),
        (repo("c", "1.4"), vec![repo("a", "2.0")]),
    ]);
    let choice = choose([repo("a", "1.0"), repo("b", "1.0")], |wanted| {
        let asked = wanted.iter().filter_map(|one| asks.get(one));
        asked.flatten().cloned().collect()
    });
    assert_eq!(choice.get("c", v("1.2")), Some(v("1.4")));
    assert_eq!(choice.get("d", v("1")), Some(v("1.7")));
    // Both majors side by side.
    assert_eq!(choice.get("a", v("1.0")), Some(v("1.0")));
    assert_eq!(choice.get("a", v("2.0")), Some(v("2.0")));
    assert_eq!(choice.get("d", v("2.0")), None);
}

#[test]
fn choosing_is_what_the_specification_says() {
    let mut seed = 99_u64;
    let mut below = |limit: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) % limit
    };
    for _ in 0..500 {
        let mut some = |most: u64| -> Vec<Wanted> {
            (0..below(most))
                .map(|_| {
                    let version = Version::new(1 + below(2) as u32, below(3) as u32, 0);
                    (format!("r{}", below(5)), version)
                })
                .collect()
        };
        let start = some(4);
        let mut asks: BTreeMap<Wanted, Vec<Wanted>> = BTreeMap::new();
        for repository in 0..5 {
            for (major, minor) in (1..3).flat_map(|major| (0..3).map(move |minor| (major, minor))) {
                asks.insert(
                    (format!("r{repository}"), Version::new(major, minor, 0)),
                    some(3),
                );
            }
        }
        // All that can be reached, until nothing new comes.
        let mut all: BTreeSet<Wanted> = start.iter().cloned().collect();
        loop {
            let more: Vec<Wanted> = all.iter().flat_map(|wanted| asks[wanted].clone()).collect();
            let before = all.len();
            all.extend(more);
            if all.len() == before {
                break;
            }
        }
        let mut calls = BTreeSet::new();
        let mut reversed = start.clone();
        let choice = choose(start, |wanted| {
            for one in wanted {
                assert!(calls.insert(one.clone()), "asked twice");
            }
            wanted.iter().flat_map(|one| asks[one].clone()).collect()
        });
        assert_eq!(choice.collected, all);
        for (repository, version) in &all {
            let same = |other: &&Wanted| other.0 == *repository && other.1.major == version.major;
            let newest = all.iter().filter(same).map(|other| other.1).max();
            assert_eq!(choice.get(repository, *version), newest);
        }
        // The order doesn't matter.
        reversed.reverse();
        let again = choose(reversed, |wanted| {
            wanted.iter().flat_map(|one| asks[one].clone()).collect()
        });
        assert_eq!(again, choice);
    }
}

#[test]
fn a_lock_keeps_what_others_wrote() {
    let text = r#"# A remark.

[[package]]
git = "https://a.b/c"
version = "1.2.0"
commit = "0123456789012345678901234567890123456789"
hash = "sha256:00"

[kernel.blur]
best = "simd"   # measured

[approval."Counter"]
by = "ana"
"#;
    let (mut lock, errors) = lock::Lock::read(FILE, text);
    assert_eq!(errors, []);
    assert_eq!(lock.versions.len(), 1);
    assert_eq!(lock.versions[0].version, Version::new(1, 2, 0));
    let written = lock.write();
    assert!(
        written.contains("best = \"simd\"   # measured\n"),
        "{written}"
    );
    // Writing again changes nothing.
    let (again, errors) = lock::Lock::read(FILE, &written);
    assert_eq!(errors, []);
    assert_eq!(again.versions, lock.versions);
    assert_eq!(again.write(), written);

    assert_eq!(
        lock.section("kernel"),
        "[kernel.blur]\nbest = \"simd\"   # measured"
    );
    assert_eq!(lock.section("kern"), "");
    lock.set_section("kernel", "[kernel.blur]\nbest = \"gpu\"\n");
    assert_eq!(lock.section("kernel"), "[kernel.blur]\nbest = \"gpu\"");
    assert_eq!(
        lock.section("approval"),
        "[approval.\"Counter\"]\nby = \"ana\""
    );
    lock.set_section("approval", "");
    assert_eq!(lock.section("approval"), "");
    lock.versions.clear();
    assert!(!lock.write().contains("[[package]]"));

    let broken = text.replace("commit = \"0", "commit = \"x");
    let (lock, errors) = lock::Lock::read(FILE, &broken);
    assert_eq!((lock.versions.len(), errors.len()), (0, 1));
}

/// The number is added where it belongs to no table, and nothing else changes.
#[test]
fn the_form_of_a_lock() {
    let title =
        "# Written by `mosaic`. Keep it with the sources, so that everybody builds the same.";
    let entry = "[[package]]\ngit = \"https://a.b/c\"\nversion = \"1.2.0\"\ncommit = \"0123456789012345678901234567890123456789\"\nhash = \"sha256:00\"\n";
    for (text, expected) in [
        ("", format!("{title}\nformat = 1\n")),
        (entry, format!("{title}\nformat = 1\n\n{entry}")),
        // As it was until there was a number.
        (
            &format!("{title}\n\n{entry}"),
            format!("{title}\nformat = 1\n\n{entry}"),
        ),
        (
            &format!("{title}\r\n\r\n# More.\r\n\n{entry}"),
            format!("{title}\r\nformat = 1\r\n\r\n# More.\n\n{entry}"),
        ),
        (
            &format!("# Ours.\n{title}\n# More.\nby = \"x\"\n\n{entry}\n[format.x]\na = 1"),
            String::new(),
        ),
        (
            &format!("# Ours.\n{title}\n# More.\nby = \"x\"\n\n{entry}\n[kernel.x]\na = 1"),
            format!(
                "# Ours.\n{title}\nformat = 1\n# More.\nby = \"x\"\n\n{entry}\n[kernel.x]\na = 1\n"
            ),
        ),
        (
            &format!("by = \"\"\"\n{title}\n\"\"\"\n"),
            format!("{title}\nformat = 1\n\nby = \"\"\"\n{title}\n\"\"\"\n"),
        ),
        // Somebody has written it in another way or place.
        (
            &format!("format = 0x1 # first\n\n{entry}"),
            format!("{title}\n\nformat = 0x1 # first\n\n{entry}"),
        ),
        (
            &format!("\u{feff}{entry}"),
            format!("{title}\nformat = 1\n\n{entry}"),
        ),
    ] {
        let (lock, errors) = lock::Lock::read(FILE, text);
        if expected.is_empty() {
            assert_eq!(errors.len(), 1, "{text}");
            continue;
        }
        assert_eq!(errors, [], "{text}");
        assert_eq!(lock.write(), expected);
        let (again, errors) = lock::Lock::read(FILE, &expected);
        assert_eq!((again.write(), errors), (expected, vec![]));
    }
    // A key of a table is something else.
    let text = format!("{entry}format = 2\n[kernel]\nformat = 3\n");
    assert_eq!(lock::Lock::read(FILE, &text).1, []);
}

/// Whatever else is in such a file can look wrong, and nothing of that is worth a word.
#[test]
fn a_lock_with_another_form() {
    let newer = "`mosaic.lock` was written by a newer `mosaic`, so this one has to be updated";
    let wrong = "`format` in `mosaic.lock` has to be 1, which stands for how the file is written";
    for (value, expected, is_fixed) in [
        ("2", newer, false),
        ("9223372036854775807", newer, false),
        ("0", wrong, true),
        ("-1", wrong, true),
        ("\"1\"", wrong, true),
        ("1.0", wrong, true),
        ("true", wrong, true),
        ("[1]", wrong, false),
        ("{ a = 1 }", wrong, false),
    ] {
        for rest in ["", "\n[[package]]\ngit = 5\n", "\npackage = 7\nx = = 1\n"] {
            let text = format!("format = {value}\n{rest}");
            let (lock, errors) = lock::Lock::read(FILE, &text);
            assert_eq!(lock.versions, []);
            // Whoever writes it all the same loses nothing.
            assert!(lock.write().ends_with(&text), "{}", lock.write());
            assert_eq!(errors.len(), 1, "{errors:?}");
            let fixed = is_fixed.then(|| format!("format = 1\n{rest}"));
            assert_eq!(
                show(&text, &errors[0]),
                (value.to_owned(), expected.to_owned(), fixed)
            );
        }
    }
}

/// Another version of these tools, or a person, may write the same in another way or more of it.
#[test]
fn a_lock_that_others_wrote_in_their_way() {
    let entry = |version: &str| {
        format!(
            "git = \"https://a.b/c\"\nversion = \"{version}\"\ncommit = \"{}\"\nhash = \"sha256:00\"\n",
            "0123456789".repeat(4)
        )
    };
    let tables = "[kernel.blur]\nsizes = [\n[1, 2],\n[3, 4],\n]\nabout = '''\n[package]\n'''\n\n  [ \"kernel\" . x ] # [package]\na = 1\n";
    let text = format!(
        "[[ package ]] # one\n{}signed = \"x\"\n[package.signature]\nby = \"ana\"\n\n  [[\"package\"]]\n{}[package.signature]\nby = \"bob\"\n\n{tables}",
        entry("1.0.0"),
        entry("1.1.0"),
    );
    let (mut lock, errors) = lock::Lock::read(FILE, &text);
    assert_eq!(errors, []);
    assert_eq!(lock.versions.len(), 2);
    let written = lock.write();
    assert_eq!(written.matches("git = ").count(), 2, "{written}");
    let (again, errors) = lock::Lock::read(FILE, &written);
    assert_eq!(errors, [], "{written}");
    assert_eq!(again.versions, lock.versions);
    assert_eq!(again.write(), written);

    assert_eq!(lock.section("kernel"), tables.trim());
    lock.set_section("kernel", "");
    assert_eq!(lock.section("kernel"), "");

    // Nothing could be added to this list.
    let (_, errors) = lock::Lock::read(FILE, "package = []\n");
    assert_eq!(errors.len(), 1);
}

#[test]
fn hashes_are_sha_256() {
    assert_eq!(
        sha256::hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256::hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let million = vec![b'a'; 1_000_000];
    assert_eq!(
        sha256::hex(&million),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
    // Every length around the size of a block, against Python.
    let script = "import hashlib\nfor n in range(260): print(hashlib.sha256(bytes(i * 7 % 256 for i in range(n))).hexdigest())";
    let Ok(output) = Command::new("python3").args(["-I", "-c", script]).output() else {
        return left_out("Python isn't there");
    };
    let output = String::from_utf8(output.stdout).unwrap();
    for (n, expected) in output.lines().enumerate() {
        let data: Vec<u8> = (0..n).map(|i| (i * 7 % 256) as u8).collect();
        assert_eq!(sha256::hex(&data), expected, "{n} bytes");
    }
}

#[test]
fn addresses_of_the_same_repository() {
    let same = store::same_repository;
    assert_eq!(
        same("https://GitHub.com/ana/charts.git"),
        same("https://github.com/ana/charts/")
    );
    assert_eq!(
        same("git@GitHub.com:ana/charts.git"),
        same("git@github.com:ana/charts")
    );
    assert_ne!(
        same("git@github.com:ana/charts"),
        same("git@github.com:Ana/charts")
    );
    assert_ne!(
        same("https://github.com/ana/charts"),
        same("https://github.com/Ana/charts")
    );
    assert_ne!(
        same("https://github.com/ana/charts"),
        same("https://github.com/ana/charts2")
    );
}

#[test]
fn editions_of_the_language() {
    let read =
        |line: &str| read_manifest(FILE, &format!("name = \"a\"\nversion = \"1.0.0\"\n{line}"));
    for line in ["", "edition = \"2027\"\n"] {
        let (manifest, errors) = read(line);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(manifest.edition, "2027");
    }
    // It stays the one of packages that name none when there are others.
    assert_eq!(EDITIONS[0], "2027");
    let version = env!("CARGO_PKG_VERSION");
    for (edition, message, note) in [
        (
            "2028",
            "edition `2028` needs a newer `mosaic`",
            format!("This is {version}, which knows `\"2027\"`."),
        ),
        (
            "2026",
            "there is no edition `2026`",
            "This Mosaic knows `\"2027\"`.".to_owned(),
        ),
        (
            "new",
            "there is no edition `new`",
            "This Mosaic knows `\"2027\"`.".to_owned(),
        ),
    ] {
        let (_, errors) = read(&format!("edition = \"{edition}\"\n"));
        assert_eq!(errors[0].message, message);
        assert_eq!(errors[0].notes, [note]);
    }
}

#[test]
fn what_programs_are_painted_with() {
    for (line, renderer) in [
        ("", None),
        ("renderer = \"gpu\"\n", Some("gpu")),
        ("renderer = \"software\"\n", Some("software")),
    ] {
        let text = format!("name = \"a\"\nversion = \"1.0.0\"\n{line}");
        let (manifest, errors) = read_manifest(FILE, &text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(manifest.renderer.as_deref(), renderer);
    }
}

#[test]
fn how_large_scripts_may_be() {
    for (value, bytes) in [
        ("0", 0),
        ("812", 812),
        ("\"0\"", 0),
        ("\"812 B\"", 812),
        ("\"4kB\"", 4_000),
        ("\"12.5 kB\"", 12_500),
        ("\"1.5 MB\"", 1_500_000),
    ] {
        let text = format!("name = \"a\"\nversion = \"1.0.0\"\nmax_script = {value}\n");
        let (manifest, errors) = read_manifest(FILE, &text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(manifest.max_script, Some(bytes), "{value}");
    }
    for text in ["", "kB", "4 k", "4 kB 1", "1.2.3 kB", "-1", "four"] {
        assert_eq!(read_size(text), None, "{text}");
    }
}

#[test]
fn what_packages_say() {
    let text = "name = \"a\"\nversion = \"1.0.0\"\n[publish]\npublisher = \"Example\"\nmaintainer = \"Ada Example <ada@example.com>\"\n\
                category = \"music\"\n[publish.permissions]\ncontacts = \"To invite others.\"\n";
    let (manifest, errors) = read_manifest(FILE, text);
    assert!(errors.is_empty(), "{errors:?}");
    let publish = manifest.publish;
    assert_eq!(publish.publisher.as_deref(), Some("Example"));
    let (name, mail) = publish.maintainer.expect("somebody");
    assert_eq!((&*name, &*mail), ("Ada Example", "ada@example.com"));
    assert_eq!(publish.category.as_deref(), Some("music"));
    assert_eq!(
        publish.permissions,
        [("contacts".to_owned(), "To invite others.".to_owned())]
    );
}

#[test]
fn what_programs_are_to_meet() {
    let read = |lines: &str| {
        let text = format!("name = \"a\"\nversion = \"1.0.0\"\n{lines}");
        let (manifest, errors) = read_manifest(FILE, &text);
        assert!(errors.is_empty(), "{errors:?}");
        manifest.standards
    };
    assert_eq!(read(""), Standards::default());
    assert_eq!(read("[standards]\n"), Standards::default());
    for wcag in Wcag::ALL {
        let asked = read(&format!("[standards]\nwcag = \"{}\"\n", wcag.name()));
        assert_eq!((asked.wcag, asked.lighthouse), (Some(wcag), None));
    }
    let asked = read("[standards]\nlighthouse = 95\n");
    assert_eq!((asked.wcag, asked.lighthouse), (None, Some(95)));
}
