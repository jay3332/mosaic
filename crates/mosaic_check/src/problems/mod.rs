//! What is wrong with how a program looks and how it is used, where the code alone says so: for every size of the window, and in
//! every theme that the program uses. `mosaic_scene::dump` finds the rest when a window is painted, and says it in the same words.
//!
//! Something that the code doesn't decide is never reported here: what a component is given from outside, a rule that may
//! change it, or what another component does with the views that it is given.

mod around;
mod called;
mod captions;
mod carrying;
mod commands;
mod contrast;
mod date;
mod dragging;
mod focus;
mod headings;
mod keys;
mod lines;
mod models;
mod overflow;
mod pictures;
mod provide;
mod rings;
mod silent;
mod sounds;
mod targets;

use std::cell::RefCell;

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, FixStatus, SourceMap, Span, Symbol};
use mosaic_ir::opt::evaluate::{Evaluator, Outcome, TokenValues};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Attr, CompId, CompUse, Const, Expr, ExprKind, Node, Program, Rule};

use crate::apps::targets::TARGETS;
use crate::checker::Checker;
use crate::comps::Sort;
use crate::consts::STEPS;
use crate::themes::contrast::Colors;
use around::{Each, Facts, Step, each_view};

/// The number of the case of a size that has a length.
const LENGTH: u32 = 3;

/// Looks at the views of one component after the other.
struct Look<'c> {
    program: &'c Program,
    facts: &'c Facts,
    themes: Vec<&'c TokenValues>,
    evaluator: &'c RefCell<Evaluator<'c>>,
    is_library: &'c dyn Fn(CompId) -> bool,
    in_library: &'c dyn Fn(Span) -> bool,
    sources: &'c SourceMap,
    terminal: &'c InTerminal,
    of: CompId,
    found: Vec<Diagnostic>,
}

/// Whether the app says that it runs in terminals, where everything is made of cells.
enum InTerminal {
    No,
    /// And nowhere else.
    Only,
    /// And on these targets.
    Beside(Vec<Symbol>),
}

impl Checker<'_> {
    fn in_terminal(&self) -> InTerminal {
        let has_terminal = self.themes.app.as_ref().is_some_and(|app| app.has_terminal);
        let Some(app) = self.program.app.as_ref().filter(|_| has_terminal) else {
            return InTerminal::No;
        };
        let mut others = app.targets.clone();
        if others.is_empty() {
            others.extend(TARGETS.map(Symbol::new));
        }
        others.retain(|target| *target != "terminal");
        if others.is_empty() {
            InTerminal::Only
        } else {
            InTerminal::Beside(others)
        }
    }

    /// Finds what can't be hit, seen or found. `themes` are the values of all tokens in each theme of the program, and
    /// `usual` those of the usual theme if the others are there for tests alone.
    pub(crate) fn problems(&mut self, themes: &[Colors], usual: Option<&TokenValues>) {
        let mut found = Vec::new();
        {
            let facts = Facts::of(&self.program);
            let is_library = |comp: CompId| self.project.is_std(self.program.comps[comp].span.file);
            let in_library = |span: Span| self.project.is_std(span.file);
            let evaluator = RefCell::new(Evaluator::new(&self.program, STEPS));
            let terminal = self.in_terminal();
            let none = evaluator.borrow_mut().tokens(|_| None);
            for comp in self.program.comps.indices().filter(|c| !is_library(*c)) {
                let there = themes.iter().filter(|theme| theme.is_around(comp));
                let mut there: Vec<&TokenValues> = there.map(|theme| &theme.values).collect();
                match usual {
                    _ if there.is_empty() => there.push(&none),
                    Some(usual) => there.push(usual),
                    None => {}
                }
                let mut look = Look {
                    program: &self.program,
                    facts: &facts,
                    themes: there,
                    evaluator: &evaluator,
                    is_library: &is_library,
                    in_library: &in_library,
                    sources: &self.project.sources,
                    terminal: &terminal,
                    of: comp,
                    found: Vec::new(),
                };
                look.small_controls();
                look.only_dragged();
                look.only_in_menus();
                each_view(&self.program, comp, &mut look);
                found.append(&mut look.found);
            }
        }
        let is_library = |span: Span| self.project.is_std(span.file);
        let with_headings = headings::WithHeadings::of(&self.program);
        for (comp, of) in self.program.comps.iter_enumerated() {
            if !is_library(of.span) {
                let program = &self.program;
                found.extend(headings::jumps(program, &with_headings, &is_library, comp));
                found.append(&mut provide::outer_uses(program, comp));
            }
        }
        let is_asked = |comp: CompId| {
            self.comps[comp].sort == Sort::Component && !is_library(self.program.comps[comp].span)
        };
        let is_made = |comp: CompId| self.comps[comp].made_for.is_some();
        found.append(&mut focus::lost(&self.program, &is_asked, &is_made));
        found.append(&mut date::old_dates(
            &self.program,
            &is_library,
            &self.project.sources,
        ));
        found.append(&mut overflow::lists_without_scroll(
            &self.program,
            &is_library,
        ));
        found.append(&mut sounds::sounds(&self.program, &is_library));
        found.append(&mut carrying::carried(&self.program, &is_library));
        self.diagnostics.append(&mut found);
    }
}

impl Each for Look<'_> {
    fn node(&mut self, node: &Node, around: &[Step<'_>]) {
        self.small_view(node, around);
        self.control_in_picture(node, around);
        self.no_ring(node, around);
        self.faint_text(node, around);
        self.silent(node, around);
        self.other_name(node);
        self.waits_for_key(node);
        self.commands_of(node);
    }

    fn usage(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        self.lost_line(usage, around);
        self.component_in_picture(usage, around);
        self.no_ring_of(usage, around);
        self.other_name_of(usage);
        self.waits_for_key_of(usage);
        self.commands_of_usage(usage);
        self.names_of_model(usage, around);
        self.no_captions(usage);
    }
}

impl Look<'_> {
    /// What a value is in each theme, if all of them have one that doesn't depend on anything else.
    fn in_each(&self, value: &Expr) -> Option<Vec<Expr>> {
        let mut globals = Vec::new();
        each_expr(value, &mut |e| {
            if let ExprKind::Global(id) = e.kind {
                globals.push(id);
            }
        });
        if !globals.is_empty() {
            self.evaluator.borrow_mut().globals(globals);
        }
        let evaluator = self.evaluator.borrow();
        let values = self.themes.iter().map(|theme| {
            let (outcome, value) = evaluator.in_theme(theme, value);
            value.filter(|_| outcome == Outcome::Done)
        });
        values.collect()
    }

    /// The length that is given, in the theme in which it is largest. `None` if it isn't always the same.
    fn largest(&self, value: &Expr) -> Option<f64> {
        let lengths = self.in_each(value)?;
        let lengths = lengths.iter().map(length);
        lengths.reduce(|a, b| Some(a?.max(b?))).flatten()
    }

    /// The value of a property that goes on to what is inside, if it is certain which one a view has.
    fn inherited<'n>(&self, node: &'n Node, around: &[Step<'n>], prop: PropId) -> Option<&'n Attr> {
        let mut at = node;
        let mut outer = around.iter().rev();
        loop {
            // Where another theme begins, this starts again.
            let is_open = has_any(&[], &at.rules, &[prop])
                || has_any(&at.attrs, &at.rules, &[PropId::Theme])
                || self.facts.is_given(self.of, at, &[prop, PropId::Theme]);
            if is_open {
                return None;
            }
            if let Some(found) = at.attrs.iter().find(|attr| attr.prop == prop) {
                return Some(found);
            }
            let Some(Step::Node(next)) = outer.next() else {
                return None;
            };
            at = next;
        }
    }

    /// Proposes one more argument for the call of a component.
    fn with_argument(
        &self,
        found: Diagnostic,
        usage: &CompUse,
        title: &str,
        new: &str,
    ) -> Diagnostic {
        let span = usage.span;
        let file = self.sources.file(span.file);
        let Some(text) = file.text.get(span.start as usize..span.end as usize) else {
            return found;
        };
        let (at, text) = match text.split_once('(') {
            Some((name, rest)) => {
                let at = span.start + name.len() as u32 + 1;
                let is_only = rest.trim_start().starts_with(')');
                let comma = if is_only { "" } else { ", " };
                (Span::new(span.file, at, at), format!("{new}{comma}"))
            }
            None => (span.at_end(), format!("({new})")),
        };
        found.fix(FixStatus::Likely, title, at, text)
    }
}

/// How many px a size is, if it is a length.
fn length(size: &Expr) -> Option<f64> {
    match &size.kind {
        ExprKind::Const(Const::Float(value)) => Some(*value),
        ExprKind::Const(Const::Int(value)) => Some(*value as f64),
        ExprKind::Some(inner) => length(inner),
        ExprKind::Variant(LENGTH, parts) => length(parts.first()?),
        _ => None,
    }
}

/// A case of an enum of the runtime, such as a role, if that is always the same.
fn case(attrs: &[Attr], prop: PropId) -> Option<u8> {
    let mut value = &attrs.iter().find(|attr| attr.prop == prop)?.value.expr;
    while let ExprKind::Some(inner) = &value.kind {
        value = inner;
    }
    match &value.kind {
        ExprKind::Variant(case, _) => u8::try_from(*case).ok(),
        _ => None,
    }
}

/// Whether one of these properties gets a value, always or by a rule.
fn has_any(attrs: &[Attr], rules: &[Rule], props: &[PropId]) -> bool {
    let of_rules = rules.iter().flat_map(|rule| &rule.attrs);
    attrs
        .iter()
        .chain(of_rules)
        .any(|attr| props.contains(&attr.prop))
}
