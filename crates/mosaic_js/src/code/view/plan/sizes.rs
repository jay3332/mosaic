//! How large the root of a component is, as far as styles tell before anything runs.

use std::collections::HashSet;

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::style::{Style, StyleValue};
use mosaic_ir::{CompId, ExprKind};

use super::{Count, NodeIx, Plan, What};

/// What says how large a view is.
const SIZES: [PropId; 10] = [
    PropId::Width,
    PropId::Height,
    PropId::MinWidth,
    PropId::MinWidthSize,
    PropId::MaxWidth,
    PropId::MaxWidthSize,
    PropId::MinHeight,
    PropId::MinHeightSize,
    PropId::MaxHeight,
    PropId::MaxHeightSize,
];

/// What says how wide a view is.
const WIDTHS: [PropId; 6] = [
    PropId::Width,
    PropId::MinWidth,
    PropId::MinWidthSize,
    PropId::MaxWidth,
    PropId::MaxWidthSize,
    PropId::Aspect,
];

/// What takes room from what is in a view, at its sides.
const SIDES: [PropId; 4] = [
    PropId::PadStart,
    PropId::PadEnd,
    PropId::BorderStart,
    PropId::BorderEnd,
];

/// Whether a value is `.fill`.
fn is_fill(value: &StyleValue) -> bool {
    let StyleValue::Const(value) = value else {
        return false;
    };
    let mut value = value.expr();
    while let ExprKind::Some(inner) | ExprKind::Convert(_, inner) = &value.kind {
        value = inner;
    }
    // The third case of `Size` is `.fill`.
    matches!(value.kind, ExprKind::Variant(2, _))
}

/// Whether a style never says any of these.
fn says_none(style: &Style, props: &[PropId]) -> bool {
    let rules = style.rules.iter().flat_map(|rule| &rule.values);
    let mut all = style.base.iter().chain(rules);
    !all.any(|(prop, _)| props.contains(prop))
}

impl Plan<'_> {
    /// What all views that can be the root of a component say about their size, if it doesn't depend on the program.
    pub(super) fn root_sizes(&self, comp: CompId) -> Vec<(PropId, StyleValue)> {
        let sizes = |style: &Style| -> Vec<(PropId, StyleValue)> {
            let known = style.base.iter().filter(|(prop, value)| {
                SIZES.contains(prop) && !matches!(value, StyleValue::Slot(_))
            });
            known.cloned().collect()
        };
        let roots = self.roots(comp);
        let mut found = roots.all.iter().map(|(node, calls)| {
            let mut out = sizes(&self.nodes[*node].style);
            for (_, style) in calls.iter().filter_map(|id| self.uses[*id].outer.as_ref()) {
                for (prop, value) in sizes(style) {
                    out.retain(|(other, _)| *other != prop);
                    out.push((prop, value));
                }
            }
            out
        });
        let mut base = found.next().unwrap_or_default();
        for other in found {
            base.retain(|entry| other.contains(entry));
        }
        base.sort_by_key(|(prop, _)| *prop);
        base
    }

    /// Whether a component is as large as the window: it is all that the program shows, and takes all the room there.
    pub fn fills_window(&self, comp: CompId) -> bool {
        let Some(mut at) = self.starts.first().copied() else {
            return false;
        };
        let count = |comp| {
            let uses = self.uses_of.get(&comp).map_or(0, Vec::len);
            uses + self.starts.iter().filter(|start| **start == comp).count()
        };
        while at != comp {
            let Some([item]) = self.roots.get(&at).map(Vec::as_slice) else {
                return false;
            };
            let (What::Use(id), Count::One) = (item.what, item.count) else {
                return false;
            };
            let used = &self.uses[id];
            if used.outer.is_some() || count(at) != 1 {
                return false;
            }
            at = used.usage.comp;
        }
        count(comp) == 1 && self.fills_all(comp)
    }

    /// Whether all views that can be the root of a component take all the room that there is, and say nothing else about their size.
    fn fills_all(&self, comp: CompId) -> bool {
        let roots = &self.roots(comp).all;
        !roots.is_empty()
            && roots.iter().all(|(node, calls)| {
                let base = self.nodes[*node].style.base.iter();
                let sizes: Vec<_> = base.filter(|(prop, _)| SIZES.contains(prop)).collect();
                let has =
                    |wanted| (sizes.iter()).any(|(prop, value)| *prop == wanted && is_fill(value));
                calls.is_empty() && sizes.len() == 2 && has(PropId::Width) && has(PropId::Height)
            })
    }

    /// Whether a component is as wide as the window, wherever it is shown: it takes all the width that there is, and so does everything around it, where
    /// nothing is beside it.
    pub fn is_as_wide_as_window(&self, comp: CompId) -> bool {
        let roots = &self.roots(comp).all;
        !roots.is_empty()
            && roots.iter().all(|(node, calls)| {
                let mut outer = calls.iter().filter_map(|id| self.uses[*id].outer.as_ref());
                self.takes_all_width(*node) && outer.all(|(_, style)| says_none(style, &WIDTHS))
            })
            && self.is_in_window(comp, &mut HashSet::new())
    }

    fn takes_all_width(&self, id: NodeIx) -> bool {
        let of = &self.nodes[id];
        let widths = |(prop, _): &&(PropId, StyleValue)| WIDTHS.contains(prop);
        let own: Vec<_> = of.style.base.iter().filter(widths).collect();
        let mut rules = of.style.rules.iter().flat_map(|rule| &rule.values);
        of.node.kind != NodeKind::Layer
            && matches!(own[..], [(PropId::Width, value)] if is_fill(value))
            && !rules.any(|value| widths(&value))
    }

    /// Whether nothing takes width from a component, in any place. `seen` has what is looked at already.
    fn is_in_window(&self, comp: CompId, seen: &mut HashSet<What>) -> bool {
        let uses = self.uses_of.get(&comp).map_or(&[][..], Vec::as_slice);
        if uses.is_empty() {
            // What a route shows is where the router is.
            let mut roots = self.roots.get(&comp).into_iter().flatten();
            return self.starts.first() == Some(&comp)
                || roots.all(|item| self.has_wide_places(item.what, seen));
        }
        uses.iter().all(|id| {
            let outer = self.uses[*id].outer.as_ref();
            outer.is_none_or(|(_, style)| says_none(style, &WIDTHS) && says_none(style, &SIDES))
                && self.has_wide_places(What::Use(*id), seen)
        })
    }

    /// The same for something in a view.
    fn has_wide_places(&self, what: What, seen: &mut HashSet<What>) -> bool {
        if !seen.insert(what) {
            return true;
        }
        let mut is_somewhere = false;
        for (id, of) in self.nodes.iter_enumerated() {
            if !of.children.iter().any(|item| item.what == what) {
                continue;
            }
            is_somewhere = true;
            let is_open = matches!(of.node.kind, NodeKind::Box | NodeKind::Column)
                && self.takes_all_width(id)
                && says_none(&of.style, &SIDES);
            if !is_open || !self.has_wide_places(What::Node(id), seen) {
                return false;
            }
        }
        for comp in &self.comps {
            if !self.is_root(*comp, what) {
                continue;
            }
            // That what a route shows is in its component says nothing.
            let is_route = !self.uses_of.contains_key(comp) && self.starts.first() != Some(comp);
            if !is_route {
                is_somewhere = true;
                if !self.is_in_window(*comp, seen) {
                    return false;
                }
            }
        }
        is_somewhere
    }
}
