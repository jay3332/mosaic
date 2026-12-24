//! The standard library, the examples and the documentation parse without diagnostics.

mod common;

use common::{check_invariants, code_blocks, mos_files, parse_text, show_diagnostics};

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
fn language_document() {
    let file = "docs/design/language.md";
    let wrong: Vec<_> = code_blocks(file)
        .iter()
        .filter(|(_, text)| !text.contains('…'))
        .filter_map(|(line, text)| clean(&format!("{file}:{line}"), text))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
