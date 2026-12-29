//! What stands in for scenes in space in a library without them. Nobody can have a value of these types, so the compiler
//! leaves out whatever is about one.

use std::convert::Infallible;

use super::Step;
use mosaic_abi::PropId;

use crate::motion::Numbers;
use crate::node::Node;
use crate::{Picture, Scene, Value};

pub(crate) type Spaces = Infallible;
pub(crate) type ThingNode = Infallible;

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

impl Scene {
    pub(crate) fn in_space(&mut self, _: Step) -> bool {
        self.spaces.is_some()
    }
}
