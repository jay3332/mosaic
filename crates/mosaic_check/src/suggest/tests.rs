use std::collections::{BTreeMap, BTreeSet, HashSet};

use mosaic_base::FileId;
use mosaic_syntax::token::TokenKind as T;
use mosaic_syntax::{lex, parse};

use super::*;
use crate::{Reach, reach};

const ALL: &[(&str, &[Foreign])] = &[
    ("types", types::TYPES),
    ("components", views::COMPONENTS),
    ("arguments", views::ARGUMENTS),
    ("events", views::EVENTS),
    ("values", values::VALUES),
    ("members", values::MEMBERS),
    ("constants", values::CONSTANTS),
    ("tested", testing::MEMBERS),
];

/// The names that the library declares and everybody knows without an import, by the word in front of them. Fields are
/// under `:`.
fn library() -> BTreeMap<String, BTreeSet<String>> {
    let mut names: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut add = |word: &str, name: &str| {
        names
            .entry(word.to_owned())
            .or_default()
            .insert(name.to_owned());
    };
    let project = crate::Project::new();
    for file in project.files() {
        let mosaic_base::SourceFile { path, text, .. } = project.sources().file(file);
        let module = path.trim_start_matches("std/").trim_end_matches(".mos");
        if reach(&module.replace('/', ".")) != Reach::Everywhere {
            continue;
        }
        let tokens = lex(file, text).tokens;
        let word = |i: usize| {
            tokens
                .get(i)
                .map_or("", |t| &text[t.span.start as usize..t.span.end as usize])
        };
        for (i, token) in tokens.iter().enumerate() {
            if token.kind != T::Eof && tokens.get(i + 1).is_some_and(|next| next.kind.is_word()) {
                add(word(i), word(i + 1));
            }
            if token.kind.is_word() && word(i + 1) == ":" {
                add(":", word(i));
            }
        }
    }
    // What the language itself has.
    for name in [
        "bool",
        "char",
        "string",
        "int",
        "int8",
        "int16",
        "int64",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "float",
        "float2",
        "float3",
        "float4",
        "float32",
        "px",
        "fr",
        "deg",
        "Duration",
        "Ratio",
        "ByteSize",
        "Color",
        "List",
        "Map",
        "Set",
        "View",
        "void",
        "never",
        "Equatable",
        "Hashable",
        "Codable",
    ] {
        add("type", name);
    }
    for name in [
        "with", "all", "cases", "name", "round", "floor", "ceil", "truncate", "sqrt", "fixed",
    ] {
        add("func", name);
    }
    names
}

#[test]
fn what_is_offered_exists() {
    let library = library();
    let has = |words: &[&str], name: &str| {
        words
            .iter()
            .any(|word| library.get(*word).is_some_and(|names| names.contains(name)))
    };
    let mut wrong = Vec::new();
    for (table, entries) in ALL {
        let words: &[&str] = match *table {
            "types" => &["type", "struct", "enum", "trait"],
            "components" => &["component"],
            "arguments" => &["property"],
            "events" => &["event"],
            "values" => &["func", "self"],
            "constants" => &["const"],
            _ => &["func", "computed", "case"],
        };
        for entry in entries.iter().filter(|entry| entry.fix.is_some()) {
            if !has(words, entry.write) && entry.write != "self" {
                wrong.push(format!("{table}: {} -> {}", entry.name, entry.write));
            }
        }
        // These names are the same everywhere, so one that Mosaic has is never looked up.
        if matches!(*table, "types" | "components") {
            let known = entries.iter().filter(|entry| has(words, entry.name));
            wrong.extend(known.map(|entry| format!("{table}: {} is known", entry.name)));
        }
    }
    assert_eq!(wrong, [""; 0]);
}

#[test]
fn every_name_is_there_once() {
    for (table, entries) in ALL {
        let mut seen = HashSet::new();
        for entry in *entries {
            assert!(
                // `items` means several things, and the first one that fits is taken.
                seen.insert((letters(entry.name).collect::<String>(), entry.write)),
                "{table}: {} is there twice",
                entry.name
            );
            assert!(
                !entry.write.is_empty() || !entry.hint.is_empty(),
                "{table}: {} says nothing",
                entry.name
            );
            assert!(
                entry.fix.is_none() || entry.hint.is_empty(),
                "{table}: {}",
                entry.name
            );
            assert!(
                entry.hint.is_empty() || entry.hint.ends_with(['.', '?', ')']),
                "{table}: {}",
                entry.name
            );
            assert_eq!(
                entry.hint.matches('`').count() % 2,
                0,
                "{table}: {}",
                entry.name
            );
        }
    }
}

/// Whether a piece of code from a hint can stand somewhere in a program.
fn is_mosaic(code: &str) -> bool {
    let quoted = code.replace("\"…\"", "\"a\"").replace("(…)", "()");
    let code = quoted
        .replace(", …)", ")")
        .replace("{ … }", "{ }")
        .replace("[…]", "[]")
        .replace("[ … ]", "[]")
        .replace("set …", "set x = 1");
    let code = code.replace('…', "x");
    let places = [
        // an item, a member, a statement, a value, a type, an argument, a pattern, a word of the language
        format!("{code}\n"),
        format!("component C {{\n  {code}\n  Text(\"\")\n}}\n"),
        format!("service C {{ {code} }}\n"),
        format!("trait C {{ {code} }}\n"),
        format!("template T for View {{ {code} }}\n"),
        format!("app C {{ {code} }}\n"),
        format!("test \"a\" {{\n  {code}\n}}\n"),
        format!("async func f() {{\n  {code}\n}}\n"),
        format!("async func f() {{\n  let a = {code}\n}}\n"),
        format!("func f(a: {code}) {{ }}\n"),
        format!("func f() {code} {{ }}\n"),
        format!("component C {{ Box({code}) }}\n"),
        format!("component C {{ Box({code}: 1) }}\n"),
        format!("component C {{ Box(on {code} => f()) }}\n"),
        format!("component C {{ Row {{ {code} }} }}\n"),
        format!("func f() = items.{code}\n"),
        format!("func f() = match a {{ case {code} => 1 }}\n"),
    ];
    let words = [
        "?",
        "$",
        ":",
        "==",
        "with",
        "set",
        "bind",
        "if",
        "match",
        "await",
        "watch",
        "mount",
        "computed",
        "state",
        "context",
        "provide",
        "consume",
        "template",
        "draw",
        "layout",
        "app",
        "route",
        "enum",
        "struct",
        "exit:",
        "enter:",
        "test",
        "expect",
        "defer",
        "spawn",
        "key",
        "when",
        "component",
        "async computed",
        "func",
        "async func",
        "property",
        "let",
        "case",
        "else",
    ];
    words.contains(&&*code)
        || places
            .iter()
            .any(|text| parse(FileId(0), text).diagnostics.is_empty())
}

#[test]
fn hints_are_written_in_mosaic() {
    let mut wrong = BTreeSet::new();
    for (table, entries) in ALL {
        for entry in *entries {
            let pieces = entry.hint.split('`').skip(1).step_by(2);
            for code in pieces.chain(Some(entry.write).filter(|write| !write.is_empty())) {
                if !is_mosaic(code) {
                    wrong.insert(format!("{table}: {} -> {code}", entry.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn words_from_elsewhere() {
    use FixStatus::{Certain, Likely};
    let write = |name, used| foreign(name, used).map(|found| (found.write, found.fix));
    assert_eq!(
        write("VStack", Use::Component),
        Some(("Column", Some(Certain)))
    );
    assert_eq!(write("println", Use::Value), Some(("print", Some(Certain))));
    assert_eq!(
        write("background_color", Use::Argument),
        Some(("background", Some(Certain)))
    );
    assert_eq!(
        write("background-color", Use::Argument),
        Some(("background", Some(Certain)))
    );
    assert_eq!(
        write("toUpperCase", Use::Member),
        Some(("upper", Some(Certain)))
    );
    assert_eq!(
        write("to_upper_case", Use::Member),
        Some(("upper", Some(Certain)))
    );
    assert_eq!(write("i32", Use::Type), Some(("int", Some(Certain))));
    assert_eq!(
        write("mouseenter", Use::Event),
        Some(("hover(inside)", None))
    );
    // Where a view can stand, other calls can too.
    assert!(
        foreign("Math", Use::Component)
            .unwrap()
            .hint
            .contains("x.sqrt()")
    );
    assert_eq!(
        write("Title", Use::Component),
        Some(("Heading", Some(Likely)))
    );
    assert_eq!(foreign("Title", Use::Value), None);
    assert_eq!(foreign("Track", Use::Component), None);
    assert_eq!(foreign("", Use::Value), None);
}

#[test]
fn names_that_are_close() {
    let names = [
        "background",
        "border_top",
        "max_width",
        "on_accent",
        "text",
        "text_align",
    ];
    for (name, expected) in [
        ("maxWidth", Some("max_width")),
        ("backgruond", Some("background")),
        ("BorderTop", Some("border_top")),
        ("align_text", Some("text_align")),
        ("topBorder", Some("border_top")),
        ("max", None),
        ("quantity", None),
        ("", None),
    ] {
        assert_eq!(similar(name, names), expected, "{name}");
    }
    // Only the way it is written differs, which is closer than any other name.
    assert_eq!(similar("isopen", ["is_open", "isopem"]), Some("is_open"));
    assert_eq!(similar("same", ["same"]), None);
}
