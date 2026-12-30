//! Reads what the page says: one number after the other.

use mosaic_abi::Repeat;
use mosaic_motion::{Motion, Motions, Transition};

/// The rest of what it said. What is missing counts as 0, so reading can't fail.
pub(crate) struct Numbers<'a>(pub &'a [f32]);

impl<'a> Numbers<'a> {
    pub fn next(&mut self) -> f32 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0.0;
        };
        self.0 = rest;
        first
    }

    pub fn flag(&mut self) -> bool {
        self.next() != 0.0
    }

    pub fn whole(&mut self) -> u32 {
        self.next() as u32
    }

    /// The next ones: how many, and then those.
    pub fn list(&mut self) -> &'a [f32] {
        let count = (self.next() as usize).min(self.0.len());
        let (list, rest) = self.0.split_at(count);
        self.0 = rest;
        list
    }

    /// A `Motion` of the library.
    pub fn motion(&mut self) -> Motion {
        match self.whole() {
            0 => Motion::Instant,
            1 => Motion::Curve {
                duration: self.next(),
                points: [self.next(), self.next(), self.next(), self.next()],
                delay: self.next(),
            },
            2 => Motion::Spring {
                stiffness: self.next(),
                damping: self.next(),
                mass: self.next(),
                delay: self.next(),
            },
            _ => Motion::Steps {
                count: self.whole(),
                duration: self.next(),
                delay: self.next(),
            },
        }
    }

    /// One that may not be there.
    fn some_motion(&mut self) -> Option<Motion> {
        self.flag().then(|| self.motion())
    }

    /// A `Motions` of the library. `usual` is for parts without a motion, when there is none for all.
    pub fn motions(&mut self, usual: Motion) -> Motions {
        let all = self.some_motion().unwrap_or(usual);
        let mut part = || self.some_motion().unwrap_or(all);
        Motions {
            place: part(),
            size: part(),
            color: part(),
            opacity: part(),
        }
    }

    /// The motion for what doesn't say its own, and a `Transition` of the library.
    pub fn transition(&mut self) -> Transition {
        let usual = self.motion();
        let opacity = self.next();
        let [offset_x, offset_x_part] = [self.next(), self.next()];
        let [offset_y, offset_y_part] = [self.next(), self.next()];
        Transition {
            opacity,
            offset_x,
            offset_y,
            offset_x_part,
            offset_y_part,
            scale: self.next(),
            rotate: self.next(),
            collapse: self.flag(),
            motion: match self.flag() {
                true => self.motions(usual),
                false => usual.into(),
            },
            delay: self.next(),
            repeats: match self.whole() {
                0 => Repeat::Once,
                1 => Repeat::Forever,
                _ => Repeat::BackAndForth,
            },
            with_parent: self.flag(),
        }
    }
}
