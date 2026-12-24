//! JavaScript: from a package to a library.
//!
//! 1. [`package`] finds the package in `node_modules`, and the file with its declarations.
//! 2. [`lexer`] and [`parse`] read the file into a [`tree`].
//! 3. [`decide`] makes the [`Library`] that somebody would write who knows Mosaic.

mod decide;
mod lexer;
mod package;
mod parse;
mod tree;

use crate::model::Library;
use crate::options::JsOptions;
use crate::problem::Problem;

/// Reads the declarations of a package. Also gives what somebody should know who asked for it.
pub(crate) fn library(name: &str, options: &JsOptions) -> Result<(Library, Vec<Problem>), Problem> {
    let found = package::find(name, options)?;
    let path = found.types.display();
    let bytes = std::fs::read(&found.types)
        .map_err(|error| Problem::new(format!("`{path}` can't be read: {error}")))?;
    let file = parse::parse(&String::from_utf8_lossy(&bytes));
    if file.exports.is_empty() {
        return Err(Problem::new(format!("`{name}` exports nothing that can be read"))
            .hint(format!("Its declarations are in `{path}`. Those with `export =` or `declare module` aren't read yet.")));
    }
    let version = found.version.as_deref().map(package::major);
    Ok(decide::Decide::new(name, version, options, &file).library())
}
