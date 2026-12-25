//! Checks that what the text of a program decides is written down, and covers what is still there (see [`crate::text`]).

use mosaic_base::Idx;

use super::{Validator, cell_names};
use crate::{CellKind, Code, CompId, Sides, print, text, visit::Visitor};

impl Validator<'_> {
    pub(super) fn text(&mut self, id: CompId) {
        let program = self.program;
        let comp = &program.comps[id];
        let named = text::uses_size(comp);
        let Some(uses) = comp.uses_size else {
            let mut kinds = comp.cells.iter().map(|cell| &cell.kind);
            let loads = kinds.any(|kind| matches!(kind, CellKind::Async { .. }));
            self.ensure(!named.any() && !loads, || {
                "what its text says about sizes and inputs isn't written down".into()
            });
            return;
        };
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
            let now = text::named(program, id, &call.expr);
            let inputs = text.inputs.iter().map(|cell| cell.index()).collect();
            let mut both = text.written.clone();
            both.union_with(&now.written);
            self.ensure(!both.intersects(&inputs), || {
                let inputs = cell_names(program, Some(id), &inputs);
                format!("one of the inputs {inputs} of `{name}` is written by its call")
            });
            let mut known = inputs;
            known.union_with(&text.written);
            self.ensure(now.read.iter().all(|cell| known.contains(cell)), || {
                let now = cell_names(program, Some(id), &now.read);
                let known = cell_names(program, Some(id), &known);
                format!("the call of `{name}` names {now} but only {known} are recorded")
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
        // Code in a call of a component that is a value belongs to the code that makes the value.
    }
}
