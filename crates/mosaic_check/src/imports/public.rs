//! Imports from the public modules of the library: `import std.ui.{Button}`.

use std::collections::BTreeMap;

use mosaic_base::diagnostic::{Edit, closest};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{self, ImportName, Item};

use crate::checker::Checker;
use crate::decl::{Def, Entry, Inside, ModuleId, PublicId};
use crate::library::{
    EVERYTHING, Home, LIBRARY, MODULES, formerly, homes, main_of, meant_module, module_called,
    renamed,
};
use crate::text::list_of_names;

/// Where the names of an import are in the library.
#[derive(Default)]
struct Places {
    /// The names of each module, as they are written in an import of it.
    names: BTreeMap<&'static str, Vec<String>>,
    /// What there is to say about each name.
    notes: Vec<String>,
    /// Not every name is in the library, or one is in two modules.
    is_unclear: bool,
}

impl Places {
    fn of(names: &[ImportName]) -> Self {
        let mut places = Self::default();
        for one in names {
            let name = one.name.name.as_str();
            let homes = homes(name);
            places.is_unclear |= homes.len() != 1;
            if let Some(note) = note_of(name, &homes) {
                places.notes.push(note);
            }
            let module = match homes[..] {
                [Home::Module(module)] => module,
                // Everybody knows it, but not by another name.
                [Home::Prelude | Home::Behind] if one.alias.is_some() => EVERYTHING,
                _ => continue,
            };
            let written = written(name, one);
            places.names.entry(module).or_default().push(written);
        }
        places
    }

    /// Adds what is known about the names, and the fix that writes imports that are right in the place of one.
    fn added_to(&self, mut diagnostic: Diagnostic, item: Span, line: Span) -> Diagnostic {
        if !self.notes.is_empty() {
            diagnostic = diagnostic.note(self.notes.join(", "));
        }
        if self.is_unclear {
            return diagnostic;
        }
        let lines = self.names.iter();
        let lines =
            lines.map(|(module, names)| format!("import std.{module}.{{{}}}", names.join(", ")));
        let lines: Vec<String> = lines.collect();
        let modules: Vec<String> = self
            .names
            .keys()
            .map(|name| format!("std.{name}"))
            .collect();
        match &modules[..] {
            [] => diagnostic.fix(FixStatus::Certain, "remove the import", line, ""),
            _ => {
                let title = format!("import from {}", list_of_names(modules.iter()));
                diagnostic.fix(FixStatus::Certain, title, item, lines.join("\n"))
            }
        }
    }
}

/// `Point` or `Point as Place`
fn written(name: &str, one: &ImportName) -> String {
    match one.alias {
        Some(alias) => format!("{name} as {}", alias.name),
        None => name.to_owned(),
    }
}

/// Where the library has a name.
fn note_of(name: &str, homes: &[Home]) -> Option<String> {
    Some(match homes {
        [] => return None,
        [Home::Prelude] => format!("`{name}` is known without an import"),
        [Home::Behind] => {
            let what = if name == "locale" {
                "context"
            } else {
                "service"
            };
            format!("`{name}` is a {what}, found behind `consume` and `needs`")
        }
        _ => {
            let modules = homes.iter().filter_map(|home| match home {
                Home::Module(module) => Some(format!("std.{module}")),
                _ => None,
            });
            let modules: Vec<String> = modules.collect();
            let modules = list_of_names(modules.iter());
            // `files` is a service, and a function of `std.markdown`.
            match homes.iter().find(|home| !matches!(home, Home::Module(_))) {
                Some(known) => {
                    format!("{}; another one is in {modules}", note_of(name, &[*known])?)
                }
                None => format!("`{name}` is in {modules}"),
            }
        }
    })
}

impl Checker<'_> {
    /// One name of `import std.ui.{…}`.
    pub(super) fn import_public(
        &mut self,
        module: ModuleId,
        one: &ImportName,
        target: PublicId,
        item: &Item,
    ) -> Def {
        let name = one.name;
        let of = self.publics[target].about.name;
        let inside = Inside::Public(target);
        let found = self.item_in(inside, name.name);
        if let Some(entry) = found.or_else(|| self.renamed_item(inside, name.name)) {
            if let Some(def) = self.definition_of(entry.def) {
                self.index.refer(name.span, def);
            }
            return entry.def;
        }
        if name.name == Symbol::EMPTY || !self.is_looked_at(module) {
            return Def::Error;
        }
        let path = self.path_of(inside);
        let mut diagnostic = Diagnostic::error(
            "import.unknown_item",
            name.span,
            format!("the module `{path}` has no item `{}`", name.name),
        );
        if let Some(now) = renamed(of, name.name.as_str()) {
            let known_as = match one.alias {
                Some(_) => now.to_owned(),
                None => format!("{now} as {}", name.name),
            };
            let title = format!("import `{now}`");
            self.report(diagnostic.note(format!("it is called `{now}` now")).fix(
                FixStatus::Certain,
                title,
                name.span,
                known_as,
            ));
            return Def::Error;
        }
        let homes = homes(name.name.as_str());
        let written = written(name.name.as_str(), one);
        let without = self.without_name(item, name.span);
        let into = match homes[..] {
            [Home::Module(module)] => Some(format!("std.{module}")),
            [Home::Prelude | Home::Behind] if one.alias.is_some() => {
                Some(format!("std.{EVERYTHING}"))
            }
            _ => None,
        };
        if let Some(note) = note_of(name.name.as_str(), &homes) {
            diagnostic = diagnostic.note(note);
        }
        diagnostic = match (into, &homes[..]) {
            (Some(into), _) => {
                let edits = match self.alone_in(item) {
                    // The whole line changes its module.
                    true => vec![Edit {
                        span: item.span,
                        text: format!("import {into}.{{{written}}}"),
                    }],
                    false => vec![without, self.add_import(module, &into, &written)],
                };
                let title = format!("import it from `{into}`");
                diagnostic.fix_edits(FixStatus::Certain, title, edits)
            }
            (None, homes) if homes.iter().any(|home| !matches!(home, Home::Module(_))) => {
                let title = format!("remove `{}` from the import", name.name);
                let status = match homes {
                    [_] => FixStatus::Certain,
                    _ => FixStatus::Likely,
                };
                diagnostic.fix_edits(status, title, vec![without])
            }
            _ => match self.imported_elsewhere(diagnostic.clone(), module, item, name) {
                Some(moved) => moved,
                None => self.with_similar_item(diagnostic, name, inside, item),
            },
        };
        self.report(diagnostic);
        // What it is, is known, so nothing follows from this.
        let known = homes.iter().find(|home| !matches!(home, Home::Module(_)));
        let entry = known.or(homes.first()).and_then(|home| match home {
            Home::Module(module) => {
                let of = self.public_called(module)?;
                self.item_in(Inside::Public(of), name.name)
            }
            Home::Prelude | Home::Behind => self.library_item(name.name.as_str()),
        });
        entry.map_or(Def::Error, |entry| entry.def)
    }

    /// What a module had under a name that is now called otherwise, as long as the old names are allowed.
    pub fn renamed_item(&self, inside: Inside, name: Symbol) -> Option<Entry> {
        let Inside::Public(of) = inside else {
            return None;
        };
        let now = renamed(self.publics[of].about.name, name.as_str());
        self.item_in(inside, Symbol::new(now.filter(|_| !self.is_strict())?))
    }

    /// What the public module that a file stands for has besides the items of this file.
    pub(super) fn beside_file(&self, file: ModuleId, name: Symbol) -> Option<Entry> {
        let file = &self.modules[file];
        let public = main_of(&file.path).filter(|_| file.is_std)?;
        self.item_in(Inside::Public(self.public_called(public)?), name)
    }

    /// Where the library has something that one of its modules doesn't, and how that is called now if it has another name.
    pub fn known_as_now(
        &self,
        inside: Inside,
        name: Symbol,
    ) -> Option<(String, Option<&'static str>)> {
        if let Inside::Public(of) = inside
            && let Some(now) = renamed(self.publics[of].about.name, name.as_str())
        {
            return Some((format!("it is called `{now}` now"), Some(now)));
        }
        Some((note_of(name.as_str(), &homes(name.as_str()))?, None))
    }

    /// Reports a path that begins with `std` and leads nowhere.
    pub(super) fn unknown_public(&mut self, item: &Item, import: &ast::Import, whole: Span) {
        let parts: Vec<&str> = import.path[1..]
            .iter()
            .map(|part| part.name.as_str())
            .collect();
        let line = self.whole_line(item.span);
        let places = Places::of(import.names.as_deref().unwrap_or_default());
        let [first, rest @ ..] = &parts[..] else {
            let diagnostic = match import.names {
                Some(_) => {
                    let message = "`std` has no names of its own";
                    let diagnostic = Diagnostic::error("import.unknown_item", whole, message);
                    places.added_to(diagnostic, item.span, line)
                }
                None => Diagnostic::error(
                    "import.unknown_module",
                    whole,
                    "`std` is all of the standard library, and has no names of its own",
                )
                .note(all_modules()),
            };
            return self.report(diagnostic);
        };
        let word = parts.join(".");
        let mut diagnostic = Diagnostic::error(
            "import.unknown_module",
            whole,
            format!("the standard library has no module `{word}`"),
        );
        if let Some(now) = formerly(&format!("{LIBRARY}.{word}")) {
            let diagnostic = to_public(diagnostic, now, whole);
            return self.report(diagnostic);
        }
        let path = |name: &str| format!("{LIBRARY}.{name}");
        if import.names.is_some() && !places.is_unclear {
            let diagnostic = places.added_to(diagnostic, item.span, line);
            return self.report(diagnostic);
        }
        // `import std.ui.Button` and `import std.Button`
        let last = parts[parts.len() - 1];
        let has_item = |name: &str| {
            let of = self.public_called(name).map(Inside::Public);
            of.is_some_and(|of| self.item_in(of, Symbol::new(last)).is_some())
        };
        let owner = match (rest, &homes(last)[..]) {
            _ if import.names.is_some() => None,
            ([_], _) if has_item(first) => Some(*first),
            ([], [Home::Module(module)]) => Some(*module),
            _ => None,
        };
        if let Some(owner) = owner {
            let owner = path(owner);
            let diagnostic = diagnostic.note(format!("`{last}` is in `{owner}`")).fix(
                FixStatus::Certain,
                format!("import it from `{owner}`"),
                whole,
                format!("{owner}.{{{last}}}"),
            );
            return self.report(diagnostic);
        }
        if !places.notes.is_empty() {
            diagnostic = diagnostic.note(places.notes.join(", "));
        }
        let near = || closest(&word, MODULES.iter().map(|module| module.name));
        let meant = meant_module(&word).or_else(near);
        if import.names.is_none() || meant.is_none() {
            diagnostic = diagnostic.note(all_modules());
        }
        if let Some(meant) = meant {
            let title = format!("import `{}`", path(meant));
            diagnostic = diagnostic.fix(FixStatus::Likely, title, whole, path(meant));
        }
        self.report(diagnostic);
    }

    /// What is meant by a path that leads to nothing in the program, if that is a module of the library. `Err` gives the message back.
    pub(super) fn meant_public(
        &self,
        item: &Item,
        import: &ast::Import,
        whole: Span,
        diagnostic: Diagnostic,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
        let text = self.text(whole);
        let places = Places::of(import.names.as_deref().unwrap_or_default());
        if let Some(now) = formerly(text) {
            return Ok(to_public(diagnostic, now, whole));
        }
        if module_called(text).is_some() {
            return Ok(match import.names {
                Some(_) => places.added_to(diagnostic, item.span, self.whole_line(item.span)),
                None => to_public(diagnostic, text, whole),
            });
        }
        let Some(meant) = meant_module(text) else {
            return Err(Box::new(diagnostic));
        };
        let title = format!("import `{LIBRARY}.{meant}`");
        let path = format!("{LIBRARY}.{meant}");
        if !places.notes.is_empty() {
            return Ok(diagnostic.note(places.notes.join(", ")).fix(
                FixStatus::Likely,
                title,
                whole,
                path,
            ));
        }
        Err(Box::new(diagnostic))
    }

    /// Whether the import binds only one name.
    fn alone_in(&self, item: &Item) -> bool {
        match &item.kind {
            ast::ItemKind::Import(import) => import.names.as_ref().is_none_or(|n| n.len() == 1),
            _ => false,
        }
    }
}

/// Says that a module of the library is meant, whose path is another one.
fn to_public(diagnostic: Diagnostic, name: &str, whole: Span) -> Diagnostic {
    let path = format!("{LIBRARY}.{name}");
    diagnostic
        .note(format!("the one of the library is `{path}`"))
        .fix(FixStatus::Certain, format!("import `{path}`"), whole, path)
}

/// `its modules are …`
fn all_modules() -> String {
    let names = MODULES.iter().map(|module| module.name);
    let names = names.filter(|name| *name != EVERYTHING);
    let paths: Vec<String> = names.map(|name| format!("{LIBRARY}.{name}")).collect();
    format!("its modules are {}", list_of_names(paths.iter()))
}
