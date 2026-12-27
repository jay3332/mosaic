//! Functions that cells keep. What they read can change without another function in the cell, and then whoever calls them has to hear of it:
//! see [`mosaic_ir::answers`]. Such cells are marked as usual, and the instance knows which of them these functions read.

use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::answers::{Answers, is_loose};
use mosaic_ir::{CellId, CellKind, CompId, ContextId};

use crate::code::Gen;
use crate::js::tree::Binary;
use crate::js::{self, Name, Stmt};

impl Gen<'_> {
    /// The cells of a component that such functions read.
    pub(in crate::code) fn read_by_kept(&self, comp: CompId) -> BitSet {
        (self.answers.as_ref()).map_or_else(BitSet::new, |answers| answers.read(comp).clone())
    }

    /// `o._asked = 5` and `o._loose = 2`, the bits of these cells. The second are those that are [`is_loose`].
    pub(super) fn declare_kept(&mut self, comp: CompId) {
        let (mut kept, mut loose) = (0, 0);
        for id in self.read_by_kept(comp).iter().map(CellId::new) {
            let cell = &self.program.comps[comp].cells[id];
            let is_derived = matches!(cell.kind, CellKind::Computed(_) | CellKind::Let(_));
            if cell.block.is_some() || is_derived {
                continue;
            }
            let bits = self.cells().bits(id).map_or(0, |(_, bits)| bits);
            if is_loose(self.program, cell) {
                loose |= bits;
            } else {
                kept |= bits;
            }
        }
        // Many cells can share the last bit.
        for (name, bits) in [("_asked", kept & !loose), ("_loose", loose)] {
            if bits != 0 {
                let member = self.owner().named(Name::new(name));
                let set = js::Expr::assign(member, js::Expr::int(bits.into()));
                self.out.push(Stmt::expr(set));
            }
        }
    }

    /// The same for a context that the instance reads, whose place is `at`. It tells by itself, because it can change when the instance is gone.
    pub(super) fn declare_kept_context(&mut self, context: ContextId, at: &js::Expr) {
        let is_read = |answers: &Answers| answers.reads_context(context);
        if self.answers.as_ref().is_some_and(is_read) {
            let is_loose = !(self.program).can_be_compared(self.program.contexts[context].ty);
            let name = if is_loose { "_loose" } else { "_asked" };
            let member = at.clone().named(Name::new(name));
            (self.out).push(Stmt::expr(js::Expr::assign(member, js::Expr::int(1))));
        }
    }

    /// The same for a fact about the surroundings, which is bit `bit` of `at`.
    pub(in crate::code) fn declare_kept_fact(&mut self, fact: &str, at: &js::Expr, bit: i64) {
        let is_read = |answers: &Answers| answers.facts().any(|name| name == fact);
        if self.answers.as_ref().is_some_and(is_read) {
            let member = at.clone().named(Name::new("_asked"));
            let all = Box::new((member, js::Expr::int(bit)));
            (self.out).push(Stmt::expr(js::Expr::Assign(Some(Binary::BitOr), all)));
        }
    }

    /// What a block does around the statement that gives it another value for some names, if functions that cells keep read them: `before` and `after`.
    /// `cells` are the names, with how each is read, and `is_changed` says that parts of the value were changed in place.
    pub(in crate::code) fn tell_kept(
        &mut self,
        cells: &[(CellId, js::Expr)],
        is_changed: Option<&js::Expr>,
    ) -> (Vec<Stmt>, Vec<Stmt>) {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let Some(comp) = self.body.cells.comp().filter(|_| self.answers.is_some()) else {
            return (before, after);
        };
        let kept = self.read_by_kept(comp);
        for (id, read) in cells.iter().filter(|(id, _)| kept.contains(id.index())) {
            let cell = &self.program.comps[comp].cells[*id];
            let (ty, is_loose) = (cell.ty, is_loose(self.program, cell));
            let args = is_loose.then(|| js::Expr::int(1)).into_iter().collect();
            let mut ask = self.call("askAgain", args, Span::default());
            if !is_loose {
                let was = self.var("was");
                before.push(Stmt::constant(was, read.clone()));
                let mut is_new = match self.same(ty) {
                    Some(same) => {
                        let values = vec![was.into(), read.clone()];
                        js::Expr::call(same, values, Span::default()).negated()
                    }
                    None => js::Expr::binary(Binary::Ne, was.into(), read.clone()),
                };
                if let Some(is_changed) = is_changed {
                    is_new = js::Expr::binary(Binary::Or, is_new, is_changed.clone());
                }
                ask = js::Expr::binary(Binary::And, is_new, ask);
            }
            after.push(Stmt::expr(ask));
        }
        (before, after)
    }
}
