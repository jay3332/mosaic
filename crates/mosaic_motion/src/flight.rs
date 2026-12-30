//! One motion of some numbers, from when it is asked for until it rests.

use super::curve::{Moment, Way};
use crate::Motion;

/// A number on its way: where it was, where it goes, and how fast it was at the start, per second.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Leg {
    /// Where it was.
    pub from: f32,
    /// Where it goes.
    pub to: f32,
    /// How fast it was at the start.
    pub speed: f32,
}

impl Leg {
    /// From one number to another.
    pub fn new(from: f32, to: f32, speed: f32) -> Self {
        Self { from, to, speed }
    }

    /// Its value.
    pub fn at(&self, moment: &Moment) -> f32 {
        let of = f64::from;
        moment.at(of(self.from), of(self.to), of(self.speed)) as f32
    }

    /// How fast it is, per second.
    pub fn speed(&self, moment: &Moment) -> f32 {
        let of = f64::from;
        moment.speed(of(self.from), of(self.to), of(self.speed)) as f32
    }
}

/// When a motion happens. Times are those of frames, in ms.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flight {
    way: Way,
    /// When it starts to move, after its delay.
    start: f64,
    /// When all of its numbers are at their ends.
    end: f64,
}

impl Flight {
    /// Starts a motion of these numbers. `delay` is added to the motion's own. Speeds that the motion can't start with
    /// are cleared.
    pub fn new(motion: &Motion, delay: f32, now: f64, legs: &mut [Leg]) -> Self {
        let (way, own) = Way::of(motion);
        let delay = if delay.is_finite() { delay } else { 0.0 };
        let mut flight = Self {
            way,
            start: now + own + f64::from(delay),
            end: f64::INFINITY,
        };
        flight.measure(legs);
        flight
    }

    /// Finds out when it ends, once it is known where the numbers go.
    pub fn measure(&mut self, legs: &mut [Leg]) {
        let mut most = 0.0f64;
        for leg in legs {
            if !self.way.keeps_speed() || !leg.speed.is_finite() {
                leg.speed = 0.0;
            }
            let distance = f64::from(leg.from) - f64::from(leg.to);
            if distance != 0.0 || leg.speed != 0.0 {
                most = most.max(self.way.length(distance, f64::from(leg.speed)));
            }
        }
        self.end = self.start + most * 1000.0;
    }

    /// Makes it end no earlier than this, for one that belongs together with others.
    pub fn lasts_until(&mut self, end: f64) {
        self.end = self.end.max(end);
    }

    /// Whether it takes any time at all.
    pub fn is_over(&self, now: f64) -> bool {
        now >= self.end
    }

    /// When it begins to move, in ms.
    pub fn start(&self) -> f64 {
        self.start
    }

    /// When all of its numbers are where they go, in ms.
    pub fn end(&self) -> f64 {
        self.end
    }

    /// Where it is. All of the way is behind it once it is over.
    pub fn moment(&self, now: f64) -> Moment {
        if now >= self.end {
            Way::Jump.at(0.0)
        } else {
            self.way.at((now - self.start) / 1000.0)
        }
    }

    /// The same for one that goes on forever: again from the start each time, or there and back in turn.
    pub fn repeated(&self, now: f64, back: bool) -> Moment {
        let (t, cycle) = (now - self.start, self.end - self.start);
        if t < 0.0 || cycle <= 0.0 {
            return Moment::START;
        }
        let turns = (t / cycle).floor();
        let mut t = t - turns * cycle;
        if back && turns % 2.0 == 1.0 {
            t = cycle - t;
        }
        self.way.at(t / 1000.0)
    }

    /// When something is different from now, if ever.
    pub fn next(&self, now: f64) -> Option<f64> {
        if now >= self.end {
            return None;
        }
        if now < self.start {
            return Some(self.start.min(self.end));
        }
        let step = self.way.next_step((now - self.start) / 1000.0);
        let step = step.map_or(now, |step| self.start + step * 1000.0);
        Some(step.clamp(now, self.end))
    }
}
