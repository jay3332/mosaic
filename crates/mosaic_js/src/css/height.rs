//! Which views have a height that follows from that of what they are in, as one in percent does.

use std::collections::HashSet;

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Idx;

use super::layout::{Main, as_child, has_ratio};
use super::state::{Limit, Size, State};
use super::view::ViewId;
use super::web::{SIZE, Web};

/// A view, and along which axis the row or column around it puts it.
pub(crate) type Placed = (ViewId, Main);

/// What can be a part of the height around a view.
const ASKING: &[PropId] = &[PropId::Height, PropId::MinHeightSize, PropId::MaxHeightSize];

impl<'p> Web<'_, 'p> {
    /// Whether a view directly in a scroll has a height that a browser only finds when that of the scroll is known.
    pub fn asks_scroll(&self, view: ViewId) -> bool {
        let kind = self.kind(view);
        let is_loose = |view: ViewId| {
            let has_least = |state: &State<'_, 'p>| state.limit(PropId::MinHeight).is_some();
            let props = [PropId::MinHeight, PropId::MinHeightSize];
            self.kind(view) == NodeKind::Icon || self.can(view, &props, &has_least)
        };
        let has_loose = || {
            let mut children = self.children_of(view).iter();
            is_loose(view) || kind == NodeKind::Box && children.any(|child| is_loose(child.view))
        };
        let fills = |state: &State<'_, 'p>| as_child(kind, state, Main::Y).fills_y;
        self.asks_height(view, Main::Y) || has_loose() && self.can(view, SIZE, &fills)
    }

    /// Whether a view in a row, column or flow with this main axis has a height that follows from the one around it, or something in it does and nothing
    /// between them has a height of its own.
    pub fn asks_height(&self, view: ViewId, main: Main) -> bool {
        let asking = self.asking.get_or_init(|| self.find_asking());
        asking.contains(&(view, main))
    }

    /// Everything that [`Self::asks_height`] is true of. Components can be in themselves, so this goes from the views that ask by themselves to those around
    /// them, and to each only once.
    fn find_asking(&self) -> HashSet<Placed> {
        let mut ends = Vec::new();
        // These fill a column instead.
        let mut only_in_rows = HashSet::new();
        for view in self.views.indices() {
            if self.has_part(view, Main::X) {
                ends.push((view, Main::X));
                if self.has_part(view, Main::Y) {
                    ends.push((view, Main::Y));
                } else {
                    only_in_rows.insert(view);
                }
            }
            if self.kind(view) == NodeKind::Column
                && let Some(children) = self.children.get(&view)
                && self.shares_height(children)
            {
                ends.extend(self.places_without_height(view));
            }
        }
        let found = self.places_around(&ends, None);
        // One of these can be in itself, first in a column and then in a row. What it says in the row counts only for others.
        let is_doubtful = |(view, main): &Placed| {
            *main == Main::X && only_in_rows.contains(view) && found.contains(&(*view, Main::Y))
        };
        let (doubtful, sure): (Vec<Placed>, Vec<Placed>) = ends.into_iter().partition(is_doubtful);
        if doubtful.is_empty() {
            return found;
        }
        let mut found = self.places_around(&sure, None);
        for end in doubtful {
            found.extend(self.places_around(&[end], Some((end.0, Main::Y))));
        }
        found
    }

    /// These places, and those around them of views without a height of their own. The way to them doesn't lead through `but`.
    fn places_around(&self, ends: &[Placed], but: Option<Placed>) -> HashSet<Placed> {
        let mut found = HashSet::new();
        let mut nodes = HashSet::new();
        let mut next = ends.to_vec();
        while let Some(place) = next.pop() {
            if Some(place) == but || !found.insert(place) {
                continue;
            }
            let (view, main) = place;
            for &node in self.parents.get(&view).into_iter().flatten() {
                let is_there = match self.kind(node) {
                    NodeKind::Column => main == Main::Y,
                    NodeKind::Row | NodeKind::Flow => main == Main::X,
                    _ => false,
                };
                if is_there && nodes.insert(node) {
                    next.extend(self.places_without_height(node));
                }
            }
        }
        found
    }

    /// Whether the height of a view, or a limit of it, can be a part of that around it.
    fn has_part(&self, view: ViewId, main: Main) -> bool {
        let is_part = |state: &State<'_, 'p>| {
            let filled = state.is_positive(PropId::Fill) && main != Main::X;
            let limits = [PropId::MinHeight, PropId::MaxHeight];
            let mut limits = limits.iter().map(|prop| state.limit(*prop));
            limits.any(|limit| matches!(limit, Some(Limit::Part(..))))
                || matches!(state.size(PropId::Height), Size::Part(..)) && !filled
        };
        // Most views say nothing about it.
        let chain = self.chain(view);
        let blocks = chain.iter().flat_map(|view| &self.blocks[view.index()]);
        let mut values = blocks.flat_map(|block| &block.values);
        values.any(|(prop, _)| ASKING.contains(prop))
            && self.parents.contains_key(&view)
            && self.can(view, &[SIZE, ASKING].concat(), &is_part)
    }

    /// Where the views of a node can be without a height of their own, so that what is in them can ask for the one around them.
    fn places_without_height(&self, node: ViewId) -> Vec<Placed> {
        let kind = self.kind(node);
        let is_so = |(view, main): &Placed| {
            self.can(*view, SIZE, &|state| {
                let filled = state.is_positive(PropId::Fill) && *main != Main::X;
                let is_px = matches!(state.size(PropId::Height), Size::Px(_));
                filled || !is_px && !has_ratio(kind, state)
            })
        };
        let views = self.group[&node].iter().copied();
        let views = views.filter(|view| self.parents.contains_key(view));
        let places = views.flat_map(|view| [(view, Main::X), (view, Main::Y)]);
        places.filter(is_so).collect()
    }
}
