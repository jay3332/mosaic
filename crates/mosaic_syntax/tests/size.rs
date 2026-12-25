//! What is said about a file stays small, whatever is in it: a page in a browser and an editor have to show it.

mod common;

use common::{check_invariants, parse_text};
use mosaic_syntax::Parsed;

/// The bytes of all fixes.
fn written(parsed: &Parsed) -> usize {
    let fixes = parsed.diagnostics.iter().flat_map(|d| &d.fixes);
    fixes
        .map(|f| f.title.len() + f.edits.iter().map(|e| e.text.len()).sum::<usize>())
        .sum()
}

/// Fixes that repeat a part of the source or the space before it, once for each level or line.
#[test]
fn fixes_are_no_larger_than_their_source() {
    let space = " ".repeat(50_000);
    let long = "a".repeat(20_000);
    let texts = [
        format!("component A {{\n{space}<A>{}</A>\n}}", "<B/>".repeat(5_000)),
        format!(
            "component A {{\n{space}<A>{}</A>\n}}",
            "{a && <B/>}".repeat(5_000)
        ),
        format!(
            "component A {{\n  {}{}{}\n}}",
            "<A>".repeat(60),
            "<B/>".repeat(5_000),
            "</A>".repeat(60)
        ),
        format!("func f() {{\n{space}{}\nb\n", "if a { ".repeat(200)),
        format!("func f() {{\n{space}{}\nb\n", "if a: ".repeat(200)),
        format!(
            "const a: L = {}{long}{}",
            "[".repeat(200),
            " for x in y]".repeat(200)
        ),
        format!(
            "const a: L = {}{long}{}",
            "(".repeat(200),
            " ? b : c)".repeat(200)
        ),
        format!(
            "func f() {{ {}{long}{} }}",
            "x[() => { ".repeat(100),
            " }] ??= 1".repeat(100)
        ),
    ];
    for text in texts {
        let parsed = parse_text(&text);
        check_invariants(&text, &parsed).unwrap();
        let written = written(&parsed);
        let shown = &text[..text.len().min(200)].trim_end();
        assert!(!parsed.diagnostics.is_empty(), "{shown}");
        assert!(written < 5 * text.len() + 0x1_0000, "{shown}: {written}");
        for d in &parsed.diagnostics {
            assert!(d.message.len() < 1_000, "{shown}");
        }
    }
}

/// A picture or a table with the name of a program has a mistake every few bytes.
#[test]
fn a_file_has_so_many_mistakes_at_most() {
    let count = 30_000;
    for text in [
        format!("const a: L = [{}]", ",".repeat(count)),
        format!("const a: L = \"{}\"", "\\q".repeat(count)),
        "~ § ".repeat(count),
        "\r'".repeat(count),
        "'a".repeat(count),
        format!("func f() {{{}}}", " a b;".repeat(count)),
        // Warnings first: a file with a mistake is still one that is refused.
        format!("func f() {{{} a b }}", "\nif (a) { b }".repeat(count)),
    ] {
        let parsed = parse_text(&text);
        check_invariants(&text, &parsed).unwrap();
        assert!(!parsed.is_ok());
        assert!(parsed.diagnostics.len() <= 10_001);
        if let [.., last] = &parsed.diagnostics[..]
            && parsed.diagnostics.len() > 10_000
        {
            let note = last.notes.last().expect("a note");
            assert!(note.contains("more mistakes"), "{note}");
        }
    }
}

/// What the lexer found in a tag is gone once the tag is read as one.
#[test]
fn escapes_in_a_tag_in_parameters() {
    for text in [
        "component A({ a }: P, a: int = <B c=\"\\q\\q\\q\"/>) {}",
        "component A(a: int = <B c=\"\\q\\q\\q\"/>) {}",
        "struct A(a: int = <B c=\"\\q\\q\\q\"/>)",
    ] {
        check_invariants(text, &parse_text(text)).unwrap();
    }
}
