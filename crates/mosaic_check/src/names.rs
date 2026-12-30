//! Names that nothing has: what was most likely meant.

use std::hash::Hash;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::ViewKind;
use mosaic_syntax::ast::{self, Ident, ItemKind};

use crate::candidates::{Exported, Origin};
use crate::checker::Checker;
use crate::decl::{Def, Entry, Inside, ModuleId};
use crate::hash::Map;
use crate::import_place::{add_import, import_place};
use crate::index::DefinitionId;
use crate::library::{Home, SCENE, homes};
use crate::suggest::{Foreign, ONLY_CALLED, Use, foreign};
use crate::text::{is_inside, list_of_names, similar};
use crate::types::Wanted;

mod former;

impl Wanted {
    /// Whether a declaration is something of this kind. What can stand at a place is less: see [`Checker::fitting`].
    pub fn accepts(self, def: Def) -> bool {
        match self {
            Self::Type => matches!(def, Def::Type(_)),
            Self::Trait => matches!(def, Def::Trait(_)),
            Self::Need => matches!(def, Def::Service(_) | Def::Context(_)),
            Self::Used | Self::Theme => matches!(def, Def::Other(_)),
            Self::Value | Self::View => !matches!(def, Def::Error | Def::Trait(_)),
        }
    }

    pub fn what(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Trait => "trait",
            Self::Need => "service or context",
            Self::Used => "template",
            Self::Theme => "theme",
            Self::Value | Self::View => "name",
        }
    }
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
        let diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("there is no {} `{text}` here", wanted.what()),
        );

        let left = match self.is_strict() {
            true => self.missing_import(diagnostic, name, module, wanted, holds),
            false => self.missing_import_formerly(diagnostic, name, module, wanted, holds),
        };
        let Some(mut diagnostic) = left else {
            return;
        };

        let used = match wanted {
            Wanted::Type | Wanted::Trait => Use::Type,
            Wanted::Need | Wanted::Used | Wanted::Theme => Use::Value,
            Wanted::View => Use::Component,
            Wanted::Value if self.is_like_view(name.span) => Use::Component,
            Wanted::Value => Use::Value,
        };
        let is_value = matches!(wanted, Wanted::Value | Wanted::View);
        // `int32.max` and `f32(x)`
        let next = self.text(Span::new(name.span.file, name.span.end, name.span.end + 2));
        let is_shown = next.trim_start().starts_with(['(', '{']);
        let number = foreign(text, Use::Type).filter(|f| {
            let is_number = ["int", "uint", "float"]
                .iter()
                .any(|n| f.write.starts_with(n));
            is_value && is_number && f.fix.is_some()
        });
        // `div { … }` is meant as a component, and `toggle()` rather not as `Toggle`.
        let is_meant = |foreign: &&Foreign| {
            let is_component = foreign.write.starts_with(char::is_uppercase);
            !is_value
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
        let is_type_fine = !is_value || matches!(next, "(" | "." | "<");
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
        let is_alone = is_value
            && text.starts_with(char::is_lowercase)
            && !after.starts_with(['(', '{', '.', '<'])
            && !after.starts_with(" {");
        let accepted = |names: &Map<Symbol, Entry>| {
            let names = names.iter().filter(|(_, e)| is_wanted(e.def));
            // A function that isn't called can't be shown in a text.
            let names =
                names.filter(|(_, e)| !(is_in_text && is_alone && matches!(e.def, Def::Func(_))));
            let names = names.map(|(n, _)| n.as_str());
            let names = names.filter(|n| !is_alone || !n.starts_with(char::is_uppercase));
            names.collect::<Vec<_>>()
        };
        let mut own = accepted(&self.modules[module].names);
        own.extend(locals.iter().map(|n| n.as_str()));
        let own = similar(text, own);
        let common = similar(text, accepted(self.known_in(module)));
        // What this file has itself is meant, unless a name of the library only differs in upper and lower case.
        let better = common
            .filter(|c| c.eq_ignore_ascii_case(text))
            .or(own)
            .or(common);
        // Or something that has to be imported.
        let imported = || similar(text, accepted(&self.library));
        let is_here = better.is_some();
        if let Some(better) = better.or_else(imported) {
            let mut edits = vec![Edit {
                span: name.span,
                text: better.to_owned(),
            }];
            if !is_here {
                edits.extend(self.reach_library(module, better).unwrap_or_default());
            }
            let title = format!("use `{better}`");
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
        } else if is_in_text {
            diagnostic = diagnostic.note(SIGN);
        }
        self.report(diagnostic);
    }

    /// Reports a name that an import would make known. Gives the error back if there is none.
    fn missing_import(
        &mut self,
        diagnostic: Diagnostic,
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
        holds: Option<ViewKind>,
    ) -> Option<Diagnostic> {
        let (mut found, hidden) = self.elsewhere(name.name, module, wanted);
        if holds == Some(ViewKind::Flat) && is_view_elsewhere(name.name) {
            found.retain(|e| !is_in_space(e));
        }
        if wanted == Wanted::Value && !self.stands_in_call(name.span) {
            // `search` alone is rather a variable that is missing.
            found.retain(|e| e.origin != Origin::Library || !matches!(e.def, Def::Func(_)));
        }
        let is_exported = !found.is_empty();
        let diagnostic = match self.with_import(diagnostic, name, module, wanted, found, hidden) {
            Ok(done) => {
                let mut edits = done.fixes.iter().flat_map(|fix| &fix.edits);
                let cures_all = match edits.next() {
                    Some(edit) => edit.span.start != name.span.start,
                    None => !is_exported,
                };
                if !cures_all || self.reports_import(module, name) {
                    self.report(done);
                }
                return None;
            }
            Err(diagnostic) => *diagnostic,
        };
        let Some(path) = self.module_called(name, module) else {
            return Some(diagnostic);
        };
        if self.reports_import(module, name) {
            let edit = self.add_line(module, &format!("import {path}"));
            let done = diagnostic
                .note(format!("`{path}` is a module, which can be imported"))
                .fix_edits(FixStatus::Certain, format!("import `{path}`"), vec![edit]);
            self.report(done);
        }
        None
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
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
        mut found: Vec<Exported>,
        hidden: Option<(String, Span)>,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
        let all: Vec<String> = found.iter().map(|e| e.path.clone()).collect();
        self.fitting(&mut found, name.span, wanted);
        if found.is_empty() && !all.is_empty() {
            return Ok(diagnostic.note(exported_by(&all)));
        }
        if !found.is_empty() {
            let status = match found.len() {
                1 => FixStatus::Certain,
                _ => FixStatus::Likely,
            };
            diagnostic = diagnostic.note(who_exports(&found));
            for exported in &found {
                let (title, edit) = self.known_after(module, exported, name, wanted);
                diagnostic = diagnostic.fix_edits(status, title, vec![edit]);
            }
            return Ok(diagnostic);
        }
        with_hidden(diagnostic, hidden)
    }

    /// The change after which a name means what another module exports, with its title: an import, or `json.` in front of the name if the module
    /// is imported as a whole.
    fn known_after(
        &self,
        module: ModuleId,
        exported: &Exported,
        name: Ident,
        wanted: Wanted,
    ) -> (String, Edit) {
        let names = self.modules[module].names.iter();
        let mut wholes = names
            .filter(|(_, entry)| entry.import.is_some() && entry.def == exported.module.def())
            .map(|(name, _)| name.as_str());
        // `consume` and other such words have no paths behind them.
        if wanted != Wanted::Need
            && let Some(whole) = wholes.next()
        {
            let edit = Edit {
                span: name.span.at_start(),
                text: format!("{whole}."),
            };
            return (format!("write `{whole}.{}`", name.name), edit);
        }
        let edit = self.add_import(module, &exported.path, name.name.as_str());
        (format!("import it from `{}`", exported.path), edit)
    }

    /// Adds the import that is missing for something after `use`, as [`Checker::with_import`] does for other names.
    pub fn with_import_of_used(
        &self,
        diagnostic: Diagnostic,
        name: Ident,
        module: ModuleId,
    ) -> Result<Diagnostic, Box<Diagnostic>> {
        let (found, hidden) = self.elsewhere(name.name, module, Wanted::Used);
        if !self.is_strict() {
            return self.with_first_import(diagnostic, name.name, module, found, hidden);
        }
        self.with_import(diagnostic, name, module, Wanted::Used, found, hidden)
    }

    /// The changes after which a module knows something by its name: none if it knows it already. `None` if an import
    /// isn't enough for that.
    pub fn reach(&self, module: ModuleId, name: Symbol, what: DefinitionId) -> Option<Vec<Edit>> {
        let is_it = |def: Def| self.definition_of(def) == Some(what);
        self.reach_what(module, name, is_it)
    }

    /// The same for something of the library, whatever the program has with this name.
    pub fn reach_library(&self, module: ModuleId, name: &str) -> Option<Vec<Edit>> {
        let name = Symbol::new(name);
        let homes = homes(name.as_str());
        let of_library = homes.iter().filter_map(|home| match home {
            Home::Prelude => self.prelude.get(&name).copied(),
            Home::Behind => self.behind_words.get(&name).copied(),
            Home::Module(of) => self.item_in(Inside::Public(self.public_called(of)?), name),
        });
        let of_library: Vec<Def> = of_library.map(|entry| entry.def).collect();
        self.reach_what(module, name, |def| of_library.contains(&def))
    }

    fn reach_what(
        &self,
        module: ModuleId,
        name: Symbol,
        is_it: impl Fn(Def) -> bool,
    ) -> Option<Vec<Edit>> {
        let own = self.modules[module].names.get(&name);
        let known = own.or_else(|| self.known_in(module).get(&name));
        if let Some(known) = known.or_else(|| self.behind_words.get(&name)) {
            return is_it(known.def).then(Vec::new);
        }
        let path = [Wanted::Value, Wanted::Trait]
            .into_iter()
            .find_map(|wanted| {
                let (found, _) = self.elsewhere(name, module, wanted);
                let found = found.into_iter().find(|e| is_it(e.def));
                let formerly = || {
                    let found = self.in_library_formerly(name, module, wanted);
                    let (path, def) = found.filter(|_| !self.is_strict())?;
                    is_it(def).then(|| path.to_owned())
                };
                found.map(|e| e.path).or_else(formerly)
            })?;
        Some(vec![self.add_import(module, &path, name.as_str())])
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
            ast::ItemKind::Trait(of) => in_func(of.funcs().collect()),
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
    ) -> Option<(String, Def, FixStatus)> {
        if holds == Some(ViewKind::Flat) && is_view_elsewhere(name.name) {
            return None;
        }
        let after = &self.project.sources.file(name.span.file).text[name.span.end as usize..];
        let is_called = after.starts_with(['(', '{']) || after.starts_with(" {");
        if !is_called && !name.name.as_str().starts_with(char::is_uppercase) {
            return None;
        }
        let (mut found, hidden) = self.elsewhere(name.name, from, wanted);
        if self.is_strict() {
            // Only what things are is worth knowing before the import is there.
            let is_only = found.len() == 1 && hidden.is_none();
            let one = found.pop().filter(|e| is_only && is_in_space(e))?;
            return Some((one.path, one.def, FixStatus::Certain));
        }
        if !found.is_empty() || hidden.is_some() {
            return None;
        }
        let (path, def) = self.in_library_formerly(name.name, from, wanted)?;
        // Many programs have an `Item` of their own. Nobody calls something else `Markdown`, and a `Material` belongs to things in space.
        let status = match def {
            Def::Other(_) => FixStatus::Certain,
            _ if path == SCENE => FixStatus::Certain,
            _ => FixStatus::Likely,
        };
        Some((path.to_owned(), def, status))
    }

    /// How a module is imported that a name in front of a dot means, if there is one with this last name. One that has what stands behind the
    /// dot comes first, and then those of the program.
    fn module_called(&self, name: Ident, from: ModuleId) -> Option<String> {
        let text = &self.project.sources.file(name.span.file).text;
        let after = text[name.span.end as usize..].strip_prefix('.')?;
        let end = after.find(|c: char| !c.is_alphanumeric() && c != '_');
        let item = Symbol::new(&after[..end.unwrap_or(after.len())]);
        let lacks_it = |inside: Inside| self.item_in(inside, item).is_none();
        let own = self.modules.iter_enumerated().filter_map(|(id, module)| {
            let last = module.path.rsplit('.').next();
            let matches = id != from && !module.is_std && last == Some(name.name.as_str());
            let path = matches.then(|| self.path_from(id, from)).flatten()?;
            Some((lacks_it(Inside::Module(id)), path.len(), path))
        });
        let own = own.min();
        let public = self.public_called(name.name.as_str()).map(Inside::Public);
        let public = public.filter(|public| !lacks_it(*public));
        match (own, public) {
            (None | Some((true, ..)), Some(public)) => Some(self.path_of(public)),
            (own, _) => own.map(|(.., path)| path),
        }
    }

    /// How a module is written in the imports of another one, if it can be.
    pub fn path_from(&self, module: ModuleId, from: ModuleId) -> Option<String> {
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
    pub fn is_elsewhere(&self, name: Symbol, from: ModuleId, wanted: Wanted) -> bool {
        let (found, hidden) = self.elsewhere(name, from, wanted);
        !found.is_empty() || hidden.is_some()
    }

    /// What other modules of the same package export under a name, with their paths.
    pub fn same_name_in_package(&self, name: Symbol, from: ModuleId) -> Vec<(Def, String)> {
        let (found, _) = self.elsewhere(name, from, Wanted::Value);
        let own = found.into_iter().filter(|e| e.origin == Origin::Package);
        own.map(|exported| (exported.def, exported.path)).collect()
    }

    /// The service or context with this name that a module could import.
    pub fn need_elsewhere(&self, name: Symbol, from: ModuleId) -> Option<Def> {
        let (found, _) = self.elsewhere(name, from, Wanted::Need);
        found.first().map(|exported| exported.def)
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
        if self.is_strict() || found.is_empty() && hidden.is_none() {
            let (traits, hidden_trait) = self.elsewhere(name.name, module, Wanted::Trait);
            hidden = hidden.or(hidden_trait);
            for other in traits {
                if found.iter().all(|one| one.path != other.path) {
                    found.push(other);
                }
            }
        }
        // If the program and the library have it, the path says which one is meant.
        let is_std = import.path.first().is_some_and(|part| part.name == "std");
        let is_meant = |one: &Exported| (one.origin == Origin::Library) == is_std;
        if found.iter().any(is_meant) {
            found.retain(is_meant);
        }
        let Some(first) = found.first() else {
            let (path, span) = hidden?;
            return Some(diagnostic.label(span, "declared here").note(format!(
                "the module `{path}` has it, but doesn't `export` it"
            )));
        };
        let status = match found.len() {
            1 => FixStatus::Certain,
            _ => FixStatus::Likely,
        };
        let diagnostic = diagnostic.note(who_exports(&found));
        let title = format!("import it from `{}`", first.path);
        let names = import.names.as_ref()?;
        if let ([start, ..], [_]) = (&import.path[..], &names[..]) {
            let end = import.path.last()?.span;
            return Some(diagnostic.fix(status, title, start.span.to(end), first.path.clone()));
        }
        let one = names.iter().find(|one| one.name.span == name.span)?;
        let own = one.name.span.to(one.alias.unwrap_or(one.name).span);
        let without = self.without_name(item, name.span);
        let with = self.add_import(module, &first.path, self.text(own));
        Some(diagnostic.fix_edits(status, title, vec![without, with]))
    }

    /// The edit that makes `name` of the module at `path` known in `module`.
    pub fn add_import(&self, module: ModuleId, path: &str, name: &str) -> Edit {
        let file = self.modules[module].file;
        let text = &self.project.sources.file(file).text;
        let edit = add_import(text, self.project.parsed(file), file, path, name);
        match edit.text.starts_with(',') {
            true => edit,
            false => self.add_line(module, &format!("import {path}.{{{name}}}")),
        }
    }

    /// The edit that adds an import to those that are there.
    pub fn add_line(&self, module: ModuleId, import: &str) -> Edit {
        if !self.is_strict() {
            return self.line_formerly(module, import);
        }
        let file = self.modules[module].file;
        let text = &self.project.sources.file(file).text;
        import_place(text, self.project.parsed(file)).edit(file, import)
    }
}

/// Adds to an error about a name that a module of the package keeps it for itself. `Err` gives it back if there is none.
fn with_hidden(
    diagnostic: Diagnostic,
    hidden: Option<(String, Span)>,
) -> Result<Diagnostic, Box<Diagnostic>> {
    let Some((path, span)) = hidden else {
        return Err(Box::new(diagnostic));
    };
    Ok(diagnostic.label(span, "declared here").note(format!(
        "the module `{path}` has it, but doesn't `export` it"
    )))
}

/// Who has what is looked for.
fn who_exports(found: &[Exported]) -> String {
    match found {
        [own, other] if (own.origin, other.origin) == (Origin::Package, Origin::Library) => {
            let (own, other) = (&own.path, &other.path);
            format!("the module `{own}` of this package exports it, and so does `{other}`")
        }
        _ => exported_by(&found.iter().map(|e| e.path.clone()).collect::<Vec<_>>()),
    }
}

fn exported_by(paths: &[String]) -> String {
    let all = list_of_names(paths.iter());
    match paths {
        [_] => format!("the module {all} exports it"),
        _ => format!("the modules {all} export something with this name"),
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

/// Whether something of the library is a thing in space or belongs to one.
fn is_in_space(found: &Exported) -> bool {
    found.origin == Origin::Library && found.path.rsplit('.').next() == Some(SCENE)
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
