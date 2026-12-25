//! Which modules of the standard library a program has to import.

/// Modules whose names are too common to be known everywhere: many programs have a `parse`, a `Shape` or a `Group` of their own.
const IMPORTED: [&str; 3] = ["ui.code", "ui.markdown", "ui.scene3d"];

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
pub fn reach(path: &str) -> Reach<'static> {
    for module in IMPORTED {
        if let Some(rest) = path.strip_prefix(module) {
            if rest.is_empty() {
                return Reach::Import(in_import(module));
            }
            if rest.starts_with('_') {
                return Reach::Inside;
            }
        }
    }
    Reach::Everywhere
}

/// The names in imports of all modules that need one.
pub(crate) fn imported() -> impl Iterator<Item = &'static str> + Clone {
    IMPORTED.iter().map(|module| in_import(module))
}

fn in_import(module: &'static str) -> &'static str {
    module.rsplit('.').next().unwrap_or(module)
}
