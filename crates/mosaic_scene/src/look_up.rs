//! Questions about what is on the screen, for tests and tools.

use mosaic_abi::{EventId, PropId};

use crate::geometry::When;
use crate::node::Flags;
use crate::sheet::Group;
use crate::{NodeId, Point, Scene, Size, Value};

impl Scene {
    /// Whether the program listens to an event of a node.
    pub fn listens(&self, node: NodeId, event: EventId) -> bool {
        self.nodes
            .find(node)
            .is_some_and(|ix| self.nodes[ix].listens(event))
    }

    /// Whether the program wants to know when the pointer, a press or the focus comes to a node or leaves it, because it shows something else
    /// then: see [`watch_state`](Self::watch_state).
    pub fn is_asked_about(&self, node: NodeId) -> bool {
        self.nodes
            .find(node)
            .is_some_and(|ix| self.nodes[ix].has(Flags::ASKED))
    }

    /// The layers that are open, from the back to the front. One that was removed isn't, although it may still be seen.
    pub fn open_layers(&self) -> impl Iterator<Item = NodeId> + '_ {
        let is_open = |ix: &u32| {
            let node = &self.nodes[*ix];
            node.layer().is_some_and(|layer| layer.open) && !node.has(Flags::LEAVING)
        };
        let open = self.layers_in_order().filter(is_open);
        open.map(|ix| self.nodes.id(ix))
    }

    /// The part of the box of a node that is in the window and that no view around it cuts off, in px, as of the last
    /// frame. Nothing if there is none. Other views can still be in front of it.
    pub fn visible_part(&self, node: NodeId) -> Option<(Point, Size)> {
        let ix = self.nodes.find(node)?;
        if !self.nodes[ix].has(Flags::ATTACHED) {
            return None;
        }
        let window = self.window.pixels();
        let clip = self
            .geometry()
            .locate(ix, When::Now, window)?
            .clip
            .intersect(&window);
        let all = self.geometry().window_rect(ix, When::Now);
        let s = self.window.scale;
        let (left, top) = (
            all.x.max(clip.left as f32 / s),
            all.y.max(clip.top as f32 / s),
        );
        let right = (all.x + all.width).min(clip.right as f32 / s);
        let bottom = (all.y + all.height).min(clip.bottom as f32 / s);
        (left < right && top < bottom)
            .then(|| (Point::new(left, top), Size::new(right - left, bottom - top)))
    }

    /// The view that a mouse at a point of the window is on, in px. Nothing outside of the window's content.
    pub fn view_at(&self, point: Point) -> Option<NodeId> {
        Some(self.nodes.id(self.hit(point)?))
    }

    /// Whether the window runs from right to left.
    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    /// Everything that the styles of a node say about a property, the strongest first: whether it applies now, and its value.
    pub fn said(&self, node: NodeId, prop: PropId) -> Vec<(bool, Value)> {
        let Some(ix) = self.nodes.find(node) else {
            return Vec::new();
        };
        let node = &self.nodes[ix];
        let stack = self.sheets.stack(node.stack);
        let holding = self.holding(node, ix, stack);
        let tokens = &self.themes[usize::from(node.theme)].tokens;
        let entries = stack.entries(Group::of(prop)).iter().rev();
        let entries = entries.filter(|entry| entry.prop == prop);
        entries
            .map(|entry| {
                let value = entry.source.read(node.slots(), tokens);
                (entry.applies(&holding), value.clone())
            })
            .collect()
    }

    /// How large a node is by what is in it, with its padding and border and before anything says how large it is: its size, and the least
    /// width that it has room in. As of the last frame.
    pub fn natural_size(&self, node: NodeId) -> Option<(Size, f32)> {
        let cache = &self.nodes[self.nodes.find(node)?].cache;
        let size = Size::new(cache.natural_width(), cache.natural_height());
        Some((size, cache.least_width()))
    }

    /// Whether what is in a view runs from right to left. A view can have a direction of its own.
    pub fn is_rtl_in(&self, node: NodeId) -> bool {
        (self.nodes.find(node)).map_or(self.rtl, |ix| self.nodes[ix].is_rtl())
    }
}
