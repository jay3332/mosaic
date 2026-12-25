//! Controls that never show that they have the keyboard focus.

use mosaic_abi::{EventId, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{Attr, CompUse, Const, ExprKind, Node, View};

use super::around::{Step, listens, shows_focus};
use super::targets::is_control;
use super::{Look, has_any};
use crate::comps::rules::walk::blocks_of;

/// What decides whether something can have the focus. Then it isn't certain here.
const DECIDES: [PropId; 5] = [
    PropId::TabIndex,
    PropId::Disabled,
    PropId::Inert,
    PropId::Hidden,
    PropId::Theme,
];

impl Look<'_> {
    /// A view of the program's own that can have the focus.
    pub(super) fn no_ring(&mut self, node: &Node, around: &[Step<'_>]) {
        // A `TextInput` has a caret.
        let is_control = listens(&node.handlers, EventId::Click)
            || node.attrs.iter().any(|attr| match attr.prop {
                PropId::Href => true,
                PropId::Focusable => {
                    matches!(attr.value.expr.kind, ExprKind::Const(Const::Bool(true)))
                }
                _ => false,
            });
        if !is_control
            || has_any(&node.attrs, &node.rules, &DECIDES)
            || self.facts.is_given(self.of, node, &DECIDES)
            || self.facts.shows_focus_around(self.of, around)
            || self.shows_focus_inside(node)
        {
            return;
        }
        if let Some(ring) = self.inherited(node, around, PropId::FocusRing) {
            self.without_ring(node.span, ring);
        }
    }

    /// A control of the library whose ring is taken away in the call.
    pub(super) fn no_ring_of(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        let ring = usage
            .outer
            .iter()
            .find(|attr| attr.prop == PropId::FocusRing);
        let Some(ring) = ring else { return };
        if !(self.is_library)(usage.comp)
            || !is_control(self.program, usage.comp)
            || has_any(&usage.outer, &usage.outer_rules, &DECIDES)
            || has_any(&[], &usage.outer_rules, &[PropId::FocusRing])
            || shows_focus(&usage.outer_rules, &usage.outer_handlers)
            || self.facts.shows_focus(usage.comp)
            || self.facts.shows_focus_around(self.of, around)
        {
            return;
        }
        self.without_ring(usage.span, ring);
    }

    fn without_ring(&mut self, control: Span, ring: &Attr) {
        let is_clear = |color: &mosaic_ir::Expr| match color.kind {
            ExprKind::Const(Const::Color(color)) => color & 0xff == 0,
            _ => false,
        };
        let Some(colors) = self.in_each(&ring.value.expr) else {
            return;
        };
        if !colors.iter().all(is_clear) {
            return;
        }
        let at = ring.value.expr.span;
        let is_own = crate::text::is_inside(at, control);
        let mut found = Diagnostic::warning(
            "access.focus_ring",
            if is_own { at } else { control },
            match is_own {
                true => "with this, nothing shows that it has the keyboard focus",
                false => "nothing shows that this has the keyboard focus",
            },
        );
        if !is_own {
            found = found.label(at, "this takes the ring from everything inside");
        }
        self.found.push(found.note(
            "whoever uses the keyboard has to see where it is: change the view `when focus_visible`, or leave the ring",
        ));
    }

    fn shows_focus_inside(&self, node: &Node) -> bool {
        shows_focus(&node.rules, &node.handlers)
            || node.children.iter().any(|view| self.shows_focus_in(view))
    }

    fn shows_focus_in(&self, view: &View) -> bool {
        match view {
            View::Node(node) => node.comp.is_some() || self.shows_focus_inside(node),
            View::Comp(usage) => {
                shows_focus(&usage.outer_rules, &usage.outer_handlers)
                    || self.facts.shows_focus(usage.comp)
            }
            View::Slot { .. } => true,
            _ => {
                let mut blocks = Vec::new();
                blocks_of(view, &mut |block, _| blocks.push(block));
                let of = &self.program.comps[self.of];
                let mut views = blocks.iter().flat_map(|block| &of.blocks[*block].views);
                views.any(|view| self.shows_focus_in(view))
            }
        }
    }
}
