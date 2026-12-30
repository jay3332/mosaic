//! Checks that what the text of a program decides is written down, and covers what is still there (see [`crate::text`]).

use mosaic_base::{BitSet, Idx};

use super::{Validator, cell_names};
use crate::{
    CellId, CellKind, Code, CompId, Sides, print, text,
    visit::{Visitor, read},
};

impl Validator<'_> {
    /// `named_lets` are the `let`s of the component that functions name.
    pub(super) fn text(&mut self, id: CompId, named_lets: &BitSet) {
        let program = self.program;
        let comp = &program.comps[id];
        for cell in comp.kept.iter() {
            let decl = comp.cells.get(CellId::new(cell));
            let is_let = decl.is_some_and(|decl| matches!(decl.kind, CellKind::Let(_)));
            self.ensure(is_let, || {
                format!("cell {cell} is recorded as a `let` that functions name but isn't one")
            });
        }
        let named = text::uses_size(comp);
        let Some(uses) = comp.uses_size else {
            let mut kinds = comp.cells.iter().map(|cell| &cell.kind);
            let loads = kinds.any(|kind| matches!(kind, CellKind::Async { .. }));
            self.ensure(!named.any() && !loads, || {
                "what its text says about sizes and inputs isn't written down".into()
            });
            return;
        };
        self.ensure(
            named_lets.iter().all(|cell| comp.kept.contains(cell)),
            || {
                let named = cell_names(program, Some(id), named_lets);
                let kept = cell_names(program, Some(id), &comp.kept);
                format!("functions name the `let`s {named} but only {kept} are recorded")
            },
        );
        for (side, is_named, is_used) in [
            ("width", named.width, uses.width),
            ("height", named.height, uses.height),
        ] {
            self.ensure(is_used || !is_named, || {
                format!("names `self.{side}` but is recorded as not using it")
            });
        }
        let mut codes = Codes {
            v: self,
            comp: id,
            uses,
        };
        codes.component(comp);
        for cell in &comp.cells {
            let CellKind::Async { call, text, .. } = &cell.kind else {
                continue;
            };
            let name = cell.name;
            let Some(text) = text else {
                self.error(format!("the inputs of `{name}` aren't written down"));
                continue;
            };
            let sorted = text.inputs.is_sorted_by(|a, b| a < b);
            self.ensure(sorted, || {
                format!("the inputs of `{name}` aren't in the order of the cells")
            });
            let inputs = text.inputs.iter().map(|cell| cell.index()).collect();
            let mut both = text.written.clone();
            both.union_with(&text::writes(program, &call.expr));
            self.ensure(!both.intersects(&inputs), || {
                let inputs = cell_names(program, Some(id), &inputs);
                format!("one of the inputs {inputs} of `{name}` is written by its call")
            });
            let now = text::named(program, id, &call.expr, &both);
            let mut known = inputs;
            known.union_with(&text.written);
            // Where the call has the code of a computed value in it by now, it names what that is made from.
            let known = text::with_sources(program, id, &known);
            // A computed value may have named something that the call writes, and doesn't by now. Then only what it is made from is recorded.
            let is_known = |cell: usize| {
                let sources = text::with_sources(program, id, &BitSet::from_iter([cell]));
                sources.iter().all(|cell| {
                    let kind = comp.cells.get(CellId::new(cell)).map(|cell| &cell.kind);
                    known.contains(cell)
                        || matches!(kind, Some(CellKind::Computed(_) | CellKind::Let(_)))
                })
            };
            // One that was folded doesn't say any more what it was made from.
            let was_known = |cell: usize| text.sources.contains(cell);
            let is_right = |cell| is_known(cell) || was_known(cell);
            self.ensure(now.cells.iter().all(is_right), || {
                let now = cell_names(program, Some(id), &now.cells);
                let known = cell_names(program, Some(id), &known);
                format!("the call of `{name}` names {now} but only {known} are recorded")
            });
            self.ensure(now.others.is_empty(), || {
                format!("the call of `{name}` reads a value of a service that has no cell")
            });
        }
    }
}

/// Goes through the codes of a component.
struct Codes<'v, 'a> {
    v: &'v mut Validator<'a>,
    comp: CompId,
    uses: Sides,
}

impl Visitor for Codes<'_, '_> {
    fn code(&mut self, code: &Code) {
        let program = self.v.program;
        let text = || print::expr(program, Some(self.comp), &code.locals, &code.expr);
        if code.needs_size && !self.uses.any() {
            let text = text();
            self.v.error(format!(
                "`{text}` is recorded as needing the size, which the component doesn't use"
            ));
        }
        if !code.needs_size && self.uses.any() && text::needs_size(program, self.comp, &code.expr) {
            let text = text();
            self.v.error(format!(
                "`{text}` needs the size but is recorded as not needing it"
            ));
        }
        read::walk_code(self, code);
    }
}
