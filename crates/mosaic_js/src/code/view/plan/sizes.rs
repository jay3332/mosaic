//! How large the root of a component is, as far as styles tell before anything runs.

use mosaic_abi::PropId;
use mosaic_ir::style::{Style, StyleValue};
use mosaic_ir::{CompId, ExprKind};

use super::{Count, Plan, What};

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
        let is_fill = |value: &StyleValue| {
            let StyleValue::Const(value) = value else {
                return false;
            };
            let mut value = value.expr();
            while let ExprKind::Some(inner) | ExprKind::Convert(_, inner) = &value.kind {
                value = inner;
            }
            // The third case of `Size` is `.fill`.
            matches!(value.kind, ExprKind::Variant(2, _))
        };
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
}
