//! All programs in the repository.

use mosaic_syntax::format;

use crate::check::{long_lines, must_hold};
use crate::common::{code_blocks, find_blocks, mos_files, parse_text, programs, root};

#[test]
fn standard_library() {
    for (name, text) in mos_files("std") {
        let formatted = must_hold(&name, &text);
        assert!(formatted == text, "{name} is not formatted");
        // Icons are one line each, with paths of any length.
        if !name.contains("icons/") {
            assert_eq!(long_lines(&formatted), [""; 0], "{name}");
        }
    }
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
