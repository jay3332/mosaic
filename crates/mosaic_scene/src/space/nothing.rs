//! What stands in for scenes in space in a library without them. Nobody can have a value of these types, so the compiler
//! leaves out whatever is about one.

use std::convert::Infallible;

use super::Step;
use mosaic_abi::PropId;
use mosaic_layout::Rect;
use mosaic_paint::{IRect, Point as PxPoint};

use crate::geometry::{Geometry, When};
use crate::motion::Numbers;
use crate::node::{Node, Nodes};
use crate::place::Place;
use crate::{Drag, EventData, NodeId, Picture, Point, Pointer, Scene, Size, Value};

pub(crate) type Spaces = Infallible;
pub(crate) type ThingNode = Infallible;
pub(crate) type Meeting = Infallible;
pub(crate) type Taken = Infallible;
pub(crate) type PinNode = Infallible;

pub(crate) enum SpaceNode {}

impl SpaceNode {
    pub fn picture(&self) -> Option<&Picture> {
        match *self {}
    }
}

impl Node {
    pub fn is_thing(&self) -> bool {
        false
    }

    pub fn is_pin(&self) -> bool {
        false
    }

    pub fn is_boxless(&self) -> bool {
        false
    }

    pub fn pin(&self) -> Option<&PinNode> {
        None
    }

    pub fn has_more_than_picture(&self) -> bool {
        false
    }

    pub fn picture_on(&self) -> Option<crate::ImageRef> {
        None
    }

    pub fn thing_value(&self, _: PropId) -> Value {
        Value::Unset
    }
}

pub(crate) fn between(_: &Scene, _: u32, _: PropId, _: &Value, _: &Value) -> Option<Numbers> {
    None
}

pub(crate) fn waits_for_picture(_: &Scene) -> bool {
    false
}

pub(crate) fn next_step(_: &Scene) -> Option<f64> {
    None
}

pub(crate) fn played(_: &Scene) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::empty()
}

pub(crate) fn box_of_thing(_: &Geometry<'_>, _: u32, _: When) -> Rect {
    Rect::default()
}

pub(crate) fn pose_of_pin(pin: &PinNode, _: When, _: Option<Point>) -> (Point, f32) {
    match *pin {}
}

pub(crate) fn flat_in<'a>(_: &'a Nodes, _: &'a Node) -> impl DoubleEndedIterator<Item = u32> + 'a {
    std::iter::empty()
}

pub(crate) fn pin_at(_: &Node) -> Point {
    Point::default()
}

pub(crate) fn room_of_pin(_: &Node) -> Size {
    Size::default()
}

pub(crate) fn ring(_: &Node, _: Place, _: f32) -> Option<(NodeId, IRect)> {
    None
}

impl Scene {
    pub(crate) fn pins_to_lay_out(&self, _: &mut Vec<u32>) {}

    pub(crate) fn flat_in_space(&self, _: u32) -> impl DoubleEndedIterator<Item = u32> + '_ {
        std::iter::empty()
    }

    pub(crate) fn hears_in_pin(&self, _: u32) -> bool {
        false
    }

    pub(crate) fn pin_came(&mut self, _: u32) {}

    pub(crate) fn replace_pins(&mut self, _: u32) {}

    pub(crate) fn meet_pin(&self, _: u32, _: u32) -> Option<Meeting> {
        None
    }

    pub(crate) fn meet(&self, _: u32, _: IRect, _: PxPoint) -> Option<(u32, Meeting)> {
        None
    }

    pub(crate) fn press_point(&self, _: u32) -> Option<(Point, Meeting)> {
        None
    }

    pub(crate) fn heard(&self, _: u32, pointer: Pointer, _: Option<Meeting>) -> EventData {
        EventData::Pointer(pointer)
    }

    pub(crate) fn take_thing(&self, _: u32, _: Option<Meeting>) -> Option<Taken> {
        None
    }

    pub(crate) fn dragged_thing(
        &self,
        _: u32,
        taken: &Taken,
        _: Drag,
        _: (Point, Point),
        _: Pointer,
    ) -> Option<EventData> {
        match *taken {}
    }

    pub(crate) fn in_space(&mut self, _: Step) -> bool {
        self.spaces.is_some()
    }
}
