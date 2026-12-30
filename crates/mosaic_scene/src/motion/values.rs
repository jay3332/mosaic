//! `animate`: changes of a view's own values.
//!
//! [`shown`] stands between the value that styles ask for and the one that is used. Each value that moves has a
//! [`Track`], which is there until [`shown`] was asked after its end: then the value is the one that styles ask for.

use mosaic_abi::{Extent, Kept, NodeKind, Part, PropId};
use mosaic_layout::LayoutStyle;

use super::curve::Moment;
use super::flight::{Flight, Leg};
use super::mix::{Numbers, join, pair, place, rounding};
use crate::look::{Fill, Look, color, set_layout};
use crate::node::{Flags, Node, dirty};
use crate::sheet::Group;
use crate::space;
use crate::{Motion, Scene, Value};

/// A value that moves.
#[derive(Debug)]
pub(crate) struct Track {
    prop: PropId,
    /// Where it goes, as the node will have it in the end.
    goal: Value,
    /// Styles ask for nothing: it goes where the value of the parent is.
    follows: bool,
    /// What kind of value it is on the way.
    like: Value,
    legs: Vec<Leg>,
    /// Where each of them stands, if it is about a thing in space.
    spots: Box<[(u32, Kept)]>,
    flight: Flight,
    /// It goes to a size that only layout knows.
    open: bool,
    /// Where it would turn back to, and how much of the usual time it takes.
    back: Value,
    share: f64,
}

impl Track {
    fn value(&self, now: f64) -> Value {
        let moment = self.flight.moment(now);
        let numbers = self.legs.iter().map(|leg| self.number(leg, &moment));
        match self.spots.is_empty() {
            true => join(self.prop, &self.like, numbers),
            false => place(&self.like, &self.spots, numbers),
        }
    }

    /// How much of the usual time a motion to `goal` takes that starts now in place of this one. One that turns back has less of the
    /// way before it, so it takes less time, as transitions of CSS do. A spring has its speed instead.
    fn share_back(&self, goal: &Value, now: f64) -> f64 {
        if self.open || self.back != *goal {
            return 1.0;
        }
        let gone = 1.0 - self.flight.moment(now).left;
        (gone * self.share + 1.0 - self.share).abs().min(1.0)
    }

    fn number(&self, leg: &Leg, moment: &Moment) -> f32 {
        match self.open {
            true => leg.from,
            false => leg.at(moment),
        }
    }

    /// See [`Flight::next`]. What it waits for isn't when its size is known, which happens in the same frame.
    pub fn next(&self, now: f64) -> Option<f64> {
        // One that is over still has to be asked about.
        Some(self.flight.next(now).unwrap_or(now))
    }

    /// The bit of [`dirty`] for its group.
    pub fn group(&self) -> u8 {
        1 << Group::of(self.prop) as u8
    }

    /// Where it goes, and for which property.
    pub fn goal(&self) -> (PropId, &Value) {
        (self.prop, &self.goal)
    }

    /// Bits of [`dirty`] for what has to be computed again because it moved.
    pub fn moves(&self, now: f64) -> u8 {
        if now < self.flight.start() && !self.flight.is_over(now) {
            0
        } else {
            self.group()
        }
    }
}

/// What a node uses for a property now.
fn current(node: &Node, prop: PropId) -> Value {
    match Group::of(prop) {
        Group::Layout => layout_value(node.base_layout(), prop),
        Group::Look => look_value(&node.look, prop),
        Group::Content => node.thing_value(prop),
        _ => Value::Color(node.inherited.color),
    }
}

/// What a node uses for a property when styles ask for `target`.
fn resolved(scene: &mut Scene, ix: u32, prop: PropId, target: &Value) -> Value {
    match Group::of(prop) {
        Group::Layout => {
            let mut style = LayoutStyle::default();
            set_layout(&mut style, prop, target);
            layout_value(&style, prop)
        }
        Group::Look => {
            let mut look = Look::default();
            look.set(prop, target);
            look_value(&look, prop)
        }
        Group::Content => target.clone(),
        _ if matches!(target, Value::Unset) => {
            let node = &scene.nodes[ix];
            let Some(parent) = scene.nodes.parent(ix) else {
                return Value::default_of(prop);
            };
            let around = scene.nodes[parent].inherited.clone();
            Value::Color(match node.own_theme() {
                Some(theme) => scene.start_again(theme, &around).color,
                None => around.color,
            })
        }
        _ => Value::Color(color(target)),
    }
}

fn layout_value(style: &LayoutStyle, prop: PropId) -> Value {
    use PropId as P;
    Value::F32(match prop {
        P::Width => return Value::Extent(style.width),
        P::Height => return Value::Extent(style.height),
        P::MinWidth => style.min_width.length(),
        P::MaxWidth => style.max_width.length(),
        P::MinHeight => style.min_height.length(),
        P::MaxHeight => style.max_height.length(),
        P::PadTop => style.pad.top,
        P::PadEnd => style.pad.end,
        P::PadBottom => style.pad.bottom,
        P::PadStart => style.pad.start,
        P::BorderTop => style.border.top,
        P::BorderEnd => style.border.end,
        P::BorderBottom => style.border.bottom,
        P::BorderStart => style.border.start,
        P::Gap => style.gap,
        P::LineGap => style.line_gap,
        _ => f32::NAN,
    })
}

fn look_value(look: &Look, prop: PropId) -> Value {
    use PropId as P;
    Value::F32(match prop {
        P::Background => {
            return match &look.background {
                Fill::Color(c) => Value::Color(*c),
                Fill::Paint(paint) => Value::Paint(paint.clone()),
            };
        }
        P::Shadow => return look.shadow.clone().map_or(Value::Unset, Value::Shadow),
        P::BorderTopColor => return Value::Color(look.border_colors[0]),
        P::BorderEndColor => return Value::Color(look.border_colors[1]),
        P::BorderBottomColor => return Value::Color(look.border_colors[2]),
        P::BorderStartColor => return Value::Color(look.border_colors[3]),
        P::RadiusTopStart => look.radii[0],
        P::RadiusTopEnd => look.radii[1],
        P::RadiusBottomEnd => look.radii[2],
        P::RadiusBottomStart => look.radii[3],
        P::Opacity => look.opacity,
        P::Blur => look.blur,
        P::BackdropBlur => look.backdrop_blur,
        P::Scale => look.scale,
        P::Rotate => look.rotate,
        P::OffsetX => look.offset.x,
        P::OffsetY => look.offset.y,
        P::OffsetXPart => look.offset_part.x,
        P::OffsetYPart => look.offset_part.y,
        _ => f32::NAN,
    })
}

/// The value to use for a property of a node with `animate`, or with [`super::is_moving`], whose style asks for
/// `target`. `Value::Unset` stands for the default, or the value of the parent.
pub(crate) fn shown(scene: &mut Scene, ix: u32, prop: PropId, target: &Value) -> Value {
    let now = scene.now;
    let track = super::moving(scene, ix)
        .and_then(|moving| moving.tracks.iter().position(|track| track.prop == prop));
    let node = &scene.nodes[ix];
    let still = scene.motion.still || (scene.reduced_motion && prop != PropId::Opacity);
    if still || node.has(Flags::FRESH) {
        drop_track(scene, ix, track);
        return target.clone();
    }
    let goal = resolved(scene, ix, prop, target);
    let follows = matches!(target, Value::Unset) && Group::of(prop) == Group::Inherited;
    if let Some(at) = track
        && let Some(moving) = super::moving_mut(scene, ix)
    {
        let track = &mut moving.tracks[at];
        if follows && track.follows && track.goal != goal {
            // It stays the same motion, to something that moves itself.
            if let Some((_, legs)) = pair(&track.goal, &goal) {
                for (own, new) in track.legs.iter_mut().zip(legs) {
                    own.to = new.to;
                }
            }
            track.goal = goal.clone();
        }
        if track.goal == goal {
            if track.open {
                return target.clone();
            }
            if track.flight.is_over(now) {
                drop_track(scene, ix, Some(at));
                if Group::of(prop) == Group::Inherited {
                    scene.motion.landed.push(ix);
                }
                return target.clone();
            }
            return track.value(now);
        }
    } else if current(&scene.nodes[ix], prop) == goal || (follows && is_carried(scene, ix, prop)) {
        return target.clone();
    }
    let part = prop.part().filter(|_| scene.nodes[ix].has(Flags::ANIMATED));
    let motion = part.map_or(Motion::Instant, |part| scene.motion_of(ix, part));
    match start(scene, ix, prop, (goal, follows), &motion, track) {
        Some(new) => {
            let value = if new.open {
                let id = scene.nodes.id(ix);
                scene.motion.measuring.push(id);
                target.clone()
            } else {
                new.value(now)
            };
            let moving = super::start(scene, ix);
            match track {
                Some(at) => moving.tracks[at] = new,
                None => moving.tracks.push(new),
            }
            value
        }
        None => {
            drop_track(scene, ix, track);
            target.clone()
        }
    }
}

/// Whether the value that a node inherits moves already, or did until this frame.
fn is_carried(scene: &Scene, ix: u32, prop: PropId) -> bool {
    let mut at = ix;
    while let Some(parent) = scene.nodes.parent(at) {
        at = parent;
        let moves = |track: &Track| track.prop == prop;
        if super::moving(scene, at).is_some_and(|moving| moving.tracks.iter().any(moves))
            || scene.motion.landed.contains(&at)
        {
            return true;
        }
    }
    false
}

fn drop_track(scene: &mut Scene, ix: u32, track: Option<usize>) {
    if let Some(at) = track
        && let Some(moving) = super::moving_mut(scene, ix)
    {
        moving.tracks.swap_remove(at);
        super::tidy(scene, ix);
    }
}

/// Makes a track from the value that is shown now to another. `None` if it gets there at once.
fn start(
    scene: &Scene,
    ix: u32,
    prop: PropId,
    (goal, follows): (Value, bool),
    motion: &Motion,
    before: Option<usize>,
) -> Option<Track> {
    let now = scene.now;
    let node = &scene.nodes[ix];
    let before = before.and_then(|at| super::moving(scene, ix)?.tracks.get(at));
    let shown = before.map_or_else(|| current(node, prop), |before| before.value(now));
    let mut spots = Box::default();
    let (like, mut legs, open) = match pair(&shown, &goal) {
        Some((like, legs)) => (like, legs, false),
        // What a hand does to the camera is shown at once.
        None if node.kind == NodeKind::SceneView && scene.is_held(ix) => return None,
        None if Group::of(prop) == Group::Content => {
            let found: Numbers = space::between(scene, ix, prop, &shown, &goal)?;
            spots = found.spots;
            (found.like, found.legs, false)
        }
        None => {
            // Sizes of different kinds: from the one that it has to the one that it gets.
            let (Value::Extent(shown), Value::Extent(_)) = (&shown, &goal) else {
                return None;
            };
            let size = node.cache.full_size();
            let size = match (before.is_some(), shown, prop) {
                (true, Extent::Px(size), _) => *size,
                (_, _, PropId::Width) => size.width,
                _ => size.height,
            };
            let like = Value::Extent(Extent::Px(size));
            (like, vec![Leg::new(size, f32::NAN, 0.0)], true)
        }
    };
    let same_kind = |before: &&Track| {
        let px = |value: &Value| matches!(value, Value::Extent(Extent::Px(_)));
        !open || px(&before.like)
    };
    let same_spots = |before: &&Track| before.spots == spots;
    if let Some(before) = before.filter(same_kind).filter(same_spots) {
        let moment = before.flight.moment(now);
        let near = rounding(&like);
        for (leg, old) in legs.iter_mut().zip(&before.legs) {
            let exact = before.number(old, &moment);
            // Colors are rounded, so this is closer. Limits are there to stay.
            if (exact - leg.from).abs() <= near {
                leg.from = exact;
            }
            leg.speed = match before.open {
                true => old.speed,
                false => old.speed(&moment),
            };
        }
    }
    let (back, share) = match before.map(|before| (before, before.share_back(&goal, now))) {
        Some((before, share)) if share < 1.0 => (before.goal.clone(), share),
        _ => (shown, 1.0),
    };
    let motion = &motion.shortened(share);
    let flight = if open {
        // How long it takes isn't known, but whether it takes any time is.
        let flight = Flight::new(motion, 0.0, now, &mut [Leg::new(0.0, 1.0, 0.0)]);
        if flight.is_over(now) {
            return None;
        }
        flight
    } else {
        let flight = Flight::new(motion, 0.0, now, &mut legs);
        if flight.is_over(now) {
            return None;
        }
        flight
    };
    Some(Track {
        prop,
        goal,
        follows,
        like,
        legs,
        spots,
        flight,
        open,
        back,
        share,
    })
}

/// Called right after every layout. Sizes that were not known before are now those that views will have in the end.
/// True if there were any: then layout has to run again, with those they have on the way there.
pub(crate) fn measured(scene: &mut Scene) -> bool {
    if scene.motion.measuring.is_empty() {
        return false;
    }
    let mut any = false;
    for id in std::mem::take(&mut scene.motion.measuring) {
        let Some(ix) = scene.nodes.find_any(id) else {
            continue;
        };
        let size = scene.nodes[ix].cache.full_size();
        let Some(moving) = super::moving_mut(scene, ix) else {
            continue;
        };
        for track in moving.tracks.iter_mut().filter(|track| track.open) {
            track.open = false;
            track.legs[0].to = match track.prop {
                PropId::Width => size.width,
                _ => size.height,
            };
            track.flight.measure(&mut track.legs);
            any = true;
        }
        scene.dirty(ix, dirty::LAYOUT);
    }
    any
}

impl Scene {
    /// The motion that `animate` has for a part.
    pub(super) fn motion_of(&self, ix: u32, part: Part) -> Motion {
        match self.value(ix, PropId::Animate) {
            Value::Motion(motion) => *motion,
            Value::Motions(motions) => motions.of(part),
            _ => Motion::Instant,
        }
    }
}
