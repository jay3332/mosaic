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
    // Behind a `\` that is no escape, the fix would write that one twice.
    for (signs, better, status) in [
        ("\\", "\\u{202e}", FixStatus::Likely),
        ("\\\\", "\\\\\\u{202e}", FixStatus::Certain),
    ] {
        for quote in ["\"", "\"\"\"\n  ", "\"$b"] {
            let end = quote.trim_end_matches("$b");
            let text = format!("const a = {quote}{signs}\u{202e}{end}\n");
            let parsed = parse_text(&text);
            let found = parsed.diagnostics.iter();
            let turned: Vec<_> = found
                .filter(|d| d.message.contains("turns the text"))
                .cloned()
                .collect();
            assert_eq!(turned[0].fixes[0].status, status, "{text:?}");
            assert_eq!(
                apply_fixes(&text, &turned),
                format!("const a = {quote}{better}{end}\n")
            );
        }
    }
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
        "東京\u{fe00}",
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
    for name in [
        "می\u{200c}خواهم",
        "क\u{94d}\u{200d}ष",
        "\u{91c}\u{93c}मीन",
        "tiếng_việt",
        "é",
        "名前",
    ] {
        let text = format!("const {name} = 1\n");
        assert_eq!(warnings(&text), Vec::<String>::new());
    }
}

/// `é` as one character and as two are different names.
#[test]
fn names_in_the_composed_form() {
    // Written with `É` and `é`, which stand for the letters with an accent of their own here.
    let apart = |text: &str| text.replace('É', "E\u{301}").replace('é', "e\u{301}");
    let fixes = |text: &str| -> Vec<FixStatus> {
        let parsed = parse_text(text);
        let found = parsed.diagnostics.iter();
        let found = found.filter(|d| d.message.contains("composed form"));
        found.map(|d| d.fixes[0].status).collect()
    };

    // One message for each name, and its fix changes all places at once.
    let own = [
        "const é = 1\nfunc f() -> int = é + é\n",
        "const é: int = 1\nexport const a = \"$é ${é}\"\n",
        "func é() { }\nexport func f() { é() }\n",
        "struct É { }\nfunc f(a: É) -> É = É()\n",
        "component É { }\ncomponent B { É { } }\n",
        "export func f() {\n  let é = 1\n  g(é, a: é)\n  if é == 1 { é.b() }\n}\n",
        "export func f() {\n  let é: int = 1; g(é)\n}\n",
        "export func f(xs: List<int>) {\n  for é in xs { g(é) }\n  if let é = a { g(é) }\n}\n",
        "extend A {\n  func f() {\n    var é = 1\n    é = 2\n  }\n}\n",
        "extend A {\n  func f() {\n    let é = a\n      .b(1) +\n      2\n    g(é)\n  }\n}\n",
        "component A {\n  let é = b[1]\n  \"$é\"\n}\n",
    ];
    for text in own {
        let written = apart(text);
        assert_eq!(warnings(&written).len(), 1, "{text}");
        assert_eq!(fixes(&written), [FixStatus::Certain], "{text}");
        assert_eq!(
            apply_fixes(&written, &parse_text(&written).diagnostics),
            text
        );
        assert_eq!(warnings(text), Vec::<String>::new());
    }

    // What another file can know, or what this one can know from another.
    let shared = [
        "export const é = 1\n",
        "export func é() { }\n",
        "export func f(é: int) -> int = é\n",
        "struct A { é: int }\n",
        "enum A { case é }\n",
        "component A { property é: int = 1 }\n",
        "component A { state é = 1 }\n",
        "component A { consume a, é }\n",
        "import é\n",
        "import a.{é}\n",
        "import a.{b as é}\n",
        "const a = b.é\n",
        "const a = b?.é\n",
        "const a = b(é: 1)\n",
        "const é = 1\nconst a = b.é + é\n",
        "const é = 1\nextend A { func f() -> int = é }\n",
        "func f() {\n  if a {\n    let é = 1\n  }\n  g(é)\n}\n",
        "func f() {\n  for é in a { }\n  g(é)\n}\n",
        // The value of a variable can have a member with its name.
        "extend A {\n  func f() {\n    let é = a\n      .b(é)\n  }\n}\n",
        "extend A {\n  func f() {\n    let é = 1 +\n      é\n  }\n}\n",
        "extend A {\n  func f() {\n    let é\n      = é\n  }\n}\n",
        "test \"a\" {\n  let é = 1\n  let b = render C() with { é }\n}\n",
        "extern c \"a.h\" { func é() }\n",
        "theme A { é { b = 1 } }\n",
        "func f<É>() { }\n",
    ];
    for text in shared {
        assert_eq!(fixes(&apart(text)), [FixStatus::Likely], "{text}");
    }

    // Two names must not become one.
    for text in [
        "const e\u{301} = 1\nconst é = 2\n",
        "const e\u{302}\u{323} = 1\nconst ê\u{323} = 2\n",
        "const e\u{301} = 1\nimport a.{é}\n",
        "const \u{212a} = 1\nconst K = 2\n",
    ] {
        let found = fixes(text);
        assert!(
            !found.is_empty() && found.iter().all(|f| *f == FixStatus::Likely),
            "{text}"
        );
    }
    // While something else is wrong, nobody knows what the names mean.
    assert_eq!(
        fixes("const e\u{301} = 1\nconst a = \n"),
        [FixStatus::Likely]
    );
}

/// Letters of two scripts in one name, where all of one look like those of the other.
#[test]
fn names_in_two_scripts() {
    for (name, script) in [
        (
            "p\u{430}ypal",
            "Cyrillic ones that look like them, such as `\u{430}`, U+0430",
        ),
        (
            "\u{3bf}k",
            "Greek ones that look like them, such as `\u{3bf}`, U+03BF",
        ),
        (
            "é\u{3cc}",
            "Greek ones that look like them, such as `\u{3cc}`, U+03CC",
        ),
        (
            "s\u{430}f\u{435}",
            "Cyrillic ones that look like them, such as `\u{430}`, U+0430",
        ),
        (
            "na\u{457}ve",
            "Cyrillic ones that look like them, such as `\u{457}`, U+0457",
        ),
        (
            "a_\u{441}",
            "Cyrillic ones that look like them, such as `\u{441}`, U+0441",
        ),
    ] {
        let text = format!("const {name} = 1\nconst a = \"${name} ${{{name}}}\"\n");
        assert_eq!(
            warnings(&text),
            [format!("this name has Latin letters, and {script}")]
        );
    }
    for name in [
        "цена_1",
        // One letter that no Latin one looks like tells what they are.
        "\u{3b4}x",
        "λ_max",
        "цена_usd",
        "\u{446}\u{430}t",
        "\u{3bc}s",
        "цена\u{ff3f}",
        "λ",
        "ωμέγα",
        "名前_a",
        "µs",
        "naïve",
    ] {
        let text = format!("const {name} = 1\n");
        assert_eq!(warnings(&text), Vec::<String>::new(), "{name}");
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
