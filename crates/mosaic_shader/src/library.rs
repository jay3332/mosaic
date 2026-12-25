//! Functions that shaders need and languages don't have, or not exactly.

use std::collections::BTreeSet;

use crate::Language;

const TEXT: &str = include_str!("library.txt");

/// What each block of the library is called, and its text without the comment before it.
fn blocks() -> impl Iterator<Item = (&'static str, &'static str)> {
    TEXT.split("\n\n").filter_map(|block| {
        let mut text = block.trim();
        while text.starts_with("//") {
            text = text.split_once('\n')?.1;
        }
        Some((names(text).next()?, text))
    })
}

/// Names of helpers in a text. A type counts where it is used, too.
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| word.starts_with("mo_"))
}

/// The helpers that `text` uses, and those that they use, in the dialect. Loops may take so many rounds together.
pub(crate) fn needed(text: &str, language: Language, rounds: u32) -> String {
    let blocks: Vec<_> = blocks()
        .map(|(first, text)| {
            // `mo_Lab mo_lab(…)`: the name of a function that gives a type of the library is the second one.
            let name = match names(text).nth(1) {
                Some(second) if text.starts_with(&format!("{first} {second}(")) => second,
                _ => first,
            };
            (name, text)
        })
        .collect();
    let mut wanted: BTreeSet<&str> = names(text).collect();
    // Everything comes after what it uses.
    let mut used: Vec<String> = Vec::new();
    for (name, text) in blocks.iter().rev() {
        let (plain, is_high) = match name.strip_suffix("_high") {
            Some(plain) => (plain, true),
            None => (*name, false),
        };
        let has_both = blocks.iter().any(|(n, _)| *n == format!("{plain}_high"));
        if !wanted.contains(plain) || (has_both && is_high != language.has_mulhi()) {
            continue;
        }
        wanted.extend(names(text));
        used.push(text.replacen(name, plain, 1));
    }
    used.reverse();
    let mut out = used.join("\n");
    out.push('\n');
    out.replace("MOST_ROUNDS", &rounds.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_used() {
        let text = needed("mo_mul_int(RUN, a, b, 8u)", Language::Glsl, 9);
        assert!(text.starts_with("void mo_stop("), "{text}");
        assert!(text.contains("\nuint mo_size("));
        assert!(text.contains("\nint mo_mul_int("));
        assert_eq!(text.matches("mo_mul_int").count(), 1);
        assert!(!text.contains("mo_add_int"));
        let text = needed("mo_mul_int(RUN, a, b, 8u)", Language::Metal, 9);
        assert!(text.contains("\nint mo_mul_int(") && text.contains("native_mulhi"));
        assert!(!text.contains("mo_size"));
        assert_eq!(needed("x", Language::Glsl, 9).trim(), "");
    }

    /// The order of the file, and that nothing is used that isn't there.
    #[test]
    fn everything_comes_after_what_it_uses() {
        let all: Vec<_> = blocks().map(|(_, text)| text).collect();
        assert!(all.len() > 60, "{}", all.len());
        let mut known = BTreeSet::from(["mo_Run"]);
        for text in all {
            let header = text.split_once('{').unwrap().0;
            known.extend(names(header));
            for name in names(text) {
                assert!(known.contains(name), "`{name}` comes too late");
            }
        }
    }
}
