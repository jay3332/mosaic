//! Which diagnostics are shown in the end, and in which order.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::hash::{Map, Set};

/// Files with mistakes in how they are written, and what is known about those places.
#[derive(Default)]
pub(crate) struct Broken {
    /// The places of the mistakes.
    places: Map<FileId, Vec<Span>>,
    /// Items and statements of these files.
    units: Vec<Span>,
    /// Files in which an `import` has a mistake, so that names may be missing.
    imports: Set<FileId>,
    /// The first line of `extend` items. After a mistake there, nobody knows what they extend.
    heads: Vec<Span>,
}

impl Broken {
    /// Remembers mistakes that the parser found.
    pub fn note(&mut self, file: FileId, diagnostics: &[Diagnostic]) {
        let errors = diagnostics.iter().filter(|d| d.is_error());
        let places: Vec<Span> = errors.map(|d| d.span).collect();
        if !places.is_empty() {
            self.places.insert(file, places);
        }
    }

    /// Remembers a statement or item, which is all that a mistake inside of it can confuse.
    pub fn unit(&mut self, span: Span) {
        if !self.places.is_empty() && self.places.contains_key(&span.file) {
            self.units.push(span);
        }
    }

    fn import(&mut self, span: Span) {
        let places = self.places.get(&span.file).into_iter().flatten();
        if places
            .into_iter()
            .any(|p| span.start <= p.start && p.start <= span.end)
        {
            self.imports.insert(span.file);
        }
    }

    /// Files in which a mistake hides a whole item or what it extends.
    fn lost(&self) -> Set<FileId> {
        let around = |place: &Span, unit: &Span| {
            unit.file == place.file && unit.start <= place.start && place.start <= unit.end
        };
        let lost = self.places.iter().filter(|(_, places)| {
            places.iter().any(|place| {
                !self.units.iter().any(|unit| around(place, unit))
                    || self.heads.iter().any(|h| around(place, h))
            })
        });
        lost.map(|(file, _)| *file).collect()
    }

    /// The innermost statement or item around each mistake.
    fn confused(&self) -> Vec<Span> {
        let places = self.places.values().flatten();
        let around = places.filter_map(|place| {
            let units = self.units.iter().filter(|unit| {
                unit.file == place.file && unit.start <= place.start && place.start <= unit.end
            });
            units.min_by_key(|unit| unit.len()).copied()
        });
        around.collect()
    }
}

impl<'a> Checker<'a> {
    /// Takes what the parser found.
    pub fn take_syntax(&mut self) {
        for file in self.project.files() {
            let parsed = self.project.parsed(file);
            self.broken.note(file, &parsed.diagnostics);
            for item in &parsed.module.items {
                self.broken.unit(item.span);
                self.broken_members(item);
                if let ast::ItemKind::Import(_) = &item.kind {
                    self.broken.import(item.span);
                }
            }
        }
    }

    /// Functions in a block of an item are apart from each other too.
    fn broken_members(&mut self, item: &'a ast::Item) {
        match &item.kind {
            ast::ItemKind::Extend(extend) => {
                if self.broken.places.contains_key(&item.span.file) {
                    let end = extend.members.first().map_or(item.span.end, |m| match m {
                        ast::TypeMember::Func(func) => func.span.start,
                        ast::TypeMember::Const(_, of) => of.name.span.start,
                        ast::TypeMember::Computed { name, .. } => name.span.start,
                    });
                    self.broken
                        .heads
                        .push(Span::new(item.span.file, item.span.start, end));
                }
                for member in &extend.members {
                    if let ast::TypeMember::Func(func) = member {
                        self.broken.unit(func.span);
                    }
                }
            }
            ast::ItemKind::Trait(declared) => {
                for func in &declared.funcs {
                    self.broken.unit(func.span);
                }
            }
            _ => {}
        }
    }

    /// Files that may miss an item because of a mistake in how it is written, and files that import from them.
    fn without_items(&self) -> Set<FileId> {
        let mut lost = self.broken.lost();
        let paths = self.modules.iter().filter(|m| lost.contains(&m.file));
        let paths: Vec<&str> = paths.map(|m| m.path.as_str()).collect();
        if paths.is_empty() {
            return lost;
        }
        for module in &self.modules {
            let mut imports = module.ast.items.iter().filter_map(|item| match &item.kind {
                ast::ItemKind::Import(_) => {
                    self.text(item.span).trim_start().strip_prefix("import")
                }
                _ => None,
            });
            if imports.any(|i| paths.iter().any(|path| i.trim_start().starts_with(path))) {
                lost.insert(module.file);
            }
        }
        lost
    }

    /// Leaves out what only follows from something else, adds what the parser found, and sorts by place.
    pub fn finish_diagnostics(&mut self) {
        let confused = self.broken.confused();
        // In code that isn't checked yet, or can't be read, a name may well be used.
        let partial = self
            .partial
            .iter()
            .copied()
            .chain(
                self.others
                    .iter()
                    .filter(|o| !o.is_checked())
                    .map(|o| o.module),
            );
        let partial: Set<FileId> = partial.map(|m| self.modules[m].file).collect();
        let lost = self.without_items();
        // What is wrong itself isn't unused as well.
        let wrong: Set<(FileId, u32)> = self
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| (d.span.file, d.span.start))
            .collect();
        self.diagnostics.retain(|d| {
            let at = d.span;
            let is_unused = matches!(d.code, "import.unused" | "name.unused" | "needs.unused");
            let follows = confused
                .iter()
                .any(|c| c.file == at.file && c.start <= at.start && at.end <= c.end);
            let in_broken = self.broken.places.contains_key(&at.file);
            let may_be_lost = matches!(
                d.code,
                "name.unknown" | "type.unknown_member" | "import.unknown_item"
            ) && lost.contains(&at.file);
            let missing_import = d.code == "name.unknown" && self.broken.imports.contains(&at.file);
            let is_moot =
                is_unused && (partial.contains(&at.file) || wrong.contains(&(at.file, at.start)));
            !(follows || missing_import || may_be_lost || in_broken && !d.is_error() || is_moot)
        });
        self.rename_uses();
        self.diagnostics.iter_mut().for_each(with_articles);
        for file in self.project.files() {
            let parsed = self.project.parsed(file);
            self.diagnostics.extend(parsed.diagnostics.iter().cloned());
        }
        self.diagnostics
            .sort_by_key(|d| (d.span.file, d.span.start, d.span.end, d.code));
        self.diagnostics
            .dedup_by(|a, b| a.code == b.code && a.span == b.span && a.message == b.message);
    }

    /// Another name for a definition is written at all of its uses too.
    fn rename_uses(&mut self) {
        for diagnostic in &mut self.diagnostics {
            if diagnostic.code != "name.reserved" {
                continue;
            }
            let at = diagnostic.span;
            let definitions = &self.index.definitions;
            let Some((def, _)) = definitions.iter_enumerated().find(|(_, d)| d.span == at) else {
                continue;
            };
            for fix in &mut diagnostic.fixes {
                let Some(new) = fix.edits.first().map(|e| e.text.clone()) else {
                    continue;
                };
                let uses = self
                    .index
                    .references
                    .iter()
                    .filter(|(span, to)| *to == def && *span != at);
                fix.edits.extend(uses.map(|(span, _)| Edit {
                    span: *span,
                    text: new.clone(),
                }));
            }
        }
    }
}

/// Writes "an" before types and names that need it, which are put into messages in many places.
fn with_articles(diagnostic: &mut Diagnostic) {
    let vowel = |text: &str| text.starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']);
    let correct = |text: &mut String| {
        let mut from = 0;
        while let Some(at) = text[from..].find("a `") {
            let at = from + at;
            from = at + 3;
            let starts_word = text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| c == ' ' || c == '(');
            if starts_word && vowel(&text[from..]) {
                text.insert(at + 1, 'n');
                from += 1;
            }
        }
    };
    correct(&mut diagnostic.message);
    diagnostic
        .labels
        .iter_mut()
        .for_each(|label| correct(&mut label.message));
    diagnostic.notes.iter_mut().for_each(correct);
    diagnostic
        .fixes
        .iter_mut()
        .for_each(|fix| correct(&mut fix.title));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articles_fit_the_word_after_them() {
        let span = Span::new(FileId(0), 0, 0);
        let mut diagnostic =
            Diagnostic::error("type.mismatch", span, "a `int`, a `px` and data `is`")
                .note("this is a `uint8` or a `Any`");
        with_articles(&mut diagnostic);
        assert_eq!(diagnostic.message, "an `int`, a `px` and data `is`");
        assert_eq!(diagnostic.notes, ["this is a `uint8` or an `Any`"]);
    }
}
