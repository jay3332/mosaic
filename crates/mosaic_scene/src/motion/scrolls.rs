//! Scrolls that move without anyone holding them: after a finger let go, back from beyond their end, and to a place
//! that a key, a wheel or the focus asked for.
//!
//! Each axis moves for itself, along `offset + pull`: beyond the end, everything further is pull. What happens at the
//! end goes by the system: on Apple's, a scroll flies beyond it and springs back; elsewhere it stops there. What is
//! inside a text field moves in the same way, and always stops at the end.

use super::curve::Way;
use super::offset;
use crate::{Point, Scene, System, edit};

/// Part of the speed that Apple's systems leave after each millisecond: `UIScrollView.DecelerationRate.normal`.
const RATE: f64 = 0.998;

/// The same as the part of the distance that is made in a second: `-1000 ln(RATE)`.
const SLOWING: f64 = 2.002_002_670_673_363;

/// A distance that nobody sees, in px.
const CLOSE: f64 = 0.4;

/// Springs that never swing, in radians per second: back from beyond the end, and to somewhere.
const BACK: f64 = 2.0 * std::f64::consts::PI / 0.575;
const GLIDE: f64 = 20.0;

/// Time between two frames, in ms. When nothing moved before, a movement is this old in its first frame.
const FRAME: f64 = 1000.0 / 60.0;

/// Constants of Android's `OverScroller`, for a screen with 160 pixels per inch, which is what a px is there.
mod android {
    /// `ln(0.78) / ln(0.9)`
    pub const POWER: f64 = 2.358_201_816_218_163;
    pub const INFLEXION: f64 = 0.35;
    /// Friction 0.015 on 9.81 m/s² in inches, by 160 pixels per inch and a factor of 0.84 for the look and feel,
    /// divided by `INFLEXION`: the speed at which it goes on for a second or so, in px per second.
    pub const SPEED: f64 = 0.015 * 9.80665 * 39.37 * 160.0 * 0.84 / INFLEXION;
}

/// How one axis moves. Times are in ms, and distances in px.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Course {
    Rest,
    /// Slows down by itself.
    Slide {
        start: f64,
        from: f64,
        speed: f64,
        /// How long it goes on on systems other than Apple's.
        length: f64,
    },
    /// Goes to a place.
    Spring {
        start: f64,
        to: f64,
        distance: f64,
        speed: f64,
        /// Back from beyond the end.
        back: bool,
    },
}

/// A scroll that moves.
#[derive(Debug)]
pub(super) struct Roll {
    x: Course,
    y: Course,
    /// The offset that it was given last. If it has another one, something else moved it, and the course goes along.
    set: Point,
    /// There was no frame since it started.
    is_new: bool,
}

/// Where something is that scrolls: a `Scroll`, or what is inside a text field.
struct Place {
    offset: Point,
    pull: Point,
    /// The offsets that it can have: from, to.
    low: Point,
    high: Point,
    /// It can be pulled beyond its end.
    gives: bool,
}

/// What happens to a [`Course`] at the end.
#[derive(Clone, Copy)]
struct Ends {
    low: f64,
    high: f64,
    /// It flies beyond it and springs back.
    give: bool,
}

impl Course {
    fn slide(from: f64, speed: f64, start: f64, apple: bool) -> Self {
        if speed.abs() < 1.0 {
            return Self::Rest;
        }
        // The time that Android takes. The distance is the one that starts with this speed.
        let pace = (speed.abs() / android::SPEED).powf(1.0 / (android::POWER - 1.0));
        Self::Slide {
            start,
            from,
            speed,
            length: match apple {
                true => 0.0,
                false => 1000.0 * android::POWER * android::INFLEXION * pace,
            },
        }
    }

    fn spring(from: f64, to: f64, speed: f64, start: f64, back: bool) -> Self {
        if (from - to).abs() < CLOSE / 4.0 && speed.abs() < 1.0 {
            return Self::Rest;
        }
        Self::Spring {
            start,
            to,
            distance: from - to,
            speed,
            back,
        }
    }

    fn way(back: bool) -> Way {
        let swing = if back { BACK } else { GLIDE };
        Way::Spring {
            swing,
            damping: swing,
        }
    }

    /// Place and speed at a time.
    fn at(&self, now: f64) -> (f64, f64) {
        match *self {
            Self::Rest => (0.0, 0.0),
            Self::Slide {
                start,
                from,
                speed,
                length,
            } => {
                let t = (now - start).max(0.0);
                if length <= 0.0 {
                    let left = RATE.powf(t);
                    (from + speed / SLOWING * (1.0 - left), speed * left)
                } else {
                    let left = (1.0 - t / length).max(0.0);
                    let far = speed * length / 1000.0 / android::POWER;
                    (
                        from + far * (1.0 - left.powf(android::POWER)),
                        speed * left.powf(android::POWER - 1.0),
                    )
                }
            }
            Self::Spring {
                start,
                to,
                distance,
                speed,
                back,
            } => {
                let moment = Self::way(back).at((now - start).max(0.0) / 1000.0);
                (
                    moment.at(to + distance, to, speed),
                    moment.speed(to + distance, to, speed),
                )
            }
        }
    }

    /// Where it comes to rest.
    fn goal(&self) -> f64 {
        match *self {
            Self::Rest => 0.0,
            Self::Slide {
                from,
                speed,
                length,
                ..
            } => match length <= 0.0 {
                true => from + speed / SLOWING,
                false => from + speed * length / 1000.0 / android::POWER,
            },
            Self::Spring { to, .. } => to,
        }
    }

    /// Whether nobody would see it move from now on.
    fn is_over(&self, now: f64) -> bool {
        match *self {
            Self::Rest => true,
            Self::Slide { .. } => (self.at(now).0 - self.goal()).abs() < CLOSE,
            Self::Spring { to, .. } => {
                let (at, speed) = self.at(now);
                // Without swinging, the rest of the way isn't longer than this.
                (at - to).abs() + speed.abs() / GLIDE < CLOSE
            }
        }
    }

    /// Starts later than it thought, if it started long before `now`. Input comes between two frames, and the time that
    /// is known then is that of the last one, which can be long ago.
    fn catch_up(&mut self, now: f64) {
        if let Self::Slide { start, .. } | Self::Spring { start, .. } = self {
            *start = start.max(now - FRAME);
        }
    }

    /// Moves all of it, because something else moved the scroll.
    fn shift(&mut self, by: f64) {
        match self {
            Self::Rest => {}
            Self::Slide { from, .. } => *from += by,
            Self::Spring { to, .. } => *to += by,
        }
    }

    /// When it passes a place, if it does so before `now`.
    fn passes(&self, place: f64, now: f64) -> Option<f64> {
        let (Self::Slide { start, .. } | Self::Spring { start, .. }) = *self else {
            return None;
        };
        let side = |t: f64| self.at(t).0 - place;
        // Each course goes past a place at most once, apart from where it starts.
        let (first, last) = (side(start), side(now));
        if first == 0.0 || first * last >= 0.0 {
            return None;
        }
        let (mut low, mut high) = (start, now);
        for _ in 0..50 {
            let middle = (low + high) / 2.0;
            if side(middle) * first > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(high)
    }

    /// Goes to `now`, which may be past an end, where another course begins. Returns the place, within the limits
    /// unless it is pulled.
    fn advance(&mut self, now: f64, ends: Ends, apple: bool) -> f64 {
        let Ends { low, high, give } = ends;
        // From sliding to beyond the end, and back into sliding. More would be too fast to see.
        for _ in 0..4 {
            match *self {
                Self::Rest => return 0.0,
                Self::Slide { speed, start, .. } => {
                    let end = if speed > 0.0 { high } else { low };
                    let from = self.at(start).0;
                    let beyond = (from - end) * speed.signum() >= 0.0;
                    let when = if beyond {
                        start
                    } else {
                        match self.passes(end, now) {
                            Some(when) => when,
                            None => break,
                        }
                    };
                    if !give {
                        *self = Self::Rest;
                        return end;
                    }
                    let speed = self.at(when).1;
                    let place = if beyond { from } else { end };
                    *self = Self::spring(place, end, speed, when, true);
                    if *self == Self::Rest {
                        return end;
                    }
                }
                Self::Spring {
                    back: true,
                    to,
                    distance,
                    speed,
                    start,
                } => {
                    let end = if distance > 0.0 || (distance == 0.0 && speed > 0.0) {
                        high
                    } else {
                        low
                    };
                    if (end - to).abs() > 0.01 {
                        // The end is somewhere else now.
                        let (at, speed) = self.at(now);
                        *self = if at <= low || at >= high {
                            Self::spring(at, at.clamp(low, high), speed, now, true)
                        } else {
                            Self::slide(at, speed, now, apple)
                        };
                        return match self {
                            Self::Rest => at.clamp(low, high),
                            _ => at,
                        };
                    }
                    let Some(when) = self.passes(to, now).filter(|when| *when > start) else {
                        break;
                    };
                    // Thrown back into the content.
                    *self = Self::slide(end, self.at(when).1, when, apple);
                    if *self == Self::Rest {
                        return end;
                    }
                }
                Self::Spring { to, .. } => {
                    let end = to.clamp(low, high);
                    if (end - to).abs() > 0.01 {
                        let (at, speed) = self.at(now);
                        *self = Self::spring(at, end, speed, now, false);
                    }
                    break;
                }
            }
        }
        if self.is_over(now) {
            let end = self.goal().clamp(low, high);
            *self = Self::Rest;
            return end;
        }
        self.at(now).0
    }
}

impl Scene {
    fn way_of(&self, ix: u32) -> Option<Place> {
        let Some(scroll) = self.nodes[ix].scroll() else {
            let (offset, low, high) = edit::places(self, ix)?;
            return Some(Place {
                offset,
                pull: Point::default(),
                low,
                high,
                gives: false,
            });
        };
        let far = f32::MAX;
        let rtl = self.nodes[ix].is_rtl();
        Some(Place {
            offset: scroll.offset,
            pull: scroll.pull,
            low: scroll.clamped(offset(-far, -far), rtl),
            high: scroll.clamped(offset(far, far), rtl),
            gives: true,
        })
    }

    /// Moves it there. A text field is never pulled.
    fn put(&mut self, ix: u32, to: Point, pull: Point) {
        if self.nodes[ix].scroll().is_some() {
            self.set_offset(ix, to);
            self.set_pull(ix, pull);
        } else if let Some((from, ..)) = edit::places(self, ix) {
            edit::scroll_by(self, ix, offset(to.x - from.x, to.y - from.y));
        }
    }

    /// Where a scroll is shown, pull included, and how fast it is.
    fn rolling(&self, ix: u32, at: &Place) -> [(f64, f64); 2] {
        let place = [
            f64::from(at.offset.x) + f64::from(at.pull.x),
            f64::from(at.offset.y) + f64::from(at.pull.y),
        ];
        let roll = super::moving(self, ix).and_then(|moving| moving.roll.as_ref());
        let speed = roll.map_or([0.0; 2], |roll| {
            [roll.x, roll.y].map(|course| course.at(self.now).1)
        });
        [(place[0], speed[0]), (place[1], speed[1])]
    }

    fn roll(&mut self, ix: u32, x: Course, y: Course) {
        let Some(set) = self.way_of(ix).map(|place| place.offset) else {
            return;
        };
        if (x, y) == (Course::Rest, Course::Rest) {
            if let Some(moving) = super::moving_mut(self, ix) {
                moving.roll = None;
            }
        } else {
            super::start(self, ix).roll = Some(Roll {
                x,
                y,
                set,
                is_new: true,
            });
        }
    }

    /// Whether a scroll is where it goes at once, and its bars don't fade.
    pub(crate) fn takes_no_time(&self) -> bool {
        self.reduced_motion || self.motion.still
    }
}

/// Moves a scroll to where it is at `now`.
pub(super) fn advance(scene: &mut Scene, ix: u32, now: f64) {
    let apple = scene.system == System::Apple;
    let Some(place) = scene.way_of(ix) else {
        return;
    };
    let (is, low, high) = (place.offset, place.low, place.high);
    let Some(roll) = super::moving_mut(scene, ix).and_then(|moving| moving.roll.as_mut()) else {
        return;
    };
    let is_new = std::mem::take(&mut roll.is_new);
    let side = |course: &mut Course, is: f32, set: f32, low: f32, high: f32| {
        course.shift(f64::from(is) - f64::from(set));
        if is_new {
            course.catch_up(now);
        }
        if *course == Course::Rest {
            return (is, 0.0);
        }
        let ends = Ends {
            low: f64::from(low),
            high: f64::from(high),
            give: apple && place.gives,
        };
        let at = course.advance(now, ends, apple);
        let within = at.clamp(ends.low, ends.high);
        (within as f32, (at - within) as f32)
    };
    let x = side(&mut roll.x, is.x, roll.set.x, low.x, high.x);
    let y = side(&mut roll.y, is.y, roll.set.y, low.y, high.y);
    let over = (roll.x, roll.y) == (Course::Rest, Course::Rest);
    scene.put(ix, offset(x.0, y.0), offset(x.1, y.1));
    let set = scene.way_of(ix).map(|place| place.offset);
    if let Some(moving) = super::moving_mut(scene, ix) {
        match (&mut moving.roll, set) {
            (Some(roll), Some(set)) if !over => roll.set = set,
            (roll, _) => *roll = None,
        }
    }
}

/// Goes to the end of a movement at once.
pub(super) fn finish(scene: &mut Scene, ix: u32, roll: &Roll) {
    let to = goal_of(scene, ix, roll);
    scene.put(ix, to, Point::default());
}

fn goal_of(scene: &Scene, ix: u32, roll: &Roll) -> Point {
    let Some(place) = scene.way_of(ix) else {
        return Point::default();
    };
    let (low, high) = (place.low, place.high);
    let side = |course: &Course, is: f32, set: f32, low: f32, high: f32| {
        let mut course = *course;
        course.shift(f64::from(is) - f64::from(set));
        match course {
            Course::Rest => is,
            course => (course.goal() as f32).clamp(low, high),
        }
    };
    offset(
        side(&roll.x, place.offset.x, roll.set.x, low.x, high.x),
        side(&roll.y, place.offset.y, roll.set.y, low.y, high.y),
    )
}

/// Called by `input` when a finger lets go of a scroll or a text field that it moved. `velocity` is that of the offset,
/// in px per second: the opposite of the finger's. It goes on and slows down, and what is pulled beyond the end goes
/// back. With `reduced_motion` it only goes back, at once.
pub(crate) fn fling(scene: &mut Scene, ix: u32, velocity: Point) {
    if scene.takes_no_time() {
        scene.roll(ix, Course::Rest, Course::Rest);
        return scene.set_pull(ix, Point::default());
    }
    let Some(place) = scene.way_of(ix) else {
        return;
    };
    let ([x, y], low, high) = (scene.rolling(ix, &place), place.low, place.high);
    let (now, apple) = (scene.now, scene.system == System::Apple);
    let side = |at: f64, speed: f32, low: f32, high: f32| {
        // Faster than anyone can move a finger.
        let speed = if speed.is_finite() {
            f64::from(speed).clamp(-30_000.0, 30_000.0)
        } else {
            0.0
        };
        let within = at.clamp(f64::from(low), f64::from(high));
        if at == within {
            if low == high {
                return Course::Rest;
            }
            Course::slide(at, speed, now, apple)
        } else {
            Course::spring(at, within, speed, now, true)
        }
    };
    // The end may be further away than when it was pulled.
    let is = offset(
        (x.0 as f32).clamp(low.x, high.x),
        (y.0 as f32).clamp(low.y, high.y),
    );
    let x = side(x.0, velocity.x, low.x, high.x);
    let y = side(y.0, velocity.y, low.y, high.y);
    if (x, y) == (Course::Rest, Course::Rest) {
        scene.put(ix, is, Point::default());
    }
    scene.roll(ix, x, y);
}

/// Called by `input` for keys, and for wheels that move in large steps: scrolls to an offset gradually. The offset is
/// one that the scroll can have. With `reduced_motion` it is there at once.
pub(crate) fn glide(scene: &mut Scene, ix: u32, to: Point) {
    scene.drop_wish(ix);
    if scene.takes_no_time() {
        scene.roll(ix, Course::Rest, Course::Rest);
        return scene.put(ix, to, Point::default());
    }
    let Some(place) = scene.way_of(ix) else {
        return;
    };
    let ([x, y], low, high) = (scene.rolling(ix, &place), place.low, place.high);
    let now = scene.now;
    let side = |(at, speed): (f64, f64), to: f32, low: f32, high: f32| {
        let to = if to.is_nan() {
            low
        } else {
            to.clamp(low, high)
        };
        Course::spring(at, f64::from(to), speed, now, false)
    };
    let x = side(x, to.x, low.x, high.x);
    let y = side(y, to.y, low.y, high.y);
    if (x, y) == (Course::Rest, Course::Rest) {
        scene.put(ix, to, Point::default());
    }
    scene.roll(ix, x, y);
}

/// Called by `input` for wheels and touchpads that move in small steps: scrolls by a distance at once. What is pulled
/// beyond the end goes back by that, and the rest of it by itself.
pub(crate) fn push(scene: &mut Scene, ix: u32, by: Point) {
    scene.drop_wish(ix);
    hold(scene, ix);
    let rtl = scene.nodes[ix].is_rtl();
    let Some(scroll) = scene.nodes[ix].scroll() else {
        return;
    };
    let pull = scroll.pull;
    let to = offset(
        scroll.offset.x + pull.x + by.x,
        scroll.offset.y + pull.y + by.y,
    );
    let within = scroll.clamped(to, rtl);
    scene.set_offset(ix, within);
    if pull != Point::default() {
        let left = |to: f32, within: f32, pull: f32| match (to - within) * pull > 0.0 {
            true => to - within,
            false => 0.0,
        };
        let left = offset(left(to.x, within.x, pull.x), left(to.y, within.y, pull.y));
        scene.set_pull(ix, left);
        fling(scene, ix, Point::default());
    }
}

/// Where a scroll will be when [`glide`] or [`fling`] is done. Its offset if it doesn't move.
pub(crate) fn aim(scene: &Scene, ix: u32) -> Point {
    match super::moving(scene, ix).and_then(|moving| moving.roll.as_ref()) {
        Some(roll) => goal_of(scene, ix, roll),
        None => (scene.way_of(ix)).map_or(Point::default(), |place| place.offset),
    }
}

/// Called by `input` when a finger, the wheel or a scroll bar takes hold of a scroll, and by `edit` when a caret has to be
/// seen. What [`glide`] or [`fling`] started stops where it is now, pull included. True if something moved visibly, so that a tap that stops it isn't a
/// click and lets go of it again. Otherwise nothing stays pulled.
pub(crate) fn hold(scene: &mut Scene, ix: u32) -> bool {
    if super::moving(scene, ix).is_none_or(|moving| moving.roll.is_none()) {
        return false;
    }
    let to = aim(scene, ix);
    let Some(place) = scene.way_of(ix) else {
        return false;
    };
    let left = [
        place.offset.x + place.pull.x - to.x,
        place.offset.y + place.pull.y - to.y,
    ];
    let Some(moving) = super::moving_mut(scene, ix) else {
        return false;
    };
    moving.roll = None;
    let is_visible = left.iter().any(|left| left.abs() > 1.0);
    if !is_visible {
        // Nobody would let it go back.
        scene.set_pull(ix, Point::default());
    }
    is_visible
}
