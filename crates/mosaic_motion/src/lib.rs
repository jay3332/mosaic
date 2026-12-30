//! Motion: how far something is on its way at a time.
//!
//! A [`Motion`] is what a program says about it: along a Bézier curve, in steps, or as on a spring. A [`Flight`] is one of them on
//! its way, with a [`Leg`] for each number that it moves. The engine and scenes in web pages move everything with this, so
//! it is the same in both.
#![forbid(unsafe_code)]

mod curve;
mod flight;
pub mod going;

use mosaic_abi::Part;

pub use curve::{Moment, Way};
pub use flight::{Flight, Leg};
pub use going::Transition;

/// How a change moves.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Motion {
    /// At once.
    #[default]
    Instant,
    /// Along a cubic Bézier curve, as `cubic-bezier` in CSS. Times in ms.
    Curve {
        /// How long.
        duration: f32,
        /// First control point, then second.
        points: [f32; 4],
        /// Wait before it starts.
        delay: f32,
    },
    /// Like a weight on a spring. Interruptions keep the current speed.
    Spring {
        /// Force per distance.
        stiffness: f32,
        /// Force per speed.
        damping: f32,
        /// Weight.
        mass: f32,
        /// Wait before it starts, in ms.
        delay: f32,
    },
    /// In steps of the same size and length, the last at the end. Times in ms.
    Steps {
        /// How many. Without one, it is at once.
        count: u32,
        /// How long all of them take.
        duration: f32,
        /// Wait before it starts.
        delay: f32,
    },
}

/// How each part of a view moves. The program fills in what counts for a part that the source leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Motions {
    /// Where it is painted.
    pub place: Motion,
    /// How large it is.
    pub size: Motion,
    /// What it is filled and drawn with.
    pub color: Motion,
    /// How much of it can be seen.
    pub opacity: Motion,
}

impl Motions {
    /// The motion of one part.
    pub fn of(&self, part: Part) -> Motion {
        match part {
            Part::Place => self.place,
            Part::Size => self.size,
            Part::Color => self.color,
            Part::Opacity => self.opacity,
        }
    }

    /// The same, to give it another one.
    pub const fn of_mut(&mut self, part: Part) -> &mut Motion {
        match part {
            Part::Place => &mut self.place,
            Part::Size => &mut self.size,
            Part::Color => &mut self.color,
            Part::Opacity => &mut self.opacity,
        }
    }
}

impl From<Motion> for Motions {
    /// The same for all parts.
    fn from(motion: Motion) -> Self {
        Self {
            place: motion,
            size: motion,
            color: motion,
            opacity: motion,
        }
    }
}

impl Motion {
    /// The same along a curve in a part of its time. A spring takes the time that it needs.
    pub fn shortened(&self, share: f64) -> Self {
        match *self {
            Self::Curve {
                duration,
                points,
                delay,
            } => Self::Curve {
                duration: (f64::from(duration) * share) as f32,
                points,
                delay: if delay < 0.0 {
                    (f64::from(delay) * share) as f32
                } else {
                    delay
                },
            },
            _ => *self,
        }
    }
}
