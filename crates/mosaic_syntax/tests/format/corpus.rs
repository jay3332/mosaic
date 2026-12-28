//! All programs in the repository.

use mosaic_syntax::format;

use crate::check::{long_lines, must_hold};
use crate::common::{code_blocks, find_blocks, mos_files, parse_text, programs, root};

#[test]
fn standard_library() {
    let mut changed = Vec::new();
    for (name, text) in mos_files("std") {
        let formatted = must_hold(&name, &text);
        if formatted != text {
            changed.push(name.clone());
        }
        // Icons are one line each, with paths of any length.
        if !name.replace('\\', "/").contains("icons/") {
            assert_eq!(long_lines(&formatted), [""; 0], "{name}");
        }
    }
    let how = "cargo run -p mosaic_syntax --example format -- --write";
    assert!(
        changed.is_empty(),
        "not formatted, use {how} {}",
        changed.join(" ")
    );
}

#[test]
fn examples() {
    for (name, text) in [mos_files("examples"), mos_files("spec/model/scenarios")].concat() {
        let formatted = must_hold(&name, &text);
        assert_eq!(long_lines(&formatted), [""; 0], "{name}");
    }
}

#[test]
fn language_document() {
    let file = "docs/design/language.md";
    let mut count = 0;
    for (line, text) in code_blocks(file) {
        if !text.contains('…') {
            must_hold(&format!("{file}:{line}"), &text);
            count += 1;
        }
    }
    assert!(count > 10, "found only {count} blocks");
}

/// The blocks of the specification that are whole programs, or parts of a component.
#[test]
fn specification() {
    let folder = root().join("spec/src/chapters");
    let mut count = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let file = format!("spec/src/chapters/{name}");
        for (line, text) in find_blocks(&file, "mosaic") {
            let name = format!("{file}:{line}");
            if parse_text(&text).is_ok() {
                must_hold(&name, &text);
            } else {
                must_hold(&name, &format!("component C {{\n{text}}}\n"));
            }
            count += 1;
        }
    }
    assert!(count > 50, "found only {count} blocks");
}

/// Line ends of Windows and tabs become line breaks and spaces, in the code, in comments and in strings.
#[test]
fn line_ends_and_tabs() {
    for folder in ["std", "examples", "spec/model/scenarios"] {
        for (name, text) in mos_files(folder) {
            let formatted = format(&text).unwrap();
            let windows = text.replace('\n', "\r\n");
            assert_eq!(must_hold(&name, &windows), formatted, "{name}");
        }
    }
    let source = "func f() {\r\n\t\ta()\t// a\r\n\r\n\r\n\tb(\"\"\"\r\n  c\r\n  \"\"\")\r\n}\r\n";
    let expected = "func f() {\n  a() // a\n\n  b(\"\"\"\n    c\n    \"\"\")\n}\n";
    assert_eq!(must_hold("tabs", source), expected);
    // One without a line feed is a line break of its own.
    let source = "const a = \"\"\"\n  one\r${x}\r\n  two\r\r\n  \"\"\"\n";
    must_hold("carriage returns in a string", source);
    let source = "/* a\r\r\n b */\r\n/* a\r\r\n* b\r\n*/\r\n";
    let expected = "/* a\n b */\n/* a\n * b\n */\n";
    assert_eq!(must_hold("carriage returns in comments", source), expected);
    let source = "\u{feff}const  a = 1";
    assert_eq!(must_hold("a byte order mark", source), "const a = 1\n");
}

#[test]
fn tricky_programs() {
    for text in programs("tests/grammar/right.txt") {
        must_hold("tests/grammar/right.txt", &text);
    }
}

/// A program with mistakes is not touched, and the diagnostics say why.
#[test]
fn wrong_programs() {
    for text in programs("tests/grammar/wrong.txt") {
        let diagnostics = format(&text).expect_err(&text);
        assert!(!diagnostics.is_empty(), "no reason given: {text}");
    }
}
