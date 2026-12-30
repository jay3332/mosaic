//! A scroll holds on to what is seen in it: when something above gets another size, comes or goes, it moves along, as in
//! browsers.
//!
//! Which view is held is found out before each layout, with the boxes from the one before. Items of a container with `lazy`
//! that don't exist have no boxes, so `lazy` holds on to one of its items by itself, and here to the container.

use std::ops::Range;

use mosaic_abi::{Axis, NodeKind, Sticky};

use crate::node::Flags;
use crate::{NodeId, Point, Scene, input};

/// What ends no further than this below the upper end of a scroll isn't seen, in px.
const EDGE: f32 = 1.0;

/// Less than this is no movement, in px.
const LEAST: f32 = 0.01;

/// A view that stays where it is on the screen during a layout.
pub(crate) struct Held {
    scroll: u32,
    view: u32,
    /// Where it was in the scroll.
    y: f32,
    /// Nodes in the scroll whose children changed places, and where those were.
    reordered: Vec<(NodeId, f32)>,
}

impl Scene {
    /// Finds out what each scroll holds on to. Before layout.
    pub(crate) fn find_held(&self) -> Vec<Held> {
        let holds = |&ix: &u32| {
            let from = self.held_from(ix)?;
            let to = from + self.nodes[ix].scroll()?.viewport.height;
            let (view, y) = self.first_seen(ix, 0.0, from..to)?;
            let reordered = self.motion.reordered();
            let reordered = reordered
                .filter_map(|id| Some((id, self.nodes.find_any(id)?)))
                .filter(|&(_, at)| at == ix || self.scroll_around(at, true) == Some(ix))
                .map(|(id, at)| (id, self.y_in(ix, at)))
                .collect();
            Some(Held {
                scroll: ix,
                view,
                y,
                reordered,
            })
        };
        self.scrolls.iter().filter_map(holds).collect()
    }

    /// Moves scrolls as far as what they hold on to has moved. After layout.
    pub(crate) fn keep_held(&mut self, held: Vec<Held>) {
        for held in held {
            let ix = held.scroll;
            let by = self.y_in(ix, held.view) - held.y;
            if by.abs() < LEAST {
                continue;
            }
            self.nodes[ix].set(Flags::SCROLL_CHECK);
            let Some(state) = self.nodes[ix].scroll_mut() else {
                continue;
            };
            // `update_scrolls` finds out how long the content is now, so this isn't too far.
            state.content.height += by.max(0.0);
            let from = state.offset;
            self.set_offset(ix, Point::new(from.x, from.y + by));
            let to = self.nodes[ix].scroll().map_or(from, |state| state.offset);
            for (id, y) in held.reordered {
                if let Some(at) = self.nodes.find_any(id) {
                    let moved = self.y_in(ix, at) - y;
                    self.note_reorder(at, to.y - from.y - moved);
                }
            }
        }
    }

    /// Whether a view is above everything that is seen in a scroll that holds on to something. What happens in it moves what
    /// is held.
    pub(crate) fn is_above_held(&self, ix: u32) -> bool {
        self.scroll_around(ix, true).is_some_and(|scroll| {
            let from = self.held_from(scroll);
            let end = self.y_in(scroll, ix) + self.nodes[ix].rect().height;
            from.is_some_and(|from| end <= from + EDGE)
        })
    }

    /// Where the visible part of a scroll begins, from its upper edge. Nothing if it doesn't hold on to anything: it is at the
    /// start, it follows the end, or the program or a person is about to move something in it.
    fn held_from(&self, ix: u32) -> Option<f32> {
        let node = &self.nodes[ix];
        let state = node.scroll()?;
        let holds = node.has(Flags::ATTACHED)
            && node.layout.axis != Axis::Horizontal
            && state.offset.y > 0.0
            && !(state.sticks && state.at_end)
            && state.wish.is_none()
            && input::lifted(self).is_none();
        holds.then(|| state.offset.y + node.layout.border.top.max(0.0))
    }

    /// The first view in a node that isn't over before the visible part, as far inside as possible, and where it is. Nothing if
    /// it only begins after that. `y` is where the node is itself.
    fn first_seen(&self, ix: u32, y: f32, visible: Range<f32>) -> Option<(u32, f32)> {
        let placed = self.nodes.children(ix).iter().copied().filter(|&child| {
            let node = &self.nodes[child];
            !node.any(Flags::FRESH.and(Flags::LEAVING))
                && !node.is_layer()
                && !node.is_lifted()
                && !node.cache.is_hidden()
        });
        let mut first = None;
        let mut before = f32::NEG_INFINITY;
        for child in placed {
            let node = &self.nodes[child];
            let rect = node.rect();
            if rect.y + rect.height / 2.0 < before {
                // They have another order now, and nobody wants to go where one of them went.
                return None;
            }
            before = rect.y;
            let ends = y + rect.y + rect.height;
            if first.is_none() && ends > visible.start + EDGE && node.layout.sticky == Sticky::Off {
                first = Some((child, y + rect.y));
            }
        }
        let (child, y) = first.filter(|(_, y)| *y < visible.end)?;
        let node = &self.nodes[child];
        let is_whole = y >= visible.start
            || matches!(node.kind, NodeKind::Text | NodeKind::Scroll)
            || node.lazy().is_some();
        let inside = (!is_whole).then(|| self.first_seen(child, y, visible));
        Some(inside.flatten().unwrap_or((child, y)))
    }

    /// Where a view is in a scroll, from the upper edge of that, as if it weren't scrolled.
    fn y_in(&self, scroll: u32, view: u32) -> f32 {
        let mut y = 0.0;
        let mut at = view;
        while at != scroll {
            y += self.nodes[at].rect().y;
            at = self.nodes[at].parent;
        }
        y
    }
}
