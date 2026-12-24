//! The standard library, the examples and the documentation parse without diagnostics, and the parser accepts and
//! rejects the same programs as the grammar in the specification.

mod common;

use common::{
    check_invariants, code_blocks, find_blocks, mos_files, parse_text, programs, root,
    show_diagnostics,
};
use mosaic_base::Severity;

fn clean(name: &str, text: &str) -> Option<String> {
    let parsed = parse_text(text);
    check_invariants(text, &parsed).unwrap_or_else(|e| panic!("{name}: {e}"));
    (!parsed.diagnostics.is_empty())
        .then(|| format!("{name}\n{}", show_diagnostics(text, &parsed.diagnostics)))
}

#[test]
fn standard_library() {
    let wrong: Vec<_> = mos_files("std")
        .iter()
        .filter_map(|(name, text)| clean(name, text))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn examples() {
    let files = [mos_files("examples"), mos_files("spec/model/scenarios")].concat();
    let wrong: Vec<_> = files
        .iter()
        .filter_map(|(name, text)| clean(name, text))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn language_document() {
    let file = "docs/design/language.md";
    let wrong: Vec<_> = code_blocks(file)
        .iter()
        .filter(|(_, text)| !text.contains('…'))
        .filter_map(|(line, text)| clean(&format!("{file}:{line}"), text))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The errors in `text`, after checking what holds for every program.
fn errors(name: &str, text: &str) -> usize {
    let parsed = parse_text(text);
    check_invariants(text, &parsed).unwrap_or_else(|e| panic!("{name}: {e}"));
    let severe = |d: &&mosaic_base::Diagnostic| d.severity == Severity::Error;
    parsed.diagnostics.iter().filter(severe).count()
}

#[test]
fn specification() {
    let folder = root().join("spec/src/chapters");
    let mut chapters: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".typ"))
        .collect();
    chapters.sort();
    let (mut right, mut wrong) = (0, 0);
    for chapter in chapters {
        let file = format!("spec/src/chapters/{chapter}");
        // A block holds declarations, or a part of a component or function.
        let accepted = |line: &usize, text: &str| {
            let name = format!("{file}:{line}");
            errors(&name, text) == 0 || errors(&name, &format!("component C {{\n{text}}}\n")) == 0
        };
        for (line, text) in find_blocks(&file, "mosaic") {
            assert!(accepted(&line, &text), "{file}:{line} is right:\n{text}");
            right += 1;
        }
        for (line, text) in find_blocks(&file, "mosaic-error") {
            assert!(!accepted(&line, &text), "{file}:{line} is wrong:\n{text}");
            wrong += 1;
        }
    }
    assert!(right > 50 && wrong > 0, "found {right} and {wrong} blocks");
}

/// Programs that are easy to get wrong, from `spec/check_grammar.py` and from comparing this parser with the grammar
/// on random programs.
#[test]
fn right_and_wrong_programs() {
    for text in programs("tests/grammar/right.txt") {
        let parsed = parse_text(&text);
        assert!(
            errors(&text, &text) == 0,
            "{text}\n{}",
            show_diagnostics(&text, &parsed.diagnostics)
        );
    }
    for text in programs("tests/grammar/wrong.txt") {
        assert!(errors(&text, &text) > 0, "accepted: {text}");
    }
}
