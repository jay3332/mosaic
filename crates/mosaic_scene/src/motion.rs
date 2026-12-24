//! Motion: `animate`, `enter`, `exit`, `shared`, repeats and scrolling that goes on.
//!
//! So far nothing moves gradually: every value is at its target at once. What the rest of the scene offers for it is
//! here and in use:
//!
//! - [`shown`] stands between the value a style asks for and the one that is used. It is asked again for every
//!   animatable property of a node whenever [`Scene::dirty`] was called for it.
//! - [`Scene::set_extra`] changes how a node looks on top of its style, without computing it again. Only `room` has an
//!   influence on layout.
//! - A node with [`Flags::LEAVING`] can't be found by its id anymore, ignores the pointer, and is still painted among its
//!   siblings. [`is_out_of_layout`] says whether it still takes up room.
//! - [`Scene::set_offset`] and [`Scene::set_pull`] scroll.

use mosaic_abi::PropId;

use crate::node::{Extra, Flags};
use crate::{Point, Scene, Value};

/// What is moving.
#[derive(Default)]
pub(crate) struct MotionState {}

/// Called at the start of every frame. Moves everything to its place at `now`.
pub(crate) fn advance(_: &mut Scene, _: f64) {}

/// When the next frame is needed because something moves. A time that isn't later than now means as soon as possible.
pub(crate) fn next(_: &Scene) -> Option<f64> {
    None
}

/// The value to use for a property of a node with `animate` whose style asks for `target`.
pub(crate) fn shown(_: &mut Scene, _: u32, _: PropId, target: &Value) -> Value {
    target.clone()
}

/// Whether a node without `animate` has values that [`shown`] has to be asked about.
pub(crate) fn is_moving(_: &Scene, _: u32) -> bool {
    false
}

/// Called when the program removes a node. True if it stays on the screen for now: then this function has set
/// [`Flags::LEAVING`], and `LIST_CHANGED` for its parent.
pub(crate) fn leave(_: &mut Scene, _: u32) -> bool {
    false
}

/// Whether a node takes no part in layout because it is leaving.
pub(crate) fn is_out_of_layout(scene: &Scene, ix: u32) -> bool {
    scene.nodes[ix].has(Flags::LEAVING)
}

/// Called for a node that leaves the tree, before its id stops working, if it [`is_moving`], is leaving, or has some
/// state or `animate`.
pub(crate) fn detached(_: &mut Scene, _: u32) {}

/// Called in every frame once everything is laid out. Nodes in `Scene::repaint` may have other boxes than those they
/// were last painted in, `Node::shown`. What this changes in layout is part of the same picture, but the program hears of
/// new sizes only in the next frame.
pub(crate) fn after_layout(_: &mut Scene) {}

/// Called by `input` when a finger lets go of a scroll that it moved. `velocity` is that of the offset, in px per second:
/// the opposite of the finger's. The scroll goes on and slows down, and what is pulled beyond the end goes back. With
/// `reduced_motion` it only goes back, at once.
pub(crate) fn fling(scene: &mut Scene, ix: u32, velocity: Point) {
    let _ = velocity;
    scene.set_pull(ix, Point::default());
}

/// Called by `input` for keys, and for wheels that move in large steps: scrolls to an offset gradually. The offset is
/// one that the scroll can have. With `reduced_motion` it is there at once.
pub(crate) fn glide(scene: &mut Scene, ix: u32, to: Point) {
    scene.set_offset(ix, to);
}

/// Where a scroll will be when [`glide`] or [`fling`] is done. Its offset if it doesn't move.
pub(crate) fn aim(scene: &Scene, ix: u32) -> Point {
    scene.nodes[ix]
        .scroll()
        .map_or(Point::default(), |scroll| scroll.offset)
}

/// Called by `input` when a finger, the wheel or a scroll bar takes hold of a scroll. What [`glide`] or [`fling`]
/// started stops where it is now, pull included. True if something moved visibly, so that a tap that stops it isn't a
/// click.
pub(crate) fn hold(_: &mut Scene, _: u32) -> bool {
    false
}

impl Scene {
    /// Changes how a node looks, on top of its style.
    ///
    /// `room` gives it a fixed size: that part of the size it had when it still took up all of its room.
    #[allow(dead_code, reason = "nothing moves yet")]
    pub(crate) fn set_extra(&mut self, ix: u32, extra: Option<Extra>) {
        let mut extra = extra.filter(|extra| *extra != Extra::default());
        let before = self.nodes[ix].extra().copied();
        if let Some(extra) = &mut extra
            && extra.room < 1.0
        {
            extra.natural = before
                .and_then(|before| before.natural)
                .or_else(|| Some(self.nodes[ix].rect().size().into()));
        }
        if before == extra {
            return;
        }
        self.remember(ix);
        let node = &mut self.nodes[ix];
        node.own().extra = extra.map(Box::new);
        let room = |extra: Option<Extra>| extra.map_or(1.0, |extra| extra.room);
        if room(before) != room(extra) {
            self.adjust_layout(ix);
        }
        self.mark_paint(ix, Flags::MOVED);
        // Something in it may have a layer attached.
        self.layers_stale |= !self.layers.is_empty();
    }
}
