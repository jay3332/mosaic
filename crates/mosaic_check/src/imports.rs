//! Imports: which module a path leads to, which of its names a file takes, and which it never uses.

use crate::checker::Checker;
use crate::collect::{ModuleTree, is_reserved};
use crate::decl::{Def, Entry, Imported, Inside, ModuleId};
use crate::library::{EVERYTHING, LIBRARY, formerly, imported_formerly};
use crate::project::PackageId;
use crate::tokens::BASE;
use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{self, Ident, Item, ItemKind};

mod public;

impl<'a> Checker<'a> {
    pub(crate) fn imports(&mut self, module: ModuleId, tree: &ModuleTree) {
        let ast = self.modules[module].ast;
        for item in &ast.items {
            if let ItemKind::Import(import) = &item.kind {
                self.import(module, item, import, tree);
            }
        }
    }

    pub(crate) fn import(
        &mut self,
        module: ModuleId,
        item: &'a Item,
        import: &'a ast::Import,
        tree: &ModuleTree,
    ) {
        let (Some(first), Some(last)) = (import.path.first(), import.path.last()) else {
            return;
        };
        let whole = first.span.to(last.span);
        let found = self.find_module(module, &import.path, tree);
        let target = match found {
            Some(Inside::Module(id)) if id == module => {
                let mut diagnostic = Diagnostic::error(
                    "import.unknown_module",
                    whole,
                    "a module can't import itself",
                );
                // It has the name that one of the library had before.
                if self.is_strict() {
                    diagnostic = match self.meant_public(item, import, whole, diagnostic) {
                        Ok(done) => done,
                        Err(diagnostic) => *diagnostic,
                    };
                }
                self.report(diagnostic);
                None
            }
            Some(inside) => {
                if let Some(to) = self.definition_of(inside.def()) {
                    self.index.refer(last.span, to);
                }
                Some(inside)
            }
            None => {
                // Of what others import, only what matters is there.
                if self.is_looked_at(module) && !self.is_unreadable(module, &import.path) {
                    self.unknown_module(module, item, import, whole, tree);
                }
                None
            }
        };
        let Some(names) = &import.names else {
            let def = target.map_or(Def::Error, Inside::def);
            self.bind_import(module, *last, last.span, (def, target), item, true);
            return;
        };
        for one in names {
            let bound = one.alias.unwrap_or(one.name);
            let def = match target {
                Some(Inside::Module(target)) => {
                    self.import_item(module, one.name, target, item, names.len())
                }
                Some(Inside::Public(target)) => self.import_public(module, one, target, item),
                None => Def::Error,
            };
            let span = one
                .alias
                .map_or(one.name.span, |a| one.name.span.to(a.span));
            self.bind_import(module, bound, span, (def, target), item, names.len() == 1);
        }
    }

    /// The module that a path leads to: one of the library if it begins with `std`, or else one of the package, or else one of a dependency.
    pub(crate) fn find_module(
        &self,
        from: ModuleId,
        path: &[Ident],
        tree: &ModuleTree,
    ) -> Option<Inside> {
        let package = self.modules[from].package;
        let first = path[0].name;
        let parts: Vec<&str> = path.iter().map(|part| part.name.as_str()).collect();
        if first == LIBRARY && !self.has_own_std(from, tree) {
            let public = || match parts[1..] {
                [name] => self.public_called(name).map(Inside::Public),
                _ => None,
            };
            return self.former(&parts).or_else(public);
        }
        let find = |package: PackageId, path: &[&str]| {
            let path = path.join(".");
            let id = *tree.paths.get(&(package, Symbol::new(&path)))?;
            (self.modules[id].path == path).then_some(id)
        };
        // What a module has itself, it can only want from somewhere else.
        let mut itself = None;
        if tree.tops.contains(&(package, first)) {
            let found = find(package, &parts);
            if found != Some(from) {
                return found.map(Inside::Module);
            }
            itself = found;
        }
        let dependencies = &self.project.packages[package].dependencies;
        if let Some((_, on)) = dependencies
            .iter()
            .find(|(name, _)| *name == first.as_str())
        {
            let inside = if parts.len() == 1 {
                &parts[..]
            } else {
                &parts[1..]
            };
            return find(*on, inside).map(Inside::Module);
        }
        self.former(&parts).or(itself.map(Inside::Module))
    }

    /// Whether `std` is a folder or a dependency of the program, which comes first as long as files know the whole library.
    fn has_own_std(&self, module: ModuleId, tree: &ModuleTree) -> bool {
        let package = self.modules[module].package;
        let mut dependencies = self.project.packages[package].dependencies.iter();
        let is_there = tree.tops.contains(&(package, Symbol::new(LIBRARY)))
            || dependencies.any(|(name, _)| name == LIBRARY);
        is_there && !self.is_strict()
    }

    /// The file of the library that a path meant before there were public modules, as long as that is allowed.
    fn former(&self, path: &[&str]) -> Option<Inside> {
        let public = formerly(&path.join(".")).filter(|_| !self.is_strict())?;
        // It is as old as the public modules, so it has always brought all that is in it.
        if public == "num" {
            return None;
        }
        let file = self.publics[self.public_called(public)?].about.main();
        let mut modules = self.modules.iter_enumerated();
        let (id, _) = modules.find(|(_, module)| module.is_std && module.path == file)?;
        Some(Inside::Module(id))
    }

    /// Whether an import is from a file that isn't text.
    fn is_unreadable(&self, from: ModuleId, path: &[Ident]) -> bool {
        let own = self.modules[from].package;
        let parts: Vec<&str> = path.iter().map(|part| part.name.as_str()).collect();
        let dependencies = &self.project.packages[own].dependencies;
        let on = dependencies.iter().find(|(name, _)| name == parts[0]);
        let inside = if parts.len() == 1 {
            &parts[..]
        } else {
            &parts[1..]
        };
        self.project.unreadable().any(|(package, module)| {
            package == own && module == parts.join(".")
                || on.is_some_and(|(_, on)| package == *on && module == inside.join("."))
        })
    }

    fn unknown_module(
        &mut self,
        module: ModuleId,
        item: &Item,
        import: &ast::Import,
        whole: Span,
        tree: &ModuleTree,
    ) {
        let text = self.text(whole).to_string();
        let package = self.modules[module].package;
        if import.path[0].name == LIBRARY && self.is_strict() {
            self.unknown_public(item, import, whole);
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "import.unknown_module",
            whole,
            format!("there is no module `{text}`"),
        );
        // `import cards.TrackRow` for an item of `cards`.
        let (last, before) = import.path.split_last().expect("not empty");
        if import.names.is_none()
            && !before.is_empty()
            && let Some(owner) = self.find_module(module, before, tree)
            && let Some(entry) = self.names_in(owner).get(&last.name)
            && entry.exported
        {
            let owner = match owner {
                Inside::Module(id) => self.modules[id].path.clone(),
                Inside::Public(_) => self.path_of(owner),
            };
            let dot = Span::new(
                last.span.file,
                before[before.len() - 1].span.end,
                last.span.end,
            );
            self.report(
                diagnostic
                    .note(format!(
                        "`{}` is an item of the module `{owner}`",
                        last.name
                    ))
                    .fix(
                        FixStatus::Certain,
                        format!("import the item `{}`", last.name),
                        dot,
                        format!(".{{{}}}", last.name),
                    ),
            );
            return;
        }
        let mut is_folder = false;
        if tree.tops.contains(&(package, import.path[0].name)) {
            let folder = format!("{}.", import.path[0].name);
            let inside = self.modules.iter().filter(|m| m.package == package);
            let mut inside: Vec<&str> = inside
                .filter(|m| m.path.starts_with(&folder))
                .map(|m| m.path.as_str())
                .collect();
            inside.sort_unstable();
            inside.truncate(5);
            is_folder = text == import.path[0].name.as_str() && !inside.is_empty();
            if is_folder {
                diagnostic = diagnostic.note(format!(
                    "`{text}` is a folder with the modules {}",
                    crate::text::list_of_names(inside.iter())
                ));
            }
        }
        let first = import.path[0].name;
        if first == LIBRARY && !tree.tops.contains(&(package, first)) {
            self.report(diagnostic.note(format!(
                "of the standard library only {} are imported; everything else is known without an import",
                crate::text::list_of_names(imported_formerly())
            )));
            return;
        }
        if !is_folder && self.is_strict() {
            diagnostic = match self.meant_public(item, import, whole, diagnostic) {
                Ok(done) => return self.report(done),
                Err(diagnostic) => *diagnostic,
            };
        }
        let paths = self
            .modules
            .iter()
            .filter(|m| m.package == package && m.path != self.modules[module].path);
        let dependencies = self.project.packages[package].dependencies.iter();
        let known = paths
            .map(|m| m.path.as_str())
            .chain(dependencies.map(|(name, _)| name.as_str()));
        // A module that has moved keeps its last name.
        let last_name = last.name.as_str();
        let moved: Vec<&str> = known
            .clone()
            .filter(|path| path.rsplit('.').next() == Some(last_name))
            .collect();
        let better = match moved[..] {
            [one] => Some(one),
            _ => mosaic_base::diagnostic::closest(&text, known),
        };
        if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("import `{better}`"),
                whole,
                better.to_string(),
            );
        } else if is_folder {
            // That says it.
        } else if self.modules[module].is_std || import.path.len() > 1 {
            diagnostic = diagnostic.note("a path leads from the source root of the package to a file: `cards.track_row` is `cards/track_row.mos`");
        } else {
            diagnostic = diagnostic.note(match self.is_strict() {
                true => "other packages are listed under `[dependencies]` in mosaic.toml, and the modules of the standard library begin with `std`",
                false => "other packages are listed under `[dependencies]` in mosaic.toml; most of the standard library needs no import",
            });
        }
        self.report(diagnostic);
    }

    /// One name of `import a.{…}`.
    fn import_item(
        &mut self,
        module: ModuleId,
        name: Ident,
        target: ModuleId,
        item: &Item,
        count: usize,
    ) -> Def {
        let path = self.path_of(Inside::Module(target));
        if let Some(entry) = self.modules[target].names.get(&name.name).copied()
            && entry.import.is_none()
        {
            if entry.exported {
                if let Some(def) = self.definition_of(entry.def) {
                    self.index.refer(name.span, def);
                }
            } else {
                self.not_exported(name, target, entry);
            }
            return entry.def;
        }
        if let Some(entry) = self.beside_file(target, name.name) {
            return entry.def;
        }
        let mut diagnostic = Diagnostic::error(
            "import.unknown_item",
            name.span,
            format!("the module `{path}` has no item `{}`", name.name),
        );
        let inner = format!("{path}.{}", name.name);
        let package = self.modules[target].package;
        let is_module = self
            .modules
            .iter()
            .any(|m| m.package == package && m.path == inner);
        if is_module && count == 1 && package == self.modules[module].package {
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                format!("import the module `{inner}`"),
                item.span,
                format!("import {inner}"),
            );
        } else if let Some(moved) = self.imported_elsewhere(diagnostic.clone(), module, item, name)
        {
            diagnostic = moved;
        } else {
            diagnostic = self.with_similar_item(diagnostic, name, Inside::Module(target), item);
        }
        self.report(diagnostic);
        Def::Error
    }

    /// Adds to an error about an import that something with a similar name could be meant.
    fn with_similar_item(
        &self,
        diagnostic: Diagnostic,
        name: Ident,
        target: Inside,
        item: &Item,
    ) -> Diagnostic {
        // What the same line imports already isn't meant.
        let written = match &item.kind {
            ItemKind::Import(import) => import.names.as_deref().unwrap_or_default(),
            _ => &[],
        };
        let mut names = self.exported_names(target);
        names.retain(|name| !written.iter().any(|one| one.name.name == *name));
        match crate::text::similar(name.name.as_str(), names) {
            Some(better) => {
                let title = format!("import `{better}`");
                diagnostic.fix(FixStatus::Likely, title, name.span, better)
            }
            None => diagnostic,
        }
    }

    /// Reports the use of an item that its module keeps to itself.
    pub fn not_exported(&mut self, name: Ident, target: ModuleId, entry: Entry) {
        let path = self.path_of(Inside::Module(target));
        let mut diagnostic = Diagnostic::error(
            "import.not_exported",
            name.span,
            format!("`{}` isn't exported by the module `{path}`", name.name),
        )
        .label(entry.span, "declared here");
        let items = &self.modules[target].ast.items;
        let item = items.iter().find(|i| {
            i.span.file == entry.span.file
                && i.span.start <= entry.span.start
                && entry.span.end <= i.span.end
        });
        // The files of other packages are changed by those who write them.
        let from = self.modules.iter().find(|m| m.file == name.span.file);
        let is_own = from.is_some_and(|m| m.package == self.modules[target].package);
        if let Some(item) = item
            && is_own
        {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("export `{}`", name.name),
                item.span.at_start(),
                "export ",
            );
        }
        self.report(diagnostic);
    }

    /// Whether an import only says what a name means anyway, as `import std.num.{float2}` does without the small prelude.
    fn is_built_in(&self, name: Symbol, def: Def, from: Option<Inside>) -> bool {
        let Some(Inside::Public(from)) = from else {
            return false;
        };
        let itself = self.publics[from].names.get(&name);
        !self.is_strict()
            && is_reserved(name, false)
            && itself.is_some_and(|entry| entry.def == def)
    }

    fn bind_import(
        &mut self,
        module: ModuleId,
        name: Ident,
        span: Span,
        (def, from): (Def, Option<Inside>),
        item: &Item,
        alone: bool,
    ) {
        if self.is_built_in(name.name, def, from) || self.check_reserved(name) {
            return;
        }
        let place = self.modules[module].imports.len() as u32;
        self.modules[module].imports.push(Imported {
            name: name.name,
            span,
            from,
            item: item.span,
            alone,
            // What couldn't be found was reported already.
            used: def == Def::Error,
        });
        let entry = Entry {
            def,
            exported: false,
            span: name.span,
            import: Some(place),
        };
        let names = &mut self.modules[module].names;
        if let Some(old) = names.get(&name.name).copied() {
            if old.def == def && old.import.is_some() {
                let mut diagnostic = Diagnostic::warning(
                    "import.unused",
                    span,
                    format!("`{}` is imported twice", name.name),
                )
                .label(old.span, "the first time here");
                if alone {
                    let line = self.whole_line(item.span);
                    diagnostic = diagnostic.fix(FixStatus::Certain, "remove this import", line, "");
                }
                self.modules[module].imports[place as usize].used = true;
                self.report(diagnostic);
                return;
            }
            self.report(
                Diagnostic::error(
                    "name.duplicate",
                    name.span,
                    format!(
                        "this module already has something with the name `{}`",
                        name.name
                    ),
                )
                .label(old.span, "the first one is here")
                .note(format!(
                    "`as` gives an imported item another name: `{} as other`",
                    name.name
                )),
            );
            return;
        }
        names.insert(name.name, entry);
    }

    /// The change that takes a name out of the braces of an import, with its comma, or the whole import if there is no other.
    pub fn without_name(&self, item: &Item, name: Span) -> Edit {
        let line = Edit {
            span: self.whole_line(item.span),
            text: String::new(),
        };
        let ItemKind::Import(import) = &item.kind else {
            return line;
        };
        let names = import.names.as_deref().unwrap_or_default();
        let span = |i: usize| {
            let one = names.get(i)?;
            Some(one.name.span.to(one.alias.unwrap_or(one.name).span))
        };
        let at = names.iter().position(|one| one.name.span == name);
        let Some((at, own)) = at.and_then(|at| Some((at, span(at)?))) else {
            return line;
        };
        // With the comma after it, or the one before the last name.
        let span = match (span(at + 1), at.checked_sub(1).and_then(span)) {
            (Some(next), _) => Span::new(own.file, own.start, next.start),
            (None, Some(before)) => Span::new(own.file, before.end, own.end),
            (None, None) => return line,
        };
        Edit {
            span,
            text: String::new(),
        }
    }

    /// A span with the line break after it, for something that takes whole lines.
    pub fn whole_line(&self, span: Span) -> Span {
        let text = &self.project.sources.file(span.file).text;
        let rest = &text[span.end as usize..];
        let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\r']).len();
        let end = if rest[blank..].starts_with('\n') {
            blank + 1
        } else {
            0
        };
        Span::new(span.file, span.start, span.end + end as u32)
    }

    /// Reports imports that nothing uses. Everything has been checked by now, except for what waits in the library.
    pub fn unused_imports(&mut self) {
        let mut found = Vec::new();
        for (id, module) in self.modules.iter_enumerated() {
            if self.is_known_right(id) {
                continue;
            }
            let for_tokens = self.import_for_tokens(id);
            let is_used = |i: usize| {
                let import = &module.imports[i];
                let is_known = self.why_known_anyway(id, import).is_some();
                import.used && !is_known || for_tokens == Some(i)
            };
            for (i, import) in module.imports.iter().enumerate() {
                let is_base = import.name == BASE;
                if is_used(i) && (import.used || is_base) {
                    continue;
                }
                let mut diagnostic = Diagnostic::warning(
                    "import.unused",
                    import.span,
                    match self.why_known_anyway(id, import) {
                        Some(why) => format!("`{}` is {why}", import.name),
                        None if is_used(i) => {
                            format!("`{}` isn't used, but tokens of `std.ui` are", import.name)
                        }
                        None => format!("nothing in this module uses `{}`", import.name),
                    },
                );
                // When a whole `{…}` is unused, one fix removes it all.
                let others = module.imports.iter().enumerate();
                let others = others.filter(|(_, other)| other.item == import.item);
                let all_unused = others.map(|(other, _)| other).all(|other| !is_used(other));
                if is_used(i) {
                    let (at, new) = match import.span == import.item || !self.has_braces(import) {
                        true => (import.item, format!("import std.ui.{{{BASE}}}")),
                        false => (import.span, BASE.to_owned()),
                    };
                    let title = format!("import `{BASE}`, the theme with these tokens");
                    diagnostic = diagnostic.fix(FixStatus::Certain, title, at, new);
                } else if import.alone || all_unused {
                    let line = self.whole_line(import.item);
                    diagnostic = diagnostic.fix(FixStatus::Certain, "remove the import", line, "");
                } else {
                    // The comma after the name goes with it, or the one before the last name.
                    let next = module.imports.get(i + 1).filter(|n| n.item == import.item);
                    let before = i
                        .checked_sub(1)
                        .and_then(|p| module.imports.get(p))
                        .filter(|p| p.item == import.item);
                    let span = match (next, before) {
                        (Some(next), _) => {
                            Span::new(import.span.file, import.span.start, next.span.start)
                        }
                        (None, Some(before)) => {
                            Span::new(import.span.file, before.span.end, import.span.end)
                        }
                        (None, None) => import.span,
                    };
                    diagnostic = diagnostic.fix(
                        FixStatus::Certain,
                        format!("remove `{}` from the import", import.name),
                        span,
                        "",
                    );
                }
                found.push(diagnostic);
            }
        }
        self.diagnostics.extend(found);
    }

    /// Whether names in braces are imported, and not the module itself.
    fn has_braces(&self, import: &Imported) -> bool {
        self.text(import.item).ends_with('}')
    }

    /// Why an import changes nothing, if its name means the same without it.
    fn why_known_anyway(&self, module: ModuleId, import: &Imported) -> Option<&'static str> {
        let Some(Inside::Public(from)) = import.from else {
            return None;
        };
        let def = self.modules[module].names.get(&import.name)?.def;
        let is_it = |entry: &Entry| entry.def == def;
        match self.publics[from].about.name {
            EVERYTHING if self.prelude.get(&import.name).is_some_and(is_it) => {
                Some("known without an import")
            }
            EVERYTHING if self.behind_words.get(&import.name).is_some_and(is_it) => {
                Some("found behind `consume` and `needs` without an import")
            }
            _ => None,
        }
    }

    /// The import through which a module knows the tokens of `Base` that it uses, if nothing else about it is used: the one of `Base` itself,
    /// or else the first one from its module.
    fn import_for_tokens(&self, module: ModuleId) -> Option<usize> {
        if !self.tokens.through_import.contains(&module) {
            return None;
        }
        let is_of_ui =
            |import: &Imported| matches!(import.from, Some(Inside::Public(from)) if from.is_ui());
        let imports = self.modules[module].imports.iter().enumerate();
        let mut of_ui = imports.filter(|(_, import)| is_of_ui(import));
        if of_ui.clone().any(|(_, import)| import.used) {
            return None;
        }
        let first = of_ui.clone().next();
        let base = of_ui.find(|(_, import)| import.name == BASE);
        base.or(first).map(|(i, _)| i)
    }
}
