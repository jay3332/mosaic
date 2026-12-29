//! What is said about unknown names as long as files know the whole library without an import. It goes away together with
//! [`Checker::is_strict`].

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{Ident, ItemKind};

use super::exported_by;
use crate::candidates::Exported;
use crate::checker::Checker;
use crate::decl::{Def, Module, ModuleId};
use crate::library::{CLI, Reach, reach};
use crate::types::Wanted;

impl Checker<'_> {
    /// Reports a name that an import would make known. Gives the error back if there is none.
    pub(super) fn missing_import_formerly(
        &mut self,
        diagnostic: Diagnostic,
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
    ) -> Option<Diagnostic> {
        let text = name.name.as_str();
        let (found, hidden) = self.elsewhere(name.name, module, wanted);
        let is_elsewhere = !found.is_empty() || hidden.is_some();
        if is_elsewhere && !self.reports_import(module, name) {
            return None;
        }
        let diagnostic = match self.with_first_import(diagnostic, name.name, module, found, hidden)
        {
            Ok(done) => {
                self.report(done);
                return None;
            }
            Err(diagnostic) => *diagnostic,
        };
        let after = Span::new(name.span.file, name.span.end, name.span.end + 1);
        if let Some(path) = self.module_called_formerly(name.name, module)
            && self.text(after) == "."
        {
            if self.reports_import(module, name) {
                let edit = self.add_line(module, &format!("import {path}"));
                let done = diagnostic
                    .note(format!("`{path}` is a module, which can be imported"))
                    .fix_edits(FixStatus::Certain, format!("import `{path}`"), vec![edit]);
                self.report(done);
            }
            return None;
        }
        let after = &self.project.sources.file(name.span.file).text[name.span.end as usize..];
        let is_called = after.starts_with(['(', '{']) || after.starts_with(" {");
        if (is_called || text.starts_with(char::is_uppercase))
            && let Some((path, def)) = self.in_library_formerly(name.name, module, wanted)
        {
            if !self.reports_import(module, name) {
                return None;
            }
            // Many programs have an `Item` of their own, and nobody calls something else `Markdown`.
            let status = match def {
                Def::Other(_) => FixStatus::Certain,
                _ => FixStatus::Likely,
            };
            let edit = self.add_import(module, path, text);
            let note = format!("the module `{path}` of the library exports it");
            let title = format!("import it from `{path}`");
            self.report(diagnostic.note(note).fix_edits(status, title, vec![edit]));
            return None;
        }
        Some(diagnostic)
    }

    /// Adds to an error about a name what other modules have with this name, and the import of the nearest one.
    pub(super) fn with_first_import(
        &self,
        diagnostic: Diagnostic,
        name: Symbol,
        module: ModuleId,
        found: Vec<Exported>,
        hidden: Option<(String, Span)>,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
        let Some(first) = found.first() else {
            return super::with_hidden(diagnostic, hidden);
        };
        let status = match found.len() {
            1 => FixStatus::Certain,
            _ => FixStatus::Likely,
        };
        let paths: Vec<String> = found.iter().map(|e| e.path.clone()).collect();
        let edit = self.add_import(module, &first.path, name.as_str());
        let title = format!("import it from `{}`", first.path);
        Ok(diagnostic
            .note(exported_by(&paths))
            .fix_edits(status, title, vec![edit]))
    }

    /// The part of the library with this name, if it has to be imported.
    pub(super) fn in_library_formerly(
        &self,
        name: Symbol,
        from: ModuleId,
        wanted: Wanted,
    ) -> Option<(&'static str, Def)> {
        // `cli.parse` and `cli.show` are written with the name of the service, so nobody means them with `parse` or `show` alone.
        let is_meant_alone =
            |module: &&Module| module.path != CLI || name != "parse" && name != "show";
        let mut modules = self.modules.iter().filter(is_meant_alone);
        modules.find_map(|module| {
            let Reach::Import(path) = reach(&module.path) else {
                return None;
            };
            let entry = module.names.get(&name)?;
            let is_meant = module.is_std
                && entry.exported
                && entry.import.is_none()
                && wanted.accepts(entry.def)
                && !self.has_own(path, from);
            is_meant.then_some((path, entry.def))
        })
    }

    /// Whether the package has a module of its own with the name of one of the library, which an import would find first.
    fn has_own(&self, path: &str, from: ModuleId) -> bool {
        let package = self.modules[from].package;
        let mut modules = self.modules.iter_enumerated();
        modules.any(|(id, m)| id != from && m.package == package && m.path == path)
    }

    /// How a module is imported whose last name is this one.
    fn module_called_formerly(&self, name: Symbol, from: ModuleId) -> Option<String> {
        let paths = self.modules.iter_enumerated().filter_map(|(id, module)| {
            let last = module.path.rsplit('.').next();
            let matches = id != from && !module.is_std && last == Some(name.as_str());
            matches.then(|| self.path_from(id, from)).flatten()
        });
        let own = paths.min_by_key(|path| (path.len(), path.clone()));
        own.or_else(|| {
            let mut library = self.modules.iter().filter(|module| module.is_std);
            let is_there =
                library.any(|module| reach(&module.path) == Reach::Import(name.as_str()));
            is_there.then(|| name.as_str().to_owned())
        })
    }

    /// The place of a new import: below the last one, or below the `//!` at the top of the file.
    pub(super) fn line_formerly(&self, module: ModuleId, import: &str) -> Edit {
        let items = self.modules[module].ast.items.iter();
        let last = items.rev().find(|i| matches!(i.kind, ItemKind::Import(_)));
        if let Some(last) = last {
            return Edit {
                span: last.span.at_end(),
                text: format!("\n{import}"),
            };
        }
        let file = self.modules[module].file;
        let text = &self.project.sources.file(file).text;
        let docs: usize = text
            .split_inclusive('\n')
            .take_while(|line| line.starts_with("//!"))
            .map(str::len)
            .sum();
        Edit {
            span: Span::new(file, docs as u32, docs as u32),
            text: match docs {
                0 => format!("{import}\n\n"),
                _ => format!("\n{import}\n"),
            },
        }
    }
}
