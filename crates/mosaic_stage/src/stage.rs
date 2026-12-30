//! The things of all scenes on a page, as the page says they are and as they are shown.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::{File, Met, NodeKind, Pixels, PropId, Repeat, Shot, Space as _, Spot};
use mosaic_motion::going::{Coming, Going, HOME, Setting, normal, still};
use mosaic_motion::{Motion, Motions, Transition};
use mosaic_space::Space;

use crate::moving::{Said, Track};
use crate::numbers::Numbers;

/// The time from one picture of a clip to the next, in milliseconds, as in the other programs.
const STEP: f64 = 1000.0 / 30.0;

/// How many points each way of the box around a thing are tried for a press without a pointer.
const TRIES: u16 = 16;

/// What a page says, as the first of some numbers. The second is the number of the scene or the thing that it is about, which the page chooses.
mod say {
    /// There is a new one: its kind.
    pub const NEW: u32 = 0;
    /// It is gone with everything in it. The page says this before it says what is where it was.
    pub const GONE: u32 = 1;
    /// What is in it: a list.
    pub const INSIDE: u32 = 2;
    /// A property has this value: which one, whether there is a value, and a list. In `animate`, a 0 or 1 comes first that says whether it is a
    /// `Motions`, and in `enter` and `exit` the motion of those that don't say their own.
    pub const VALUE: u32 = 3;
    /// It has this picture, or this file with a model. 0 is none.
    pub const PICTURE: u32 = 4;
    /// Somebody drags in this scene.
    pub const HELD: u32 = 5;
    /// Somebody sees this scene.
    pub const SEEN: u32 = 6;
    /// About all: whether nothing may take time, and whether little should move.
    pub const SETTING: u32 = 7;
}

/// A scene or a thing.
struct One {
    kind: NodeKind,
    /// What the keeper of things calls it.
    number: u32,
    around: Option<u32>,
    inside: Vec<u32>,
    /// What the page says, and what is shown of it now.
    said: Vec<(PropId, Said)>,
    shown: Vec<(PropId, Rc<[f32]>)>,
    animate: Option<Motions>,
    enter: Option<Transition>,
    exit: Option<Transition>,
    tracks: Vec<Track>,
    going: Option<Going>,
    /// It is gone for the page, and stays in the picture until then.
    leaves: Option<f64>,
    is_inert: bool,
    is_held: bool,
    is_seen: bool,
    /// It was made in this frame. What is said about it until the next one is there at once.
    is_fresh: bool,
    /// What is shown of it isn't what was said.
    is_stale: bool,
    /// The keeper knows what is shown, with these besides: the size, the angle and the opacity by which it differs while it comes or goes, and what the
    /// camera goes along with.
    is_told: bool,
    told: ([f32; 3], Option<u32>),
    /// The picture of this scene isn't right anymore.
    has_changed: bool,
}

/// Something that the page has loaded: a picture with its width and height, or a file.
struct Loaded {
    size: [u32; 2],
    words: Vec<u32>,
    /// How many bytes there are.
    length: usize,
}

/// Everything that is in the scenes of a page.
#[derive(Default)]
pub struct Stage {
    ones: HashMap<u32, One>,
    /// What the page calls those that the keeper calls something else.
    names: HashMap<u32, u32>,
    pub(crate) space: Space,
    /// What was loaded since the last frame.
    loaded: HashMap<u32, Loaded>,
    now: f64,
    /// When clips went on last.
    played: Option<f64>,
    is_still: bool,
    is_reduced: bool,
}

impl Stage {
    /// Keeps something that was loaded, until the end of the next frame. `words` have `length` bytes.
    pub fn load(&mut self, name: u32, size: [u32; 2], words: Vec<u32>, length: usize) {
        let loaded = Loaded {
            size,
            words,
            length,
        };
        self.loaded.insert(name, loaded);
    }

    /// Hears what the page says, and moves everything to where it is at this time, in ms. Gives the time when it wants to be asked again if
    /// nothing else happens, which is infinite if nothing moves. If a page has more to say about the same frame, it says it `again`.
    pub fn frame(&mut self, now: f64, again: bool, said: &[f32]) -> f64 {
        if !again {
            self.ones.values_mut().for_each(|one| one.is_fresh = false);
        }
        self.now = now;
        self.hear(Numbers(said));
        self.loaded.clear();
        self.finish_exits();
        self.play();
        let mut all: Vec<u32> = self.ones.keys().copied().collect();
        // In the order in which they came, so that nothing depends on chance.
        all.sort_unstable();
        for &one in &all {
            self.describe(one);
        }
        for &one in &all {
            self.come(one);
        }
        for one in all {
            self.tell(one);
        }
        self.next()
    }

    fn setting(&self) -> Setting {
        Setting {
            still: self.is_still,
            reduced: self.is_reduced,
        }
    }

    /// Takes in what the page says.
    fn hear(&mut self, mut n: Numbers<'_>) {
        while !n.0.is_empty() {
            let (what, name) = (n.whole(), n.whole());
            match what {
                say::NEW => {
                    let kind = NodeKind::from_u8(n.whole() as u8).unwrap_or(NodeKind::Group);
                    self.make(name, kind);
                    continue;
                }
                say::GONE => {
                    self.leave(name);
                    continue;
                }
                say::INSIDE => {
                    let inside = n.list().iter().map(|name| *name as u32).collect();
                    self.arrange(name, inside);
                    continue;
                }
                say::SETTING => {
                    (self.is_still, self.is_reduced) = (n.flag(), n.flag());
                    self.reduce();
                    continue;
                }
                _ => {}
            }
            let mut nobody = One::new(NodeKind::Group, 0);
            let one = self.ones.get_mut(&name).unwrap_or(&mut nobody);
            match what {
                say::VALUE => {
                    let prop = PropId::from_u8(n.whole() as u8);
                    let value = n.flag().then(|| n.list());
                    if let Some(prop) = prop {
                        one.hear(prop, value);
                    }
                }
                say::HELD => one.is_held = n.flag(),
                say::SEEN => one.is_seen = n.flag(),
                say::PICTURE => {
                    let picture = n.whole();
                    self.cover(name, picture);
                }
                _ => {}
            }
        }
    }

    fn make(&mut self, name: u32, kind: NodeKind) {
        let number = self.space.add(kind);
        self.names.insert(number, name);
        self.ones.insert(name, One::new(kind, number));
    }

    /// Says what is in one. Those that are leaving stay behind what they were behind.
    fn arrange(&mut self, around: u32, mut inside: Vec<u32>) {
        let Some(one) = self.ones.get(&around) else {
            return;
        };
        let mut before = None;
        for &old in &one.inside {
            if self.ones.get(&old).is_some_and(|old| old.leaves.is_some()) {
                let at = before.and_then(|before| inside.iter().position(|one| *one == before));
                inside.insert(at.map_or(0, |at| at + 1), old);
            }
            before = Some(old);
        }
        self.put(around, inside);
    }

    fn put(&mut self, around: u32, inside: Vec<u32>) {
        let mut numbers = Vec::new();
        for name in &inside {
            if let Some(one) = self.ones.get_mut(name) {
                one.around = Some(around);
                numbers.push(one.number);
            }
        }
        if let Some(one) = self.ones.get_mut(&around) {
            one.inside = inside;
            self.space.arrange(one.number, &numbers);
        }
        self.mark(around);
        // The camera may go along with something that is new.
        if let Some(scene) = self.scene_of(around)
            && let Some(scene) = self.ones.get_mut(&scene)
        {
            scene.is_stale = true;
        }
    }

    /// The scene that one is in, or that it is.
    pub fn scene_of(&self, name: u32) -> Option<u32> {
        let mut at = name;
        loop {
            let one = self.ones.get(&at)?;
            if one.kind == NodeKind::SceneView {
                return Some(at);
            }
            at = one.around?;
        }
    }

    /// Notes that the picture that one is in isn't right anymore.
    fn mark(&mut self, name: u32) {
        if let Some(scene) = self.scene_of(name)
            && let Some(scene) = self.ones.get_mut(&scene)
        {
            scene.has_changed = true;
        }
    }

    fn cover(&mut self, name: u32, picture: u32) {
        let Some(one) = self.ones.get(&name) else {
            return;
        };
        let loaded = self.loaded.get(&picture);
        if one.kind == NodeKind::Figure {
            let bytes: Option<Vec<u8>> = loaded.map(|loaded| {
                let all = loaded.words.iter().flat_map(|word| word.to_le_bytes());
                all.take(loaded.length).collect()
            });
            let file = bytes.as_ref().map(|bytes| File {
                id: picture.into(),
                bytes,
            });
            self.space.load(one.number, file);
        } else {
            let pixels = loaded.map(|loaded| Pixels {
                id: picture.into(),
                width: loaded.size[0],
                height: loaded.size[1],
                pixels: &loaded.words,
            });
            self.space.cover(one.number, pixels);
        }
        self.mark(name);
    }

    /// All in one that come or go in some way, and it itself.
    fn that_go(&self, top: u32) -> Vec<u32> {
        let all = self.ones.get(&top).is_some_and(|top| top.leaves.is_some());
        let (mut found, mut open) = (Vec::new(), vec![top]);
        while let Some(name) = open.pop() {
            let Some(one) = self.ones.get(&name) else {
                continue;
            };
            if !all && one.leaves.is_some() {
                continue;
            }
            if one.enter.is_some() || one.exit.is_some() || one.going.is_some() {
                found.push(name);
            }
            open.extend(one.inside.iter().rev());
        }
        found
    }

    fn way(&self, name: u32, is_exit: bool) -> Option<Coming> {
        let one = self.ones.get(&name)?;
        let own = if is_exit { &one.exit } else { &one.enter };
        own.as_ref()?.coming(is_exit, self.setting(), self.now)
    }

    /// One is gone for the page. It stays for as long as its `exit` takes, with those in it.
    fn leave(&mut self, top: u32) {
        let mut until = None;
        if self.ones.get(&top).is_some_and(|top| !top.is_fresh) {
            for name in self.that_go(top) {
                let way = self.way(name, true);
                let Some(way) = way.filter(|way| name == top || way.with_parent) else {
                    continue;
                };
                if let Some(one) = self.ones.get_mut(&name) {
                    let from = (one.going.as_ref()).map_or(normal(), |going| going.look(self.now));
                    let going = Going::new(from, way.far, way.motion, Repeat::Once, self.now);
                    until = Some(going.end().max(until.unwrap_or(self.now)));
                    one.going = Some(going);
                }
            }
        }
        match (until, self.ones.get_mut(&top)) {
            (Some(until), Some(one)) if one.around.is_some() => one.leaves = Some(until),
            _ => self.remove(top),
        }
    }

    fn remove(&mut self, name: u32) {
        self.mark(name);
        let Some(one) = self.ones.remove(&name) else {
            return;
        };
        self.names.remove(&one.number);
        for inside in one.inside {
            // It may be somewhere else already.
            if self
                .ones
                .get(&inside)
                .is_some_and(|one| one.around == Some(name))
            {
                self.remove(inside);
            }
        }
        self.space.remove(one.number);
        if let Some(around) = one.around
            && let Some(outer) = self.ones.get(&around)
            && outer.inside.contains(&name)
        {
            let inside = outer.inside.iter().copied().filter(|one| *one != name);
            self.put(around, inside.collect());
        }
    }

    fn finish_exits(&mut self) {
        let is_over = |one: &One| {
            one.leaves
                .is_some_and(|until| self.is_still || until <= self.now)
        };
        let over: Vec<u32> = (self.ones.iter())
            .filter(|(_, one)| is_over(one))
            .map(|(name, _)| *name)
            .collect();
        for name in over {
            self.remove(name);
        }
    }

    /// Lets the clips of models go on that somebody sees.
    fn play(&mut self) {
        let plays = self.plays();
        // Frames can come a little earlier than they were asked for.
        let is_early = |played: f64| self.now < played + STEP * 0.9;
        if plays.is_empty() || self.played.is_some_and(is_early) {
            return;
        }
        self.played = Some(self.now);
        for name in plays {
            self.space.play(self.ones[&name].number, self.now / 1000.0);
            self.mark(name);
        }
    }

    /// The models with a clip that runs and that somebody sees.
    fn plays(&self) -> Vec<u32> {
        if self.is_still || self.is_reduced {
            return Vec::new();
        }
        let all = self.ones.iter().filter(|(name, one)| {
            // How much there is of it, and how many letters its name has.
            let clip = one.shown(PropId::Playing);
            clip.is_some_and(|clip| clip.get(1).is_some_and(|count| *count > 0.0))
                && self.is_seen(**name)
        });
        all.map(|(name, _)| *name).collect()
    }

    fn is_seen(&self, name: u32) -> bool {
        let scene = self.scene_of(name).and_then(|scene| self.ones.get(&scene));
        scene.is_some_and(|scene| scene.is_seen)
    }

    /// Finds out what one shows now.
    fn describe(&mut self, name: u32) {
        let (now, is_still, is_reduced) = (self.now, self.is_still, self.is_reduced);
        let Some(one) = self.ones.get_mut(&name) else {
            return;
        };
        if !one.is_stale && one.tracks.is_empty() {
            return;
        }
        one.is_stale = false;
        let mut new = Vec::new();
        for (prop, said) in one.said.clone() {
            let at = one.tracks.iter().position(|track| track.prop == prop);
            let is_at_once = is_still || is_reduced && prop != PropId::Opacity || one.is_fresh;
            let shown: Said = one.shown(prop).cloned();
            let goes_there = at.is_some_and(|at| one.tracks[at].goes_to(&said));
            let value = if is_at_once || !goes_there && at.is_none() && shown == said {
                one.tracks.retain(|track| track.prop != prop);
                said
            } else if let Some(track) = at.map(|at| &one.tracks[at]).filter(|_| goes_there) {
                if track.is_over(now) {
                    one.tracks.retain(|track| track.prop != prop);
                    said
                } else {
                    Some(track.value(now))
                }
            } else {
                let motions = one.animate.filter(|_| !one.is_held);
                let motion = (motions.zip(prop.part()))
                    .map_or(Motion::Instant, |(motions, part)| motions.of(part));
                let before = at.map(|at| one.tracks.swap_remove(at));
                let what = (prop, &shown, said.clone());
                match Track::start(&self.space, one.kind, what, motion, before.as_ref(), now) {
                    Some(track) => {
                        let value = track.value(now);
                        one.tracks.push(track);
                        Some(value)
                    }
                    None => said,
                }
            };
            new.extend(value.map(|value| (prop, value)));
        }
        one.shown = new;
        one.is_told = false;
    }

    /// Starts `enter` of a new one.
    fn come(&mut self, name: u32) {
        let Some(one) = self.ones.get(&name).filter(|one| one.is_fresh) else {
            return;
        };
        let around = one.around.and_then(|around| self.ones.get(&around));
        let is_beside = around.is_some_and(|around| !around.is_fresh);
        let way = self
            .way(name, false)
            .filter(|way| way.repeats != Repeat::Once || way.with_parent || is_beside);
        let Some(way) = way else {
            return;
        };
        let going = Going::new(still(way.far), HOME, way.motion, way.repeats, self.now);
        let is_over = !going.repeats() && going.is_over(self.now);
        if let Some(one) = self.ones.get_mut(&name) {
            one.going = (!is_over).then_some(going);
        }
    }

    /// Tells the keeper what one shows, with what comes and goes.
    fn tell(&mut self, name: u32) {
        let followed = self.followed(name);
        let Some(one) = self.ones.get_mut(&name) else {
            return;
        };
        one.going.take_if(|going| going.is_done(self.now));
        let look = match &one.going {
            Some(going) if self.is_still => going.first(),
            Some(going) => going.look(self.now).map(|number| number.at),
            None => HOME,
        };
        let new = ([look[3], look[4], look[0].clamp(0.0, 1.0)], followed);
        if one.is_told && one.told == new {
            return;
        }
        (one.is_told, one.told) = (true, new);
        let first = |prop: PropId, usual: f32| {
            let shown = one.shown(prop).and_then(|shown| shown.first().copied());
            shown.unwrap_or(usual)
        };
        let scale = [first(PropId::Scale, 1.0) * look[3]];
        let turn = [first(PropId::Turn, 0.0) + look[4]];
        let opacity = [first(PropId::Opacity, 1.0) * new.0[2]];
        let follow = followed.map(|number| [number as f32]);
        const OWN: [PropId; 5] = [
            PropId::Scale,
            PropId::Turn,
            PropId::Opacity,
            PropId::Follow,
            PropId::Id,
        ];
        let others = one.shown.iter().filter(|(prop, _)| !OWN.contains(prop));
        let mut all: Vec<(PropId, &[f32])> = others.map(|(prop, v)| (*prop, &**v)).collect();
        all.extend([
            (PropId::Scale, &scale[..]),
            (PropId::Turn, &turn),
            (PropId::Opacity, &opacity),
        ]);
        all.extend(follow.iter().map(|number| (PropId::Follow, &number[..])));
        self.space.describe(one.number, &all);
        self.mark(name);
    }

    /// What the keeper calls the thing that the camera of a scene goes along with.
    fn followed(&self, scene: u32) -> Option<u32> {
        let one = self.ones.get(&scene)?;
        let id = one.shown(PropId::Follow).filter(|id| !id.is_empty())?;
        let mut open = one.inside.clone();
        while let Some(at) = open.pop() {
            let Some(one) = self.ones.get(&at) else {
                continue;
            };
            if one.shown(PropId::Id) == Some(id) {
                return Some(one.number);
            }
            open.extend_from_slice(&one.inside);
        }
        None
    }

    /// The setting for motion is another one.
    fn reduce(&mut self) {
        for one in self.ones.values_mut() {
            one.is_stale |= !one.tracks.is_empty();
            if self.is_reduced {
                one.going.take_if(|going| !going.reduce());
                one.is_told = false;
            }
        }
        if self.is_reduced {
            return;
        }
        // What moves forever begins again.
        for name in self.ones.keys().copied().collect::<Vec<_>>() {
            let way = self.way(name, false);
            let way = way.filter(|way| way.repeats != Repeat::Once);
            if let Some(way) = way
                && let Some(one) = self.ones.get_mut(&name)
                && one.going.is_none()
            {
                let going = Going::new(still(way.far), HOME, way.motion, way.repeats, self.now);
                one.going = Some(going);
            }
        }
    }

    /// Whether something is on its way to somewhere. What repeats forever isn't, and neither is a clip.
    pub fn is_moving(&self) -> bool {
        let goes = |going: &Going| !going.repeats();
        let mut all = self.ones.values();
        all.any(|one| !one.tracks.is_empty() || one.going.as_ref().is_some_and(goes))
    }

    /// When something is somewhere else.
    fn next(&self) -> f64 {
        let mut next = f64::INFINITY;
        for (name, one) in &self.ones {
            for track in &one.tracks {
                next = next.min(track.next(self.now));
            }
            next = next.min(one.leaves.unwrap_or(f64::INFINITY));
            if let Some(going) = &one.going
                && (!going.repeats() || !self.is_still && self.is_seen(*name))
            {
                next = next.min(going.next(self.now).unwrap_or(f64::INFINITY));
            }
        }
        if !self.plays().is_empty() {
            next = next.min(self.played.map_or(self.now, |played| played + STEP));
        }
        next
    }

    /// Whether the picture of a scene isn't right anymore. It is from then on.
    pub fn has_changed(&mut self, scene: u32) -> bool {
        let one = self.ones.get_mut(&scene);
        one.is_some_and(|one| std::mem::take(&mut one.has_changed))
    }

    /// The number that the keeper has for one.
    pub(crate) fn number(&self, name: u32) -> Option<u32> {
        self.ones.get(&name).map(|one| one.number)
    }

    /// The middle of all things in a scene, how far they reach, and how high they are.
    pub fn around(&mut self, scene: u32) -> Option<[f32; 5]> {
        let around = self.space.around(self.number(scene)?);
        let [x, y, z] = around.middle;
        Some([x, y, z, around.radius, around.height])
    }

    /// Makes the answers about a scene those about this picture of it, without painting it.
    pub fn look(&mut self, scene: u32, shot: &Shot) {
        if let Some(number) = self.number(scene) {
            self.space.paint_with(number, shot, |_, _, _| ());
        }
    }

    /// The first thing at a point of the picture that hears of presses, but for one.
    pub fn meet(&mut self, scene: u32, point: [f32; 2], but: u32) -> Option<(u32, Met)> {
        let number = self.number(scene)?;
        let (ones, names) = (&self.ones, &self.names);
        let counts = |number| {
            let Some(name) = names.get(&number).filter(|name| **name != but) else {
                return false;
            };
            let mut at = Some(*name);
            while let Some(one) = at.and_then(|at| ones.get(&at)) {
                if one.is_inert || one.leaves.is_some() {
                    return false;
                }
                at = one.around;
            }
            true
        };
        let met = self.space.meet(number, point, &counts)?;
        Some((*self.names.get(&met.number)?, met))
    }

    /// Where something without a pointer presses a thing: the point nearest to the middle of its picture where a pointer would hit it, or
    /// where it is.
    pub fn press_point(&mut self, thing: u32) -> Option<([f32; 2], Met)> {
        let scene = self.scene_of(thing)?;
        if let Some([left, top, right, bottom]) = self.area(thing) {
            let part = |at: u16| (f32::from(at) + 0.5) / f32::from(TRIES);
            let far = |at: u16| (part(at) - 0.5).powi(2);
            let mut all: Vec<(u16, u16)> = (0..TRIES * TRIES)
                .map(|at| (at % TRIES, at / TRIES))
                .collect();
            let size = (right - left, bottom - top);
            let distance = |&(x, y): &(u16, u16)| far(x) * size.0.powi(2) + far(y) * size.1.powi(2);
            all.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            for (x, y) in all {
                let point = [left + part(x) * size.0, top + part(y) * size.1];
                if let Some((mut at, met)) = self.meet(scene, point, 0) {
                    while at != thing {
                        match self.ones.get(&at).and_then(|one| one.around) {
                            Some(around) => at = around,
                            None => break,
                        }
                    }
                    if at == thing {
                        return Some((point, met));
                    }
                }
            }
        }
        let spot = self.spot(thing)?;
        let [x, y, _] = spot.seen.unwrap_or([-1.0; 3]);
        let met = Met {
            number: 0,
            at: spot.place,
            normal: spot.toward,
        };
        Some(([x, y], met))
    }

    /// From where a point of the picture is seen and in which direction, as it counts in one.
    pub fn ray(&mut self, scene: u32, point: [f32; 2], within: u32) -> Option<[[f32; 3]; 2]> {
        let (scene, within) = (self.number(scene)?, self.number(within)?);
        let (from, to) = self.space.ray(scene, point, within)?;
        Some([from, to])
    }

    /// A place and a direction of the scene, as they count in one.
    pub fn within(&mut self, one: u32, at: [f32; 3], normal: [f32; 3]) -> Option<[[f32; 3]; 2]> {
        let number = self.number(one)?;
        let (at, normal) = self.space.within(number, at, normal)?;
        Some([at, normal])
    }

    /// The box in the picture around a thing with everything in it.
    pub fn area(&mut self, thing: u32) -> Option<[f32; 4]> {
        self.space.area(self.number(thing)?)
    }

    /// Where a thing is.
    pub fn spot(&mut self, thing: u32) -> Option<Spot> {
        self.space.spot(self.number(thing)?)
    }

    /// The opacity of everything that a thing is in.
    pub fn fade(&self, thing: u32) -> f32 {
        let mut fade = 1.0;
        let mut at = self.ones.get(&thing).and_then(|one| one.around);
        while let Some(one) = at.and_then(|at| self.ones.get(&at)) {
            let own = one.shown(PropId::Opacity).and_then(|own| own.first());
            fade *= own.unwrap_or(&1.0) * one.told.0[2];
            at = one.around;
        }
        fade.clamp(0.0, 1.0)
    }
}

impl One {
    fn new(kind: NodeKind, number: u32) -> Self {
        Self {
            kind,
            number,
            around: None,
            inside: Vec::new(),
            said: Vec::new(),
            shown: Vec::new(),
            animate: None,
            enter: None,
            exit: None,
            tracks: Vec::new(),
            going: None,
            leaves: None,
            is_inert: false,
            is_held: false,
            is_seen: false,
            is_fresh: true,
            is_stale: true,
            is_told: false,
            told: ([1.0, 0.0, 1.0], None),
            has_changed: true,
        }
    }

    fn hear(&mut self, prop: PropId, value: Option<&[f32]>) {
        let mut n = value.map(Numbers);
        match prop {
            PropId::Animate => {
                self.animate = n.map(|mut n| match n.flag() {
                    true => n.motions(Motion::Instant),
                    false => n.motion().into(),
                });
            }
            PropId::Enter => self.enter = n.map(|mut n| n.transition()),
            PropId::Exit => self.exit = n.map(|mut n| n.transition()),
            PropId::Inert => self.is_inert = n.as_mut().is_some_and(Numbers::flag),
            _ => {
                self.said.retain(|(other, _)| *other != prop);
                self.said.push((prop, value.map(Rc::from)));
                self.is_stale = true;
            }
        }
    }

    fn shown(&self, prop: PropId) -> Option<&Rc<[f32]>> {
        let found = self.shown.iter().find(|(shown, _)| *shown == prop);
        found.map(|(_, numbers)| numbers)
    }
}
