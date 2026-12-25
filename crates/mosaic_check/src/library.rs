//! Which modules of the standard library a program has to import.

/// Modules whose names are too common to be known everywhere, such as `parse`.
const IMPORTED: [&str; 2] = ["ui.code", "ui.markdown"];

/// How a program gets at what a module of the library exports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach<'a> {
    /// The names are known everywhere.
    Everywhere,
    /// After an import of this name, such as `markdown`.
    Import(&'a str),
    /// Not at all: the module is a part of another one, as `ui.markdown_blocks` is of `ui.markdown`.
    Inside,
}

/// Says that for the path of a module in the library, such as `ui.markdown`.
///
/// ```
/// use mosaic_check::{Reach, reach};
///
/// assert_eq!(reach("ui.buttons"), Reach::Everywhere);
/// assert_eq!(reach("ui.markdown"), Reach::Import("markdown"));
/// assert_eq!(reach("ui.markdown_blocks"), Reach::Inside);
/// ```
pub fn reach(path: &str) -> Reach<'_> {
    for module in IMPORTED {
        if let Some(rest) = path.strip_prefix(module) {
            if rest.is_empty() {
                return Reach::Import(path.rsplit('.').next().unwrap_or(path));
            }
            if rest.starts_with('_') {
                return Reach::Inside;
            }
        }
    }
    Reach::Everywhere
}
