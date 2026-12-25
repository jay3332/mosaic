//! What the language itself has: its words, types and traits, which no file of the library declares.

use std::sync::LazyLock;

/// Something that is built into the language, or several things that are explained together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// What it is called: `let` and `var`. A member has its dot: `.cases`.
    pub names: Vec<&'static str>,
    /// `word`, `type`, `trait` or `member`.
    pub kind: &'static str,
    /// What it is, in one paragraph.
    pub docs: &'static str,
    /// A short program that uses it.
    pub example: Option<&'static str>,
}

/// Everything in `language.md`, in its order.
pub(super) static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let text = include_str!("language.md");
    let mut entries = Vec::new();
    for part in text.split("\n# ").skip(1) {
        let mut parts = part.split("\n## ");
        let kind = parts.next().unwrap_or_default().trim();
        entries.extend(parts.map(|part| entry(kind, part)));
    }
    entries
});

/// The entry of a word or type of the language: `state`, `async computed`, `px`.
pub fn entry_of(name: &str) -> Option<&'static Entry> {
    // Members have a dot, and are found by their type.
    ENTRIES.iter().find(|entry| entry.names.contains(&name))
}

fn entry(kind: &'static str, text: &'static str) -> Entry {
    let (names, text) = text.split_once('\n').unwrap_or((text, ""));
    let (docs, example) = match text.split_once("```mosaic\n") {
        Some((docs, example)) => (docs, Some(example)),
        None => (text, None),
    };
    Entry {
        names: names.split(", ").collect(),
        kind,
        docs: docs.trim(),
        example: example.and_then(|text| Some(text.split_once("\n```")?.0)),
    }
}
