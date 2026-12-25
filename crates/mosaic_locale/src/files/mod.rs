//! Files with translations, `languages/de.toml`, as `docs/design/languages.md` describes them.
//!
//! The checker finds the texts of a program that people read, and gives them to this as [`Texts`]. Everything else is here: what a file
//! says ([`File::read`]) and which translation a place gets ([`translation`]), what is wrong with it, missing or not used
//! ([`names`], [`problems`]), and changes that leave the rest of a file as somebody wrote it ([`set`], [`remove`]).

mod compare;
mod edit;
mod message;
mod plural;
mod read;
#[cfg(test)]
mod tests;
mod texts;

pub use compare::{
    Near, State, TagProblem, Unused, compare, files_for, names, problems, said, tag_problem,
    translation,
};
pub use edit::{New, remove, set};
pub use message::{Hole, Message, Part, Unclosed};
pub use plural::{Example, Needed, needed};
pub use read::{Case, Entry, File, Forms, Said};
pub use texts::{Number, Shown, Texts, Used};

/// What isn't a file with translations at all: the code of all mistakes in TOML.
const FILE: &str = mosaic_package::toml::CODE;
/// The codes of what is found here. The checker has explanations for them.
pub const CODES: [&str; 6] = [FORM, HOLE, MARK, MISSING, UNKNOWN, UNUSED];
const FORM: &str = "language.form";
const HOLE: &str = "language.hole";
const MARK: &str = "language.mark";
const MISSING: &str = "language.missing";
const UNKNOWN: &str = "language.unknown";
const UNUSED: &str = "language.unused";

/// `a, b and c`
fn listed(names: impl IntoIterator<Item = String>, last: &str) -> String {
    let names: Vec<String> = names.into_iter().collect();
    match names.as_slice() {
        [all @ .., end] if !all.is_empty() => format!("{} {last} {end}", all.join(", ")),
        _ => names.concat(),
    }
}
