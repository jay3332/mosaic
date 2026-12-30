//! Rules that need all code of the program: what the code of a component does and reads, directly or through functions, and
//! what its views hold, directly or through other components.

mod endless;
mod hugs;
mod keys;
mod labels;
mod lazy;
mod lists;
mod missing;
mod order;
mod paths;
mod purity;
mod sizes;
mod spans;
mod views;
pub(crate) mod walk;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::CompId;
use mosaic_syntax::ast::MemberKind;

use super::{Change, InstanceKind, Sort};
use crate::checker::Checker;
use crate::text::list_of_names;

impl Checker<'_> {
    /// Checks what can only be known when all code and all views are there, with what they read.
    pub fn component_rules(&mut self) {
        self.orders();
        self.keys();
        self.lazy_columns();
        self.labels();
        self.sizes();
        self.spans();
        self.endless_views();
        self.missing_implementations();
        self.same_defaults();
        self.kept_views();
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            self.unused_members(comp);
        }
    }

    /// Everything of a component that nothing in it uses, and that nobody else can use.
    fn unused_members(&mut self, comp: CompId) {
        let info = &self.comps[comp];
        if info.sort == Sort::Made || self.is_known_right(info.module) {
            return;
        }
        let has_mistake = self.has_mistake(comp);
        let unused = info.consumed.iter();
        // Code with a mistake may need more than what can be seen in it.
        let is_unclear = has_mistake && self.is_strict();
        let unused = unused.filter(|c| c.is_everywhere && !c.used && !is_unclear);
        // What the service of an implementation consumes is for the service, and for all of its implementations.
        let is_used = |name: Span| {
            let mut all = self.comps.iter().flat_map(|other| &other.consumed);
            all.any(|c| c.used && c.name.span == name)
        };
        let own =
            unused.filter(|c| !self.is_taken_over(comp, c.name.span) && !is_used(c.name.span));
        let unused: Vec<_> = own.map(|c| c.name).collect();
        let (of, word) = (info.name, self.comp_word(comp));
        for name in unused {
            let line = self.without_consumed(comp, name.span);
            let mut diagnostic = Diagnostic::warning(
                "needs.unused",
                name.span,
                format!("the {word} `{of}` doesn't use `{}`", name.name),
            );
            if name.name == "window" {
                diagnostic = diagnostic.note("`window.width`, `window.height`, `window.visible`, `window.active` and `window.full_screen` are known without it");
            }
            self.report(diagnostic.fix(
                FixStatus::Certain,
                format!("remove `{}`", name.name),
                line,
                "",
            ));
        }
        // Others see everything of a service, and a drawing has nothing else.
        let sort = self.comps[comp].sort;
        if !matches!(sort, Sort::Component | Sort::Gesture) || has_mistake {
            return;
        }
        let members = self.comps[comp].members.clone();
        let mut unused = Vec::new();
        for (name, member) in members.iter() {
            let what = match member.kind {
                InstanceKind::Cell(_, Change::Assigned) => "state",
                InstanceKind::Cell(_, Change::Derived) => "computed value",
                InstanceKind::Func(_) => "function",
                _ => continue,
            };
            if !self.comps[comp].used.contains(name) {
                unused.push((self.index.definitions[member.def].span, *name, what));
            }
        }
        unused.sort_unstable_by_key(|(span, ..)| *span);
        for (span, name, what) in unused {
            self.unused_member(comp, mosaic_syntax::ast::Ident { name, span }, what);
        }
    }

    /// Whether an error was reported in the text of a component. What it was meant to use isn't known then.
    pub fn has_mistake(&self, comp: CompId) -> bool {
        let info = &self.comps[comp];
        let written = info.written.iter().map(|w| w.member.span);
        let handlers = info.phases.iter().flat_map(|p| &p.ast.handlers);
        let parts: Vec<Span> = written.chain(handlers.map(|h| h.span)).collect();
        self.diagnostics.iter().filter(|d| d.is_error()).any(|d| {
            parts.iter().any(|of| {
                of.file == d.span.file && of.start <= d.span.start && d.span.end <= of.end
            })
        })
    }

    /// What to remove so that a component doesn't consume something: the name with its comma, or the whole line.
    fn without_consumed(&self, comp: CompId, name: Span) -> Span {
        for of in &self.comps[comp].written {
            let MemberKind::Consume(names) = &of.member.kind else {
                continue;
            };
            let Some(at) = names.iter().position(|n| n.span == name) else {
                continue;
            };
            if let Some(next) = names.get(at + 1) {
                return Span::new(name.file, name.start, next.span.start);
            }
            if at > 0 {
                return Span::new(name.file, names[at - 1].span.end, name.end);
            }
            return self.whole_line(of.member.span);
        }
        name
    }

    /// Offers to let a component have something that its code needs.
    pub fn with_consume(
        &self,
        comp: CompId,
        diagnostic: Diagnostic,
        names: &[Symbol],
    ) -> Diagnostic {
        let info = &self.comps[comp];
        if info.sort == Sort::Primitive {
            return diagnostic
                .note("layouts and drawings only know their parameters: pass the value as one");
        }
        let what = list_of_names(names.iter());
        let joined: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        let joined = joined.join(", ");
        if let Some(func) = info.made_for {
            return match self.needs_edit(func, names) {
                Some(edit) => diagnostic.fix_edits(
                    FixStatus::Certain,
                    format!("add {what} to `needs`"),
                    vec![edit],
                ),
                None => diagnostic,
            };
        }
        let own = info.written.iter().filter(|w| w.module == info.module);
        let consumed = own.clone().find_map(|w| match &w.member.kind {
            MemberKind::Consume(names) => names.last(),
            _ => None,
        });
        let title = format!("let `{}` use {what}", info.name);
        if let Some(last) = consumed {
            let at = last.span.at_end();
            return diagnostic.fix(FixStatus::Certain, title, at, format!(", {joined}"));
        }
        let phase = info.phases.first().and_then(|phase| self.word_of(phase));
        let Some(first) = own.map(|w| w.member.span).chain(phase).min() else {
            return diagnostic;
        };
        let text = &self.project.sources.file(first.file).text;
        let line = text[..first.start as usize]
            .rfind('\n')
            .map_or(0, |at| at + 1);
        let before = &text[line..first.start as usize];
        let after = match before.trim().is_empty() {
            true => format!("\n{before}"),
            false => "; ".to_string(),
        };
        let at = first.at_start();
        diagnostic.fix(
            FixStatus::Certain,
            title,
            at,
            format!("consume {joined}{after}"),
        )
    }
}
