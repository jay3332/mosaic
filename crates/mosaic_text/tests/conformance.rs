//! The Unicode test files. `tests/data` holds a sample of each; set `MOSAIC_UCD` to a directory with the full
//! files to run every case.

use mosaic_text::unicode::{Break, Graphemes, LineBreaker, Props, WordBreaker};
use std::path::PathBuf;

fn load(name: &str) -> String {
    let dir = std::env::var_os("MOSAIC_UCD").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data"),
        PathBuf::from,
    );
    std::fs::read_to_string(dir.join(name)).expect("the Unicode test file is readable")
}

/// Runs a break test file: `÷ 0061 × 0301 ÷`.
fn check(file: &str, mut breaks: impl FnMut(&[Props]) -> Vec<usize>) {
    let text = load(file);
    let (mut cases, mut failures) = (0, Vec::new());
    for line in text.lines() {
        let (case, note) = line.split_once('#').unwrap_or((line, ""));
        if case.trim().is_empty() {
            continue;
        }
        let (mut chars, mut expected) = (Vec::new(), Vec::new());
        for token in case.split_whitespace() {
            match token {
                "÷" => expected.push(chars.len()),
                "×" => {}
                hex => {
                    let code = u32::from_str_radix(hex, 16).expect("a code point");
                    chars.push(Props::of(char::from_u32(code).expect("a scalar value")));
                }
            }
        }
        expected.retain(|i| *i != 0 && *i != chars.len());
        cases += 1;
        let found = breaks(&chars);
        if found != expected {
            failures.push(format!(
                "{}\n    {note}\n    found {found:?}, expected {expected:?}",
                case.trim()
            ));
        }
    }
    assert!(cases > 100, "{file} has only {cases} cases");
    assert!(
        failures.is_empty(),
        "{file}: {} of {cases} cases fail\n{}",
        failures.len(),
        failures[..failures.len().min(12)].join("\n")
    );
}

#[test]
fn line_breaks() {
    let mut breaker = LineBreaker::new();
    check("LineBreakTest.txt", |text| {
        let mut out = Vec::new();
        breaker.run(text.iter().copied(), |i, b| {
            assert_ne!(b, Break::Never);
            out.push(i);
        });
        out
    });
}

#[test]
fn grapheme_clusters() {
    check("GraphemeBreakTest.txt", |text| {
        let mut state = Graphemes::new();
        (0..text.len())
            .filter(|i| state.starts_cluster(text[*i]) && *i != 0)
            .collect()
    });
}

#[test]
fn words() {
    let mut breaker = WordBreaker::new();
    check("WordBreakTest.txt", |text| {
        let mut out = Vec::new();
        breaker.run(text.iter().copied(), |i, _| {
            if i != 0 {
                out.push(i);
            }
        });
        out
    });
}
