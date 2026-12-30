//! The words in which problems are told. The files in `tests/messages` say what comes out; `MOSAIC_PROVE_WRITE=1` writes them.

#![allow(missing_docs)]

mod small;

use std::path::Path;

use mosaic_base::render;
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::Prover;

fn said(source: &str, options: Options) -> String {
    let program = small::compile(source);
    let files = small::files(source);
    let prover = Prover::new(&program);
    let checker = Checker::new(&prover, &files, options);
    let all = checker.program().into_iter();
    let all: Vec<_> = all
        .map(|found| render::text(&files, &found, false))
        .collect();
    all.join("\n")
}

#[test]
fn problems_are_told_in_these_words() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/messages");
    let writes = std::env::var_os("MOSAIC_PROVE_WRITE").is_some();
    let only = std::env::var("MOSAIC_PROVE_ONLY").unwrap_or_default();
    let mut wrong = Vec::new();
    let mut count = 0;
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    for path in files
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
    {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if !name.contains(&only) {
            continue;
        }
        count += 1;
        let source = std::fs::read_to_string(path).unwrap();
        let options = Options {
            strict: name.starts_with("strict"),
            ..Options::default()
        };
        let said = said(&source, options);
        let expected = path.with_extension("txt");
        if writes {
            std::fs::write(&expected, &said).unwrap();
        } else if std::fs::read_to_string(&expected).unwrap_or_default() != said {
            wrong.push(format!("{name} says\n{said}"));
        }
    }
    assert!(count > 0 && wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// Whoever reads the findings knows whether they are all.
#[test]
fn it_says_that_there_is_more() {
    let source = |count: usize| {
        let line = "    Row { Box(width: 400px, height: 20px) }\n";
        format!(
            "component Many {{\n  Column {{\n{}  }}\n}}\n",
            line.repeat(count)
        )
    };
    let strict = Options {
        strict: true,
        fixes: false,
        ..Options::default()
    };
    for (count, has_more) in [(4, false), (5, true)] {
        let said = said(&source(count), strict);
        assert_eq!(said.matches("error[spec.refuted]").count(), 4, "{said}");
        let is_said = said.contains("what else sticks out in `Many`: stopped after 4 findings");
        assert_eq!(is_said, has_more, "{said}");
    }
}
