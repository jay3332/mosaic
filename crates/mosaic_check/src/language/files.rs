//! The languages that a program speaks, and what is wrong with its files of translations.

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Symbol};
use mosaic_locale::data;
use mosaic_locale::files::{File, Texts, names, problems, tag_problem};
use mosaic_package::toml::quote;

use crate::checker::Checker;
use crate::project::{Package, PackageId};

/// The language of texts whose package names none.
const USUAL: &str = "en";

impl Checker<'_> {
    /// Finds the texts of the program, reads the files in `languages` of all packages, and tells the program which languages it has: its own
    /// first, then those of its files. One that has neither files nor a `language` gets none, and stays as small as it is.
    pub fn languages(&mut self) {
        let project = self.project;
        let Some(root) = project.root().filter(|_| self.notes.is_on) else {
            return;
        };
        // Without the texts of the places that have mistakes, a translation would seem to be of no use.
        let is_whole = !self.diagnostics.iter().any(Diagnostic::is_error);
        let package = &project.packages[root];
        let own = self.own_language(package).unwrap_or(USUAL);
        // `en.toml` of an English program has only forms for its own texts.
        let is_other =
            |tag: &str| data::plain(tag) != data::plain(own) && tag_problem(tag).is_none();
        let has_others = package.languages.iter().any(|(tag, _)| is_other(tag));
        let texts = if is_whole {
            let (texts, mut warnings) = self.find_texts();
            // Without another language nothing is translated. Numbers of machines look English.
            let is_english = data::language_of(own) == Some(USUAL);
            warnings.retain(|d| has_others || d.code == "language.number" && !is_english);
            self.diagnostics.extend(warnings);
            texts
        } else {
            Texts::default()
        };
        let packages = project.packages.iter();
        let mut files: IndexVec<PackageId, Vec<File>> = packages
            .map(|package| self.files_of(package, &texts))
            .collect();
        let others = files[root].iter().map(|file| file.tag.as_str());
        self.program.languages = std::iter::once(own)
            .chain(others.filter(|tag| is_other(tag)))
            .map(Symbol::new)
            .collect();
        if is_whole {
            self.diagnostics.extend(problems(&texts, &files[root], own));
            self.speak(&texts, &files);
        }
        self.texts = texts;
        self.translations = std::mem::take(&mut files[root]);
    }

    /// Reads the translations of a package.
    fn files_of(&mut self, package: &Package, texts: &Texts) -> Vec<File> {
        let mut files = Vec::with_capacity(package.languages.len());
        for (tag, file) in &package.languages {
            let text = &self.project.sources.file(*file).text;
            let (read, problems) = File::read(tag, *file, text, texts);
            files.push(read);
            self.diagnostics.extend(problems);
        }
        self.diagnostics.extend(names(&files));
        files
    }

    /// The `language` of a package, if there is one with this name.
    fn own_language<'p>(&mut self, package: &'p Package) -> Option<&'p str> {
        let (tag, span) = package.language.as_ref()?;
        let Some(problem) = tag_problem(tag) else {
            return Some(tag);
        };
        let mut error = problem.diagnostic(*span);
        if let Some((better, _)) = &problem.better {
            let title = format!("use `{better}`");
            error = error.fix(FixStatus::Likely, title, *span, quote(better));
        }
        self.diagnostics.push(error);
        None
    }
}
