//! Flat views in a scene: those in a `Pin`, which stand where a place in space is seen, and those behind all things.
//!
//! A pin is a root for layout, like a layer, but it is painted and hit as a part of its scene. Where it is follows from the picture that is
//! shown, so it is found out after that is painted.

use mosaic_abi::{Align, EventId, NodeKind, PropId, Spot};
use mosaic_layout::Rect;
use mosaic_paint::IRect;

use super::hits::{ToPicture, scene_of};
use super::things::{Kept, SpaceNode};
use crate::geometry::When;
use crate::node::{Content, Flags, Node, Nodes};
use crate::place::Place;
use crate::{NodeId, Point, Scene, Size, Value, access, edit};

/// What a pin has besides what things have.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct PinNode {
    /// Its top left corner, from that of the scene, in px.
    pub at: Point,
    /// The opacity of what it is in.
    pub fade: f32,
    /// The most room that it can have: the content box of the scene.
    pub room: Size,
    /// Where its place is. Nothing before the first picture.
    pub spot: Option<Spot>,
}

/// What a scene shows over its picture.
#[derive(Default)]
pub(crate) struct Over {
    /// Its pins that are shown, in the order in which they are painted.
    pub pins: Vec<NodeId>,
    /// What lies behind all things.
    pub behind: Option<NodeId>,
    /// The box around the thing that has the focus, from the corner of the scene.
    pub ring: Option<(NodeId, Rect)>,
}

impl Node {
    /// Whether it is a thing with flat views in it.
    pub fn is_pin(&self) -> bool {
        matches!(self.kind, NodeKind::Pin | NodeKind::Backdrop)
    }

    /// Whether it is a thing without a box in the window.
    pub fn is_boxless(&self) -> bool {
        self.is_thing() && !self.is_pin()
    }

    pub fn pin(&self) -> Option<&PinNode> {
        match &self.content {
            Content::Thing(thing) => thing.pin.as_deref(),
            _ => None,
        }
    }

    fn pin_mut(&mut self) -> Option<&mut PinNode> {
        match &mut self.content {
            Content::Thing(thing) => thing.pin.as_deref_mut(),
            _ => None,
        }
    }
}

impl Kept {
    /// The pins that are in the window, for layout.
    pub fn pins(&self) -> &[NodeId] {
        &self.pins
    }
}

impl Scene {
    /// Pins are roots for layout.
    pub(crate) fn pins_to_lay_out(&self, add: &mut Vec<u32>) {
        let Some(spaces) = &self.spaces else {
            return;
        };
        let there = spaces
            .pins()
            .iter()
            .filter_map(|&id| self.nodes.find_any(id));
        add.extend(there.filter(|&ix| self.nodes[ix].has(Flags::ATTACHED)));
    }

    /// The flat views in a scene, in the order in which they are painted, and nothing for other views.
    pub(crate) fn flat_in_space(&self, ix: u32) -> impl DoubleEndedIterator<Item = u32> + '_ {
        flat_in(&self.nodes, &self.nodes[ix])
    }

    /// Whether a press on a view in a pin is for that view, or one around it in the pin.
    pub(crate) fn hears_in_pin(&self, ix: u32) -> bool {
        const PRESSES: [EventId; 9] = [
            EventId::Click,
            EventId::DoubleClick,
            EventId::LongPress,
            EventId::ContextMenu,
            EventId::PointerDown,
            EventId::PointerMove,
            EventId::Drag,
            EventId::Hover,
            EventId::Wheel,
        ];
        let mut at = ix;
        while !self.nodes[at].is_pin() {
            let node = &self.nodes[at];
            if PRESSES.iter().any(|event| node.listens(*event))
                || node.scroll().is_some()
                || edit::is_text(self, at)
                || self.wants_keys(at)
            {
                return true;
            }
            let Some(around) = self.nodes.parent(at) else {
                return false;
            };
            at = around;
        }
        false
    }

    /// Puts the pins of all scenes whose picture, size or focus is new where they belong. True if there was one: something else can be under the
    /// pointer then, also in a scene without pins.
    pub(super) fn place_pins(&mut self) -> bool {
        // With or without a ring.
        let focused = self.focused().map(|id| {
            let ix = self.nodes.find(id);
            (id, ix.is_some_and(|ix| self.nodes[ix].has_ring()))
        });
        let Some(spaces) = &mut self.spaces else {
            return false;
        };
        let mut scenes = std::mem::take(&mut spaces.unplaced);
        if std::mem::replace(&mut spaces.focused, focused) != focused {
            scenes.clone_from(&spaces.scenes);
        }
        let is_new = !scenes.is_empty();
        for id in scenes {
            if let Some(ix) = self.there(id) {
                self.place_pins_in(ix);
            }
        }
        is_new
    }

    fn place_pins_in(&mut self, scene: u32) {
        let geometry = self.geometry();
        let Some(spaces) = &self.spaces else {
            return;
        };
        let to = ToPicture::of(&geometry, scene);
        let [top, _, _, left] = geometry.insets(&self.nodes[scene]);
        let mut behind = None;
        let mut found = Vec::new();
        for &id in spaces.pins() {
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            let node = &self.nodes[ix];
            if !node.has(Flags::ATTACHED) || scene_of(&geometry, ix) != Some(scene) {
                continue;
            }
            if node.kind == NodeKind::Backdrop {
                behind = Some(id);
                found.push((ix, None, Point::new(left, top), 1.0));
                continue;
            }
            let number = node.number();
            let spot = number.and_then(|number| spaces.keeper().spot(number));
            let seen = spot.and_then(|spot| spot.seen);
            let at = match (&to, seen) {
                (Some(to), Some([x, y, _])) => {
                    let at = to.box_point([x, y]);
                    let (right, down) = self.origin_of_pin(ix);
                    let rect = node.rect();
                    Point::new(at.x - rect.width * right, at.y - rect.height * down)
                }
                _ => node.pin().map_or(Point::default(), |pin| pin.at),
            };
            let around = std::iter::successors(self.nodes.parent(ix), |&at| self.nodes.parent(at));
            let around = around.take_while(|&at| self.nodes[at].is_thing());
            let fade = around.map(|at| {
                let node = &self.nodes[at];
                node.look.opacity * node.extra().map_or(1.0, |extra| extra.opacity)
            });
            found.push((ix, spot, at, fade.product::<f32>().clamp(0.0, 1.0)));
        }
        let focused = self.focused();
        let has_focus = |ix: u32| {
            let focused = focused.and_then(|id| self.nodes.find(id));
            focused.is_some_and(|at| self.nodes.is_in(at, ix))
        };
        let in_front = |ix: u32| match self.nodes[ix].thing_value(PropId::InFront) {
            Value::Numbers(numbers) => numbers.first().is_some_and(|v| *v != 0.0),
            _ => false,
        };
        let mut shown = Vec::new();
        for (ix, spot, ..) in &found {
            if let Some(spot) = spot
                && let Some([_, _, depth]) = spot.seen
                && (spot.is_free || in_front(*ix) || has_focus(*ix))
            {
                shown.push((*ix, in_front(*ix), depth));
            }
        }
        let order: Vec<u32> = shown.iter().map(|one| one.0).collect();
        let order = self.in_tree_order(scene, &order);
        shown.sort_by_key(|one| order.iter().position(|ix| *ix == one.0));
        // Those that are equally far away stay in the order of the program.
        shown.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)));
        let pins: Vec<NodeId> = shown.iter().map(|one| self.nodes.id(one.0)).collect();
        let ring = focused.filter(|&id| {
            let ix = self.nodes.find(id);
            ix.is_some_and(|ix| {
                let node = &self.nodes[ix];
                node.is_boxless() && node.has_ring() && scene_of(&geometry, ix) == Some(scene)
            })
        });
        let ring = ring.and_then(|id| {
            let number = self.nodes[self.nodes.find(id)?].number()?;
            let area = spaces.keeper().area(number);
            let to = to?;
            let rect = match area {
                Some([left, top, right, bottom]) => {
                    let (from, to) = (to.box_point([left, top]), to.box_point([right, bottom]));
                    Rect::new(from.x, from.y, to.x - from.x, to.y - from.y)
                }
                None => {
                    let rect = self.nodes[scene].rect();
                    Rect::new(0.0, 0.0, rect.width, rect.height)
                }
            };
            Some((id, rect))
        });
        let mut moved = false;
        for (ix, spot, at, fade) in found {
            let Some(pin) = self.nodes[ix].pin().copied() else {
                continue;
            };
            if pin.at != at || pin.fade != fade {
                self.remember(ix);
                self.mark_paint(ix, Flags::MOVED);
                moved = true;
            }
            if let Some(pin) = self.nodes[ix].pin_mut() {
                (pin.at, pin.fade, pin.spot) = (at, fade, spot);
            }
        }
        let Some(space) = self.nodes[scene].space() else {
            return;
        };
        let new = Over { pins, behind, ring };
        if space.over.pins != new.pins
            || space.over.ring != new.ring
            || space.over.behind != new.behind
        {
            space.over = new;
            self.mark_paint(scene, Flags::REPAINT);
            moved = true;
        }
        if moved {
            access::changed(self, scene);
        }
    }

    /// The point of a pin that lies at its place, as parts of its width and of its height. The start is at the left.
    fn origin_of_pin(&self, ix: u32) -> (f32, f32) {
        use Align::{Bottom, BottomEnd, BottomStart, End, Start, Top, TopEnd, TopStart};
        let align = match self.nodes[ix].thing_value(PropId::Origin) {
            Value::Numbers(numbers) => numbers.first().and_then(|v| Align::from_u8(*v as u8)),
            _ => None,
        };
        let x = match align {
            Some(Start | TopStart | BottomStart) => 0.0,
            Some(End | TopEnd | BottomEnd) => 1.0,
            _ => 0.5,
        };
        let y = match align {
            Some(Top | TopStart | TopEnd) => 0.0,
            Some(Bottom | BottomStart | BottomEnd) => 1.0,
            _ => 0.5,
        };
        (x, y)
    }

    /// Tells the pins in a scene how much room it has.
    pub(super) fn give_pins_room(&mut self, scene: u32) {
        let room = self.drawing_size(scene);
        let Some(spaces) = &self.spaces else {
            return;
        };
        for id in spaces.pins().to_vec() {
            let Some(ix) = self.there(id) else {
                continue;
            };
            if scene_of(&self.geometry(), ix) == Some(scene)
                && let Some(pin) = self.nodes[ix].pin_mut()
                && std::mem::replace(&mut pin.room, room) != room
            {
                self.adjust_layout(ix);
            }
        }
    }

    /// A pin has come into the window.
    pub(crate) fn pin_came(&mut self, ix: u32) {
        let id = self.nodes.id(ix);
        let Some(scene) = scene_of(&self.geometry(), ix) else {
            return;
        };
        if let Some(spaces) = &mut self.spaces
            && !spaces.pins.contains(&id)
        {
            spaces.pins.push(id);
        }
        self.give_pins_room(scene);
    }

    /// The pins in the scene that something is in have to be placed again.
    pub(crate) fn replace_pins(&mut self, ix: u32) {
        let scene = scene_of(&self.geometry(), ix).map(|scene| self.nodes.id(scene));
        if let Some(scene) = scene
            && let Some(spaces) = &mut self.spaces
            && !spaces.unplaced.contains(&scene)
        {
            spaces.unplaced.push(scene);
        }
    }
}

/// The flat views in a scene, in the order in which they are painted.
pub(crate) fn flat_in<'a>(
    nodes: &'a Nodes,
    scene: &'a Node,
) -> impl DoubleEndedIterator<Item = u32> + 'a {
    let over = scene.over_picture();
    let behind = over.and_then(|over| over.behind).into_iter();
    let pins = over.map_or(&[][..], |over| &over.pins);
    let all = behind.chain(pins.iter().copied());
    all.filter_map(|id| nodes.find(id))
}

/// Where a pin is, from the corner of its scene.
pub(crate) fn pin_at(node: &Node) -> Point {
    node.pin().map_or(Point::default(), |pin| pin.at)
}

/// The most room that a pin can have.
pub(crate) fn room_of_pin(node: &Node) -> Size {
    node.pin().map_or(Size::default(), |pin| pin.room)
}

/// The box around the thing with the focus in a scene that is at this place, and the thing.
pub(crate) fn ring(node: &Node, place: Place, scale: f32) -> Option<(NodeId, IRect)> {
    let (id, r) = node.over_picture()?.ring?;
    let (right, bottom) = (r.right() * scale, r.bottom() * scale);
    Some((id, place.edges(r.x * scale, r.y * scale, right, bottom)))
}

impl Node {
    fn over_picture(&self) -> Option<&Over> {
        match &self.content {
            Content::Space(space) => Some(space.over()),
            _ => None,
        }
    }

    /// Whether something is painted over the picture of a scene.
    pub fn has_more_than_picture(&self) -> bool {
        let over = self.over_picture();
        over.is_some_and(|over| {
            !over.pins.is_empty() || over.behind.is_some() || over.ring.is_some()
        })
    }
}

impl SpaceNode {
    fn over(&self) -> &Over {
        &self.over
    }
}

/// What a pin moves by, for its pose.
pub(crate) fn pose_of_pin(pin: &PinNode, when: When, old: Option<Point>) -> (Point, f32) {
    let at = match (when, old) {
        (When::Shown, Some(old)) => old,
        _ => pin.at,
    };
    (at, pin.fade)
}
