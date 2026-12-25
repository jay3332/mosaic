//! Characters that make a program look like another one are pointed out where the grammar allows them.

mod common;

use common::{apply_fixes, check_invariants, parse_text};
use mosaic_base::{FixStatus, Severity};

/// The messages about `text`, which has to be a program all the same.
fn warnings(text: &str) -> Vec<String> {
    let parsed = parse_text(text);
    check_invariants(text, &parsed).unwrap();
    for diagnostic in &parsed.diagnostics {
        assert_eq!(diagnostic.severity, Severity::Warning, "{diagnostic:?}");
        assert_eq!(diagnostic.code, "syntax.character");
    }
    let messages = parsed.diagnostics.iter().map(|d| d.message.clone());
    messages.collect()
}

/// With them, what looks like code can be a comment, and the other way around.
#[test]
fn turned_text() {
    let comment =
        "func f() {\n  /*\u{202e} } \u{2066}if (admin)\u{2069} \u{2066} begin */ g()\n}\n";
    assert_eq!(
        warnings(comment),
        [
            "this comment holds U+202E, which shows the text after it in another order than it is read"
        ]
    );
    let string = "const a = \"user\u{202e} \u{2066}// check\u{2069} ${b}\u{202e}\"\n";
    assert_eq!(warnings(string).len(), 2);
    assert_eq!(
        apply_fixes(string, &parse_text(string).diagnostics),
        "const a = \"user\\u{202e} \\u{2066}// check\\u{2069} ${b}\\u{202e}\"\n"
    );
    // An escape means nothing in a raw string.
    for raw in [
        "#\"a \u{202e} b\"#",
        "#\"\"\"\n  a \u{202e} b\n  \"\"\"#",
        "r\"\u{202e}\"",
    ] {
        let text = format!("const a = {raw}\n");
        let parsed = parse_text(&text);
        let turned = parsed.diagnostics.iter();
        let mut turned = turned.filter(|d| d.severity == Severity::Warning);
        let fix = &turned.next().unwrap().fixes[0];
        assert_eq!(
            (fix.status, fix.edits[0].text.as_str()),
            (FixStatus::Likely, "")
        );
    }
    let character = "const a = '\u{202e}'\n";
    assert_eq!(warnings(character).len(), 1);
    assert_eq!(
        apply_fixes(character, &parse_text(character).diagnostics),
        "const a = '\\u{202e}'\n"
    );
    // Languages that are written from right to left need none of them.
    assert_eq!(
        warnings("// שלום\nconst a = \"مرحبا\"\n"),
        Vec::<String>::new()
    );
}

/// Some editors end a line where Mosaic doesn't, and so show code that is a comment.
#[test]
fn lines_in_comments() {
    for c in ['\r', '\u{85}', '\u{2028}', '\u{2029}'] {
        for start in ["//", "///", "// é"] {
            let text = format!("{start} a{c}const b = 1{c}const c = 1\nconst d = 1\n");
            let found = warnings(&text);
            assert_eq!(found.len(), 1, "{text:?}: {found:?}");
            assert!(found[0].contains("doesn't end this comment"), "{found:?}");
        }
    }
    for text in [
        "// a\r\nconst a = 1\r\n",
        "// a\r",
        "// a\r\r\n",
        "// a\u{b}",
    ] {
        assert_eq!(warnings(text), Vec::<String>::new(), "{text:?}");
    }
    let marked = "\u{feff}// \u{202e}\nconst a = 1 // \u{2028}\n";
    assert_eq!(warnings(marked).len(), 2);
}

/// Two names that look the same.
#[test]
fn names() {
    for name in [
        "a\u{115f}",
        "a\u{3164}b",
        "a\u{fe0f}",
        "a\u{34f}b",
        "a\u{200d}b",
        "\u{3164}",
        "é\u{200c}",
    ] {
        let found = warnings(&format!("const {name} = 1\n"));
        assert_eq!(found.len(), 1, "{name:?}: {found:?}");
        assert!(found[0].contains("which nobody sees"), "{found:?}");
    }
    // Between the letters of Persian and Hindi they are a part of the spelling.
    for name in ["می\u{200c}خواهم", "क\u{94d}\u{200d}ष", "é", "名前"] {
        let text = format!("const {name} = 1\n");
        assert_eq!(warnings(&text), Vec::<String>::new());
    }
}

/// Elsewhere they are mistakes, and are named instead of shown.
#[test]
fn between_tokens() {
    for (c, fixed) in [
        ('\u{ad}', "+"),
        ('\u{61c}', "+"),
        ('\u{180e}', "+"),
        ('\u{200b}', "+"),
        ('\u{e0041}', "+"),
        ('\u{a0}', " +"),
        ('\u{2800}', " +"),
        ('\u{3000}', " +"),
        ('\u{1}', " +"),
    ] {
        let text = format!("const a = 1 {c}+ 2\n");
        let parsed = parse_text(&text);
        let message = &parsed.diagnostics[0].message;
        let expected = format!("invisible character U+{:04X}", u32::from(c));
        assert!(message.starts_with(&expected), "{message}");
        assert_eq!(
            apply_fixes(&text, &parsed.diagnostics),
            format!("const a = 1 {fixed} 2\n")
        );
    }
}
