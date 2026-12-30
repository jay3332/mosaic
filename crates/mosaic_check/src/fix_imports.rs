//! The imports that fixes need. What they write can be something of the library that the file doesn't know, wherever in the checker
//! they are made.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{FileId, Symbol};
use mosaic_syntax::ast::ItemKind;
use mosaic_syntax::token::TokenKind as T;

use crate::checker::Checker;
use crate::decl::{Inside, ModuleId};
use crate::hash::Map;
use crate::library::{Home, homes};

impl Checker<'_> {
    /// Adds to each fix the imports that its file lacks for the names in it.
    pub fn imports_for_fixes(&mut self) {
        if self.diagnostics.is_empty() {
            return;
        }
        let modules = self.modules.iter_enumerated();
        let modules = modules.filter(|(_, module)| !module.is_std);
        let modules: Map<FileId, ModuleId> =
            modules.map(|(id, module)| (module.file, id)).collect();
        let mut diagnostics = std::mem::take(&mut self.diagnostics);
        for fix in diagnostics.iter_mut().flat_map(|one| &mut one.fixes) {
            let mut lacking: Vec<Edit> = Vec::new();
            for edit in &fix.edits {
                let Some(module) = modules.get(&edit.span.file) else {
                    continue;
                };
                for import in self.imports_of(*module, edit) {
                    if !fix.edits.contains(&import) && !lacking.contains(&import) {
                        lacking.push(import);
                    }
                }
            }
            fix.edits.extend(lacking);
        }
        self.diagnostics = diagnostics;
    }

    /// The imports for what an edit writes and didn't stand there before.
    fn imports_of(&self, module: ModuleId, edit: &Edit) -> Vec<Edit> {
        if !edit.text.contains(char::is_alphabetic) || self.is_no_code(edit) {
            return Vec::new();
        }
        let file = &self.project.sources.file(edit.span.file).text;
        let replaced = &file[edit.span.start as usize..edit.span.end as usize];
        let is_after_dot = file[..edit.span.start as usize].ends_with('.');
        let tokens = mosaic_syntax::lex(FileId::default(), &edit.text).tokens;
        let word = |at: usize| {
            let token = tokens.get(at).filter(|token| token.kind == T::Ident)?;
            Some(&edit.text[token.span.start as usize..token.span.end as usize])
        };
        // `rgb` in `"rgb(0, 0, 0)"` or in `rgba` isn't there yet.
        let stood = mosaic_syntax::lex(FileId::default(), replaced).tokens;
        let stood: Vec<&str> = (stood.iter())
            .filter(|token| token.kind == T::Ident)
            .map(|token| &replaced[token.span.start as usize..token.span.end as usize])
            .collect();
        let mut edits = Vec::new();
        for at in 0..tokens.len() {
            let Some(name) = word(at).filter(|name| !stood.contains(name)) else {
                continue;
            };
            let before = at.checked_sub(1).map(|before| tokens[before].kind);
            if before.map_or(is_after_dot, |before| !can_be_used_after(before)) {
                continue;
            }
            match tokens.get(at + 1).map(|after| after.kind) {
                // The name of an argument.
                Some(T::Colon) => {}
                Some(T::Dot) if name.starts_with(char::is_lowercase) => {
                    let import =
                        word(at + 2).and_then(|item| self.whole_import(module, name, item));
                    edits.extend(import);
                }
                after => {
                    let is_meant = name.starts_with(char::is_uppercase) || after == Some(T::LParen);
                    if is_meant && matches!(homes(name)[..], [Home::Module(_)]) {
                        edits.extend(self.reach_library(module, name).unwrap_or_default());
                    }
                }
            }
        }
        edits
    }

    /// `import std.json` for `json.decode`, if the file knows nothing with this name.
    fn whole_import(&self, module: ModuleId, name: &str, item: &str) -> Option<Edit> {
        let public = Inside::Public(self.public_called(name)?);
        let symbol = Symbol::new(name);
        let is_known = self.modules[module].names.contains_key(&symbol)
            || self.known_in(module).contains_key(&symbol)
            || self.behind_words.contains_key(&symbol);
        if is_known || self.item_in(public, Symbol::new(item)).is_none() {
            return None;
        }
        Some(self.add_line(module, &format!("import {}", self.path_of(public))))
    }

    /// Whether an edit writes an import, or something in a text.
    fn is_no_code(&self, edit: &Edit) -> bool {
        if edit.text.trim_start().starts_with("import ") {
            return true;
        }
        let parsed = self.project.parsed(edit.span.file);
        let start = edit.span.start;
        let mut items = parsed.module.items.iter();
        let is_import = items.any(|item| {
            let is_around = item.span.start <= start && start < item.span.end;
            is_around && matches!(item.kind, ItemKind::Import(_))
        });
        let at = (parsed.tokens).partition_point(|token| token.span.end <= start);
        let is_in_text = parsed.tokens.get(at).is_some_and(|token| match token.kind {
            T::StrText => token.span.start <= start,
            T::Str | T::StrStart | T::StrEnd => token.span.start < start,
            _ => false,
        });
        is_import || is_in_text
    }
}

/// Whether a name after something else can be one of the library. After `use`, the component brings its templates.
fn can_be_used_after(before: T) -> bool {
    !matches!(
        before,
        T::Dot
            | T::QuestionDot
            | T::Use
            | T::Let
            | T::Var
            | T::Func
            | T::Const
            | T::State
            | T::Struct
            | T::Enum
            | T::Trait
            | T::Type
            | T::Component
            | T::Service
            | T::Context
            | T::Theme
            | T::Template
    )
}
