//! Lazy columns that can't be, because an item of theirs isn't one view.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{BlockId, Component, Const, ExprKind, Node, View};

use super::walk::parts;
use crate::checker::Checker;

/// Where a view says `lazy: true`.
fn asks(node: &Node) -> Option<Span> {
    let mut all = node
        .attrs
        .iter()
        .chain(node.rules.iter().flat_map(|r| &r.attrs));
    let value = &all.find(|a| a.prop == PropId::Lazy)?.value.expr;
    let is_off = matches!(value.kind, ExprKind::Const(Const::Bool(false)));
    (node.kind == NodeKind::Column && !is_off).then_some(value.span)
}

/// What an item of the only `for` in a view is, if it isn't one view.
fn wrong_item(comp: &Component, node: &Node) -> Option<&'static str> {
    let [View::For { body, .. }] = &node.children[..] else {
        return None;
    };
    match &comp.blocks[*body].views[..] {
        [] | [View::Node(_) | View::Comp(_)] => None,
        [View::If { .. }] => Some("is an `if`"),
        [View::Match { .. }] => Some("is a `match`"),
        [View::For { .. }] => Some("is a `for`"),
        [View::Slot { .. }] => Some("is a value, which can be any number of views"),
        [View::ProvideContext { .. } | View::ProvideService { .. }] => Some("is a `provide`"),
        _ => Some("is more than one view"),
    }
}

impl Checker<'_> {
    /// Warns where `lazy: true` makes all items at once.
    pub(super) fn lazy_columns(&mut self) {
        let mut found = Vec::new();
        for comp in &self.program.comps {
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            for node in parts(comp, &blocks).nodes {
                if let Some(at) = asks(node)
                    && let Some(what) = wrong_item(comp, node)
                {
                    found.push((at, what));
                }
            }
        }
        for (at, what) in found {
            let message = format!(
                "this has no effect, and all items are made at once: an item of the `for` {what}"
            );
            self.report(Diagnostic::warning("view.lazy", at, message).note(
                "put one view around everything that belongs to an item, such as a `Column`",
            ));
        }
    }
}
