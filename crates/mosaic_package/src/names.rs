//! Names of modules and packages.

use mosaic_base::FileId;
use mosaic_syntax::token::TokenKind;

/// Whether a word can be a part of the path of a module: a name that starts with a lower-case letter.
pub fn is_module_name(word: &str) -> bool {
    if !word.starts_with(|c: char| c.is_ascii_lowercase()) {
        return false;
    }
    let lexed = mosaic_syntax::lex(FileId(0), word);
    let mut tokens = lexed
        .tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Eof);
    let is_name = tokens
        .next()
        .is_some_and(|token| token.kind.is_name() && token.span.len() as usize == word.len());
    is_name && tokens.next().is_none()
}

/// The name in front of every module of the standard library, which no dependency can have.
pub(crate) const LIBRARY: &str = "std";

/// Lower-case letters, digits and `_`, starting with a letter.
pub fn is_package_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// What names have in common that people take for one another. In a list, only one of them can be there.
pub(crate) fn looks_of(name: &str) -> String {
    let letters = name.chars().filter(|c| *c != '_');
    let letters = letters.map(|c| match c {
        '0' => 'o',
        '1' => 'l',
        _ => c,
    });
    letters.collect()
}

/// `MyApp` and `my-app` as `my_app`.
pub fn snake_case(name: &str) -> String {
    let mut result = String::new();
    let mut after_lower = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            if c.is_uppercase() && after_lower {
                result.push('_');
            }
            after_lower = !c.is_uppercase();
            result.extend(c.to_lowercase());
        } else {
            if !result.is_empty() && !result.ends_with('_') {
                result.push('_');
            }
            after_lower = false;
        }
    }
    result.trim_end_matches('_').to_owned()
}
