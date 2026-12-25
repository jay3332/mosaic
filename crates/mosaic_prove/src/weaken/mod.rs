//! Finds specs that say less than they did in an older version of the program.
//!
//! Only a person may weaken a spec. So whoever changes a program, the specs before and after are compared, and `mosaic check` fails if a component
//! doesn't promise everything that it promised, until somebody has seen the difference and run `mosaic approve`. Both programs are given as
//! the checker made them, before `mono`, which leaves out what isn't used.
//!
//! The comparison is about the statements alone (see [`Norm`]). What the new program does isn't asked: a spec that is weakened while the program
//! still happens to meet the old one is the first half of breaking it.

mod approvals;
mod norm;
mod reader;

use std::collections::HashMap;

use mosaic_base::{Diagnostic, SourceMap, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CellKind, Code, CompId, Component, Expr, ExprKind, Kernel, Program, Verify};

pub use approvals::{Approval, Approvals};
pub use norm::{Most, Norm};
use reader::Reader;

use crate::key;

/// Something whose spec says less than before.
#[derive(Clone, Debug)]
pub struct Weakened {
    /// The component or kernel, by its path in the program.
    pub path: Symbol,
    /// Its name.
    pub name: Symbol,
    /// What doesn't follow from the new spec.
    pub lost: Vec<Lost>,
    /// Stands for the new spec in `mosaic.lock`. The same for specs that say the same.
    pub spec: String,
    /// Where the component is in the new program, if it is still there.
    pub span: Option<Span>,
}

/// A part of a spec that is missing or new.
#[derive(Clone, PartialEq, Debug)]
pub struct Lost {
    /// What about it.
    pub how: How,
    /// Where it is: in the new program for [`How::Assumed`], otherwise in the old one.
    pub span: Span,
}

/// See [`Lost`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// An `assert` doesn't follow any more.
    Asserted,
    /// A new `given`, or a condition of the type of a property, leaves out inputs that counted before.
    Assumed,
    /// A `budget` is gone or higher.
    Budgeted,
    /// The component isn't there any more, or has another name.
    Gone,
    /// A kernel is checked less strictly than before.
    Checked,
    /// A kernel may be slower than before.
    Kept,
}

/// The clauses of one `spec`.
#[derive(Default)]
struct Clauses {
    /// With the conditions of the types of properties.
    givens: Vec<Given>,
    asserts: Vec<(Norm, Span)>,
    /// What is measured on which device.
    budgets: Vec<(Option<Symbol>, Option<Most>, Span)>,
}

#[derive(Clone)]
struct Given {
    holds: Norm,
    span: Span,
    /// The properties that it is about, if it is about nothing else.
    only: Option<Vec<Symbol>>,
}

/// Compares every spec of two versions of a program. What has been approved is in the result too: see [`Approvals::covers`].
pub fn weakened(old: &Program, new: &Program) -> Vec<Weakened> {
    let mut all = Vec::new();
    let now = new.comps.iter_enumerated().map(|(id, c)| (c.path, id));
    let now: HashMap<Symbol, CompId> = now.collect();
    for (id, before) in old.comps.iter_enumerated() {
        if before.specs.is_empty() {
            continue;
        }
        let Some(now) = now.get(&before.path).copied() else {
            all.push(Weakened {
                path: before.path,
                name: before.name,
                lost: vec![Lost {
                    how: How::Gone,
                    span: before.span,
                }],
                spec: "gone".into(),
                span: None,
            });
            continue;
        };
        let props = &before.props;
        let props: Vec<_> = props.iter().map(|p| before.cells[p.cell].name).collect();
        let new_specs = clauses(new, now, "new");
        let lost = lost(&clauses(old, id, "old"), &new_specs, &props);
        if !lost.is_empty() {
            all.push(Weakened {
                path: before.path,
                name: before.name,
                lost,
                spec: hash(&new_specs),
                span: Some(new.comps[now].span),
            });
        }
    }
    all.extend(kernels(old, new));
    all
}

fn clauses(program: &Program, comp: CompId, side: &'static str) -> Vec<Clauses> {
    let mut reader = Reader::new(program, comp, side);
    let this = &program.comps[comp];
    // Properties whose type has a condition can't be anything either.
    let mut of_types = Vec::new();
    for prop in &this.props {
        if let Some(holds) = reader.type_condition(prop.cell) {
            let cell = &this.cells[prop.cell];
            of_types.push(Given {
                holds,
                span: cell.span,
                only: Some(vec![cell.name]),
            });
        }
    }
    let specs = this.specs.iter().map(|spec| {
        let givens = spec.givens.iter().map(|given| Given {
            holds: reader.condition(given),
            span: given.expr.span,
            only: only_properties(this, given),
        });
        let givens = of_types.iter().cloned().chain(givens).collect();
        let asserts = spec.asserts.iter();
        let asserts = asserts
            .map(|e| (reader.condition(e), e.expr.span))
            .collect();
        let budgets = spec.budgets.iter();
        let budgets = budgets.map(|(code, device)| (*device, reader.budget(code), code.expr.span));
        Clauses {
            givens,
            asserts,
            budgets: budgets.collect(),
        }
    });
    specs.collect()
}

/// The properties that a condition is about, if it is about nothing else.
fn only_properties(comp: &Component, code: &Code) -> Option<Vec<Symbol>> {
    struct Inputs<'a> {
        comp: &'a Component,
        found: Option<Vec<Symbol>>,
    }
    impl Visitor for Inputs<'_> {
        fn expr(&mut self, e: &Expr) {
            let is_other = match &e.kind {
                ExprKind::Cell(id) => {
                    let cell = &self.comp.cells[*id];
                    if let (CellKind::Prop, Some(found)) = (&cell.kind, &mut self.found) {
                        found.push(cell.name);
                    }
                    !matches!(cell.kind, CellKind::Prop)
                }
                ExprKind::SpecSelf => true,
                // A function of the component can read whatever it has.
                ExprKind::Call(..) | ExprKind::CallValue(..) | ExprKind::Closure(..) => true,
                _ => false,
            };
            if is_other {
                self.found = None;
            }
            read::walk_expr(self, e);
        }
    }
    let mut inputs = Inputs {
        comp,
        found: Some(Vec::new()),
    };
    inputs.expr(&code.expr);
    inputs.found
}

/// What the new specs of a component don't say any more. `known` are the properties that it had before.
fn lost(old: &[Clauses], new: &[Clauses], known: &[Symbol]) -> Vec<Lost> {
    let mut all: Vec<Lost> = Vec::new();
    let mut add = |how, span| {
        let lost = Lost { how, span };
        if !all.contains(&lost) {
            all.push(lost);
        }
    };
    let all_of = |specs: &[&Clauses]| {
        let asserts = specs.iter().flat_map(|spec| &spec.asserts);
        Norm::all(asserts.map(|(holds, _)| holds.clone()))
    };
    for before in old {
        let inputs = Norm::all(before.givens.iter().map(|given| given.holds.clone()));
        // Conditions that leave out inputs that count here.
        let narrower = |spec: &Clauses| -> Vec<Span> {
            let givens = spec.givens.iter().filter(|given| {
                let is_new = |names: &Vec<Symbol>| {
                    !names.is_empty() && names.iter().all(|name| !known.contains(name))
                };
                !given.only.as_ref().is_some_and(is_new) && !inputs.implies(&given.holds)
            });
            givens.map(|given| given.span).collect()
        };
        let as_wide: Vec<_> = new.iter().filter(|s| narrower(s).is_empty()).collect();
        let promised = all_of(&as_wide);
        for (holds, span) in &before.asserts {
            if promised.implies(holds) {
                continue;
            }
            // Is it still there, for fewer inputs?
            let says_it = new.iter().find(|spec| all_of(&[spec]).implies(holds));
            match says_it {
                Some(spec) => {
                    for span in narrower(spec) {
                        add(How::Assumed, span);
                    }
                }
                None => add(How::Asserted, *span),
            }
        }
        for (device, most, span) in &before.budgets {
            let mut budgets = new.iter().flat_map(|spec| &spec.budgets);
            let is_kept = budgets.any(|(other, limit, _)| {
                let (Some(limit), Some(most)) = (limit, most) else {
                    return false;
                };
                other == device && Norm::Most(limit.clone()).implies(&Norm::Most(most.clone()))
            });
            if !is_kept {
                add(How::Budgeted, *span);
            }
        }
    }
    all
}

/// Stands for what the specs of a component say.
fn hash(specs: &[Clauses]) -> String {
    let mut texts: Vec<String> = Vec::new();
    for spec in specs {
        let mut text: Vec<String> = Vec::new();
        text.extend(
            spec.givens
                .iter()
                .map(|given| format!("given {}", given.holds)),
        );
        text.extend(
            spec.asserts
                .iter()
                .map(|(holds, _)| format!("assert {holds}")),
        );
        text.extend(spec.budgets.iter().map(|(on, most, _)| {
            let most = most.clone().map(Norm::Most);
            format!("budget {most:?} on {on:?}")
        }));
        text.sort();
        texts.push(text.join("\n"));
    }
    texts.sort();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    format!("{:032x}", key::hash(&texts))
}

/// How strictly a kernel is checked: runs with random inputs, where a proof is more than any number of them.
fn strictness(kernel: &Kernel) -> u64 {
    match kernel.verify {
        Verify::Exhaustive | Verify::Solver => u64::MAX,
        Verify::Sampled(runs) => runs.min(u64::MAX - 1),
    }
}

fn kernels(old: &Program, new: &Program) -> Vec<Weakened> {
    let mut all = Vec::new();
    for before in &old.kernels {
        let name = old.funcs[before.func].name;
        let mut now = new.kernels.iter();
        let Some(now) = now.find(|kernel| new.funcs[kernel.func].name == name) else {
            continue;
        };
        let span = old.funcs[before.func].span;
        let mut lost = Vec::new();
        if strictness(now) < strictness(before) {
            let how = How::Checked;
            lost.push(Lost { how, span });
        }
        let enough = |program, kernel: &Kernel, side| {
            let keep = kernel.keep?;
            Some(Reader::outside(program, side).enough(keep))
        };
        let (kept, kept_before) = (enough(new, now, "new"), enough(old, before, "old"));
        // Something slower is kept now.
        if kept_before.is_some_and(|before| !kept.as_ref().is_some_and(|now| now.implies(&before)))
        {
            let how = How::Kept;
            lost.push(Lost { how, span });
        }
        if !lost.is_empty() {
            all.push(Weakened {
                path: name,
                name,
                lost,
                spec: match kept {
                    Some(kept) => format!("{:?}, keep if {kept}", now.verify),
                    None => format!("{:?}", now.verify),
                },
                span: Some(new.funcs[now.func].span),
            });
        }
    }
    all
}

impl Weakened {
    /// The problem for people. The sources are those of the two versions.
    pub fn diagnostic(&self, old: &SourceMap, new: &SourceMap) -> Diagnostic {
        let name = self.name;
        let is_gone = self.lost.iter().any(|lost| lost.how == How::Gone);
        let message = if is_gone {
            format!("`{name}` and its spec are gone")
        } else {
            format!("the spec of `{name}` promises less than before")
        };
        // Something that isn't there any more has no place. The file where it was is the closest.
        let place = || {
            let was = self.lost.first().map(|lost| lost.span.file);
            let file = was.and_then(|file| new.find(&old.file(file).path));
            Span::new(file.unwrap_or_default(), 0, 0)
        };
        let span = self.span.unwrap_or_else(place);
        let mut diagnostic = Diagnostic::error("spec.weakened", span, message);
        for lost in &self.lost {
            let before = || one_line(old.slice(lost.span));
            let note = match lost.how {
                How::Assumed => {
                    let what = "this leaves out inputs that counted before";
                    diagnostic = diagnostic.label(lost.span, what);
                    continue;
                }
                How::Asserted => format!("No longer promised: `assert {}`.", before()),
                How::Budgeted => format!("No longer promised: `budget {}`.", before()),
                How::Gone => "If it has another name now, that counts too.".into(),
                How::Checked => "Fewer inputs are checked than before.".into(),
                How::Kept => "A version may be slower than before.".into(),
            };
            diagnostic = diagnostic.note(note);
        }
        diagnostic.note("Only a person can accept this, with `mosaic approve`.")
    }
}

/// Source without its line breaks and what is before the lines.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
