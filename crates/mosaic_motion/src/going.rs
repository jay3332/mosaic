//! `enter` and `exit`: how something comes and goes, and moves forever.

use mosaic_abi::{Part, Repeat};

use crate::{Flight, Leg, Motions};

/// How a view comes or goes: how it differs from its normal look at the far end.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    /// Times its opacity.
    pub opacity: f32,
    /// Moved toward the end, in px.
    pub offset_x: f32,
    /// Moved down.
    pub offset_y: f32,
    /// Moved toward the end by a part of its own width as well: 1 is all of it.
    pub offset_x_part: f32,
    /// Moved down by a part of its own height as well.
    pub offset_y_part: f32,
    /// Times its size.
    pub scale: f32,
    /// Turned, in degrees.
    pub rotate: f32,
    /// Takes no room there, so its neighbors move gradually.
    pub collapse: bool,
    /// How it gets there. The program fills in the theme's choice when the source leaves it out.
    pub motion: Motions,
    /// Wait before it starts, in ms, added to the motion's own.
    pub delay: f32,
    /// Whether it runs again.
    pub repeats: Repeat,
    /// Also when it comes or goes together with its parent.
    pub with_parent: bool,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            offset_x_part: 0.0,
            offset_y_part: 0.0,
            scale: 1.0,
            rotate: 0.0,
            collapse: false,
            motion: Motions::default(),
            delay: 0.0,
            repeats: Repeat::Once,
            with_parent: false,
        }
    }
}

/// How a view differs from its normal look: opacity, distance toward the end and down, size, turn, distance in parts of its
/// own width and height, and the part of its room that it takes up.
pub type Look = [Number; 8];

/// A number and how fast it changes, per second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Number {
    /// What it is.
    pub at: f32,
    /// How fast it changes.
    pub speed: f32,
}

/// The normal look.
pub const HOME: [f32; 8] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// Which of them is the room.
pub const ROOM: usize = 7;

/// The parts of a view that these numbers belong to.
const PARTS: [Part; 3] = [Part::Opacity, Part::Place, Part::Size];

/// Which of [`PARTS`] each number belongs to. Those of one part stand together.
const PART_OF: [usize; 8] = [0, 1, 1, 1, 1, 1, 1, 2];

/// On its way from or to another look.
#[derive(Debug)]
pub struct Going {
    legs: [Leg; 8],
    /// One for each of [`PARTS`]. Those with the same motion end together.
    flights: [Flight; 3],
    repeats: Repeat,
    /// What it was made from, for one that comes in its place: `enter` may have no motion of its own.
    motion: (Motions, f32),
}

impl Going {
    /// Starts one.
    pub fn new(
        from: Look,
        to: [f32; 8],
        motion: (Motions, f32),
        repeats: Repeat,
        now: f64,
    ) -> Self {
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

    /// Whether it goes on forever.
    pub fn repeats(&self) -> bool {
        self.repeats != Repeat::Once
    }

    /// Whether it is where it goes, and that is the normal look.
    pub fn is_done(&self, now: f64) -> bool {
        !self.repeats() && self.is_over(now) && self.legs.map(|leg| leg.to) == HOME
    }

    /// When something is different from now, if ever.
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
    pub fn end(&self) -> f64 {
        let ends = self.flights.iter().map(Flight::end);
        ends.fold(f64::NEG_INFINITY, f64::max)
    }

    /// Whether everything is where it goes.
    pub fn is_over(&self, now: f64) -> bool {
        now >= self.end()
    }

    /// The look of the moment.
    pub fn look(&self, now: f64) -> Look {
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

    /// The look at its beginning, where it stays if nothing may move.
    pub fn first(&self) -> [f32; 8] {
        self.legs.map(|leg| leg.from)
    }

    /// The look that it goes to.
    pub fn goal(&self) -> [f32; 8] {
        self.legs.map(|leg| leg.to)
    }

    /// How far one of the numbers of the look is from 0 at the most, but for curves and springs that go too far.
    pub fn farthest(&self, n: usize) -> f32 {
        self.legs[n].from.abs().max(self.legs[n].to.abs())
    }

    /// What it was made from.
    pub fn motion(&self) -> (Motions, f32) {
        self.motion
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

/// What people have set about motion.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// Nothing takes time, as in tests.
    pub still: bool,
    /// Only what doesn't change its place or size.
    pub reduced: bool,
}

/// A transition that has something to show.
#[derive(Clone, Copy, Debug)]
pub struct Coming {
    /// The look at its far end.
    pub far: [f32; 8],
    /// How it gets there, and how long it waits before.
    pub motion: (Motions, f32),
    /// Whether it runs again.
    pub repeats: Repeat,
    /// Also when it comes or goes together with what is around it.
    pub with_parent: bool,
}

impl Transition {
    /// What it does. `None` if nothing would be seen of it.
    pub fn coming(&self, is_exit: bool, setting: Setting, now: f64) -> Option<Coming> {
        let Self {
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
        } = *self;
        // Going out happens once.
        let repeats = if is_exit { Repeat::Once } else { repeats };
        let shows = match repeats {
            Repeat::Once => !setting.still,
            // With `still`, it stays at its start.
            _ => !setting.reduced,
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
            if !far.is_finite() || (setting.reduced && n > 0) {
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
                let flight = Flight::new(&motion.of(PARTS[*part]), delay, now, whole);
                far != home && !flight.is_over(now)
            });
        takes_time.then_some(Coming {
            far,
            motion: (motion, delay),
            repeats,
            with_parent,
        })
    }
}

/// A look that doesn't change.
pub fn still(look: [f32; 8]) -> Look {
    look.map(|at| Number { at, speed: 0.0 })
}

/// The normal look, at rest.
pub fn normal() -> Look {
    still(HOME)
}
