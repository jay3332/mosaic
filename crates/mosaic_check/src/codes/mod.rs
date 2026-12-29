//! What every diagnostic means, for `mosaic explain` and the documentation.
//!
//! There is an [`Entry`] for each code that the compiler gives, those of the parser included. The files here follow the
//! first part of the codes. A new code needs an entry in its file; `tests.rs` says so if it is missing, and
//! checks the examples.

mod annotations;
mod app;
mod components;
mod declarations;
mod effects;
mod expressions;
mod foreign;
mod gpu;
mod items;
mod languages;
mod lending;
mod operators;
mod packages;
mod space;
mod statements;
mod stops;
mod style;
mod syntax;
mod types;
pub mod wcag;

#[cfg(test)]
mod tests;

pub use mosaic_base::Severity;

/// One code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    /// `type.mismatch`
    pub code: &'static str,
    /// How serious it is, mostly.
    pub severity: Severity,
    /// A few words, as a heading.
    pub title: &'static str,
    /// What it means and what to do, in plain words. Code stands in backticks.
    pub text: &'static str,
    /// A complete program that gives this code and no other error. [`files`] tells its files apart if it has several.
    pub wrong: &'static str,
    /// The same thing done right.
    pub right: &'static str,
}

/// The entries of each file here.
const AREAS: &[&[Entry]] = &[
    annotations::ENTRIES,
    app::ENTRIES,
    components::ENTRIES,
    declarations::ENTRIES,
    effects::ENTRIES,
    expressions::ENTRIES,
    foreign::ENTRIES,
    gpu::ENTRIES,
    items::ENTRIES,
    lending::ENTRIES,
    languages::ENTRIES,
    operators::ENTRIES,
    packages::ENTRIES,
    space::ENTRIES,
    statements::ENTRIES,
    style::ENTRIES,
    syntax::ENTRIES,
    types::ENTRIES,
];

/// Every entry, by area.
pub fn all() -> impl Iterator<Item = &'static Entry> {
    AREAS.iter().flat_map(|area| area.iter())
}

/// What a running program can stop with. The checker gives none of these. The wrong examples are right for it, and those that have a
/// test stop when it runs.
pub fn stops() -> impl Iterator<Item = &'static Entry> {
    stops::ENTRIES.iter()
}

/// The entry for `code`, of the compiler.
pub fn explain(code: &str) -> Option<&'static Entry> {
    all().find(|entry| entry.code == code)
}

/// The files of an example. Most have one, `main.mos`. In others, a line `// file: name.mos` or `# file: mosaic.toml`
/// starts each.
pub fn files(example: &str) -> Vec<(&str, &str)> {
    let mut files = vec![("main.mos", 0, 0)];
    let mut at = 0;
    for line in example.split_inclusive('\n') {
        let name = line
            .strip_prefix("// file: ")
            .or_else(|| line.strip_prefix("# file: "));
        if let Some(name) = name {
            files.push((name.trim(), at, at + line.len()));
        }
        at += line.len();
    }
    if files.len() > 1 {
        files.remove(0);
    }
    let ends: Vec<usize> = files
        .iter()
        .skip(1)
        .map(|file| file.1)
        .chain([example.len()])
        .collect();
    let files = files.into_iter().zip(ends);
    files
        .map(|((name, _, start), end)| (name, &example[start..end]))
        .collect()
}

const fn error(
    name: &'static str,
    title: &'static str,
    text: &'static str,
    wrong: &'static str,
    right: &'static str,
) -> Entry {
    Entry {
        code: name,
        severity: Severity::Error,
        title,
        text,
        wrong: below(wrong),
        right: below(right),
    }
}

const fn warning(
    name: &'static str,
    title: &'static str,
    text: &'static str,
    wrong: &'static str,
    right: &'static str,
) -> Entry {
    Entry {
        severity: Severity::Warning,
        ..error(name, title, text, wrong, right)
    }
}

/// Examples start in the line below the quotation mark.
const fn below(example: &'static str) -> &'static str {
    match example.as_bytes() {
        [b'\n', ..] => example.split_at(1).1,
        _ => example,
    }
}
