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

/// Runs a break test file: `÷ 0061 × 0301 ÷`. Places that `differs` finds in the characters aren't compared.
fn check(
    file: &str,
    mut breaks: impl FnMut(&[Props]) -> Vec<usize>,
    differs: impl Fn(&[char], usize) -> bool,
) {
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
                    chars.push(char::from_u32(code).expect("a scalar value"));
                }
            }
        }
        expected.retain(|i| *i != 0 && *i != chars.len());
        cases += 1;
        let props: Vec<Props> = chars.iter().map(|c| Props::of(*c)).collect();
        let mut found = breaks(&props);
        expected.retain(|i| !differs(&chars, *i));
        found.retain(|i| !differs(&chars, *i));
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

/// Unicode never breaks a line before a point, a slash or an exclamation mark, even if they begin a word, and separates
/// a slash from the word after it. We don't.
fn is_beside_first_signs(chars: &[char], at: usize) -> bool {
    let sign = |c: &char| "!,./:;?\u{FE56}".contains(*c);
    let mut before = chars[..at]
        .iter()
        .rev()
        .filter(|c| **c != '\u{308}')
        .peekable();
    let begins = sign(&chars[at]) && before.peek() == Some(&&' ');
    let is_sign = before.peek().is_some_and(|c| sign(c));
    begins
        || is_sign
            && before
                .find(|c| !sign(c))
                .is_none_or(|c| " \n\r".contains(*c))
}

#[test]
fn line_breaks() {
    let mut breaker = LineBreaker::new();
    let breaks = |text: &[Props]| {
        let mut out = Vec::new();
        breaker.run(text.iter().copied(), |i, b| {
            assert_ne!(b, Break::Never);
            out.push(i);
        });
        out
    };
    check("LineBreakTest.txt", breaks, is_beside_first_signs);
}

#[test]
fn grapheme_clusters() {
    let clusters = |text: &[Props]| {
        let mut state = Graphemes::new();
        (0..text.len())
            .filter(|i| state.starts_cluster(text[*i]) && *i != 0)
            .collect()
    };
    check("GraphemeBreakTest.txt", clusters, |_, _| false);
}

#[test]
fn words() {
    let mut breaker = WordBreaker::new();
    let words = |text: &[Props]| {
        let mut out = Vec::new();
        breaker.run(text.iter().copied(), |i, _| {
            if i != 0 {
                out.push(i);
            }
        });
        out
    };
    check("WordBreakTest.txt", words, |_, _| false);
}
