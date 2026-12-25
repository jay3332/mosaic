//! Characters that make a program look like another one are pointed out where the grammar allows them.

mod common;

use common::{apply_fixes, check_invariants, parse_text};
use mosaic_base::{FixStatus, Severity};

/// The messages about `text`, which has to be a program all the same.
fn warnings(text: &str) -> Vec<String> {
    messages(text, Severity::Warning)
}

/// The messages about `text`, which is no program because of them.
fn errors(text: &str) -> Vec<String> {
    messages(text, Severity::Error)
}

fn messages(text: &str, severity: Severity) -> Vec<String> {
    let parsed = parse_text(text);
    check_invariants(text, &parsed).unwrap();
    for diagnostic in &parsed.diagnostics {
        assert_eq!(diagnostic.severity, severity, "{text:?}: {diagnostic:?}");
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
        errors(comment),
        ["U+202E turns the text around, and this comment ends without U+202C, which turns it back"]
    );
    assert_eq!(
        warnings("// \u{2067}a\u{2069}\n"),
        [
            "this comment holds U+2067, which shows the text after it in another order than it is read"
        ]
    );
    let string = "const a = \"user\u{202e} \u{2066}// check\u{2069} ${b}\u{202e}\"\n";
    assert_eq!(errors(string).len(), 2);
    assert_eq!(
        apply_fixes(string, &parse_text(string).diagnostics),
        "const a = \"user\\u{202e} \\u{2066}// check\\u{2069} ${b}\\u{202e}\"\n"
    );
    // An escape means nothing in a raw string.
    for raw in [
        "#\"a \u{202e} b\"#",
        "#\"\"\"\n  a \u{202e} b\n  \"\"\"#",
        "#\"\u{202c}\"#",
        "r\"\u{202e}\"",
    ] {
        let text = format!("const a = {raw}\n");
        let parsed = parse_text(&text);
        let turned = parsed.diagnostics.iter();
        let mut turned = turned.filter(|d| d.message.contains("U+202"));
        let fix = &turned.next().unwrap().fixes[0];
        assert_eq!(
            (fix.status, fix.edits[0].text.as_str()),
            (FixStatus::Likely, "")
        );
    }
    let character = "const a = '\u{202e}'\n";
    assert_eq!(errors(character).len(), 1);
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

/// Each character that turns text around needs the one that turns it back, as brackets do.
#[test]
fn turned_back() {
    // `<` and `[` stand for the two kinds, and `>` and `]` for their ends.
    let written = |text: &str| {
        let signs = [
            ('<', "\u{202e}"),
            ('>', "\u{202c}"),
            ('[', "\u{2067}"),
            (']', "\u{2069}"),
        ];
        let mut out = text.to_owned();
        for (sign, c) in signs {
            out = out.replace(sign, c);
        }
        out
    };
    let forms = |inner: &str| {
        [
            format!("// {inner}\nconst a = 1\n"),
            format!("/* {inner} */ const a = 1\n"),
            format!("const a = \"{inner}\"\n"),
            format!("const a = \"\"\"\n  {inner}\n  \"\"\"\n"),
            format!("const a = #\"{inner}\"#\n"),
            format!("const a = \"$b {inner} ${{c}}\"\n"),
        ]
    };
    for inner in [
        "<a>", "[a]", "<[a]>", "[<a>]", "[a][a]", ">", "]", "<a]>", "[a>]",
    ] {
        for text in forms(&written(inner)) {
            assert_eq!(warnings(&text).len(), 1);
        }
    }
    for inner in ["<", "[", "<a]", "[a>", "[a]<", "<<a>", "[<a]", "<[a>]"] {
        for text in forms(&written(inner)) {
            assert_eq!(errors(&text).len(), 1);
        }
    }
    // Over several lines, and with a comment within another one.
    assert_eq!(warnings(&written("/* <a\n  b> /* [c] */ */\n")).len(), 1);
    assert_eq!(errors(&written("/* a\n  [b /* ] */ < */\n")).len(), 1);
    // The code between the pieces of a string would be turned as well.
    for value in ["$b", "${b}"] {
        let text = written(&format!("const a = \"[{value}]\"\n"));
        let parsed = parse_text(&text);
        let is_error: Vec<bool> = parsed.diagnostics.iter().map(|d| d.is_error()).collect();
        assert_eq!(is_error, [true, false]);
        assert_eq!(
            apply_fixes(&text, &parsed.diagnostics),
            format!("const a = \"\\u{{2067}}{value}\\u{{2069}}\"\n")
        );
    }
    // An error isn't lost among more warnings than anybody reads.
    let many = written(&"// [a]\n".repeat(10_001)) + &written("// [a\n");
    assert!(parse_text(&many).diagnostics.iter().any(|d| d.is_error()));
}

/// Some editors end a line where Mosaic doesn't, and so show code that is a comment.
#[test]
fn lines_in_comments() {
    for c in ['\r', '\u{85}', '\u{2028}', '\u{2029}'] {
        for start in ["//", "///", "// é"] {
            let text = format!("{start} a{c}const b = 1{c}const c = 1\nconst d = 1\n");
            let found = errors(&text);
            assert_eq!(found.len(), 1, "{text:?}: {found:?}");
            assert!(found[0].contains("doesn't end this comment"), "{found:?}");
        }
        for text in [format!("// a{c}"), format!("// a{c}\r\n// {c}b\n")] {
            assert_eq!(errors(&text).len(), text.lines().count());
        }
        // Another comment goes on there for everybody.
        assert_eq!(
            warnings(&format!("/* a{c}b */ const a = 1\n")),
            Vec::<String>::new()
        );
    }
    for text in ["// a\r\nconst a = 1\r\n// b\r\n", "// a\u{b}"] {
        assert_eq!(warnings(text), Vec::<String>::new(), "{text:?}");
    }
    let marked = "\u{feff}// \u{202e}\nconst a = 1 // \u{2028}\n";
    assert_eq!(errors(marked).len(), 2);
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
