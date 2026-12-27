//! Functions that cells keep. What they read can change without another function in the cell, and then whoever calls them has to hear of it: see
//! [`mosaic_ir::answers`]. Instances with such code follow `mos_answers`, and whatever gives another value to something that these functions read calls
//! `mos_answers_changed`.

use std::collections::BTreeMap;

use mosaic_base::Idx;
use mosaic_ir::answers::is_loose;
use mosaic_ir::{CellId, CompId, ContextId};

use super::Views;
use super::build::{THEME, around};
use super::plan::{How, Plan};
use crate::context::Cx;

/// The call after something has changed that these functions read. `is_loose` if it is [`is_loose`].
const fn told(is_loose: bool) -> &'static str {
    if is_loose {
        "mos_answers_changed(true)"
    } else {
        "mos_answers_changed(false)"
    }
}

/// The cells of a component that such functions read, and whether each of them is [`is_loose`].
pub(super) fn read_by_kept(cx: &Cx, comp: CompId) -> BTreeMap<CellId, bool> {
    let Some(answers) = cx.effects.answers() else {
        return BTreeMap::new();
    };
    let cells = answers.read(comp).iter().map(CellId::new);
    cells
        .map(|cell| {
            (
                cell,
                is_loose(cx.program, &cx.program.comps[comp].cells[cell]),
            )
        })
        .collect()
}

impl Plan<'_> {
    /// What to call when some of these cells got other values, if functions that cells keep read one of them.
    pub(super) fn tell_kept(&self, cells: &[CellId]) -> Option<&'static str> {
        (cells.iter().filter_map(|cell| self.kept.get(cell)))
            .min()
            .map(|is_loose| told(*is_loose))
    }
}

impl Views<'_, '_> {
    /// The same for another value of a context.
    pub(super) fn tell_kept_context(&self, context: ContextId) -> Option<&'static str> {
        let is_read = self.cx.effects.answers()?.reads_context(context);
        let program = self.cx.program;
        is_read.then(|| told(!program.can_be_compared(program.contexts[context].ty)))
    }

    /// The bits of the facts about the window that these functions read.
    pub(super) fn facts_of_kept(&self) -> u32 {
        let Some(answers) = self.cx.effects.answers() else {
            return 0;
        };
        let facts = answers
            .facts()
            .filter_map(|name| match around(name.as_str()) {
                How::Around(_, n) => Some(n),
                _ => None,
            });
        let theme = answers.reads_theme().then_some(THEME as u32);
        facts.chain(theme).fold(0, |all, n| all | 1 << n)
    }
}
