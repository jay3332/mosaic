//! What the tests of both sides need.

#![allow(dead_code)]

pub mod cc;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
pub mod node;
pub mod web;

pub use left_out::left_out;

use std::path::{Path, PathBuf};

use mosaic_bind::{Args, Bound, rules};

/// A file or a folder of the tests.
pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

/// A project with real packages: the one that `MOSAIC_BIND_PROJECT` names, or else `tests/packages` after `npm ci`.
pub fn real_packages() -> Option<PathBuf> {
    let named = std::env::var_os("MOSAIC_BIND_PROJECT").map(PathBuf::from);
    let project = named.unwrap_or_else(|| path("packages"));
    let is_there = project.join("node_modules").is_dir();
    if !is_there {
        left_out("nobody has called `npm ci` in `tests/packages`");
    }
    is_there.then_some(project)
}

/// The options that a case has on its first line: `// bind: --link z`.
pub fn args(library: &str, text: &str) -> Args {
    let first = text.lines().next().unwrap_or("");
    let words = first
        .strip_prefix("// bind:")
        .unwrap_or("")
        .split_whitespace();
    let words = words.chain([library]).map(str::to_owned);
    Args::read(words).unwrap_or_else(|problem| panic!("{library}: {problem}"))
}

/// Compares a text with a file. `UPDATE=1` writes the file.
pub fn golden(name: &str, text: &str) {
    let path = path(name);
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let old = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if old != text {
        let line = old.lines().zip(text.lines()).position(|(a, b)| a != b);
        let line = line.unwrap_or_else(|| old.lines().count().min(text.lines().count()));
        let at = |text: &str| text.lines().nth(line).unwrap_or("(the end)").to_owned();
        panic!(
            "{name}:{} is different. `UPDATE=1` writes the file.\n  file: {}\n  now:  {}",
            line + 1,
            at(&old),
            at(text)
        );
    }
}

/// Everything that has to be true for each output, whatever the library is: the specification allows it, the formatter
/// leaves it as it is, and the checker finds nothing, not even something to warn about.
pub fn sound(bound: &Bound) {
    let name = &bound.module;
    let problems = rules::problems(&bound.library);
    assert!(problems.is_empty(), "{name}: {}", problems.join("\n"));
    accepted(name, &bound.text);
    let formatted = mosaic_syntax::format(&bound.text).unwrap();
    assert_eq!(formatted, bound.text, "{name}: the formatter changes it");
    let count = bound.library.doubts.len()
        + bound
            .library
            .items()
            .map(|item| item.doubts.len())
            .sum::<usize>();
    assert_eq!(
        bound.checks().len(),
        count,
        "{name}: a doubt isn't found again"
    );
}

/// What the checker says about a project. Warnings about files of the library belong to the library.
fn said<'a>(
    project: &'a mosaic_check::Project,
    checked: &'a mosaic_check::Checked,
) -> Vec<&'a mosaic_base::Diagnostic> {
    let is_ours = |d: &&mosaic_base::Diagnostic| {
        let file = project.sources().file(d.span.file);
        d.is_error() || !file.path.starts_with("std/")
    };
    checked.diagnostics.iter().filter(is_ours).collect()
}

/// Gives a file to the checker, which mustn't say anything.
pub fn accepted(name: &str, text: &str) {
    let project = mosaic_check::Project::single(&format!("{name}.mos"), text);
    let checked = mosaic_check::check(&project);
    let said = said(&project, &checked);
    if let Some(d) = said.first() {
        let shown = mosaic_base::render::text(project.sources(), d, false);
        panic!(
            "{name}: the checker says {} things. The first one:\n{shown}",
            said.len()
        );
    }
}

/// Gives a program that uses the declarations to the checker, which mustn't say anything about it.
pub fn used_by(bound: &Bound, name: &str, program: &str) {
    let mut project = mosaic_check::Project::new();
    let package = project.add_package(name, "");
    project.add_file(
        package,
        &format!("{}.mos", bound.module),
        bound.text.clone(),
    );
    project.add_file(package, &format!("{name}.mos"), program);
    let checked = mosaic_check::check(&project);
    if let Some(d) = said(&project, &checked).first() {
        panic!("{}", mosaic_base::render::text(project.sources(), d, false));
    }
}
