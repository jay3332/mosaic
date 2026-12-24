//! Names that nothing has: what was most likely meant.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{Ident, ItemKind};

use crate::checker::Checker;
use crate::decl::{Def, ModuleId};
use crate::suggest::{Use, foreign};
use crate::text::{list_of_names, similar};
use crate::types::Wanted;

impl Wanted {
    /// Whether a declaration can stand where this is wanted.
    fn accepts(self, def: Def) -> bool {
        match self {
            Self::Type => matches!(def, Def::Type(_)),
            Self::Trait => matches!(def, Def::Trait(_)),
            Self::Need => matches!(def, Def::Service(_) | Def::Context(_)),
            Self::Value => !matches!(def, Def::Error | Def::Trait(_)),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Trait => "trait",
            Self::Need => "service or context",
            Self::Value => "name",
        }
    }
}

/// A module that exports what is looked for.
struct Exported {
    /// As it is written in an import.
    path: String,
    module: ModuleId,
}

impl<'a> Checker<'a> {
    /// Reports a name that isn't known in a module. `locals` are names that are known at this place besides those of the
    /// module.
    pub fn unknown_name(
        &mut self,
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
        locals: &[Symbol],
    ) {
        if name.name == Symbol::EMPTY {
            return;
        }
        let text = name.name.as_str();
        if text == "Self" {
            self.report(Diagnostic::error(
                "name.self",
                name.span,
                "`Self` is only known in a trait and in an `extend`",
            ));
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("there is no {} `{text}` here", wanted.what()),
        );

        let (found, hidden) = self.elsewhere(name.name, module, wanted);
        if !found.is_empty() || hidden.is_some() {
            // The import will cure every other place too.
            if !self.reported.insert((module, name.name)) {
                return;
            }
        }
        if let [first, ..] = &found[..] {
            let paths = list_of_names(found.iter().map(|e| &e.path));
            diagnostic = diagnostic.note(if found.len() == 1 {
                format!("the module {paths} exports it")
            } else {
                format!("the modules {paths} export something with this name")
            });
            let status = if found.len() == 1 {
                FixStatus::Certain
            } else {
                FixStatus::Likely
            };
            let edit = self.add_import(module, &first.path, name.name);
            let title = format!("import it from `{}`", first.path);
            self.report(diagnostic.fix_edits(status, title, vec![edit]));
            return;
        }
        if let Some((path, span)) = hidden {
            diagnostic = diagnostic
                .label(span, "declared here")
                .note(format!("the module `{path}` has it, but doesn't `export` it"));
            self.report(diagnostic);
            return;
        }

        if let Some(path) = self.module_called(name.name, module)
            && self.text(Span::new(name.span.file, name.span.end, name.span.end + 1)) == "."
        {
            if !self.reported.insert((module, name.name)) {
                return;
            }
            let edit = self.add_line(module, &format!("import {path}"));
            self.report(
                diagnostic
                    .note(format!("`{path}` is a module, which can be imported"))
                    .fix_edits(FixStatus::Certain, format!("import `{path}`"), vec![edit]),
            );
            return;
        }

        let used = match wanted {
            Wanted::Type | Wanted::Trait => Use::Type,
            Wanted::Need => Use::Value,
            Wanted::Value if text.starts_with(char::is_uppercase) => Use::Component,
            Wanted::Value => Use::Value,
        };
        if let Some(foreign) = foreign(text, used) {
            if !foreign.hint.is_empty() {
                diagnostic = diagnostic.note(foreign.hint);
            }
            if foreign.same {
                diagnostic = diagnostic.fix(
                    FixStatus::Certain,
                    format!("use `{}`", foreign.write),
                    name.span,
                    foreign.write,
                );
            } else if !foreign.write.is_empty() && foreign.hint.is_empty() {
                diagnostic = diagnostic.note(format!("it is `{}` in Mosaic", foreign.write));
            }
            self.report(diagnostic);
            return;
        }

        let mut known: Vec<&str> = locals.iter().map(|n| n.as_str()).collect();
        let names = self.modules[module].names.iter().chain(&self.prelude);
        known.extend(
            names
                .filter(|(_, e)| wanted.accepts(e.def))
                .map(|(n, _)| n.as_str()),
        );
        known.sort_unstable();
        known.dedup();
        if let Some(better) = similar(text, known) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        }
        self.report(diagnostic);
    }

    /// How a module is imported whose last name is this one.
    fn module_called(&self, name: Symbol, from: ModuleId) -> Option<String> {
        let paths = self.modules.iter_enumerated().filter_map(|(id, module)| {
            let last = module.path.rsplit('.').next();
            let matches = id != from && !module.is_std && last == Some(name.as_str());
            matches.then(|| self.path_from(id, from)).flatten()
        });
        paths.min_by_key(|path| (path.len(), path.clone()))
    }

    /// How a module is written in the imports of another one, if it can be.
    fn path_from(&self, module: ModuleId, from: ModuleId) -> Option<String> {
        let module = &self.modules[module];
        let package = self.modules[from].package;
        if module.package == package {
            return Some(module.path.clone());
        }
        let mut dependencies = self.project.packages[package].dependencies.iter();
        let (dependency, _) = dependencies.find(|(_, on)| *on == module.package)?;
        Some(if module.path == *dependency {
            dependency.clone()
        } else {
            format!("{dependency}.{}", module.path)
        })
    }

    /// Other modules that have a name: those that export it, and one that keeps it for itself.
    fn elsewhere(
        &self,
        name: Symbol,
        from: ModuleId,
        wanted: Wanted,
    ) -> (Vec<Exported>, Option<(String, Span)>) {
        let package = self.modules[from].package;
        let mut found = Vec::new();
        let mut hidden = None;
        for (id, module) in self.modules.iter_enumerated() {
            if id == from || module.is_std {
                continue;
            }
            let Some(entry) = module.names.get(&name) else {
                continue;
            };
            if entry.import.is_some() || !wanted.accepts(entry.def) {
                continue;
            }
            let Some(path) = self.path_from(id, from) else {
                continue;
            };
            if entry.exported {
                found.push(Exported { path, module: id });
            } else if module.package == package {
                hidden = Some((path, entry.span));
            }
        }
        // Modules of the same package first, and the nearest ones before others.
        found.sort_by(|a, b| {
            let far = |e: &Exported| self.modules[e.module].package != package;
            (far(a), &a.path).cmp(&(far(b), &b.path))
        });
        (found, hidden)
    }

    /// The edit that makes `name` of the module at `path` known in `module`.
    fn add_import(&self, module: ModuleId, path: &str, name: Symbol) -> Edit {
        let ast = self.modules[module].ast;
        for item in &ast.items {
            let ItemKind::Import(import) = &item.kind else {
                continue;
            };
            let parts: Vec<&str> = import.path.iter().map(|p| p.name.as_str()).collect();
            if parts.join(".") == path
                && let Some(names) = &import.names
                && let Some(end) = names.last()
            {
                let end = end.alias.unwrap_or(end.name).span;
                return Edit {
                    span: end.at_end(),
                    text: format!(", {name}"),
                };
            }
        }
        self.add_line(module, &format!("import {path}.{{{name}}}"))
    }

    /// The edit that adds an import to those that are there.
    fn add_line(&self, module: ModuleId, import: &str) -> Edit {
        let items = self.modules[module].ast.items.iter();
        let last = items.rev().find(|i| matches!(i.kind, ItemKind::Import(_)));
        if let Some(last) = last {
            return Edit {
                span: last.span.at_end(),
                text: format!("\n{import}"),
            };
        }
        let file = self.modules[module].file;
        // Below the description of the module.
        let text = &self.project.sources.file(file).text;
        let docs: usize = text
            .split_inclusive('\n')
            .take_while(|line| line.starts_with("//!"))
            .map(str::len)
            .sum();
        let line = format!("{import}\n");
        Edit {
            span: Span::new(file, docs as u32, docs as u32),
            text: match docs {
                0 => format!("{line}\n"),
                _ => format!("\n{line}"),
            },
        }
    }
}
