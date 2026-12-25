//! Rules that need all code of the program: what the code of a component does and reads, directly or through functions, and
//! what its views hold, directly or through other components.

mod endless;
mod floors;
mod keys;
mod labels;
mod missing;
mod order;
mod purity;
mod sizes;
pub(crate) mod walk;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::CompId;
use mosaic_syntax::ast::MemberKind;

use super::{Change, InstanceKind, Sort};
use crate::checker::Checker;
use crate::text::{is_inside, list_of_names};

impl Checker<'_> {
    /// Checks what can only be known when all code and all views are there, with what they read.
    pub fn component_rules(&mut self) {
        self.orders();
        self.keys();
        self.labels();
        self.sizes();
        self.floors();
        self.endless_views();
        self.service_circles();
        self.missing_implementations();
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            self.unused_members(comp);
        }
    }

    /// Everything of a component that nothing in it uses, and that nobody else can use.
    fn unused_members(&mut self, comp: CompId) {
        let info = &self.comps[comp];
        if info.sort == Sort::Made {
            return;
        }
        // An implementation has what its service consumes for the members that it takes over.
        let service = match info.sort {
            Sort::Service(id) => {
                let place = &self.services[id].place;
                (info.def != Some(place.def)).then_some(place.ast)
            }
            _ => None,
        };
        let is_taken_over = |name: Span| {
            let mut members = service.iter().flat_map(|ast| &ast.members);
            members.any(|member| is_inside(name, member.span))
        };
        let unused = info.consumed.iter().filter(|c| c.is_everywhere && !c.used);
        let unused = unused.filter(|c| !is_taken_over(c.name.span));
        let unused: Vec<_> = unused.map(|c| c.name).collect();
        let (of, word) = (info.name, self.comp_word(comp));
        for name in unused {
            let line = self.without_consumed(comp, name.span);
            self.report(
                Diagnostic::warning(
                    "needs.unused",
                    name.span,
                    format!("the {word} `{of}` doesn't use `{}`", name.name),
                )
                .fix(
                    FixStatus::Certain,
                    format!("remove `{}`", name.name),
                    line,
                    "",
                ),
            );
        }
        // Others see everything of a service, and a drawing has nothing else.
        let sort = self.comps[comp].sort;
        if !matches!(sort, Sort::Component | Sort::Gesture) || self.has_mistake(comp) {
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
