//! Functions that shaders need and languages don't have, or not exactly.

use std::collections::BTreeSet;

use crate::Language;

/// In the dialect, for all languages.
const TEXT: &str = include_str!("library.txt");
/// In the words of CUDA. It takes the place of what has the same name in the other one.
const CUDA: &str = include_str!("cuda.txt");

/// What each block of a library defines, and its text without the comment before it.
fn blocks(library: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    library.split("\n\n").filter_map(|block| {
        let mut text = block.trim();
        while text.starts_with("//") {
            text = text.split_once('\n')?.1;
        }
        let head = text.split(['(', '{']).next()?;
        Some((names(head).last()?, text))
    })
}

/// Names of helpers in a text. A type counts where it is used, too.
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| word.starts_with("mo_"))
}

type Gets = fn(Language) -> bool;

/// What the names of blocks end with that only some languages get, in place of the block without that end.
const SPECIAL: [(&str, Gets); 3] = [
    ("_high", Language::has_mulhi),
    ("_exact", Language::keeps_nan),
    ("_glsl", |language| matches!(language, Language::Glsl)),
];

/// The helpers that `text` uses and that a language has in its own words, with what they use.
pub(crate) fn own(text: &str, language: Language) -> String {
    if language != Language::Cuda {
        return String::new();
    }
    let blocks: Vec<_> = blocks(CUDA).collect();
    let mut wanted: BTreeSet<&str> = names(text).collect();
    let mut used = Vec::new();
    for (name, text) in blocks.iter().rev() {
        if wanted.contains(name) {
            wanted.extend(names(text));
            used.extend(["\n", text]);
        }
    }
    used.reverse();
    used.concat()
}

/// The other helpers that `text` uses, and those that they use, in the dialect. Loops may take so many rounds together.
pub(crate) fn needed(text: &str, language: Language, rounds: u32) -> String {
    let blocks: Vec<_> = blocks(TEXT).collect();
    let is_own = |name| language == Language::Cuda && self::blocks(CUDA).any(|(n, _)| n == name);
    let mut wanted: BTreeSet<&str> = names(text).collect();
    // Everything comes after what it uses.
    let mut used: Vec<String> = Vec::new();
    for (name, text) in blocks.iter().rev() {
        let own = SPECIAL
            .iter()
            .find_map(|(end, gets)| Some((name.strip_suffix(end)?, gets(language))));
        let is_there = |name: String| blocks.iter().any(|(other, _)| *other == name);
        let has_own = || {
            let mut ends = SPECIAL.iter().filter(|(_, gets)| gets(language));
            ends.any(|(end, _)| is_there(format!("{name}{end}")))
        };
        let (plain, fits) = own.unwrap_or_else(|| (*name, !has_own()));
        if !fits || !wanted.contains(plain) || is_own(plain) {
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

    #[test]
    fn cuda_has_its_own_functions_for_float32() {
        let call = "mo_exp_float32(x)";
        assert!(needed(call, Language::Metal, 9).contains("\nfloat mo_exp_float32(float x)"));
        assert_eq!(own(call, Language::Metal), "");
        assert_eq!(needed(call, Language::Cuda, 9).trim(), "");
        let text = own(call, Language::Cuda);
        assert!(text.starts_with("struct mo_Pair {"), "{text}");
        assert!(text.contains("inline float mo_exp_float32(float v) {"));
        assert!(!text.contains("mo_sin") && !text.contains("mo_ln"));
        // One with 32 bits, and one for constants.
        let text = own("mo_pow_float32(x, y)", Language::Cuda);
        assert_eq!(text.matches("float mo_pow_float32(").count(), 2);
        // Helpers for all languages may use some of them.
        let text = needed("mo_rem_int(RUN, a, b, 8u)", Language::Cuda, 9);
        assert!(text.contains("mo_left(mo_size(a), y)") && !text.contains("uint mo_left("));
        assert!(own(&text, Language::Cuda).contains("return a % b;"));
        let text = needed("mo_log10(x)", Language::Cuda, 9);
        assert!(text.contains("mo_log2(x) * 0.30103") && !text.contains("mo_is_nan"));
        assert!(own(&text, Language::Cuda).contains("return log2f(v);"));
    }

    /// In older HLSL, the variable of a loop stays until the end of the function, so there is no second one with its name.
    #[test]
    fn loops_have_variables_of_their_own() {
        let mut most = 0;
        for (name, text) in blocks(TEXT) {
            let loops = text.split("for (").skip(1);
            let all: Vec<_> = loops.map(|rest| rest.split(' ').nth(1)).collect();
            let different: BTreeSet<_> = all.iter().collect();
            assert_eq!(different.len(), all.len(), "`{name}`");
            most = most.max(all.len());
        }
        assert_eq!(most, 2);
    }

    /// The order of the file, and that nothing is used that isn't there.
    #[test]
    fn everything_comes_after_what_it_uses() {
        for (library, least) in [(TEXT, 60), (CUDA, 25)] {
            let all: Vec<_> = blocks(library).collect();
            assert!(all.len() > least, "{}", all.len());
            let mut known = BTreeSet::from(["mo_Run"]);
            for (name, text) in all {
                known.insert(name);
                for name in names(text) {
                    assert!(known.contains(name), "`{name}` comes too late");
                }
            }
        }
    }
}
