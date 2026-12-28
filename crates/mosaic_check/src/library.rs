//! Which modules of the standard library a program has to import.

/// The modules that need it, and the names that they have in an import. The names in most of them are too common to be known
/// everywhere, such as `parse`, and nobody wants to be offered every icon twice.
const IMPORTED: [(&str, &str); 12] = [
    ("code", "ui.code"),
    ("markdown", MARKDOWN),
    ("std.binary", "core.binary"),
    ("std.cli", CLI),
    ("std.compression", "core.compression"),
    ("std.csv", "core.csv"),
    ("std.facts", "core.facts"),
    ("std.feed", "core.feed"),
    ("std.hash", "core.hash"),
    ("std.icons.all", "icons.all"),
    ("std.paths", "core.paths"),
    ("std.tasks", "core.tasks"),
];

/// The module with the members of the function `asset`, which are found through it.
pub(crate) const ASSET_MEMBERS: &str = "core.asset";

/// The module with `markdown.files`, which the checker does a part of.
pub(crate) const MARKDOWN: &str = "ui.markdown";

/// The module that programs for the command line are run with.
pub(crate) const CLI: &str = "core.cli";

/// How a program gets at what a module of the library exports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach<'a> {
    /// The names are known everywhere.
    Everywhere,
    /// After an import of this name, such as `markdown`.
    Import(&'a str),
    /// Not at all: the module is a part of something else, as `ui.markdown_blocks` is of `ui.markdown`.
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
pub fn reach(path: &str) -> Reach<'static> {
    if path == ASSET_MEMBERS {
        return Reach::Inside;
    }
    for (name, module) in IMPORTED {
        if let Some(rest) = path.strip_prefix(module) {
            if rest.is_empty() {
                return Reach::Import(name);
            }
            if rest.starts_with('_') {
                return Reach::Inside;
            }
        }
    }
    Reach::Everywhere
}

/// The names in imports of all modules that need one.
pub(crate) fn imported() -> impl Iterator<Item = &'static str> {
    IMPORTED.iter().map(|(name, _)| *name)
}
