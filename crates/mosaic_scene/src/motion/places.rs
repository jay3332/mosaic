//! Views that change their place: among their siblings, or because they stand for another view with the same `shared`.

use mosaic_abi::{Part, PropId};
use mosaic_layout::Rect;
use mosaic_paint::{Affine, Point as PxPoint, Rect as PxRect};

use super::flight::{Flight, Leg};
use crate::geometry::When;
use crate::node::{Extra, Flags, NIL};
use crate::{Motion, NodeId, Point, Scene, Str, Value};

/// A movement by less than this isn't one, in px.
const LEAST: f32 = 0.01;

/// On its way to its place: how far it is away.
#[derive(Debug)]
pub(super) struct Shift {
    legs: [Leg; 2],
    pub flight: Flight,
}

impl Shift {
    pub fn add_to(&self, extra: &mut Extra, now: f64) {
        let moment = self.flight.moment(now);
        let [x, y] = self.legs.map(|leg| leg.at(&moment));
        extra.offset.x += x;
        extra.offset.y += y;
    }
}

/// On its way from the box of another view to its own: how far its corner is away, and how large it is painted.
#[derive(Debug)]
pub(super) struct Link {
    legs: [Leg; 4],
    pub flight: Flight,
}

impl Link {
    pub fn add_to(&self, extra: &mut Extra, now: f64) {
        let moment = self.flight.moment(now);
        let [x, y, wide, high] = self.legs.map(|leg| leg.at(&moment));
        extra.offset.x += x;
        extra.offset.y += y;
        extra.stretch = (wide, high);
    }
}

/// A view with `shared` that was removed.
pub(super) struct Gone {
    name: Str,
    /// Where it was, in the window.
    rect: Rect,
    node: NodeId,
}

/// A new view that starts where another one was.
pub(super) struct Linked {
    node: NodeId,
    from: Rect,
}

impl Scene {
    /// Notes that children of a node came, went or changed places, so that those with `animate` go to their new places
    /// gradually. `by` is how far its scroll moved to make up for that.
    pub(crate) fn note_reorder(&mut self, ix: u32, by: f32) {
        if self.motion.still || self.reduced_motion {
            return;
        }
        let node = &mut self.nodes[ix];
        if node.has(Flags::REORDERED) {
            if by != 0.0 {
                let id = self.nodes.id(ix);
                let noted = self
                    .motion
                    .parents
                    .iter_mut()
                    .find(|(other, _)| *other == id);
                if let Some((_, sum)) = noted {
                    *sum += by;
                }
            }
        } else if by == 0.0
            && node.has(Flags::ATTACHED)
            && !node.has(Flags::FRESH)
            && !self.motion.quiet
        {
            node.set(Flags::REORDERED);
            let id = self.nodes.id(ix);
            self.motion.parents.push((id, 0.0));
        }
    }

    fn name_of(&self, ix: u32) -> Option<Str> {
        match self.transition_of(ix, PropId::Shared) {
            Value::Str(name) if !name.is_empty() => Some(name),
            _ => None,
        }
    }
}

/// Called after layout: children of the noted nodes whose place is another one now are painted where they were, and go
/// from there.
pub(super) fn start_shifts(scene: &mut Scene) {
    let now = scene.now;
    let settling = std::mem::take(&mut scene.motion.settling);
    for (id, scrolled) in std::mem::take(&mut scene.motion.parents) {
        let Some(parent) = scene.nodes.find_any(id) else {
            continue;
        };
        scene.nodes[parent].clear(Flags::REORDERED);
        let settles = settling.contains(&id);
        for at in 0..scene.nodes.children(parent).len() {
            let ix = scene.nodes.children(parent)[at];
            let node = &scene.nodes[ix];
            if !(node.has(Flags::ANIMATED) || settles)
                || node.is_lifted()
                || node.any(Flags::FRESH.and(Flags::LEAVING))
                || node.is_layer()
                || node.cache.is_hidden()
                || !node.was_placed()
            {
                continue;
            }
            let (before, after) = (node.shown, node.rect());
            let by = [before.x - after.x, before.y - after.y + scrolled];
            if by.iter().all(|by| by.abs() < LEAST) {
                continue;
            }
            let motion = match scene.motion_of(ix, Part::Place) {
                Motion::Instant if settles => scene.motion.settle,
                motion => motion,
            };
            let old = super::moving(scene, ix).and_then(|moving| moving.shift.as_ref());
            let moment = old.map(|old| old.flight.moment(now));
            let mut legs = by.map(|by| Leg::new(by, 0.0, 0.0));
            if let (Some(old), Some(moment)) = (old, moment) {
                for (leg, old) in legs.iter_mut().zip(&old.legs) {
                    leg.from += old.at(&moment);
                    leg.speed = old.speed(&moment);
                }
            }
            let flight = Flight::new(&motion, 0.0, now, &mut legs);
            if !flight.is_over(now) {
                super::start(scene, ix).shift = Some(Shift { legs, flight });
            } else if old.is_some() {
                super::start(scene, ix).shift = None;
            } else {
                continue;
            }
            super::apply(scene, ix);
        }
    }
}

/// Lets a node that somebody has moved go to its place, from so far away. False if that takes no time.
pub(crate) fn bring_back(scene: &mut Scene, ix: u32, by: Point) -> bool {
    if scene.motion.still || scene.reduced_motion {
        return false;
    }
    let motion = match scene.motion_of(ix, Part::Place) {
        Motion::Instant => scene.motion.settle,
        motion => motion,
    };
    let mut legs = [by.x, by.y].map(|by| Leg::new(by, 0.0, 0.0));
    let flight = Flight::new(&motion, 0.0, scene.now, &mut legs);
    if flight.is_over(scene.now) {
        return false;
    }
    super::start(scene, ix).shift = Some(Shift { legs, flight });
    super::apply(scene, ix);
    true
}

/// Whether a node is on its way to its place.
pub(crate) fn is_on_its_way(scene: &Scene, ix: u32) -> bool {
    super::moving(scene, ix).is_some_and(|moving| moving.shift.is_some())
}

/// Ends the way of a node to its place, because somebody moves it now.
pub(crate) fn stop_shift(scene: &mut Scene, ix: u32) {
    if is_on_its_way(scene, ix) {
        super::start(scene, ix).shift = None;
        super::apply(scene, ix);
    }
}

/// Notes which of these nodes, which are about to be removed, others may take the place of.
pub(super) fn note_shared(scene: &mut Scene, nodes: &[u32]) {
    for &ix in nodes {
        let node = &scene.nodes[ix];
        if node.any(Flags::FRESH.and(Flags::LEAVING)) {
            continue;
        }
        let Some(name) = scene.name_of(ix) else {
            continue;
        };
        let geometry = scene.geometry();
        if geometry.is_there(ix, When::Shown) {
            let gone = Gone {
                name,
                rect: geometry.window_rect(ix, When::Shown),
                node: scene.nodes.id(ix),
            };
            scene.motion.gone.push(gone);
        }
    }
}

/// Finds out whether a new view takes the place of one that was removed in the same frame.
pub(super) fn link(scene: &mut Scene, ix: u32) -> bool {
    if scene.motion.gone.is_empty() {
        return false;
    }
    let Some(name) = scene.name_of(ix) else {
        return false;
    };
    let gone = &mut scene.motion.gone;
    let Some(at) = gone.iter().rposition(|gone| gone.name == name) else {
        return false;
    };
    let old = gone.swap_remove(at);
    // The next one with this name has nothing to come from.
    gone.retain(|gone| gone.name != name);
    if let Some(node) = scene.nodes.find_any(old.node) {
        let parent = scene.nodes[node].parent;
        if parent != NIL && scene.nodes[parent].has(Flags::LEAVING) {
            scene.hide(node);
        } else {
            scene.remove_now(node);
        }
    }
    scene.motion.linked.push(Linked {
        node: scene.nodes.id(ix),
        from: old.rect,
    });
    true
}

/// Called after layout: views that take the place of others start where those were.
pub(super) fn start_links(scene: &mut Scene) {
    let now = scene.now;
    let still = scene.motion.still || scene.reduced_motion;
    for Linked { node, from } in std::mem::take(&mut scene.motion.linked) {
        if still {
            continue;
        }
        let Some(ix) = scene.nodes.find(node) else {
            continue;
        };
        let Some(legs) = way_from(scene, ix, from) else {
            continue;
        };
        let mut legs = legs;
        let motion = match scene.motion_of(ix, Part::Place) {
            Motion::Instant => scene.motion.settle,
            motion => motion,
        };
        let flight = Flight::new(&motion, 0.0, now, &mut legs);
        if !flight.is_over(now) {
            super::start(scene, ix).link = Some(Link { legs, flight });
            super::apply(scene, ix);
        }
    }
}

/// How a node has to be moved and stretched so that its box is somewhere in the window.
fn way_from(scene: &Scene, ix: u32, from: Rect) -> Option<[Leg; 4]> {
    let geometry = scene.geometry();
    let rect = scene.nodes[ix].rect();
    let offset = geometry.pose(ix, When::Now).offset;
    // From the node to the window, and from where it is placed to the window.
    let own = geometry.window_of(ix, When::Now);
    let corner = PxPoint::new(rect.x + offset.x, rect.y + offset.y);
    let turn = geometry.own_turn(ix, When::Now);
    let around = own.then_inner(&turn.invert()?);
    let around = around.then_inner(&Affine::translate(-corner.x, -corner.y));
    let to = turn.bounds(&PxRect::new(0.0, 0.0, rect.width, rect.height));
    let from = around.invert()?.bounds(&PxRect {
        left: from.x,
        top: from.y,
        right: from.x + from.width,
        bottom: from.y + from.height,
    });
    let part = |from: f32, to: f32| if to > 0.0 { from / to } else { 1.0 };
    let wide = part(from.right - from.left, to.right - to.left);
    let high = part(from.bottom - from.top, to.bottom - to.top);
    let legs = [
        Leg::new(from.left - (corner.x + to.left * wide), 0.0, 0.0),
        Leg::new(from.top - (corner.y + to.top * high), 0.0, 0.0),
        Leg::new(wide, 1.0, 0.0),
        Leg::new(high, 1.0, 0.0),
    ];
    let fine = |leg: &Leg| leg.from.is_finite();
    legs.iter().all(fine).then_some(legs)
}
