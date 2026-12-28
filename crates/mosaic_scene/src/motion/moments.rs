//! What tests see of a motion that isn't over.

use super::moving;
use crate::geometry::When;
use crate::node::{Flags, NIL};
use crate::{NodeId, Point, Scene, Size};

/// How a view is painted at the moment, for tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// Where its box is in the window, in px. The smallest box around it if it is turned.
    pub at: Point,
    /// How large that is.
    pub size: Size,
    /// Together with that of everything around it, up to its layer.
    pub opacity: f32,
    /// Its own.
    pub scale: f32,
    /// Its own, in degrees.
    pub rotate: f32,
}

impl Scene {
    /// How a view is painted as of the last frame, also one that is on its way out. Nothing if it isn't shown.
    pub fn shown(&self, node: NodeId) -> Option<Shown> {
        let ix = self.nodes.find_any(node)?;
        if !self.nodes[ix].has(Flags::ATTACHED) {
            return None;
        }
        let geometry = self.geometry();
        geometry.locate(ix, When::Now, self.window.pixels())?;
        let rect = geometry.window_rect(ix, When::Now);
        let own = geometry.pose(ix, When::Now);
        let mut opacity = own.opacity;
        let mut at = ix;
        while !self.nodes[at].is_apart() && self.nodes[at].parent != NIL {
            at = self.nodes[at].parent;
            opacity *= geometry.pose(at, When::Now).opacity;
        }
        Some(Shown {
            at: Point::new(rect.x, rect.y),
            size: Size::new(rect.width, rect.height),
            opacity,
            scale: own.scale,
            rotate: own.rotate,
        })
    }

    /// Whether something is on its way to an end. What repeats forever doesn't count.
    pub fn is_moving(&self) -> bool {
        self.scrolls_at_edge() || self.moving_views().next().is_some()
    }

    /// The views that are on their way to an end.
    pub fn moving_views(&self) -> impl Iterator<Item = NodeId> + '_ {
        let now = self.now;
        let is_on_its_way = move |ix: u32| {
            moving(self, ix).is_some_and(|moving| {
                let going = moving.going.as_ref();
                !moving.tracks.is_empty()
                    || going.is_some_and(|going| !going.repeats() && going.next(now).is_some())
                    || moving.exit.is_some()
                    || moving.shift.is_some()
                    || moving.link.is_some()
                    || moving.roll.is_some()
            })
        };
        let active = self.motion.active.iter().copied();
        active
            .filter(move |ix| self.nodes[*ix].has(Flags::ATTACHED) && is_on_its_way(*ix))
            .map(|ix| self.nodes.id(ix))
    }
}
