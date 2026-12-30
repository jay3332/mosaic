//! Tags in texts, such as `::forecast{city="Oslo"}`, that nothing in the program shows.
//!
//! What a tag becomes is decided by a function of the program, which gets the name as a text. So a tag is unknown if its name stands nowhere in the code.

use std::collections::BTreeSet;

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Component, Const, Expr, ExprKind, Pattern};

use crate::Project;
use crate::checker::Checker;

/// Those that `markdown.notes` shows.
const NOTES: [&str; 5] = ["note", "important", "tip", "warning", "caution"];

/// A tag in a file that `markdown.files` reads.
#[derive(Clone)]
pub(crate) struct Tag {
    pub name: String,
    pub place: Span,
    /// The call that reads the file.
    pub call: Span,
}

/// The texts that are written in the program outside of the library, and those among them that a `match` looks for.
struct Names<'a> {
    project: &'a Project,
    is_own: bool,
    all: BTreeSet<Symbol>,
    looked_for: BTreeSet<Symbol>,
}

impl Visitor for Names<'_> {
    // The patterns of a `match` between views stand in no expression.
    fn component(&mut self, comp: &Component) {
        self.is_own = !self.project.is_std(comp.span.file);
        read::walk_component(self, comp);
        self.is_own = false;
    }
    fn expr(&mut self, e: &Expr) {
        let before = self.is_own;
        self.is_own = !self.project.is_std(e.span.file);
        if self.is_own
            && let ExprKind::Const(Const::Str(text)) = &e.kind
        {
            self.all.insert(*text);
        }
        read::walk_expr(self, e);
        self.is_own = before;
    }
    fn pattern(&mut self, pattern: &Pattern) {
        if self.is_own
            && let Pattern::Const(Const::Str(text)) = pattern
        {
            self.all.insert(*text);
            self.looked_for.insert(*text);
        }
        read::walk_pattern(self, pattern);
    }
}

impl Checker<'_> {
    /// Warns about tags whose name stands nowhere in the program.
    pub(crate) fn unknown_tags(&mut self) {
        let mut tags = std::mem::take(&mut self.tags);
        // What is wrong elsewhere can be the reason why a name isn't there.
        if tags.is_empty() || self.diagnostics.iter().any(Diagnostic::is_error) {
            return;
        }
        let mut names = Names {
            project: self.project,
            is_own: false,
            all: BTreeSet::new(),
            looked_for: BTreeSet::new(),
        };
        read::walk_program(&mut names, &self.program);
        tags.sort_by_key(|tag| (tag.place.file, tag.place.start));
        tags.dedup_by_key(|tag| tag.place);
        for Tag { name, place, call } in tags {
            if NOTES.contains(&&*name) || names.all.contains(&Symbol::new(&name)) {
                continue;
            }
            let message = format!("nothing shows the tag `{name}`");
            let mut warning = Diagnostic::warning("markdown.unknown", place, message)
                .label(call, "this text is read here");
            let known = names.looked_for.iter().map(|name| name.as_str());
            match closest(&name, known.chain(NOTES)) {
                Some(near) => {
                    let title = format!("write `{near}`");
                    warning = warning.fix(FixStatus::Likely, title, place, near);
                }
                None => {
                    warning = warning.note(format!(
                        "`show` of `Markdown` says what a tag is: `case tag(\"{name}\", values, _) => …`"
                    ));
                }
            }
            self.report(warning);
        }
    }
}
