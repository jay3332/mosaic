use super::*;
use crate::rng::Rng;

fn mosaic_files(dir: &std::path::Path, all: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            mosaic_files(&path, all);
        } else if path.extension().is_some_and(|e| e == "mos") {
            all.push(path);
        }
    }
}

#[test]
fn the_grammar_accepts_the_library_and_the_examples() {
    let grammar = Grammar::default();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    mosaic_files(&root.join("std"), &mut files);
    mosaic_files(&root.join("examples"), &mut files);
    assert!(files.len() > 20, "the files are found");
    crate::command::on_large_stack(move || {
        for path in files {
            let text = std::fs::read_to_string(&path).expect("it can be read");
            if text.len() > 400_000 {
                continue;
            }
            if let Err(wrong) = grammar.accepts(&text) {
                let line = text[..wrong.at].matches('\n').count() + 1;
                panic!("{}:{line}: {}", path.display(), wrong.message);
            }
        }
    });
}

#[test]
fn some_texts_are_no_programs() {
    let grammar = Grammar::default();
    for (code, text) in [
        ("syntax.unclosed_comment", "/* /* */"),
        ("syntax.unit", "const a = 1.5em"),
        ("syntax.number", "const a = 0x"),
        ("syntax.number", "const a = 1_"),
        ("syntax.number", "const a = 18446744073709551616"),
        ("syntax.number", "const a = 99999999999999999999px"),
        ("syntax.color", "const a = #12345"),
        ("syntax.escape", "const a = \"\\q\""),
        ("syntax.escape", "const a = '\\u{d800}'"),
        ("syntax.quotes", "const a = ''"),
        ("syntax.unclosed_string", "const a = \"${\n1}\""),
        ("syntax.interpolation", "const a = \"$if\""),
        ("syntax.character", "const a = §"),
        ("syntax", "const a = @"),
        ("syntax.character", "// a\u{2028}const a = 1"),
        ("syntax.character", "/* \u{202e}\n */"),
        ("syntax.character", "const a = \"\u{2068}$b\u{2069}\""),
        ("syntax", "const a = -5.abs()"),
        ("syntax", "const a = b < c < d"),
        ("syntax", "func f() { a = 1 b = 2 }"),
        ("syntax", "func f() { if Panel { a } { b } }"),
        ("syntax", "const a = \"${}\""),
    ] {
        assert_eq!(
            grammar.accepts(text).map_err(|w| w.code),
            Err(code),
            "{text}"
        );
    }
}

#[test]
fn marks_decide() {
    let grammar = Grammar::default();
    let right = [
        "func f() { let a = b\n-c }",
        "const a = (b\n-c)",
        "component Star { Row { Icon(.star) Text(\"Starred\") \"again\" } }",
        "component E { if (Panel { \"a\" }).visible { \"b\" } }",
        "const a = f(b<c, d>(e))",
        "component E { Box(width: raw(2), height: raw - 1, pad: raw.size) }",
        "component E { Box(width: raw (2px), height: raw -1px, pad: raw .size) }",
        "const a = x.0.1",
    ];
    for text in right {
        assert_eq!(grammar.accepts(text), Ok(()), "{text}");
    }
}

#[test]
fn a_good_part_of_the_random_texts_is_right() {
    crate::command::on_large_stack(|| {
        let grammar = Grammar::default();
        let writer = Writer::new(&grammar);
        let mut right = 0;
        for seed in 0..400 {
            let mut rng = Rng::new(seed);
            let text = writer.text("Module", 40, &mut rng);
            right += usize::from(grammar.accepts(&text).is_ok());
            // It ends, whatever the text.
            let _ = grammar.accepts(&damaged(&text, &mut rng));
        }
        assert!(right > 60, "only {right}");
    });
}

#[test]
fn the_grammar_accepts_the_examples_of_the_specification() {
    let grammar = Grammar::default();
    let all = examples();
    assert!(all.len() > 50, "only {}", all.len());
    for text in all {
        if grammar.accepts(&text).is_err() {
            assert_eq!(grammar.accepts_as(&text, "Snippet"), Ok(()), "{text}");
        }
    }
}
