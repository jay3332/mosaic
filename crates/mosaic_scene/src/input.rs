//! Input: what pointers and keys do, and who hears of it.
//!
//! So far this is only what the rest of the scene needs to work: the window's size, `hovered` and `hover`, wheels that
//! scroll at once, and a focus that the program can move. There are no clicks, drags, keys, scroll bars, touch or Tab
//! order yet.
//!
//! The scene calls the functions here that aren't methods: see `README.md`.

use mosaic_abi::{EventId, Interaction};
use mosaic_paint::{IRect, Point as PxPoint};

use crate::geometry::When;
use crate::node::{Flags, NIL, Node};
use crate::paint::Walk;
use crate::place::{Place, to_px};
use crate::{EventData, Host, Input, NodeId, Point, PointerAction, Scene};

/// What is known about pointers and the keyboard.
#[derive(Debug, Default)]
pub(crate) struct InputState {
    /// Where the pointer was last, in px.
    pub pointer: Point,
    /// It is in the window.
    inside: bool,
    /// The node under the pointer, and those around it.
    hovered: Vec<u32>,
    focused: Option<u32>,
}

impl Scene {
    /// Handles input from the window, and calls the program for what it listens to.
    pub fn input(&mut self, input: Input, host: &mut dyn Host) {
        match input {
            Input::Resize {
                size,
                scale,
                insets,
            } => self.resize(size, scale, insets),
            Input::Pointer {
                action, position, ..
            } => {
                self.input.pointer = position;
                self.input.inside = !matches!(action, PointerAction::Leave | PointerAction::Cancel);
                self.update_hover();
            }
            Input::Wheel {
                position, delta, ..
            } => {
                self.input.pointer = position;
                self.wheel(position, delta);
            }
            _ => {}
        }
        self.deliver(host);
    }

    /// Scrolls the innermost scroll under the pointer that can still go that way.
    fn wheel(&mut self, position: Point, delta: Point) {
        let mut at = self.hit(position);
        while let Some(ix) = at {
            if let Some(scroll) = self.nodes[ix].scroll() {
                let to = Point::new(scroll.offset.x + delta.x, scroll.offset.y + delta.y);
                if self.set_offset(ix, to) {
                    return;
                }
            }
            at = match self.nodes[ix].is_layer() {
                true => None,
                false => self.nodes.parent(ix),
            };
        }
    }

    /// Gives a node the keyboard focus, or takes it away from the one that has it. `visible` says whether to show it,
    /// as after a key press but not after a click.
    pub fn focus(&mut self, node: Option<NodeId>, visible: bool) {
        let new = node.and_then(|id| self.nodes.find(id));
        let old = self.input.focused;
        if let Some(ix) = old {
            self.set_state(ix, Interaction::FocusVisible, visible && old == new);
        }
        if let Some(ix) = new {
            self.set_state(ix, Interaction::FocusVisible, visible);
        }
        if old != new {
            self.input.focused = new;
            let (before, after) = (self.around(old), self.around(new));
            for &ix in before.iter().filter(|ix| !after.contains(ix)) {
                self.set_state(ix, Interaction::Focused, false);
                self.raise(ix, EventId::Blur, EventData::None);
            }
            for &ix in after.iter().filter(|ix| !before.contains(ix)) {
                self.set_state(ix, Interaction::Focused, true);
                self.raise(ix, EventId::Focus, EventData::None);
            }
        }
        self.layers_stale |= !self.layers.is_empty();
    }

    /// The node that has the keyboard focus.
    pub fn focused(&self) -> Option<NodeId> {
        self.input.focused.map(|ix| self.nodes.id(ix))
    }

    /// A node and those around it, up to the root of the window or its layer.
    fn around(&self, ix: Option<u32>) -> Vec<u32> {
        let mut all = Vec::new();
        let mut at = ix;
        while let Some(ix) = at {
            all.push(ix);
            at = match self.nodes[ix].is_layer() {
                true => None,
                false => self.nodes.parent(ix),
            };
        }
        all
    }

    /// Finds out which nodes the pointer is on.
    fn update_hover(&mut self) {
        let under = if self.input.inside {
            self.hit(self.input.pointer)
        } else {
            None
        };
        if self.input.hovered.first().copied() == under {
            return;
        }
        let new = self.around(under);
        let old = std::mem::take(&mut self.input.hovered);
        // Those that were left hear of it from the inside out, then those that were entered from the outside in.
        for &ix in old.iter().filter(|ix| !new.contains(ix)) {
            self.set_state(ix, Interaction::Hovered, false);
            self.raise(ix, EventId::Hover, EventData::Hover(false));
        }
        for &ix in new.iter().rev().filter(|ix| !old.contains(ix)) {
            self.set_state(ix, Interaction::Hovered, true);
            self.raise(ix, EventId::Hover, EventData::Hover(true));
        }
        self.input.hovered = new;
        self.layers_stale |= !self.layers.is_empty();
    }

    /// The frontmost node at a point of the window, in px.
    pub(crate) fn hit(&self, point: Point) -> Option<u32> {
        for ix in self.layers_in_order().rev() {
            let Some(layer) = self.nodes[ix].layer().filter(|layer| layer.open) else {
                continue;
            };
            if self.is_in_hint(ix) {
                continue;
            }
            let found = self.hit_in(ix, point);
            if found.is_some() {
                return found;
            }
            if layer.modal {
                return Some(ix);
            }
        }
        self.hit_in(self.root, point)
    }

    /// Whether a layer has `hover_only` or is inside one that has. Those can't be hit: the pointer would leave what
    /// shows them, they would close, and it would come back.
    fn is_in_hint(&self, layer: u32) -> bool {
        let mut at = Some(layer);
        while let Some(ix) = at {
            if self.nodes[ix].layer().is_some_and(|layer| layer.hover_only) {
                return true;
            }
            at = self
                .nodes
                .parent(ix)
                .and_then(|parent| self.layer_of(parent));
        }
        false
    }

    /// Looks at nodes in the order they are painted in. The last one at the point is in front.
    fn hit_in(&self, root: u32, point: Point) -> Option<u32> {
        let geometry = self.geometry();
        let s = geometry.scale;
        let mut found = None;
        let mut work = vec![(
            root,
            Place::default(),
            PxPoint::new(point.x * s, point.y * s),
        )];
        let mut inside = Vec::new();
        while let Some((ix, from, point)) = work.pop() {
            let node = &self.nodes[ix];
            if !geometry.is_shown(ix, When::Now) || node.has(Flags::LEAVING) {
                continue;
            }
            let pose = geometry.pose(ix, When::Now);
            let (place, edges) = geometry.step(from, node.rect(), pose.offset);
            let point = match geometry.turn(&node.look, &pose, edges) {
                Some(turn) => match turn.invert() {
                    Some(back) => back.apply(point),
                    None => continue,
                },
                None => point,
            };
            let hit = contains(&geometry.shape(&node.look, edges), point);
            if hit {
                found = Some(ix);
            }
            if node.clips() {
                let r = to_px(geometry.inside(&node.layout, edges));
                let within = r.left <= point.x
                    && point.x < r.right
                    && r.top <= point.y
                    && point.y < r.bottom;
                if !hit || !within {
                    continue;
                }
            }
            if node.kind == mosaic_abi::NodeKind::Text {
                continue;
            }
            let inner = geometry.inner(ix, place, When::Now);
            let (x, y) = (point.x.floor() as i32, point.y.floor() as i32);
            let pixel = IRect {
                left: x,
                top: y,
                right: x.saturating_add(1),
                bottom: y.saturating_add(1),
            };
            let (first, last) = geometry.visible(node, inner, &pixel);
            let children = &node.children.as_slice()[first as usize..last as usize];
            inside.extend(children.iter().filter(|&&c| !self.nodes[c].is_layer()));
            if node.has(Flags::HAS_Z) {
                inside.sort_by_key(|&c| self.nodes[c].look.z);
            }
            work.extend(inside.drain(..).rev().map(|c| (c, inner, point)));
        }
        found
    }
}

/// Whether a point is inside a rounded rectangle.
fn contains(shape: &mosaic_paint::RRect, p: PxPoint) -> bool {
    let r = &shape.rect;
    if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
        return false;
    }
    let corners = [
        (r.left, r.top, 1.0, 1.0),
        (r.right, r.top, -1.0, 1.0),
        (r.right, r.bottom, -1.0, -1.0),
        (r.left, r.bottom, 1.0, -1.0),
    ];
    shape
        .radii
        .iter()
        .zip(corners)
        .all(|(radius, (x, y, dx, dy))| {
            // Distance from the corner toward the middle, as a part of the radius.
            let (x, y) = ((p.x - x) * dx / radius.x, (p.y - y) * dy / radius.y);
            let cut = x < 1.0 && y < 1.0 && radius.x > 0.0 && radius.y > 0.0;
            !cut || (1.0 - x).powi(2) + (1.0 - y).powi(2) <= 1.0
        })
}

/// Called for a node that leaves the tree and has some state, before its id stops working.
pub(crate) fn detached(scene: &mut Scene, ix: u32) {
    if let Some(at) = scene.input.hovered.iter().position(|&other| other == ix) {
        // What was inside is gone too.
        scene.input.hovered.drain(..=at);
    }
    if scene.input.focused == Some(ix) {
        scene.input.focused = None;
        // Those around it are still there, or are detached themselves in a moment.
        let mut at = scene.nodes[ix].parent;
        while at != NIL {
            scene.set_state(at, Interaction::Focused, false);
            scene.raise(at, EventId::Blur, EventData::None);
            if scene.nodes[at].is_layer() {
                break;
            }
            at = scene.nodes[at].parent;
        }
    }
    let node = &mut scene.nodes[ix];
    for what in [
        Interaction::Hovered,
        Interaction::Pressed,
        Interaction::Focused,
        Interaction::FocusVisible,
    ] {
        node.state &= !crate::node::bit(what);
    }
}

/// Called in every frame once everything is laid out: other things may be under the pointer now. If that changes
/// something, it is called again after the next layout, up to 3 times.
pub(crate) fn after_layout(scene: &mut Scene) {
    if !scene.repaint.is_empty() && scene.input.inside {
        scene.update_hover();
    }
}

/// When something will happen without input, such as a long press.
pub(crate) fn next(_: &Scene) -> Option<f64> {
    None
}

/// Whether a layer is shown now. Only those with `hover_only` may not be: the one that is attached to the innermost view
/// around the pointer or the focus that has such a layer.
pub(crate) fn layer_is_open(scene: &Scene, ix: u32) -> bool {
    let is_hint = |ix: u32| {
        scene.nodes[ix]
            .layer()
            .is_some_and(|layer| layer.hover_only)
    };
    if !is_hint(ix) {
        return true;
    }
    let Some(parent) = scene.nodes.parent(ix) else {
        return false;
    };
    let around = &scene.nodes[parent];
    if around.is(Interaction::FocusVisible) {
        return true;
    }
    if !around.is(Interaction::Hovered) {
        return false;
    }
    let mut inside = scene.input.hovered.iter().take_while(|&&at| at != parent);
    !inside.any(|&at| {
        scene
            .layers_in_order()
            .any(|other| scene.nodes[other].parent == at && is_hint(other))
    })
}

/// Adds what [`paint_over`] paints for a scroll, in device pixels: it doesn't move when the scroll does.
pub(crate) fn over_scroll(_: &Scene, _: u32, _: &mut Vec<IRect>) {}

/// Paints what lies over the content of a scroll with these edges. The painter's clip is still that of the content.
pub(crate) fn paint_over(_: &mut Walk<'_>, _: &Node, _: IRect) {}
