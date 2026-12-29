//! Code that doesn't run in the order in which it is checked: a loop runs again after what its body has changed, and some arguments
//! are checked after others that stand behind them, because those say what their types are.
//!
//! What was proved there is proved once more, without the facts that have ended by the time it runs.

use std::ops::Range;

use mosaic_base::Span;
use mosaic_ir::{Conversion, Expr, ExprKind, RefinedId};

use super::Body;
use super::changes::Changes;
use super::proof::only_in_first_round;
use crate::refine::{Facts, Term, fits};

/// A value that was shown to be one of a refinement type.
pub(super) struct Proved {
    pub id: RefinedId,
    pub value: Expr,
    pub span: Span,
    pub term: Term,
    /// What was known there.
    pub facts: Facts,
}

/// Where code begins that can run more than once.
pub(super) struct Begin {
    facts: Facts,
    proved: usize,
}

/// Why a fact doesn't hold where it was used.
#[derive(Clone, Copy)]
enum Ended {
    InLoop,
    Before,
}

/// Parts of an expression, which run one after the other as they are written, whatever the order in which they are checked.
pub(super) struct Parts {
    start: Facts,
    done: Vec<Done>,
    /// Where the last part stands that has changed something.
    last_change: Option<u32>,
    /// One was checked after such a part that stands behind it.
    is_mixed: bool,
}

/// A part that was checked.
struct Done {
    at: u32,
    /// What was known where it began, also by the parts before it: a condition in one of them can say something about all that follows, if its
    /// other branch leaves.
    start: Facts,
    changes: Changes,
    proved: Range<usize>,
}

impl Body<'_, '_> {
    /// What is known and proved where a loop begins.
    pub(super) fn begins(&self) -> Begin {
        Begin {
            facts: self.flow.fork(),
            proved: self.flow.proved.len(),
        }
    }

    /// Ends what a loop changes. That is gone from its second round on, so nothing in the loop may need it.
    pub(super) fn repeats(&mut self, begin: &Begin, changes: &Changes) {
        if !self.flow.is_on() || changes.is_empty() {
            return;
        }
        let all = begin.proved..self.flow.proved.len();
        self.prove_again(all, &begin.facts, changes, Ended::InLoop);
        self.end_changed(changes);
    }

    /// Before the parts of an expression.
    pub(super) fn parts_begin(&self) -> Parts {
        Parts {
            start: self.flow.fork(),
            done: Vec::new(),
            last_change: None,
            is_mixed: false,
        }
    }

    /// Checks the part that stands at `at`, with what is known when it runs.
    pub(super) fn ordered(
        &mut self,
        parts: &mut Parts,
        at: Span,
        check: impl FnOnce(&mut Self) -> Expr,
    ) -> Expr {
        if !self.flow.is_on() {
            return check(self);
        }
        let proved = self.flow.proved.len();
        self.known_at(parts, at.start);
        let start = self.flow.fork();
        let value = check(self);
        // A lambda that is a part itself is called when all of them have their values.
        let changes = match is_lambda(&value) {
            true => Changes::default(),
            false => self.changes_of(&value),
        };
        self.is_done(parts, at.start, start, changes, proved);
        value
    }

    /// Goes on with the value of a part that was checked before, when more is known about its type.
    pub(super) fn part_again(
        &mut self,
        parts: &mut Parts,
        at: Span,
        convert: impl FnOnce(&mut Self) -> Expr,
    ) -> Expr {
        if !self.flow.is_on() {
            return convert(self);
        }
        let proved = self.flow.proved.len();
        self.known_at(parts, at.start);
        let start = self.flow.fork();
        let value = convert(self);
        self.is_done(parts, at.start, start, Changes::default(), proved);
        value
    }

    /// Goes on behind all parts.
    pub(super) fn parts_end(&mut self, parts: &Parts) {
        if parts.is_mixed {
            self.known_after(parts, u32::MAX);
        }
    }

    /// Ends what was only known because of the order in which the parts were checked.
    fn known_at(&mut self, parts: &mut Parts, at: u32) {
        parts.is_mixed |= parts.last_change.is_some_and(|last| at < last);
        if parts.is_mixed {
            self.known_after(parts, at);
        }
    }

    /// Goes back to what was known before all parts, without what those up to a place have changed.
    fn known_after(&mut self, parts: &Parts, at: u32) {
        self.flow.back(parts.start.clone());
        for done in parts.done.iter().filter(|done| done.at <= at) {
            self.end_changed(&done.changes);
        }
    }

    fn is_done(
        &mut self,
        parts: &mut Parts,
        at: u32,
        start: Facts,
        changes: Changes,
        proved: usize,
    ) {
        if !changes.is_empty() {
            for later in parts.done.iter().filter(|done| done.at > at) {
                let proved = later.proved.clone();
                self.prove_again(proved, &later.start, &changes, Ended::Before);
            }
            parts.last_change = parts.last_change.max(Some(at));
        }
        let proved = proved..self.flow.proved.len();
        if !changes.is_empty() || !proved.is_empty() {
            parts.done.push(Done {
                at,
                start,
                changes,
                proved,
            });
        }
    }

    /// Proves some values once more, when the facts from before them that are about `changes` no longer hold.
    fn prove_again(&mut self, which: Range<usize>, old: &Facts, changes: &Changes, why: Ended) {
        let changed = self.changed_parts(changes);
        for i in which {
            let proved = &mut self.flow.proved[i];
            let terms = &mut self.c.terms;
            let gone = proved.facts.end_old(terms, old, &changed, changes.states);
            let Some(gone) = gone else {
                continue;
            };
            let (id, span) = (proved.id, proved.span);
            let Some(refinement) = self.c.refinement(id) else {
                continue;
            };
            let proved = &self.flow.proved[i];
            let Err(misfit) = fits(&mut self.c.terms, &proved.facts, proved.term, refinement)
            else {
                continue;
            };
            let about = self.c.terms.show_changed(gone);
            let note = match why {
                Ended::InLoop => only_in_first_round(&about),
                Ended::Before => format!(
                    "what stands in front of this can change {about}, so what was known about it before doesn't hold here"
                ),
            };
            let diagnostic = self.unproved(id, &misfit, &proved.value, span);
            self.report(diagnostic.note(note));
            // Said once is enough.
            self.flow.proved[i].facts = Facts::new();
        }
    }
}

/// Whether a value is a function that was written there.
fn is_lambda(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Closure(..) => true,
        ExprKind::Convert(Conversion::Wrap | Conversion::Refine, of) => is_lambda(of),
        _ => false,
    }
}
