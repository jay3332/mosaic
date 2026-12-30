//! What stands in for scenes in space in a library without them. Nobody can have a value of these types, so the compiler
//! leaves out whatever is about one.

use std::convert::Infallible;

use super::Step;
use crate::node::Node;
use crate::{Picture, Scene};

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
}

impl Scene {
    pub(crate) fn in_space(&mut self, _: Step) -> bool {
        self.spaces.is_some()
    }
}
