//! `enter` and `exit`: views that come and go, those that move forever, and layers that open and close.

use mosaic_abi::{Interaction, NodeKind, Part, PropId, Repeat};

use super::flight::{Flight, Leg};
use super::places;
use crate::geometry::{When, reach};
use crate::node::{Extra, Flags, NIL};
use crate::{Motions, NodeId, Scene, Transition, Value, edit, input};

/// How a view differs from its normal look: opacity, distance toward the end and down, size, turn, distance in parts of its
/// own width and height, and the part of its room that it takes up.
pub(super) type Look = [Number; 8];

/// A number and how fast it changes, per second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Number {
    at: f32,
    speed: f32,
}

/// The normal look.
const HOME: [f32; 8] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// Which of them is the room.
const ROOM: usize = 7;

/// The parts of a view that these numbers belong to.
const PARTS: [Part; 3] = [Part::Opacity, Part::Place, Part::Size];

/// Which of [`PARTS`] each number belongs to. Those of one part stand together.
const PART_OF: [usize; 8] = [0, 1, 1, 1, 1, 1, 1, 2];

/// On its way from or to another look.
#[derive(Debug)]
pub(super) struct Going {
    legs: [Leg; 8],
    /// One for each of [`PARTS`]. Those with the same motion end together.
    flights: [Flight; 3],
    repeats: Repeat,
    /// What it was made from, for one that comes in its place: `enter` may have no motion of its own.
    motion: (Motions, f32),
}

/// A view that stays on the screen for a while.
#[derive(Debug)]
pub(super) struct Exit {
    /// When everything about it is over.
    pub until: f64,
    /// Its siblings take its room already.
    pub is_out: bool,
}

impl Going {
    fn new(from: Look, to: [f32; 8], motion: (Motions, f32), repeats: Repeat, now: f64) -> Self {
        let mut legs = [Leg::default(); 8];
        for ((leg, from), to) in legs.iter_mut().zip(from).zip(to) {
            *leg = Leg::new(from.at, to, from.speed);
        }
        let own = PARTS.map(|part| motion.0.of(part));
        let mut flights = [0, 1, 2].map(|part| {
            let first = PART_OF.iter().take_while(|of| **of < part).count();
            let count = PART_OF.iter().filter(|of| **of == part).count();
            Flight::new(&own[part], motion.1, now, &mut legs[first..first + count])
        });
        let ends = flights.map(|flight| flight.end());
        for (flight, motion) in flights.iter_mut().zip(own) {
            for (end, _) in ends.iter().zip(own).filter(|(_, other)| *other == motion) {
                flight.lasts_until(*end);
            }
        }
        Self {
            legs,
            flights,
            repeats,
            motion,
        }
    }

    pub fn repeats(&self) -> bool {
        self.repeats != Repeat::Once
    }

    /// Whether it is where it goes, and that is the normal look.
    pub fn is_done(&self, now: f64) -> bool {
        !self.repeats() && self.is_over(now) && self.legs.map(|leg| leg.to) == HOME
    }

    pub fn next(&self, now: f64) -> Option<f64> {
        match self.repeats() {
            true => Some(now.max(self.start())),
            false => {
                let next = self.flights.iter().filter_map(|flight| flight.next(now));
                next.reduce(f64::min)
            }
        }
    }

    /// When the first part starts to move.
    fn start(&self) -> f64 {
        let starts = self.flights.iter().map(Flight::start);
        starts.fold(f64::INFINITY, f64::min)
    }

    /// When the last part is at its end.
    fn end(&self) -> f64 {
        let ends = self.flights.iter().map(Flight::end);
        ends.fold(f64::NEG_INFINITY, f64::max)
    }

    fn is_over(&self, now: f64) -> bool {
        now >= self.end()
    }

    /// The look of the moment.
    fn look(&self, now: f64) -> Look {
        let moments = self.flights.map(|flight| match self.repeats {
            Repeat::Once => flight.moment(now),
            repeats => flight.repeated(now, repeats == Repeat::BackAndForth),
        });
        std::array::from_fn(|n| {
            let (leg, moment) = (&self.legs[n], &moments[PART_OF[n]]);
            Number {
                at: leg.at(moment),
                speed: leg.speed(moment),
            }
        })
    }

    pub fn add_to(&self, extra: &mut Extra, now: f64, rtl: bool, still: bool) {
        let look = match still {
            true => self.legs.map(|leg| Number {
                at: leg.from,
                speed: 0.0,
            }),
            false => self.look(now),
        };
        let [opacity, x, y, scale, rotate, x_part, y_part, room] = look.map(|part| part.at);
        extra.opacity *= opacity.clamp(0.0, 1.0);
        let way = if rtl { -1.0 } else { 1.0 };
        extra.offset.x += x * way;
        extra.offset.y += y;
        extra.offset_part.x += x_part * way;
        extra.offset_part.y += y_part;
        extra.scale *= scale;
        extra.rotate += rotate;
        extra.room *= room.max(0.0);
    }

    /// Leaves only what moves with `reduced_motion` too. False if that is nothing.
    pub fn reduce(&mut self) -> bool {
        for (leg, home) in self.legs.iter_mut().zip(HOME).skip(1) {
            *leg = Leg::new(home, home, 0.0);
        }
        self.flights = [self.flights[0]; 3];
        !self.repeats() && self.legs[0].from != self.legs[0].to
    }
}

/// A transition that has something to show.
struct Way {
    far: [f32; 8],
    motion: (Motions, f32),
    repeats: Repeat,
    with_parent: bool,
}

impl Scene {
    /// What `enter` or `exit` of a node do. `None` if there isn't any, or nothing would be seen of it.
    fn way(&self, ix: u32, prop: PropId) -> Option<Way> {
        let Value::Transition(own) = self.transition_of(ix, prop) else {
            return None;
        };
        let Transition {
            opacity,
            offset_x,
            offset_y,
            offset_x_part,
            offset_y_part,
            scale,
            rotate,
            collapse,
            motion,
            delay,
            repeats,
            with_parent,
        } = *own;
        // Going out happens once.
        let repeats = if prop == PropId::Exit {
            Repeat::Once
        } else {
            repeats
        };
        let shows = match repeats {
            Repeat::Once => !self.motion.still,
            // With `still`, it stays at its start.
            _ => !self.reduced_motion,
        };
        if !shows {
            return None;
        }
        let room = if collapse { 0.0 } else { 1.0 };
        let mut far = [
            opacity.clamp(0.0, 1.0),
            offset_x,
            offset_y,
            scale,
            rotate,
            offset_x_part,
            offset_y_part,
            room,
        ];
        for (n, (far, home)) in far.iter_mut().zip(HOME).enumerate() {
            if !far.is_finite() || (self.reduced_motion && n > 0) {
                *far = home;
            }
        }
        if far == HOME {
            return None;
        }
        let takes_time = PART_OF
            .iter()
            .zip(far)
            .zip(HOME)
            .any(|((part, far), home)| {
                let whole = &mut [Leg::new(1.0, 0.0, 0.0)];
                let flight = Flight::new(&motion.of(PARTS[*part]), delay, self.now, whole);
                far != home && !flight.is_over(self.now)
            });
        takes_time.then_some(Way {
            far,
            motion: (motion, delay),
            repeats,
            with_parent,
        })
    }

    /// Whether a view that moves forever may be seen now, or at another moment of its movement.
    pub(crate) fn may_be_seen(&self, mut ix: u32) -> bool {
        // Things have no box, but the scene that they are in has one.
        while self.nodes[ix].is_thing() {
            let Some(around) = self.nodes.parent(ix) else {
                return false;
            };
            ix = around;
        }
        let geometry = self.geometry();
        let window = self.window.pixels();
        let Some(found) = geometry.locate(ix, When::Now, window) else {
            return false;
        };
        let node = &self.nodes[ix];
        let mut by = node.over.map(reach).into_iter().fold(0.0, f32::max);
        if let Some(going) = super::moving(self, ix).and_then(|moving| moving.going.as_ref()) {
            let far = |n: usize| going.legs[n].from.abs().max(going.legs[n].to.abs());
            let rect = node.rect();
            let side = rect.width.max(rect.height);
            // Curves and springs may go a little too far. Twice as far is far.
            let parts = far(5).max(far(6)) + far(3).max(1.0);
            by += 2.0 * (far(1).max(far(2)) + side * parts);
        }
        let by = (by * self.window.scale).min(1e8) as i32;
        !found.in_window(found.edges.grow(by)).is_empty()
    }

    /// Whether a node plays its `enter` again and again.
    #[cfg(any(test, feature = "space"))]
    pub(crate) fn is_repeating(&self, ix: u32) -> bool {
        let going = super::moving(self, ix).and_then(|moving| moving.going.as_ref());
        going.is_some_and(Going::repeats)
    }

    /// Gives a node its normal look, whatever its `enter` says.
    #[cfg(test)]
    pub(crate) fn stop_repeating(&mut self, ix: u32) {
        if let Some(moving) = super::moving_mut(self, ix) {
            moving.going.take_if(|going| going.repeats());
            super::apply(self, ix);
        }
    }

    /// The nodes in `top` and itself whose styles have something to say about coming and going, or had when they
    /// started. What was removed from it goes for a reason of its own.
    fn that_go(&self, top: u32) -> Vec<u32> {
        let goes = |ix| super::moving(self, ix).is_some_and(|moving| moving.going.is_some());
        let all = self.nodes[top].has(Flags::LEAVING);
        let mut found = Vec::new();
        let mut work = vec![top];
        while let Some(ix) = work.pop() {
            if !all && self.nodes[ix].has(Flags::LEAVING) {
                continue;
            }
            if self.nodes[ix].has(Flags::GOES) || goes(ix) {
                found.push(ix);
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
        found
    }

    /// Lets a new view go on where one is that was removed and hasn't left the screen yet: `old` disappears, and the
    /// new one starts with its look of the moment, and comes back from there. For views with the same key, call it in
    /// the turn in which the new one is made, before or after it is put into the tree.
    ///
    /// Nothing happens if `old` isn't leaving. Then the result is false.
    pub fn continue_from(&mut self, new: NodeId, old: NodeId) -> bool {
        let (Some(new), Some(old)) = (self.nodes.find(new), self.nodes.find_any(old)) else {
            return false;
        };
        if !self.nodes[old].has(Flags::LEAVING) || new == old {
            return false;
        }
        // One that is only inside of something that leaves has no exit of its own.
        let going = super::moving(self, old).and_then(|moving| moving.going.as_ref());
        let look = going.map_or(rest(), |going| going.look(self.now));
        let motion = match going {
            Some(going) => Some(going.motion),
            None => self.way(old, PropId::Exit).map(|way| way.motion),
        };
        let outermost = match self.nodes.parent(old) {
            Some(parent) => !self.nodes[parent].has(Flags::LEAVING),
            None => true,
        };
        if outermost {
            self.remove_now(old);
        } else {
            self.hide(old);
        }
        let Some(motion) = motion else {
            return true;
        };
        // Holds the motion for a view without `enter`.
        let going = Going::new(look, HOME, motion, Repeat::Once, self.now);
        let moving = super::start(self, new);
        moving.resumes = Some(look);
        moving.going = Some(going);
        if !self.nodes[new].has(Flags::GOES) {
            super::goes(self, new, true);
        }
        true
    }

    /// Shows nothing of a node that is still on the screen.
    pub(super) fn hide(&mut self, ix: u32) {
        super::start(self, ix).hidden = true;
        super::apply(self, ix);
    }
}

fn rest() -> Look {
    HOME.map(|at| Number { at, speed: 0.0 })
}

/// Called when the program removes a node. True if it stays on the screen for now: then this function has set
/// [`Flags::LEAVING`] for it and everything in it. With `is_let_go` it does so without `exit` too: somebody has just let
/// go of it.
pub(crate) fn leave(scene: &mut Scene, ix: u32, is_let_go: bool) -> bool {
    let id = scene.nodes.id(ix);
    let node = &scene.nodes[ix];
    let quiet = scene.motion.quiet && !scene.motion.dropped.contains(&id);
    if quiet || !node.has(Flags::ATTACHED) || node.has(Flags::FRESH) || node.kind == NodeKind::Span
    {
        return false;
    }
    let goes = scene.that_go(ix);
    if goes.is_empty() && !is_let_go {
        return false;
    }
    places::note_shared(scene, &goes);
    let shows = |&at: &u32| {
        scene
            .way(at, PropId::Exit)
            .is_some_and(|way| at == ix || way.with_parent)
    };
    if !goes.iter().any(shows) && !is_let_go {
        return false;
    }
    let mut work = vec![ix];
    while let Some(at) = work.pop() {
        work.extend_from_slice(scene.nodes.children(at));
        let node = &scene.nodes[at];
        if node.has(Flags::LEAVING) {
            continue;
        }
        if node.state != 0 || node.kind == NodeKind::TextInput {
            // In a window without the keyboard, what is selected can be seen as long as the field has the focus.
            if node.has_ring() || node.is(Interaction::Focused) {
                scene.repaint_with_text(at);
            }
            input::detached(scene, at);
            edit::detached(scene, at);
        }
        scene.nodes[at].set(Flags::LEAVING);
    }
    if let Some(parent) = scene.nodes.parent(ix) {
        scene.nodes[parent].set(Flags::HAS_LEAVING);
        scene.children_changed(parent);
    }
    scene.motion.leaving.push(id);
    true
}

/// Starts what [`leave`] noted, once it is known which views around them go too.
pub(crate) fn start_exits(scene: &mut Scene) {
    if scene.motion.leaving.is_empty() {
        return;
    }
    for id in std::mem::take(&mut scene.motion.leaving) {
        let Some(ix) = scene.nodes.find_any(id) else {
            continue;
        };
        let parent = scene.nodes[ix].parent;
        if parent == NIL || scene.nodes[parent].has(Flags::LEAVING) {
            // It is a part of that now, which shows what it has `with_parent` for.
            continue;
        }
        if let Some(until) = go_out(scene, ix).or_else(|| fade_out(scene, ix)) {
            let is_out = match super::moving(scene, ix).and_then(|moving| moving.going.as_ref()) {
                // The program places these, and doesn't know of it anymore.
                Some(going) => {
                    going.legs[ROOM].to == HOME[ROOM]
                        || scene.nodes[parent].kind == NodeKind::Custom
                }
                None => true,
            };
            super::start(scene, ix).exit = Some(Exit { until, is_out });
            scene.nodes[parent].set(Flags::LIST_CHANGED);
            scene.mark_layout(parent, false);
        } else {
            scene.remove_now(ix);
        }
    }
}

/// Starts `exit` of a view and of those in it that have it `with_parent`. Returns when all of them are over, or nothing
/// if there is none.
fn go_out(scene: &mut Scene, top: u32) -> Option<f64> {
    let now = scene.now;
    let mut until = None;
    for ix in scene.that_go(top) {
        let Some(way) = scene.way(ix, PropId::Exit) else {
            continue;
        };
        if ix != top && !way.with_parent {
            continue;
        }
        let moving = super::start(scene, ix);
        let from = moving
            .going
            .as_ref()
            .map_or(rest(), |going| going.look(now));
        let going = Going::new(from, way.far, way.motion, Repeat::Once, now);
        until = Some(going.end().max(until.unwrap_or(now)));
        moving.going = Some(going);
        super::apply(scene, ix);
    }
    until
}

/// Lets a view disappear that was let go somewhere, and has no `exit` of its own.
fn fade_out(scene: &mut Scene, ix: u32) -> Option<f64> {
    if !scene.nodes[ix].is_lifted() || scene.motion.still {
        return None;
    }
    let mut far = HOME;
    far[0] = 0.0;
    let motion = (Motions::from(scene.motion.settle), 0.0);
    let going = Going::new(rest(), far, motion, Repeat::Once, scene.now);
    let until = going.end();
    super::start(scene, ix).going = Some(going);
    super::apply(scene, ix);
    Some(until)
}

/// Starts what moves forever and didn't because of the setting for less motion.
pub(super) fn repeat_again(scene: &mut Scene) {
    let all: Vec<u32> = scene.nodes.alive().collect();
    for ix in all {
        if !scene.nodes[ix].has(Flags::GOES.and(Flags::ATTACHED)) {
            continue;
        }
        let way = scene.way(ix, PropId::Enter);
        if let Some(way) = way.filter(|way| way.repeats != Repeat::Once) {
            let from = way.far.map(|at| Number { at, speed: 0.0 });
            let going = Going::new(from, HOME, way.motion, way.repeats, scene.now);
            super::start(scene, ix).going = Some(going);
            super::apply(scene, ix);
        }
    }
}

/// Starts `enter` of new views. Called when their styles are known, and before layout, so that everything has the size
/// that is painted.
pub(crate) fn start_enters(scene: &mut Scene) {
    let mut at = 0;
    while let Some(&id) = scene.motion.coming.get(at) {
        let ready = |ix: &u32| {
            let node = &scene.nodes[*ix];
            node.has(Flags::ATTACHED) && !node.has(Flags::STYLE_QUEUED)
        };
        match scene.nodes.find(id) {
            None => {
                scene.motion.coming.swap_remove(at);
            }
            Some(ix) if ready(&ix) => {
                scene.motion.coming.swap_remove(at);
                come(scene, ix);
            }
            // It isn't in the tree yet.
            Some(_) => at += 1,
        }
    }
}

fn come(scene: &mut Scene, ix: u32) {
    let now = scene.now;
    let resumes = super::moving_mut(scene, ix).and_then(|moving| moving.resumes.take());
    if !scene.nodes[ix].has(Flags::FRESH) {
        return;
    }
    if places::link(scene, ix) {
        if let Some(moving) = super::moving_mut(scene, ix) {
            moving.going = None;
        }
        return super::apply(scene, ix);
    }
    // One that takes the place of a view that was let go is there already.
    let is_lifted = scene.nodes[ix].is_lifted();
    let way = scene.way(ix, PropId::Enter);
    let way = way.filter(|way| !is_lifted || way.repeats != Repeat::Once);
    let going = match (resumes, way) {
        (Some(from), way) => {
            let before = super::moving(scene, ix).and_then(|moving| moving.going.as_ref());
            let own = before.map(|going| going.motion);
            let Some(motion) = way.map(|way| way.motion).or(own) else {
                return;
            };
            Going::new(from, HOME, motion, Repeat::Once, now)
        }
        (None, Some(way)) if scene.enters(ix, &way) => {
            let from = way.far.map(|at| Number { at, speed: 0.0 });
            Going::new(from, HOME, way.motion, way.repeats, now)
        }
        _ => return,
    };
    let done = !going.repeats() && going.is_over(now);
    if done && super::moving(scene, ix).is_none() {
        return;
    }
    super::start(scene, ix).going = (!done).then_some(going);
    super::apply(scene, ix);
}

impl Scene {
    /// Whether a new view comes gradually, or moves forever.
    fn enters(&self, ix: u32, way: &Way) -> bool {
        if way.repeats != Repeat::Once {
            return true;
        }
        // A hint that isn't shown yet comes when it opens.
        let layer = self
            .layer_of(ix)
            .and_then(|layer| self.nodes[layer].layer());
        if layer.is_some_and(|layer| layer.hover_only) {
            return false;
        }
        // Items that come by scrolling were there all the time.
        let mut at = ix;
        while at != NIL && self.nodes[at].has(Flags::FRESH) {
            if self.nodes[at].has(Flags::SILENT) {
                return false;
            }
            at = self.nodes[at].parent;
        }
        let parent = self.nodes[ix].parent;
        way.with_parent || (parent != NIL && !self.nodes[parent].has(Flags::FRESH))
    }
}

/// Whether a layer is shown, if it should be or shouldn't be. Starts its `enter` or `exit` when that changes, if only
/// the pointer or the focus decides about it: others are there as long as they exist.
pub(crate) fn layer_stays_open(scene: &mut Scene, ix: u32, wanted: bool) -> bool {
    let now = scene.now;
    let Some(layer) = scene.nodes[ix].layer() else {
        return wanted;
    };
    let was = layer.open;
    let leaves = scene.nodes[ix].has(Flags::LEAVING);
    let exit = super::moving(scene, ix).and_then(|moving| moving.exit.as_ref());
    let closes = exit.map(|exit| exit.until).filter(|_| !leaves);
    // One that was about to close may just have become one that is always there.
    if !layer.hover_only && closes.is_none() {
        return wanted;
    }
    if leaves {
        return was && scene.anchor_is_shown(ix);
    }
    match (wanted, was, closes) {
        (true, false, _) | (true, true, Some(_)) => {
            for at in scene.that_go(ix) {
                come_back(scene, at, at == ix, was);
            }
            if let Some(moving) = super::moving_mut(scene, ix) {
                moving.exit = None;
            }
            true
        }
        (true, true, None) => true,
        (false, false, _) => false,
        (false, true, Some(until))
            if until > now && !scene.motion.still && scene.anchor_is_shown(ix) =>
        {
            true
        }
        (false, true, None)
            if !scene.nodes[ix].has(Flags::FRESH)
                && scene.anchor_is_shown(ix)
                && let Some(until) = go_out(scene, ix) =>
        {
            super::start(scene, ix).exit = Some(Exit {
                until,
                is_out: false,
            });
            true
        }
        (false, true, _) => {
            // Everything looks as it will when it opens again.
            for at in scene.that_go(ix) {
                if let Some(moving) = super::moving_mut(scene, at) {
                    moving.exit = None;
                    moving.going.take_if(|going| !going.repeats());
                }
                super::apply(scene, at);
                super::tidy(scene, at);
            }
            // It waited for something in it, and may have no `exit` itself.
            if let Some(moving) = super::moving_mut(scene, ix) {
                moving.exit = None;
                super::tidy(scene, ix);
            }
            false
        }
    }
}

impl Scene {
    /// Whether what a layer is attached to is on the screen.
    fn anchor_is_shown(&self, ix: u32) -> bool {
        let parent = self.nodes.parent(ix);
        parent.is_some_and(|parent| self.geometry().is_there(parent, When::Now))
    }
}

/// Starts `enter` of a view in a layer that opens, from the look that it has if it was about to close.
fn come_back(scene: &mut Scene, ix: u32, is_layer: bool, was: bool) {
    let now = scene.now;
    let way = scene.way(ix, PropId::Enter);
    let way = way.filter(|way| is_layer || way.with_parent || way.repeats != Repeat::Once);
    let going = super::moving(scene, ix).and_then(|moving| moving.going.as_ref());
    if going.is_some_and(Going::repeats) {
        return;
    }
    let before = going
        .filter(|_| was)
        .map(|going| (going.look(now), going.motion));
    let new = match (before, way) {
        (Some((from, motion)), way) => {
            let motion = way.map_or(motion, |way| way.motion);
            Going::new(from, HOME, motion, Repeat::Once, now)
        }
        (None, Some(way)) => {
            let from = way.far.map(|at| Number { at, speed: 0.0 });
            Going::new(from, HOME, way.motion, way.repeats, now)
        }
        (None, None) => return,
    };
    super::start(scene, ix).going = Some(new).filter(|new| !new.is_done(now));
    super::apply(scene, ix);
}
