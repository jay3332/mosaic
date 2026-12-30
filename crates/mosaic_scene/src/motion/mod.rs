//! Motion: `animate`, `enter`, `exit`, `shared`, repeats and scrolling that goes on. Chapter 9 of the specification has
//! the rules.
//!
//! | Module | What it does |
//! | --- | --- |
//! | `curve` | How far a motion is at a time: Bézier curves and springs |
//! | `flight` | One motion of some numbers, from its delay until it rests |
//! | `mix` | Values between two others |
//! | `values` | `animate`: changes of a view's own values |
//! | `comings` | `enter` and `exit`, repeats, and layers that open and close |
//! | `places` | Views that change their place among their siblings, and `shared` |
//! | `scrolls` | Scrolls that go on after a finger let go, bounce, or go somewhere |
//! | `moments` | What tests see of a motion that isn't over |
//! | `rest` | Where everything would be if nothing moved, also for tests |
//!
//! What moves is in [`Moving`], which few nodes have, and all of those are in one list. Every position is computed from
//! the time since the start and not from the last frame, so how often frames come makes no difference. A motion ends at
//! a time that is known when it starts, and then no more frames are asked for.
//!
//! Two things reach the rest of the scene. Values of a view go through its styles again, which compute them with
//! [`shown`]: only the group of the value that moves, so one that is only painted causes no layout. Everything else is
//! an [`Extra`] on top of the styles, and changes nothing but that.

mod comings;
mod curve;
mod flight;
mod mix;
mod moments;
mod places;
mod rest;
mod scrolls;
mod values;

use mosaic_abi::PropId;

use crate::node::{Extra, Flags, Nodes};
use crate::space::Step;
use crate::{Motion, NodeId, Point, Scene, Value};

pub use moments::Shown;

#[cfg(feature = "space")]
pub(crate) use flight::Leg;
pub(crate) use mix::Numbers;

pub(crate) use comings::{layer_stays_open, leave, start_enters, start_exits};
pub(crate) use places::{bring_back, is_on_its_way, stop_shift};
pub(crate) use scrolls::{aim, fling, glide, hold, push};
pub(crate) use values::{measured, shown};

/// Nothing but what repeats takes longer, in ms.
const LONG: f64 = 1e300;

/// What is moving, and what may start to.
pub(crate) struct MotionState {
    /// Nodes with [`Moving`], each once. They have [`Flags::MOVING`], and may be gone until `sweep` runs.
    active: Vec<u32>,
    /// New nodes that have `enter` or `shared`.
    coming: Vec<NodeId>,
    /// Nodes that the program removed and that have something to show before they are gone.
    leaving: Vec<NodeId>,
    /// Sizes that the next layout will tell.
    measuring: Vec<NodeId>,
    /// Nodes whose children came, went or changed places, and how far scrolling made up for that. They have
    /// [`Flags::REORDERED`].
    parents: Vec<(NodeId, f32)>,
    /// Nodes that make room for something that is carried, or don't any longer: all of their children go to their new
    /// places gradually.
    pub settling: Vec<NodeId>,
    /// Nodes with `shared` that were removed in this frame, and where they were.
    gone: Vec<places::Gone>,
    /// Nodes that take the place of one of those.
    linked: Vec<places::Linked>,
    /// Nodes whose color was still moving in the last frame, and isn't anymore.
    landed: Vec<u32>,
    /// Items that the program took out of a lazy container. Others that it removes there were only scrolled away.
    pub dropped: Vec<NodeId>,
    /// The program makes and removes items because something was scrolled.
    pub quiet: bool,
    /// Nothing takes time.
    pub still: bool,
    /// For `shared` views without `animate`.
    settle: Motion,
}

impl Default for MotionState {
    fn default() -> Self {
        Self {
            active: Vec::new(),
            coming: Vec::new(),
            leaving: Vec::new(),
            measuring: Vec::new(),
            parents: Vec::new(),
            settling: Vec::new(),
            gone: Vec::new(),
            linked: Vec::new(),
            landed: Vec::new(),
            dropped: Vec::new(),
            quiet: false,
            still: false,
            settle: Motion::Spring {
                stiffness: 420.0,
                damping: 38.0,
                mass: 1.0,
                delay: 0.0,
            },
        }
    }
}

impl MotionState {
    /// Nodes whose children came, went or changed places.
    pub fn reordered(&self) -> impl Iterator<Item = NodeId> {
        self.parents.iter().map(|&(id, _)| id)
    }

    /// Takes nodes that are gone out of the list, before their slots are used again.
    pub fn sweep(&mut self, nodes: &Nodes) {
        self.active.retain(|&ix| nodes[ix].has(Flags::MOVING));
    }
}

/// What moves about one node.
#[derive(Default)]
pub(crate) struct Moving {
    tracks: Vec<values::Track>,
    /// On its way in or out.
    going: Option<comings::Going>,
    /// It stays on the screen until something is over, although the program, or what it is attached to, is done with
    /// it.
    exit: Option<comings::Exit>,
    /// Where it goes on from, if it is made in place of one that was leaving.
    resumes: Option<comings::Look>,
    /// On its way to another place among its siblings.
    shift: Option<places::Shift>,
    /// On its way from the place of another view.
    link: Option<places::Link>,
    /// Another view took its place.
    hidden: bool,
    roll: Option<scrolls::Roll>,
}

impl Moving {
    fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.going.is_none()
            && self.exit.is_none()
            && self.resumes.is_none()
            && self.shift.is_none()
            && self.link.is_none()
            && !self.hidden
            && self.roll.is_none()
    }

    /// When the next frame is needed for what comes to rest.
    fn next(&self, now: f64) -> Option<f64> {
        let tracks = self.tracks.iter().filter_map(|track| track.next(now));
        let going = self.going.as_ref().filter(|going| !going.repeats());
        let others = [
            going.and_then(|going| going.next(now)),
            self.exit.as_ref().map(|exit| exit.until.max(now)),
            self.shift.as_ref().and_then(|shift| shift.flight.next(now)),
            self.link.as_ref().and_then(|link| link.flight.next(now)),
            self.roll.as_ref().map(|_| now),
        ];
        let all = tracks.chain(others.into_iter().flatten());
        all.reduce(f64::min)
    }

    /// The same for what moves for ever.
    fn next_repeat(&self, now: f64) -> Option<f64> {
        let going = self.going.as_ref().filter(|going| going.repeats());
        going.and_then(|going| going.next(now))
    }
}

/// What moves by itself: see [`Scene::in_motion`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InMotion {
    /// Views that come to rest.
    pub ending: Vec<NodeId>,
    /// Views that move for as long as they can be seen, such as a spinner.
    pub endless: Vec<NodeId>,
}

fn moving(scene: &Scene, ix: u32) -> Option<&Moving> {
    scene.nodes[ix].own.as_ref()?.motion.as_deref()
}

fn moving_mut(scene: &mut Scene, ix: u32) -> Option<&mut Moving> {
    scene.nodes[ix].own.as_mut()?.motion.as_deref_mut()
}

/// For adding something that moves.
fn start(scene: &mut Scene, ix: u32) -> &mut Moving {
    let node = &mut scene.nodes[ix];
    if !node.has(Flags::MOVING) {
        node.set(Flags::MOVING);
        scene.motion.active.push(ix);
    }
    node.own().motion.get_or_insert_default()
}

/// Notes whether the styles of a node say how it comes and goes.
pub(crate) fn goes(scene: &mut Scene, ix: u32, goes: bool) {
    let id = scene.nodes.id(ix);
    let node = &mut scene.nodes[ix];
    node.put(Flags::GOES, goes);
    if goes {
        // `come` finds out whether it is new.
        scene.motion.coming.push(id);
    }
}

/// Whether a node without `animate` has values that [`shown`] has to be asked about.
pub(crate) fn is_moving(scene: &Scene, ix: u32) -> bool {
    moving(scene, ix).is_some_and(|moving| !moving.tracks.is_empty())
}

/// Whether [`detached`] has to be called for a node.
pub(crate) fn has_motion(scene: &Scene, ix: u32) -> bool {
    moving(scene, ix).is_some()
}

/// Called for a node that leaves the tree, before its id stops working, if it [`has_motion`].
pub(crate) fn detached(scene: &mut Scene, ix: u32) {
    // `advance` takes it out of the list. It may be in the tree again before that.
    let own = scene.nodes[ix].own();
    own.motion = None;
    own.extra = None;
}

/// Whether a node takes no part in layout because it is leaving.
pub(crate) fn is_out_of_layout(scene: &Scene, ix: u32) -> bool {
    scene.nodes[ix].has(Flags::LEAVING)
        && moving(scene, ix)
            .and_then(|moving| moving.exit.as_ref())
            .is_some_and(|exit| exit.is_out)
}

/// Called at the start of every frame. Moves everything to its place at `now`.
pub(crate) fn advance(scene: &mut Scene, now: f64) {
    scene.motion.landed.clear();
    start_exits(scene);
    let mut at = 0;
    while let Some(&ix) = scene.motion.active.get(at) {
        if advance_one(scene, ix, now) {
            at += 1;
        } else {
            scene.nodes[ix].clear(Flags::MOVING);
            scene.motion.active.swap_remove(at);
        }
    }
}

/// False if nothing about the node moves anymore.
fn advance_one(scene: &mut Scene, ix: u32, now: f64) -> bool {
    let still = scene.motion.still;
    let now = if still { now + LONG } else { now };
    let Some(moving) = moving_mut(scene, ix) else {
        return false;
    };
    if moving.exit.as_ref().is_some_and(|exit| exit.until <= now) {
        if scene.nodes[ix].has(Flags::LEAVING) {
            // It took no room at the end, so nothing changes its place because of this.
            let quiet = std::mem::replace(&mut scene.motion.quiet, true);
            scene.remove_now(ix);
            scene.motion.quiet = quiet;
            return false;
        }
        // A layer that closes. `place_layers` does the rest.
        scene.layers_stale = true;
        return true;
    }
    let what = (moving.tracks.iter()).fold(0, |all, track| all | track.moves(now));
    let extra = moving.going.is_some() || moving.shift.is_some() || moving.link.is_some();
    if let Some(roll) = moving.roll.take_if(|_| still) {
        scrolls::finish(scene, ix, &roll);
    } else if moving.roll.is_some() {
        scrolls::advance(scene, ix, now);
    }
    if what != 0 {
        scene.dirty(ix, what);
    }
    if extra {
        end_extras(scene, ix, now);
        apply(scene, ix);
    }
    tidy(scene, ix)
}

/// Forgets motions that are over and leave a node as it is without them.
fn end_extras(scene: &mut Scene, ix: u32, now: f64) {
    let Some(moving) = moving_mut(scene, ix) else {
        return;
    };
    moving.going.take_if(|going| going.is_done(now));
    moving.shift.take_if(|shift| shift.flight.is_over(now));
    moving.link.take_if(|link| link.flight.is_over(now));
}

/// Frees the memory for motions of a node if there are none. False then.
fn tidy(scene: &mut Scene, ix: u32) -> bool {
    let some = moving(scene, ix).is_some_and(|moving| !moving.is_empty());
    if !some && let Some(own) = &mut scene.nodes[ix].own {
        own.motion = None;
    }
    some
}

/// Puts everything together that changes how a node looks on top of its style.
fn apply(scene: &mut Scene, ix: u32) {
    let (now, rtl) = (scene.now, scene.nodes[ix].is_rtl());
    let still = scene.motion.still;
    let mut extra = Extra::default();
    if let Some(moving) = moving(scene, ix) {
        if let Some(going) = &moving.going {
            going.add_to(&mut extra, now, rtl, still);
        }
        if let Some(shift) = &moving.shift {
            shift.add_to(&mut extra, now);
        }
        if let Some(link) = &moving.link {
            link.add_to(&mut extra, now);
        }
        if moving.hidden {
            extra.opacity = 0.0;
        }
    }
    scene.set_extra(ix, Some(extra));
}

/// Called in every frame once everything is laid out. Nodes in `Scene::repaint` may have other boxes than those they
/// were last painted in, `Node::shown`. What this changes in layout is part of the same picture, but the program hears
/// of new sizes only in the next frame.
pub(crate) fn after_layout(scene: &mut Scene) {
    places::start_shifts(scene);
    places::start_links(scene);
    for id in std::mem::take(&mut scene.motion.coming) {
        // It isn't in the tree, so it is too late to go on for another view.
        let ix = scene.nodes.find(id);
        if let Some(moving) = ix.and_then(|ix| moving_mut(scene, ix)) {
            moving.resumes = None;
        }
    }
    scene.motion.gone.clear();
    scene.motion.dropped.clear();
}

/// When the next frame is needed because something moves. A time that isn't later than now means as soon as possible.
pub(crate) fn next(scene: &Scene) -> Option<f64> {
    let now = scene.now;
    if scene.scrolls_at_edge() {
        return Some(now);
    }
    let mut first = crate::space::next_step(scene);
    if first.is_some_and(|at| at <= now) {
        return Some(now);
    }
    for &ix in &scene.motion.active {
        let Some(moving) = moving(scene, ix) else {
            continue;
        };
        let repeat = moving.next_repeat(now).filter(|_| shows_repeats(scene, ix));
        for at in [moving.next(now), repeat].into_iter().flatten() {
            if at <= now {
                return Some(now);
            }
            first = Some(first.map_or(at, |first| first.min(at)));
        }
    }
    first
}

/// Whether anybody sees that something about a node repeats.
fn shows_repeats(scene: &Scene, ix: u32) -> bool {
    !scene.motion.still && scene.may_be_seen(ix)
}

/// Called when the setting for less motion was changed.
pub(crate) fn reduced(scene: &mut Scene) {
    if !scene.reduced_motion {
        return comings::repeat_again(scene);
    }
    for at in 0..scene.motion.active.len() {
        let ix = scene.motion.active[at];
        let Some(moving) = moving_mut(scene, ix) else {
            continue;
        };
        moving.shift = None;
        moving.link = None;
        if let Some(going) = &mut moving.going
            && !going.reduce()
        {
            moving.going = None;
        }
        let what = moving
            .tracks
            .iter()
            .fold(0, |all, track| all | track.group());
        if let Some(roll) = moving.roll.take() {
            scrolls::finish(scene, ix, &roll);
        }
        if what != 0 {
            scene.dirty(ix, what);
        }
        apply(scene, ix);
    }
}

impl Scene {
    /// Which views move, or are about to. A caret that blinks and scroll bars that fade aren't among them.
    pub fn in_motion(&self) -> InMotion {
        let mut all = InMotion::default();
        for &ix in &self.motion.active {
            let Some(moving) = moving(self, ix) else {
                continue;
            };
            let id = self.nodes.id(ix);
            if moving.next(self.now).is_some() {
                all.ending.push(id);
            }
            if moving.next_repeat(self.now).is_some() && shows_repeats(self, ix) {
                all.endless.push(id);
            }
        }
        all.endless.extend(crate::space::played(self));
        all
    }

    /// Lets motion take no time, for tests: changes, transitions and scrolling are at their end in the frame in which
    /// they start, and what repeats stays at its start.
    pub fn set_still(&mut self, still: bool) {
        self.motion.still = still;
    }

    /// The motion of views with `shared` that have no `animate`: the theme's `motion.settle`.
    pub fn set_settle_motion(&mut self, motion: Motion) {
        self.motion.settle = motion;
    }

    /// Changes how a node looks, on top of its style.
    pub(crate) fn set_extra(&mut self, ix: u32, extra: Option<Extra>) {
        let extra = extra.filter(|extra| *extra != Extra::default());
        let before = self.nodes[ix].extra().copied();
        if before == extra {
            return;
        }
        self.remember(ix);
        match (&mut self.nodes[ix].own().extra, extra) {
            // In every frame of a movement.
            (Some(slot), Some(extra)) => **slot = extra,
            (slot, extra) => *slot = extra.map(Box::new),
        }
        let room = |extra: Option<Extra>| extra.map_or(1.0, |extra| extra.room);
        if room(before) != room(extra) {
            self.mark_layout(ix, true);
        }
        self.mark_paint(ix, Flags::MOVED);
        // Something in it may have a layer attached.
        self.layers_stale |= !self.layers.is_empty();
        if self.nodes[ix].is_thing() {
            self.in_space(Step::Moved(ix));
        }
    }

    /// The value of a property that says how a node comes, goes or is linked.
    fn transition_of(&self, ix: u32, prop: PropId) -> Value {
        match self.nodes[ix].has(Flags::GOES) {
            true => self.value(ix, prop),
            false => Value::Unset,
        }
    }

    /// Whether nothing moves, and nothing is kept for that.
    #[cfg(test)]
    pub(crate) fn is_at_rest(&self) -> bool {
        next(self).is_none() && self.kept_motions().is_empty()
    }

    /// What is kept for motions that will end.
    #[cfg(test)]
    pub(crate) fn kept_motions(&self) -> Vec<(u32, &'static str)> {
        let mut all = Vec::new();
        for &ix in &self.motion.active {
            let Some(moving) = moving(self, ix) else {
                continue;
            };
            if !self.nodes[ix].has(Flags::ATTACHED) {
                // It waits until it is put into the tree.
                continue;
            }
            // Those that repeat never end, but nothing wakes the program for those that nobody sees.
            let going = moving.going.as_ref();
            let kept = [
                ("track", !moving.tracks.is_empty()),
                ("going", going.is_some_and(|going| !going.repeats())),
                ("exit", moving.exit.is_some()),
                ("resumes", moving.resumes.is_some()),
                ("shift", moving.shift.is_some()),
                ("link", moving.link.is_some()),
                ("hidden", moving.hidden),
                ("roll", moving.roll.is_some()),
            ];
            all.extend(kept.iter().filter(|kept| kept.1).map(|kept| (ix, kept.0)));
        }
        all
    }
}

/// A distance in the window.
fn offset(x: f32, y: f32) -> Point {
    Point { x, y }
}
