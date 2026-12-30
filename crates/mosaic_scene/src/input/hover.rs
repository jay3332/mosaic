//! `hovered`, `hover`, the cursor, and things that are dragged over the window.

use mosaic_abi::{Cursor, EventId, Interaction, PropId};

use super::hit::Path;
use crate::look::case;
use crate::{Ask, DropItem, EventData, Host, NodeId, Point, Scene, Takes, edit};

#[derive(Default)]
pub(super) struct Hover {
    /// Where a pointer is that can hover, if it is in the window.
    pub at: Option<Point>,
    /// The view that it hits and those around it in its chain, from the inside out.
    pub chain: Vec<NodeId>,
    /// Where something is dragged over the window that can be dropped.
    pub over: Option<Point>,
    /// The view that would get it.
    target: Option<NodeId>,
    /// What the window shows, if it was told.
    cursor: Option<Cursor>,
}

impl Scene {
    /// Where a pointer is that can be over something without pressing it, if there is one in the window. In px.
    pub fn pointer(&self) -> Option<Point> {
        self.input.hover.at
    }

    /// Finds out which views the pointer is on. Raises `hover` for those that it has entered or left.
    pub(super) fn update_hover(&mut self, now: f64) {
        if !self.has_pointer_elsewhere() {
            self.find_hovered();
        }
        for at in 0..self.input.hover.chain.len() {
            // Those that were somewhere else in the meantime have lost it.
            if let Some(ix) = self.there(self.input.hover.chain[at]) {
                self.set_state(ix, Interaction::Hovered, true);
            }
        }
        self.update_hints(now);
        self.update_cursor();
    }

    /// Whether the pointer is busy with a press that something has claimed, or with what is carried.
    fn has_pointer_elsewhere(&self) -> bool {
        let mut presses = self.input.presses.iter();
        presses.any(super::press::Press::is_claimed) || self.is_carrying()
    }

    fn find_hovered(&mut self) {
        let hit = self.input.hover.at.and_then(|at| self.hit(at));
        self.update_bar_hover();
        if self.is_hovered_chain(hit) {
            return;
        }
        let new: Vec<NodeId> = hit
            .into_iter()
            .flat_map(|ix| self.chain(ix))
            .map(|ix| self.nodes.id(ix))
            .collect();
        let old = std::mem::take(&mut self.input.hover.chain);
        // Those that were left hear of it from the inside out, then those that were entered from the outside in.
        for id in old.iter().filter(|id| !new.contains(id)) {
            let Some(ix) = self.there(*id) else { continue };
            self.set_state(ix, Interaction::Hovered, false);
            self.raise(ix, EventId::Hover, EventData::Hover(false));
        }
        for id in new.iter().rev().filter(|id| !old.contains(id)) {
            if let Some(ix) = self.there(*id) {
                self.raise(ix, EventId::Hover, EventData::Hover(true));
            }
        }
        self.input.hover.chain = new;
    }

    /// Whether what is known to be hovered is this view and those around it.
    fn is_hovered_chain(&self, hit: Option<u32>) -> bool {
        let mut known = self.input.hover.chain.iter();
        let mut now = hit.into_iter().flat_map(|ix| self.chain(ix));
        now.all(|ix| known.next() == Some(&self.nodes.id(ix))) && known.next().is_none()
    }

    /// The pointer has left the window.
    pub(super) fn pointer_left(&mut self, now: f64) {
        self.input.hover.at = None;
        self.update_hover(now);
    }

    /// What was hit under the pointer, as a path.
    pub(super) fn path_at(&self, point: Point) -> Path {
        self.path(self.find_hit(point))
    }

    /// Asks the window for another pointer if a view under it wants one.
    pub(super) fn update_cursor(&mut self) {
        if self.input.hover.at.is_none() {
            return;
        }
        let cursor = self.cursor();
        let before = self.input.hover.cursor.replace(cursor);
        if before.unwrap_or(Cursor::Arrow) != cursor {
            self.asks.push(Ask::Cursor(cursor));
        }
    }

    fn cursor(&self) -> Cursor {
        if self.is_carrying() {
            return Cursor::Grabbing;
        }
        if self.is_on_bar() {
            return Cursor::Arrow;
        }
        let chain = &self.input.hover.chain;
        let off = chain
            .iter()
            .find_map(|&id| self.there(id))
            .is_some_and(|ix| self.is_off(ix));
        for ix in chain.iter().filter_map(|&id| self.there(id)) {
            let cursor = case(
                &self.value(ix, PropId::Cursor),
                Cursor::from_u8,
                Cursor::Auto,
            );
            if cursor != Cursor::Auto {
                return cursor;
            }
            if off {
                continue;
            }
            if edit::is_text(self, ix) {
                return Cursor::Text;
            }
            if self.can_click(ix) {
                return Cursor::Pointer;
            }
        }
        Cursor::Arrow
    }

    /// Something is dragged over the window, or no longer.
    pub(super) fn drag_over(&mut self, position: Option<Point>, host: &mut dyn Host) {
        self.input.hover.over = position;
        self.update_drop_target(host);
    }

    /// The view that something dropped at a point goes to.
    fn drop_target(&mut self, point: Point, host: &mut dyn Host) -> Option<u32> {
        let ix = self.hit(point)?;
        if self.is_off(ix) {
            return None;
        }
        let listens = |ix: &u32| self.nodes[*ix].listens(EventId::Drop);
        let around: Vec<u32> = self.chain(ix).filter(listens).collect();
        around.into_iter().find(|&ix| self.takes_files(ix, host))
    }

    /// Whether a view that listens to `drop` takes something from outside now.
    fn takes_files(&mut self, ix: u32, host: &mut dyn Host) -> bool {
        let id = self.nodes.id(ix);
        let takes = self.nodes[ix].takes().to_vec();
        let mut files = (takes.iter().enumerate()).filter(|(_, takes)| takes.what == Takes::FILES);
        takes.is_empty()
            || files.any(|(at, takes)| !takes.is_asked || host.may_drop(self, id, at, None))
    }

    pub(super) fn update_drop_target(&mut self, host: &mut dyn Host) {
        let over = self.input.hover.over;
        if over.is_none() && self.input.hover.target.is_none() {
            return;
        }
        let new = over.and_then(|at| self.drop_target(at, host));
        let id = new.map(|ix| self.nodes.id(ix));
        let old = std::mem::replace(&mut self.input.hover.target, id);
        if let Some(old) = old
            && Some(old) != id
            && let Some(ix) = self.nodes.find(old)
        {
            self.set_state(ix, Interaction::Targeted, false);
        }
        if let Some(ix) = new {
            self.set_state(ix, Interaction::Targeted, true);
        }
    }

    pub(super) fn drop_at(
        &mut self,
        position: Point,
        items: Vec<DropItem>,
        host: &mut dyn Host,
    ) -> bool {
        self.drag_over(None, host);
        let Some(ix) = self.drop_target(position, host) else {
            return false;
        };
        let id = self.nodes.id(ix);
        self.tell_with(id, EventId::Drop, &EventData::Drop(items), host);
        true
    }

    /// The views that should be hovered by where they are now. `None` while a press is claimed or
    /// something is carried. For tests.
    #[cfg(test)]
    pub(crate) fn fresh_hover(&self) -> Option<Vec<NodeId>> {
        if self.has_pointer_elsewhere() {
            return None;
        }
        let hit = self.input.hover.at.and_then(|at| self.hit(at));
        let chain = hit.into_iter().flat_map(|ix| self.chain(ix));
        Some(chain.map(|ix| self.nodes.id(ix)).collect())
    }

    /// Whether `hover` was raised for a view, or would have been if it had listened, and not its end. For tests.
    #[cfg(test)]
    pub(crate) fn has_pointer(&self, node: NodeId) -> bool {
        self.input.hover.chain.contains(&node)
    }

    /// The bits of `state` that input is responsible for, by what is known here. For tests.
    #[cfg(test)]
    pub(crate) fn expected_state(&self, ix: u32) -> u16 {
        use crate::node::bit;
        let id = self.nodes.id(ix);
        let mut state = self.state_by_carrying(id);
        let hover = &self.input.hover;
        if hover.chain.contains(&id) {
            state |= bit(Interaction::Hovered);
        }
        if hover.target == Some(id) {
            state |= bit(Interaction::Targeted);
        }
        if self.input.focus.chain.contains(&id) {
            state |= bit(Interaction::Focused);
        }
        if self.input.focus.first() == Some(id) && self.input.focus.visible {
            state |= bit(Interaction::FocusVisible);
        }
        if self.input.pressed.contains(&id) {
            state |= bit(Interaction::Pressed);
        }
        state
    }
}
