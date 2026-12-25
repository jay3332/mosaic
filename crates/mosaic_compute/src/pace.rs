//! How many items a card gets at once.
//!
//! A piece can't be interrupted, so its size has to be right before it starts. It follows from how long the pieces before took. Most cards say that
//! themselves. With the others there are only the moments at which somebody looked: work that is done now ended at some time since the last look, and
//! the next one began then. That gives two times, and the right one is between them. Taking a time that is too short would make the next piece too long.

/// How long one piece of the work should take, in nanoseconds. A card can't be interrupted, and also paints the screen, and the
/// processor has other things to do between two pieces.
pub(crate) const PIECE: f64 = 6_000_000.0;
/// How long to look at the first items before anything is decided. A card needs a good part of a shorter time only to start.
pub(crate) const GLANCE: f64 = 300_000.0;
/// What a piece may take if it isn't clear how long that is.
const MOST: f64 = 4.0 * PIECE;

/// What is known about the time that a card needs for an item of a kernel, in nanoseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Pace {
    /// It is between these two. They are the same if the card says it.
    least: f64,
    most: f64,
    /// What the most expensive pieces took, in this run of the kernel and in the one before: in a picture, some rows may take a hundred times as
    /// long as others.
    peaks: [f64; 2],
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            least: 0.0,
            most: f64::INFINITY,
            peaks: [0.0; 2],
        }
    }
}

impl Pace {
    /// The kernel starts with other lists.
    pub fn again(self) -> Self {
        Self {
            peaks: [0.0, self.peaks[0]],
            ..self
        }
    }

    /// The card took a time between these two for so many items.
    pub fn learn(&mut self, items: usize, least: f64, most: f64) {
        let [first, last] = [least, most].map(|time| time / items as f64);
        // What was known before still holds if it fits. Something else may have kept the card busy, so the least time has to be seen again and again.
        let known = (first.max(self.least * 0.9), last.min(self.most));
        (self.least, self.most) = if known.0 <= known.1 {
            known
        } else {
            (first, last)
        };
        if least > GLANCE {
            self.peaks[0] = self.peaks[0].max(first);
        }
    }

    /// How many items take as long as `wish`. None if nothing is known.
    pub fn items(&self, wish: f64) -> usize {
        let most = self.most.max(self.peaks[0]).max(self.peaks[1]);
        (wish / self.least).min(MOST / most) as usize
    }
}

/// When a card was looked at that doesn't say how long it works. It does one piece after the other.
#[derive(Default)]
pub(crate) struct Looks {
    /// The first piece that isn't done hadn't begun then, and it had begun then.
    before: f64,
    after: f64,
    /// It wasn't done then.
    last: f64,
}

impl Looks {
    /// A piece starts now, and nothing else is on its way.
    pub fn start(&mut self, now: f64) {
        *self = Self {
            before: now,
            after: now,
            last: now,
        };
    }

    /// The first pieces were seen to be done, which wasn't so at the last look: how long all of these took together, at least and at most. The
    /// piece after them was started at `next`.
    pub fn done(&mut self, now: f64, next: f64) -> (f64, f64) {
        let times = ((self.last - self.after).max(0.0), now - self.before);
        self.before = next.max(self.last);
        self.after = now;
        times
    }

    /// The first piece wasn't done at `now`.
    pub fn not_done(&mut self, now: f64) {
        self.last = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card that says how long it worked.
    #[test]
    fn a_time_gives_a_size() {
        let mut pace = Pace::default();
        assert_eq!(pace.items(PIECE), 0);
        pace.learn(1000, 1e6, 1e6);
        assert_eq!(pace.items(PIECE), 6000);
        // The last piece counts, in both directions.
        pace.learn(1000, 2e6, 2e6);
        assert_eq!(pace.items(PIECE), 3000);
        pace.learn(1000, 1e6, 1e6);
        assert_eq!(pace.items(PIECE), 6000);
    }

    /// Cheap items don't make a piece so large that it takes too long if expensive ones come, which were there the last time.
    #[test]
    fn expensive_items_are_remembered() {
        let mut pace = Pace::default();
        pace.learn(1000, 5e6, 5e6);
        for _ in 0..2 {
            pace.learn(100_000, 1e6, 1e6);
            assert_eq!(pace.items(PIECE), 4800);
            pace = pace.again();
        }
        assert_eq!(pace.items(PIECE), 600_000);
    }

    /// Two pieces that are done at the same look: neither took nearly no time.
    #[test]
    fn what_is_seen_together_is_measured_together() {
        let mut looks = Looks::default();
        looks.start(100.0);
        assert_eq!(looks.done(1100.0, 0.0), (0.0, 1000.0));
        // One look says nothing, one finds the first piece done, and one the second.
        looks.start(2000.0);
        looks.not_done(3000.0);
        assert_eq!(looks.done(3500.0, 2100.0), (1000.0, 1500.0));
        looks.not_done(3400.0);
        looks.not_done(5000.0);
        // The second piece may have begun right after the look that saw the first one at work.
        assert_eq!(looks.done(6000.0, 0.0), (1500.0, 3000.0));
    }

    /// Looks that are far from each other say little, but nothing that was known is lost.
    #[test]
    fn looks_give_two_limits() {
        let mut pace = Pace::default();
        // Not longer than 10 ms.
        pace.learn(1000, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 2400);
        pace.learn(2000, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 4800);
        pace.learn(1000, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 4800);
        // Not shorter than 6 ms.
        pace.learn(4000, 6e6, 16e6);
        assert_eq!(pace.items(PIECE), 4000);
        // Something else was before: that is forgotten if nothing says it again.
        pace.learn(4000, 0.0, 16e6);
        assert_eq!(pace.items(PIECE), 4444);
        // Now the items are other ones.
        pace.learn(1000, 0.0, 1e6);
        assert_eq!(pace.items(PIECE), 16_000);
    }
}
