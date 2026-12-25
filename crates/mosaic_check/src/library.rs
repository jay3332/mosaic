//! Which modules of the standard library a program has to import.

/// The modules that need it, and the names that they have in an import. The names in them are too common to be known everywhere: most
/// programs have a `Shape` or a `Group` of their own.
const IMPORTED: [(&str, &str); 1] = [("scene3d", "ui.scene3d")];

/// How a program gets at what a module of the library exports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach<'a> {
    /// The names are known everywhere.
    Everywhere,
    /// After an import of this name, such as `scene3d`.
    Import(&'a str),
    /// Not at all: the module is a part of something else, as `ui.scene3d_hands` would be of `ui.scene3d`.
    Inside,
}

/// Says that for the path of a module in the library, such as `ui.scene3d`.
///
/// ```
/// use mosaic_check::{Reach, reach};
///
/// assert_eq!(reach("ui.buttons"), Reach::Everywhere);
/// assert_eq!(reach("ui.scene3d"), Reach::Import("scene3d"));
/// assert_eq!(reach("ui.scene3d_hands"), Reach::Inside);
/// ```
pub fn reach(path: &str) -> Reach<'static> {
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
pub(crate) fn imported() -> impl Iterator<Item = &'static str> + Clone {
    IMPORTED.iter().map(|(name, _)| *name)
}
