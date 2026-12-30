//! The examples of the specification: a line with a comment `error some.code` has that error, and nothing else has one.

mod common;

use std::fmt::Write as _;
use std::path::Path;

use common::{check_all, project};

/// Codes that aren't reported yet, because they belong to kernels or specs, or to what is only known when a program runs.
fn is_later(code: &str) -> bool {
    let known = mosaic_check::codes::explain(code).is_some();
    assert!(known, "`{code}` in the specification doesn't exist");
    // This list has to become empty.
    LATER.iter().any(|start| code.starts_with(start))
}

const LATER: &[&str] = &[
    "extern.context",
    "extern.library",
    "extern.mismatch",
    "kernel.refuted",
    "kernel.too_many_inputs",
    "kernel.unknown",
    "layout.overflow",
    "spec.contradiction",
    "spec.refuted",
    "spec.unknown",
    "spec.weakened",
    "view.duplicate_key",
];

/// Files that belong to the packages of examples. The compiler reads how long recordings are.
const ASSETS: &[(&str, &[u8])] = &[
    (
        "coin.wav",
        include_bytes!("../../../examples/tunes/steps.wav"),
    ),
    (
        "songs/needle.mp3",
        include_bytes!("../../mosaic_media/tests/files/even.mp3"),
    ),
];

/// Examples that go on with an earlier one of the same chapter: what they have in them, and what the earlier one has.
const GO_ON: &[(&str, &str)] = &[("service Audit for payments", "service payments {")];

#[test]
fn examples_are_right() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/src/chapters");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    // The first chapters show how things are written, with names that don't exist.
    files.retain(|f| {
        !["01", "02", "03"]
            .iter()
            .any(|n| f.file_name().unwrap().to_str().unwrap().starts_with(n))
    });
    let mut wrong = String::new();
    let mut count = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        for (at, block) in text.match_indices("```mosaic\n") {
            let code = &text[at + block.len()..];
            let code = &code[..code.find("```").unwrap()];
            count += 1;
            let line = text[..at].matches('\n').count() + 1;
            let name = format!("{}:{line}", path.file_name().unwrap().to_str().unwrap());
            let mut whole = String::new();
            for (_, earlier) in GO_ON.iter().filter(|(own, _)| code.contains(own)) {
                let blocks = text[..at].split("```mosaic\n").skip(1);
                let mut blocks = blocks.map(|b| b.split("```").next().unwrap());
                whole += blocks
                    .find(|b| b.contains(earlier))
                    .expect("an earlier one");
            }
            whole += code;
            compare(&name, &whole, &mut wrong);
        }
    }
    assert!(count > 50, "the examples are written in another way now");
    assert!(wrong.is_empty(), "\n{wrong}");
}

fn compare(name: &str, code: &str, wrong: &mut String) {
    // Views and statements by themselves belong to something around them.
    let parsed = mosaic_syntax::parse(mosaic_base::FileId(0), code);
    if parsed
        .diagnostics
        .iter()
        .any(|d| d.code == "syntax.misplaced")
    {
        return;
    }
    let mut expected: Vec<(usize, &str)> = Vec::new();
    for (i, line) in code.lines().enumerate() {
        if let Some((_, comment)) = line.split_once("// error ") {
            let code = comment.split([':', ' ', ',']).next().unwrap();
            if code.contains('.') && !is_later(code) {
                expected.push((i + 1, code));
            }
        }
    }
    let mut project = project(code);
    let package = project.root().unwrap();
    for (path, content) in ASSETS {
        project.add_asset(package, path, *content);
    }
    let checked = check_all(&project);
    let mut found: Vec<(usize, &str)> = Vec::new();
    let mut shown = String::new();
    for d in checked.diagnostics.iter().filter(|d| d.is_error()) {
        let before = &code[..d.span.start as usize];
        found.push((before.matches('\n').count() + 1, d.code));
        shown.push_str(&mosaic_base::render::text(project.sources(), d, false));
    }
    found.dedup();
    if found != expected {
        let _ = writeln!(wrong, "== {name}\n{code}expected: {expected:?}\n{shown}");
    }
}
