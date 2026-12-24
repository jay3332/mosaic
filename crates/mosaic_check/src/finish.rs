//! Which diagnostics are shown in the end, and in which order.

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
            }
        }
    }

    /// Functions in a block of an item are apart from each other too.
    fn broken_members(&mut self, item: &'a ast::Item) {
        match &item.kind {
            ast::ItemKind::Extend(extend) => {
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

    /// Leaves out what only follows from something else, adds what the parser found, and sorts by place.
    pub fn finish_diagnostics(&mut self) {
        let confused = self.broken.confused();
        // In code that isn't checked yet, or can't be read, a name may well be used.
        let partial: Set<FileId> = self.partial.iter().map(|m| self.modules[*m].file).collect();
        self.diagnostics.retain(|d| {
            let at = d.span;
            let is_unused = matches!(d.code, "import.unused" | "name.unused" | "needs.unused");
            let follows = confused
                .iter()
                .any(|c| c.file == at.file && c.start <= at.start && at.end <= c.end);
            let in_broken = self.broken.places.contains_key(&at.file);
            !(follows || in_broken && !d.is_error() || is_unused && partial.contains(&at.file))
        });
        for file in self.project.files() {
            let parsed = self.project.parsed(file);
            self.diagnostics.extend(parsed.diagnostics.iter().cloned());
        }
        self.diagnostics
            .sort_by_key(|d| (d.span.file, d.span.start, d.span.end, d.code));
        self.diagnostics
            .dedup_by(|a, b| a.code == b.code && a.span == b.span && a.message == b.message);
    }
}
