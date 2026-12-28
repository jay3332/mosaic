//! Writes the declarations of foreign libraries: `extern` blocks for C headers and for packages from npm.
//!
//! [`bind_c`] and [`bind_js`] read a library and decide what somebody would write who knows Mosaic. Both make a
//! [`model::Library`], and one [writer](write) turns it into text. The README has the rules for these decisions, with
//! their reasons.
//!
//! ```no_run
//! let options = mosaic_bind::COptions { link: vec!["sqlite3".into()], ..Default::default() };
//! let bound = mosaic_bind::bind_c("sqlite3.h", &options)?;
//! std::fs::write(format!("{}.mos", bound.module), &bound.text)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
#![forbid(unsafe_code)]

mod args;
mod c;
pub mod docs;
mod js;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;
pub mod model;
pub mod names;
mod options;
mod problem;
pub mod rules;
pub mod write;

pub use args::Args;
pub use docs::Docs;
pub use js::{Import, Owner, Shipped, address, ship_js, with_addresses};
use model::{Doubt, Library};
pub use options::{COptions, JsOptions, Pattern, Wanted};
pub use problem::{Place, Problem};

/// The declarations for a library.
#[derive(Clone, Debug)]
pub struct Bound {
    /// A name for the module, and so for the file: `sqlite3` for `sqlite3.h`.
    pub module: String,
    /// The text of the file.
    pub text: String,
    /// What the text says, with everything that was left out.
    pub library: Library,
    /// What somebody should know who asked for this, such as a wanted name that the library doesn't have.
    pub warnings: Vec<Problem>,
}

/// A doubt in the text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Check<'a> {
    /// The line of its comment, from 1.
    pub line: u32,
    /// What it is about, by its name in Mosaic. `None` for the whole library.
    pub name: Option<&'a str>,
    /// What isn't certain.
    pub doubt: &'a Doubt,
}

impl Bound {
    /// Writes a library.
    fn new(library: Library, warnings: Vec<Problem>) -> Result<Self, Problem> {
        let name = match &library.origin {
            model::Origin::C { header, .. } => header,
            model::Origin::Js { package, .. } => package,
        };
        let text = write::write(&library).map_err(|message| {
            Problem::new(format!("the declarations for `{name}` can't be written: {message}"))
                .hint("This is a mistake in Mosaic. Please report it, with the name and the version of the library.")
        })?;
        Ok(Self {
            module: names::module(name),
            text,
            library,
            warnings,
        })
    }

    /// Every doubt, in the order of the text.
    pub fn checks(&self) -> Vec<Check<'_>> {
        let whole = self.library.doubts.iter().map(|doubt| (None, doubt));
        let items = self.library.items();
        let items = items.flat_map(|item| {
            item.doubts
                .iter()
                .map(|doubt| (Some(item.kind.name()), doubt))
        });
        let is_check = |line: &str| {
            line.trim_start()
                .strip_prefix("// ")
                .is_some_and(|text| text.starts_with(write::CHECK))
        };
        let lines = self
            .text
            .lines()
            .zip(1..)
            .filter(|(line, _)| is_check(line));
        let checks = lines.zip(whole.chain(items));
        checks
            .map(|((_, line), (name, doubt))| Check { line, name, doubt })
            .collect()
    }
}

/// Reads a C header, as after `#include`: `sqlite3.h`, or `./tiny.h` for a file next to the module. This runs the
/// preprocessor of the C compiler, and nothing else.
pub fn bind_c(header: &str, options: &COptions) -> Result<Bound, Problem> {
    let (library, warnings) = c::library(header, options)?;
    Bound::new(library, warnings)
}

/// Reads the types of a package that is in `node_modules`: `marked`, or `chart.js/auto` for an entry of it. Nothing is
/// downloaded, and nothing in the package is run.
pub fn bind_js(package: &str, options: &JsOptions) -> Result<Bound, Problem> {
    let (library, warnings) = js::library(package, options)?;
    Bound::new(library, warnings)
}
