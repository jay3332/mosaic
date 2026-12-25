//! Names that nothing has: what was most likely meant.

use std::hash::Hash;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::ViewKind;
use mosaic_syntax::ast::{self, Ident, ItemKind};

use crate::checker::Checker;
use crate::decl::{Def, Entry, ModuleId};
use crate::hash::Map;
use crate::index::DefinitionId;
use crate::library::{Reach, reach};
use crate::suggest::{Foreign, ONLY_CALLED, Use, foreign};
use crate::text::{is_inside, list_of_names, similar};
use crate::types::Wanted;

impl Wanted {
    /// Whether a declaration can stand where this is wanted.
    pub fn accepts(self, def: Def) -> bool {
        match self {
            Self::Type => matches!(def, Def::Type(_)),
            Self::Trait => matches!(def, Def::Trait(_)),
            Self::Need => matches!(def, Def::Service(_) | Def::Context(_)),
            Self::Used => matches!(def, Def::Other(_)),
            Self::Value => !matches!(def, Def::Error | Def::Trait(_)),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Trait => "trait",
            Self::Need => "service or context",
            Self::Used => "template",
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

/// For a name in a text that nothing has.
const SIGN: &str = "`$` puts a value into a text, and the character itself is written `\\$`";

impl<'a> Checker<'a> {
    /// Reports a name that isn't known in a module. `locals` are names that are known at this place besides those of the
    /// module, and `holds` is the kind of the views around it, if it can be one of them.
    pub fn unknown_name(
        &mut self,
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
        locals: &[Symbol],
        holds: Option<ViewKind>,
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
        if matches!(wanted, Wanted::Type) && self.undeclared_parameter(name, module) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("there is no {} `{text}` here", wanted.what()),
        );

        let (found, hidden) = self.elsewhere(name.name, module, wanted);
        let is_elsewhere = !found.is_empty() || hidden.is_some();
        if is_elsewhere && !self.reports_import(module, name) {
            return;
        }
        diagnostic = match self.with_import(diagnostic, name.name, module, found, hidden) {
            Ok(done) => return self.report(done),
            Err(diagnostic) => *diagnostic,
        };

        if let Some(path) = self.module_called(name.name, module)
            && self.text(Span::new(name.span.file, name.span.end, name.span.end + 1)) == "."
        {
            if !self.reports_import(module, name) {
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

        if let Some((path, _, status)) = self.not_imported(name, module, wanted, holds) {
            if !self.reports_import(module, name) {
                return;
            }
            let edit = self.add_import(module, path, text);
            let note = format!("the module `{path}` of the library exports it");
            let title = format!("import it from `{path}`");
            self.report(diagnostic.note(note).fix_edits(status, title, vec![edit]));
            return;
        }

        let used = match wanted {
            Wanted::Type | Wanted::Trait => Use::Type,
            Wanted::Need | Wanted::Used => Use::Value,
            Wanted::Value if self.is_like_view(name.span) => Use::Component,
            Wanted::Value => Use::Value,
        };
        // `int32.max` and `f32(x)`
        let next = self.text(Span::new(name.span.file, name.span.end, name.span.end + 2));
        let is_shown = next.trim_start().starts_with(['(', '{']);
        let number = foreign(text, Use::Type).filter(|f| {
            let is_number = ["int", "uint", "float"]
                .iter()
                .any(|n| f.write.starts_with(n));
            wanted == Wanted::Value && is_number && f.fix.is_some()
        });
        // `div { … }` is meant as a component, and `toggle()` rather not as `Toggle`.
        let is_meant = |foreign: &&Foreign| {
            let is_component = foreign.write.starts_with(char::is_uppercase);
            wanted != Wanted::Value
                || !is_component
                || text.starts_with(char::is_uppercase)
                || is_shown && is_tag(text)
        };
        let is_called = next.starts_with('(');
        let known = foreign(text, used)
            .filter(is_meant)
            .filter(|_| is_called || !ONLY_CALLED.contains(&text));
        let known = match next.chars().next() {
            Some('.') => number.or(known),
            Some('(') => known.or(number),
            _ => known,
        };
        if let Some(foreign) = known {
            if !foreign.hint.is_empty() {
                diagnostic = diagnostic.note(foreign.hint);
            }
            if let Some(status) = foreign.fix {
                let title = format!("use `{}`", foreign.write);
                let edits = self.renamed(name.span, foreign.write);
                diagnostic = diagnostic.fix_edits(status, title, edits);
            } else if !foreign.write.is_empty() && foreign.hint.is_empty() {
                diagnostic = diagnostic.note(format!("it is `{}` in Mosaic", foreign.write));
            }
            self.report(diagnostic);
            return;
        }

        // A type by itself is no value.
        let is_type_fine = wanted != Wanted::Value || matches!(next, "(" | "." | "<");
        let is_wanted =
            |def: Def| wanted.accepts(def) && (is_type_fine || !matches!(def, Def::Type(_)));
        let file = &self.project.sources.file(name.span.file).text;
        let before = &file[..name.span.start as usize];
        let is_in_text = before.ends_with('$') || before.ends_with("${");
        if is_in_text && text.len() > 1 && !text.contains(char::is_lowercase) {
            // `"echo $HOME"`: nothing in Mosaic is written like this.
            let sign = before.trim_end_matches('{').len() as u32 - 1;
            let at = Span::new(name.span.file, sign, sign);
            diagnostic = diagnostic.fix(FixStatus::Likely, "keep it as text", at, "\\");
            self.report(diagnostic.note(SIGN));
            return;
        }

        // Neither is a component, for a name that is written as one of a value.
        let after = &file[name.span.end as usize..];
        let is_alone = matches!(wanted, Wanted::Value)
            && text.starts_with(char::is_lowercase)
            && !after.starts_with(['(', '{', '.', '<'])
            && !after.starts_with(" {");
        let accepted = |names: &Map<Symbol, Entry>| {
            let names = names.iter().filter(|(_, e)| is_wanted(e.def));
            let names = names.map(|(n, _)| n.as_str());
            let names = names.filter(|n| !is_alone || !n.starts_with(char::is_uppercase));
            names.collect::<Vec<_>>()
        };
        let mut own = accepted(&self.modules[module].names);
        own.extend(locals.iter().map(|n| n.as_str()));
        let own = similar(text, own);
        let common = similar(text, accepted(&self.prelude));
        // What this file has itself is meant, unless a name of the library only differs in upper and lower case.
        let better = common
            .filter(|c| c.eq_ignore_ascii_case(text))
            .or(own)
            .or(common);
        if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if is_in_text {
            diagnostic = diagnostic.note(SIGN);
        }
        self.report(diagnostic);
    }

    /// Whether this is the place to report that a module needs an import for a name. It cures every other place too.
    pub fn reports_import(&mut self, module: ModuleId, name: Ident) -> bool {
        let import = (module, name.name);
        is_place_for(import, name.span, &mut self.reported, &self.diagnostics)
    }

    /// Whether a name is written as a view is: with `(…)` or `{ … }` behind it, at the beginning of a statement or of
    /// what is behind a `=>`.
    fn is_like_view(&self, name: Span) -> bool {
        let text = &self.project.sources.file(name.file).text;
        let after = &text[name.end as usize..];
        let before = &text[..name.start as usize];
        let line = before.trim_end_matches([' ', '\t']);
        (after.starts_with(['(', '{']) || after.starts_with(" {"))
            && (line.is_empty() || line.ends_with(['\n', '{', '}', ';']) || line.ends_with("=>"))
    }

    /// Adds to an error about a name what other modules have with this name. `Err` gives it back if there is nothing.
    fn with_import(
        &self,
        mut diagnostic: Diagnostic,
        name: Symbol,
        module: ModuleId,
        found: Vec<Exported>,
        hidden: Option<(String, Span)>,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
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
            let edit = self.add_import(module, &first.path, name.as_str());
            let title = format!("import it from `{}`", first.path);
            return Ok(diagnostic.fix_edits(status, title, vec![edit]));
        }
        let Some((path, span)) = hidden else {
            return Err(Box::new(diagnostic));
        };
        Ok(diagnostic.label(span, "declared here").note(format!(
            "the module `{path}` has it, but doesn't `export` it"
        )))
    }

    /// Adds the import that is missing for something after `use`, as [`Checker::with_import`] does for other names.
    pub fn with_import_of_used(
        &self,
        diagnostic: Diagnostic,
        name: Symbol,
        module: ModuleId,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
        let (found, hidden) = self.elsewhere(name, module, Wanted::Used);
        self.with_import(diagnostic, name, module, found, hidden)
    }

    /// The changes after which a module knows something by its name: none if it knows it already. `None` if an import
    /// isn't enough for that.
    pub fn reach(&self, module: ModuleId, name: Symbol, what: DefinitionId) -> Option<Vec<Edit>> {
        let is_it = |entry: &Entry| self.definition_of(entry.def) == Some(what);
        let known = self.modules[module].names.get(&name);
        if let Some(known) = known.or_else(|| self.prelude.get(&name)) {
            return is_it(known).then(Vec::new);
        }
        let (found, _) = self.elsewhere(name, module, Wanted::Value);
        let from = found
            .iter()
            .find(|e| self.modules[e.module].names.get(&name).is_some_and(is_it))?;
        Some(vec![self.add_import(module, &from.path, name.as_str())])
    }

    /// The edits that give something at a place the name that it has here.
    pub(crate) fn renamed(&self, name: Span, write: &str) -> Vec<Edit> {
        let mut edits = vec![Edit {
            span: name,
            text: write.to_string(),
        }];
        // `rgba(0, 0, 0, 0.5)` and `.opacity(0.5)`: how much of a color is seen is a percentage here.
        let count = match write {
            "rgb" => 4,
            "faded" => 1,
            _ => return edits,
        };
        let text = &self.project.sources.file(name.file).text;
        let args = text[name.end as usize..].strip_prefix('(');
        let Some((args, _)) = args.and_then(|rest| rest.split_once(')')) else {
            return edits;
        };
        let last = args.rsplit(',').next().unwrap_or(args).trim_start();
        let is_number = last.starts_with(|c: char| c.is_ascii_digit());
        if args.split(',').count() == count
            && is_number
            && let Ok(share) = last.trim_end().parse::<f64>()
            && (0.0..=1.0).contains(&share)
        {
            let end = name.end + 1 + args.len() as u32;
            let start = end - last.len() as u32;
            edits.push(Edit {
                span: Span::new(name.file, start, start + last.trim_end().len() as u32),
                text: format!("{}%", (share * 1e6).round() / 1e4),
            });
        }
        edits
    }

    /// Reports a name such as `T` that is meant as a type parameter, once for the item that should declare it.
    fn undeclared_parameter(&mut self, name: Ident, module: ModuleId) -> bool {
        let text = name.name.as_str();
        let mut chars = text.chars();
        if !chars.next().is_some_and(|c| c.is_ascii_uppercase())
            || !chars.all(|c| c.is_ascii_digit())
        {
            return false;
        }
        let file = self.modules[module].file;
        let items = &self.project.parsed(file).module.items;
        let Some(item) = items.iter().find(|i| is_inside(name.span, i.span)) else {
            return false;
        };
        let in_func = |funcs: Vec<&'a ast::Func>| {
            let func = funcs.into_iter().find(|f| is_inside(name.span, f.span))?;
            Some((func.span, &func.generics, func.name.span.end))
        };
        let funcs = |members: &'a [ast::TypeMember]| {
            let funcs = members.iter().filter_map(|m| match m {
                ast::TypeMember::Func(func) => Some(func),
                _ => None,
            });
            funcs.collect()
        };
        // Where the parameters are, or could be.
        let place = match &item.kind {
            ast::ItemKind::Func(func) => in_func(vec![func]),
            ast::ItemKind::Struct(of) => Some((item.span, &of.generics, of.name.span.end)),
            ast::ItemKind::Enum(of) => Some((item.span, &of.generics, of.name.span.end)),
            ast::ItemKind::Alias(of) => Some((item.span, &of.generics, of.name.span.end)),
            ast::ItemKind::Trait(of) => in_func(of.funcs.iter().collect()),
            ast::ItemKind::Extend(extend) => {
                let ty = self.text(extend.ty.span);
                let words = ty.split(|c: char| !c.is_alphanumeric() && c != '_');
                if words.into_iter().any(|word| word == text) {
                    let before =
                        &self.project.sources.file(file).text[..extend.ty.span.start as usize];
                    let end = before.trim_end().len() as u32;
                    Some((item.span, &extend.generics, end))
                } else {
                    in_func(funcs(&extend.members))
                }
            }
            _ => None,
        };
        let Some((owner, generics, end)) = place else {
            return false;
        };
        let param = (owner, name.name);
        if !is_place_for(param, name.span, &mut self.undeclared, &self.diagnostics) {
            return true;
        }
        let (at, new) = match generics.last() {
            Some(last) => (
                last.bounds.last().map_or(last.name.span, |b| b.span).end,
                format!(", {text}"),
            ),
            None => (end, format!("<{text}>")),
        };
        self.report(
            Diagnostic::error(
                "name.unknown",
                name.span,
                format!("there is no type `{text}` here, and nothing declares a type parameter with this name"),
            )
            .fix(
                FixStatus::Likely,
                format!("declare the type parameter `{text}`"),
                Span::new(file, at, at),
                new,
            ),
        );
        true
    }

    /// What a name means that lacks nothing but an import from the library, how that is imported, and whether it is certainly meant.
    /// Who forgets the import of something certain means it, and is told so. Only among flat views, a name that other toolkits have
    /// for one of them isn't ours.
    pub fn not_imported(
        &self,
        name: Ident,
        from: ModuleId,
        wanted: Wanted,
        holds: Option<ViewKind>,
    ) -> Option<(&'static str, Def, FixStatus)> {
        let after = &self.project.sources.file(name.span.file).text[name.span.end as usize..];
        let is_called = after.starts_with(['(', '{']) || after.starts_with(" {");
        if !is_called && !name.name.as_str().starts_with(char::is_uppercase) {
            return None;
        }
        let (own, hidden) = self.elsewhere(name.name, from, wanted);
        let is_flat = holds == Some(ViewKind::Flat) && is_view_elsewhere(name.name);
        if is_flat || !own.is_empty() || hidden.is_some() {
            return None;
        }
        self.modules.iter().find_map(|module| {
            let Reach::Import(path) = reach(&module.path) else {
                return None;
            };
            let entry = module.names.get(&name.name).filter(|_| module.is_std)?;
            let is_meant = entry.exported
                && entry.import.is_none()
                && wanted.accepts(entry.def)
                && !self.has_own(path, from);
            // Many programs have an `Item` of their own. Nobody calls something else `Markdown`, and a `Material` belongs to things in space.
            let status = match entry.def {
                Def::Other(_) => FixStatus::Certain,
                _ if path == "scene3d" => FixStatus::Certain,
                _ => FixStatus::Likely,
            };
            is_meant.then_some((path, entry.def, status))
        })
    }

    /// Whether the package has a module of its own with the name of one of the library, which an import would find first.
    fn has_own(&self, path: &str, from: ModuleId) -> bool {
        let package = self.modules[from].package;
        let mut modules = self.modules.iter_enumerated();
        modules.any(|(id, m)| id != from && m.package == package && m.path == path)
    }

    /// How a module is imported whose last name is this one.
    fn module_called(&self, name: Symbol, from: ModuleId) -> Option<String> {
        let paths = self.modules.iter_enumerated().filter_map(|(id, module)| {
            let last = module.path.rsplit('.').next();
            let matches = id != from && !module.is_std && last == Some(name.as_str());
            matches.then(|| self.path_from(id, from)).flatten()
        });
        let own = paths.min_by_key(|path| (path.len(), path.clone()));
        own.or_else(|| {
            let mut library = self.modules.iter().filter(|module| module.is_std);
            library
                .any(|module| reach(&module.path) == Reach::Import(name.as_str()))
                .then(|| name.as_str().to_owned())
        })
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

    /// Whether another module has something with this name, so that an import could be missing.
    pub fn is_elsewhere(&self, name: Symbol, from: ModuleId) -> bool {
        let (found, hidden) = self.elsewhere(name, from, Wanted::Value);
        !found.is_empty() || hidden.is_some()
    }

    /// What other modules of the same package export under a name, with their paths.
    pub fn same_name_in_package(&self, name: Symbol, from: ModuleId) -> Vec<(Def, String)> {
        let package = self.modules[from].package;
        let (found, _) = self.elsewhere(name, from, Wanted::Value);
        let own = found.into_iter().filter_map(|exported| {
            let module = &self.modules[exported.module];
            let entry = module.names.get(&name)?;
            (module.package == package).then_some((entry.def, exported.path))
        });
        own.collect()
    }

    /// The service or context with this name that a module could import.
    pub fn need_elsewhere(&self, name: Symbol, from: ModuleId) -> Option<Def> {
        let (found, _) = self.elsewhere(name, from, Wanted::Need);
        let first = found.first()?;
        self.modules[first.module]
            .names
            .get(&name)
            .map(|entry| entry.def)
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

    /// Adds to the message about an import which module has a name, if the module that is written hasn't.
    pub fn imported_elsewhere(
        &self,
        diagnostic: Diagnostic,
        module: ModuleId,
        item: &ast::Item,
        name: Ident,
    ) -> Option<Diagnostic> {
        let ItemKind::Import(import) = &item.kind else {
            return None;
        };
        let (mut found, mut hidden) = self.elsewhere(name.name, module, Wanted::Value);
        if found.is_empty() && hidden.is_none() {
            (found, hidden) = self.elsewhere(name.name, module, Wanted::Trait);
        }
        let Some(first) = found.first() else {
            let (path, span) = hidden?;
            return Some(diagnostic.label(span, "declared here").note(format!(
                "the module `{path}` has it, but doesn't `export` it"
            )));
        };
        let paths = list_of_names(found.iter().map(|e| &e.path));
        let (status, note) = match found.len() {
            1 => (FixStatus::Certain, format!("the module {paths} exports it")),
            _ => (
                FixStatus::Likely,
                format!("the modules {paths} export something with this name"),
            ),
        };
        let diagnostic = diagnostic.note(note);
        let title = format!("import it from `{}`", first.path);
        let names = import.names.as_ref()?;
        if let ([start, ..], [_]) = (&import.path[..], &names[..]) {
            let end = import.path.last()?.span;
            return Some(diagnostic.fix(status, title, start.span.to(end), first.path.clone()));
        }
        let at = names.iter().position(|one| one.name.span == name.span)?;
        let span = |i: usize| {
            let one = names.get(i)?;
            Some(one.name.span.to(one.alias.unwrap_or(one.name).span))
        };
        // With the comma after it, or the one before the last name.
        let own = span(at)?;
        let without = match (span(at + 1), at.checked_sub(1).and_then(span)) {
            (Some(next), _) => Span::new(own.file, own.start, next.start),
            (None, Some(before)) => Span::new(own.file, before.end, own.end),
            (None, None) => own,
        };
        let without = Edit {
            span: without,
            text: String::new(),
        };
        let with = self.add_import(module, &first.path, self.text(own));
        Some(diagnostic.fix_edits(status, title, vec![without, with]))
    }

    /// The edit that makes `name` of the module at `path` known in `module`.
    pub fn add_import(&self, module: ModuleId, path: &str, name: &str) -> Edit {
        if let Some(names) = self.names_of(module, path)
            && let Some(end) = names.last()
        {
            let end = end.alias.unwrap_or(end.name).span;
            return Edit {
                span: end.at_end(),
                text: format!(", {name}"),
            };
        }
        self.add_line(module, &format!("import {path}.{{{name}}}"))
    }

    /// The names that a module imports from the one at `path`.
    fn names_of(&self, module: ModuleId, path: &str) -> Option<&'a [ast::ImportName]> {
        self.modules[module].ast.items.iter().find_map(|item| {
            let ItemKind::Import(import) = &item.kind else {
                return None;
            };
            let parts: Vec<&str> = import.path.iter().map(|p| p.name.as_str()).collect();
            let names = import.names.as_deref()?;
            (parts.join(".") == path && !names.is_empty()).then_some(names)
        })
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

/// Whether `place` is where something is reported for which one error is enough. Then it is remembered.
///
/// An error elsewhere only counts while it is there. Some code is checked several times, and what was said about it before is
/// taken back.
fn is_place_for<T: Eq + Hash>(
    what: T,
    place: Span,
    reported: &mut Map<T, Span>,
    diagnostics: &[Diagnostic],
) -> bool {
    let is_there = |at: &Span| diagnostics.iter().any(|d| d.is_error() && d.span == *at);
    if reported.get(&what).is_some_and(is_there) {
        return false;
    }
    reported.insert(what, place);
    true
}

/// Whether other toolkits have a view with this name, as they have a `Group` for flat views.
pub fn is_view_elsewhere(name: Symbol) -> bool {
    foreign(name.as_str(), Use::Component).is_some()
}

/// The elements of HTML that people write out of habit, as far as they have a component here.
fn is_tag(name: &str) -> bool {
    const TAGS: [&str; 29] = [
        "a", "article", "aside", "button", "dialog", "div", "footer", "form", "h1", "h2", "h3",
        "header", "hr", "img", "input", "kbd", "label", "li", "main", "nav", "ol", "p", "pre",
        "section", "select", "span", "strong", "textarea", "ul",
    ];
    TAGS.contains(&name)
}
