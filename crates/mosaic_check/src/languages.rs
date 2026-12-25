//! The languages that a program speaks, and what is wrong with its files of translations.

use mosaic_base::{FixStatus, Symbol};
use mosaic_locale::data;
use mosaic_locale::files::{File, Texts, names, tag_problem};
use mosaic_package::toml::quote;

use crate::checker::Checker;

/// The language of texts whose package names none.
const USUAL: &str = "en";

impl Checker<'_> {
    /// Reads the files in `languages` of all packages, and tells the program which languages it has: its own first, then those of its files.
    /// One that has neither files nor a `language` gets none, and stays as small as it is.
    pub fn languages(&mut self) {
        let project = self.project;
        for (id, package) in project.packages.iter_enumerated() {
            let texts = Texts::default();
            let mut files = Vec::new();
            for (tag, file) in &package.languages {
                let (read, problems) =
                    File::read(tag, *file, &project.sources.file(*file).text, &texts);
                files.push(read);
                self.diagnostics.extend(problems);
            }
            self.diagnostics.extend(names(&files));
            let own = package.language.as_ref().and_then(|(tag, span)| {
                let Some(problem) = tag_problem(tag) else {
                    return Some(tag.as_str());
                };
                let mut error = problem.diagnostic(*span);
                if let Some((better, _)) = &problem.better {
                    let title = format!("use `{better}`");
                    error = error.fix(FixStatus::Likely, title, *span, quote(better));
                }
                self.diagnostics.push(error);
                None
            });
            if Some(id) != project.root() || own.is_none() && files.is_empty() {
                continue;
            }
            let own = own.unwrap_or(USUAL);
            // `en.toml` of an English program has only forms for its own texts.
            let is_other =
                |tag: &&str| data::plain(tag) != data::plain(own) && tag_problem(tag).is_none();
            let others = files.iter().map(|file| file.tag.as_str()).filter(is_other);
            self.program.languages = std::iter::once(own)
                .chain(others)
                .map(Symbol::new)
                .collect();
        }
    }
}
