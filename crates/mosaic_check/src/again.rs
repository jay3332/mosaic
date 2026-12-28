//! Taking back what was found in code that is checked more than once.

use mosaic_base::Span;

use crate::checker::Checker;
use crate::text::is_inside;

/// How much was found before some code was checked.
#[derive(Clone, Copy)]
pub(crate) struct Before {
    pub diagnostics: usize,
    references: usize,
    types: usize,
    definitions: usize,
    unused: usize,
    stale: usize,
    crosswise: usize,
    straight: usize,
    passed: usize,
    quantified: usize,
    drop_conditions: usize,
    works: usize,
    proofs: usize,
}

impl Checker<'_> {
    pub fn before(&self) -> Before {
        Before {
            diagnostics: self.diagnostics.len(),
            references: self.index.references.len(),
            types: self.index.types.len(),
            definitions: self.index.definitions.len(),
            unused: self.pending_unused.len(),
            stale: self.pending_stale.len(),
            crosswise: self.pending_crosswise.len(),
            straight: self.straight.len(),
            passed: self.passed.len(),
            quantified: self.quantified.len(),
            drop_conditions: self.drop_conditions.len(),
            works: self.works.len(),
            proofs: self.pending_proofs.len(),
        }
    }

    /// Takes back everything that was found in some code. What was found elsewhere meanwhile, in constants that it mentions,
    /// stays.
    pub fn take_back(&mut self, before: Before, code: Span) {
        self.take_back_names(before, code);
        let definitions = &mut self.index.definitions.raw;
        let new = &definitions[before.definitions..];
        if new.iter().all(|d| is_inside(d.span, code)) {
            definitions.truncate(before.definitions);
        }
    }

    /// The same for a declaration whose definitions are still needed.
    pub fn take_back_names(&mut self, before: Before, code: Span) {
        let outside = |s: Span| !is_inside(s, code);
        keep(&mut self.diagnostics, before.diagnostics, |d| {
            // A circle is only found once, while the type of a cell isn't known yet.
            outside(d.place_in_code()) || matches!(d.code, "computed.cycle" | "state.order")
        });
        let index = &mut self.index;
        keep(&mut index.references, before.references, |r| outside(r.0));
        keep(&mut index.types, before.types, |t| outside(t.0));
        keep(&mut self.pending_unused, before.unused, |p| {
            outside(p.diagnostic.span)
        });
        keep(&mut self.pending_stale, before.stale, |p| {
            outside(p.diagnostic.span)
        });
        keep(&mut self.pending_crosswise, before.crosswise, |p| {
            outside(p.0.span)
        });
        keep(&mut self.straight, before.straight, |call| {
            outside(call.span)
        });
        keep(&mut self.passed, before.passed, |p| outside(p.span));
        keep(&mut self.quantified, before.quantified, |effects| {
            effects.iter().all(|e| outside(e.span))
        });
        keep(
            &mut self.drop_conditions,
            before.drop_conditions,
            |effects| effects.iter().all(|e| outside(e.span)),
        );
        keep(&mut self.works, before.works, |w| outside(w.call));
        keep(&mut self.pending_proofs, before.proofs, |p| {
            outside(p.value.span)
        });
    }
}

/// Keeps those after the first `from` that should stay.
pub(crate) fn keep<T>(all: &mut Vec<T>, from: usize, stays: impl Fn(&T) -> bool) {
    let new = all.split_off(from);
    all.extend(new.into_iter().filter(stays));
}
