//! How many items a card gets at once.
//!
//! A piece can't be interrupted, so its size has to be right before it starts. It follows from how long the pieces before took. Most cards say that
//! themselves. With the others there are only the moments at which somebody looked: work that is done now ended at some time since the last look, and
//! the next one began then. That gives two times, and the right one is between them. Taking a time that is too short would make the next piece too long.
//! If a program waits, both are the same, because it goes on as soon as the work is done.
//!
//! A card does many items at the same time, so some of them take as long as one. A larger piece never takes longer for each item than a smaller one did,
//! if the items are alike, but it may take a thousand times less.

use crate::costs::Time;

/// How long one piece of the work should take, in nanoseconds. A card can't be interrupted, and also paints the screen, and the
/// processor has other things to do between two pieces.
pub(crate) const PIECE: f64 = 6_000_000.0;
/// How long to look at the first items before anything is decided. A card needs a good part of a shorter time only to start.
pub(crate) const GLANCE: f64 = 300_000.0;
/// What a piece may take if it isn't clear how long that is.
const MOST: f64 = 4.0 * PIECE;

/// What is known about the time that a card needs for a kernel, in nanoseconds.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Pace {
    /// How many items the last piece had, and how long it took for each of them. That is between these two, which are the same if the card says it.
    items: usize,
    least: f64,
    most: f64,
    /// How long the smallest piece took that there can be. A piece takes as long as its longest item, so others don't take much less.
    floor: f64,
    /// The same for deciding where a list goes, where a busy moment of the card must change little. It is between these two.
    pub start: Time,
    pub limit: Time,
    /// The numbers that all items of the last list got.
    same: Vec<u32>,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            items: 0,
            least: 0.0,
            most: f64::INFINITY,
            floor: 0.0,
            start: Time::default(),
            limit: Time::default(),
            same: Vec::new(),
        }
    }
}

impl Pace {
    /// All items of the next list get these numbers. One of them may say how often something is done for each item. So where they have grown, pieces
    /// have fewer items by as much, until the card has shown how long they take.
    pub fn next(&mut self, same: Vec<u32>) {
        for (old, new) in self.same.iter().zip(&same) {
            let [old, new] = [old, new].map(|word| f64::from((*word as i32).unsigned_abs()));
            // From 0 to a very large one: that is a number with a point.
            if old > 0.0 || new < 8_388_608.0 {
                let times = (new / old.max(1.0)).max(1.0);
                self.least *= times;
                self.most *= times;
            }
        }
        self.same = same;
    }

    /// The card took a time between these two for so many items. It can't do fewer at once if `is_smallest`.
    pub fn learn(&mut self, items: usize, is_smallest: bool, least: f64, most: f64) {
        if is_smallest {
            if least > 0.0 {
                // Looks that say less exactly how long it took don't speak against what was seen before.
                self.floor = self.start.learn(least.max(self.start.last.min(most)));
            }
            self.limit.learn(most);
        }
        self.floor = self.floor.min(most);
        self.start.at_most(most);
        self.limit.at_most(most);
        if self.start.known == 0.0 {
            // The only measurement that says at least how long may be the one that took too long.
            self.start.at_most(self.limit.guess());
        }
        let [first, last] = [least, most].map(|time| time / items as f64);
        // What was known before still holds if it fits. But a larger piece may have taken less for each item, and something else may have kept the card
        // busy, so the least time has to be seen again and again.
        let before = self.least * (self.items as f64 / items as f64).min(1.0) * 0.9;
        let known = (first.max(before), last.min(self.most));
        (self.least, self.most) = if known.0 <= known.1 {
            known
        } else {
            (first, last)
        };
        self.items = items;
    }

    /// The same for what was left at the end of a list. If that didn't take longer than a larger piece before, its items aren't more expensive: the card
    /// does so many at once. Otherwise the next list would begin with pieces that are too small, and end like this one.
    pub fn learn_last(&mut self, items: usize, is_smallest: bool, least: f64, most: f64) {
        let before = (self.items, self.least, self.most);
        self.learn(items, is_smallest, least, most);
        if items < before.0 && most <= before.2 * before.0 as f64 {
            (self.items, self.least, self.most) = before;
        }
    }

    /// How many items take as long as `wish`. None if nothing is known.
    pub fn items(&self, wish: f64) -> usize {
        // Fewer items don't help if each takes longer than that. More may cost nothing.
        let wish = wish.max(1.5 * self.floor);
        (wish / self.least).min(MOST.max(wish) / self.most) as usize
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

    /// The first piece wasn't done at `now`, or only just then.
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
        pace.learn(1000, false, 1e6, 1e6);
        assert_eq!(pace.items(PIECE), 6000);
        // The last piece counts, in both directions.
        pace.learn(1000, false, 2e6, 2e6);
        assert_eq!(pace.items(PIECE), 3000);
        pace.learn(1000, false, 1e6, 1e6);
        assert_eq!(pace.items(PIECE), 6000);
    }

    /// Items that take longer than a piece should: as many as the card does at the same time, and not fewer and fewer.
    #[test]
    fn long_items_go_together() {
        let mut pace = Pace::default();
        pace.learn(64, true, 10e6, 10e6);
        pace.learn(64, true, 10e6, 10e6);
        assert_eq!(pace.items(PIECE), 96);
        pace.learn(96, false, 10e6, 10e6);
        assert_eq!(pace.items(PIECE), 144);
        // That was too much.
        pace.learn(144, false, 20e6, 20e6);
        assert_eq!(pace.items(PIECE), 108);
        // The next items are short ones.
        pace.learn(108, false, 1e6, 1e6);
        assert_eq!(pace.items(PIECE), 648);
    }

    /// A count that grows may make every item longer. The sign and numbers with a point say nothing.
    #[test]
    fn larger_numbers_give_shorter_pieces() {
        let mut pace = Pace::default();
        for (count, point, length, items) in [
            (10, 0.0_f32, 5, 6000),
            (20, 1.5, 5, 3000),
            (-20, 1.5, 5, 6000),
            (20, 0.0, 50, 600),
            (1, -1.5, 5, 6000),
            (3, -1.5, 20, 500),
        ] {
            pace.learn(1000, false, 1e6, 1e6);
            assert_eq!(pace.items(PIECE), 6000);
            pace.next(vec![count as u32, point.to_bits(), length]);
            assert_eq!(pace.items(PIECE), items, "{count}, {point}, {length}");
        }
        // The other sign is hardly another number.
        pace.learn(1000, false, 1e6, 1e6);
        pace.next(vec![3, 1.5_f32.to_bits(), 20]);
        pace.next(vec![3, (-1.5_f32).to_bits(), 20]);
        assert!(pace.items(PIECE) > 5900);
    }

    /// What decisions need is the time of the shortest work, and a busy moment of the card changes it little.
    #[test]
    fn a_busy_moment_changes_little() {
        let mut pace = Pace::default();
        pace.learn(64, true, 4e3, 4e3);
        pace.learn(64, true, 2e6, 2e6);
        assert_eq!((pace.start.known, pace.floor), (4e3, 4e3));
        // Twice is no accident.
        pace.learn(64, true, 2e6, 2e6);
        assert_eq!((pace.start.known, pace.floor), (4.5e3, 2e6));
        pace.learn(1000, false, 4e3, 4e3);
        assert_eq!((pace.start.known, pace.floor), (4e3, 4e3));
        // Nobody knows more than that it was no longer.
        pace = Pace::default();
        pace.learn(64, true, 0.0, 16e6);
        assert_eq!((pace.start, pace.limit.guess()), (Time::default(), 16e6));
        pace.learn(1000, false, 0.0, 9e6);
        assert_eq!((pace.start, pace.limit.guess()), (Time::default(), 9e6));
        // Four looks were in the first piece and two in the second, which may have taken as long.
        pace = Pace::default();
        pace.learn(64, true, 8e6, 12e6);
        pace.learn(64, true, 4e6, 12e6);
        assert_eq!((pace.start.known, pace.floor), (8e6, 8e6));
        assert_eq!(pace.items(PIECE), 106);
        pace.learn(64, true, 4e6, 6e6);
        assert_eq!(pace.floor, 6e6);
        // Something else came between the looks at one of two pieces, and the other one shows that it was too long.
        pace = Pace::default();
        pace.learn(64, true, 0.0, 7e3);
        pace.learn(64, true, 5e6, 5e6);
        assert_eq!((pace.start.guess(), pace.limit.known), (7e3, 7e3));
    }

    /// Whoever waits knows when each piece was done, and so how long it took.
    #[test]
    fn waiting_gives_one_time() {
        let mut looks = Looks::default();
        looks.start(100.0);
        looks.not_done(150.0);
        looks.not_done(1100.0);
        assert_eq!(looks.done(1100.0, 120.0), (1000.0, 1000.0));
        looks.not_done(1200.0);
        looks.not_done(1500.0);
        assert_eq!(looks.done(1500.0, 1210.0), (400.0, 400.0));
        // This one was done before somebody asked.
        assert_eq!(looks.done(1800.0, 0.0), (0.0, 300.0));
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

    /// The short end of a list takes as long as a larger piece, if the card does both at once.
    #[test]
    fn the_end_of_a_list_says_little() {
        let mut pace = Pace::default();
        pace.learn_last(100, false, 4e5, 4e5);
        assert_eq!(pace.items(PIECE), 1500);
        pace.learn(400, false, 4e5, 4e5);
        pace.learn_last(100, false, 4e5, 4e5);
        assert_eq!(pace.items(PIECE), 6000);
        // These items do take longer.
        pace.learn_last(100, false, 8e5, 8e5);
        assert_eq!(pace.items(PIECE), 750);
    }

    /// Looks that are far from each other say little, but nothing that was known is lost.
    #[test]
    fn looks_give_two_limits() {
        let mut pace = Pace::default();
        // Not longer than 10 ms.
        pace.learn(1000, false, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 2400);
        pace.learn(2000, false, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 4800);
        pace.learn(1000, false, 0.0, 10e6);
        assert_eq!(pace.items(PIECE), 4800);
        // Not shorter than 6 ms.
        pace.learn(4000, false, 6e6, 16e6);
        assert_eq!(pace.items(PIECE), 4000);
        // Something else was before: that is forgotten if nothing says it again.
        pace.learn(4000, false, 0.0, 16e6);
        assert_eq!(pace.items(PIECE), 4444);
        // Now the items are other ones.
        pace.learn(1000, false, 0.0, 1e6);
        assert_eq!(pace.items(PIECE), 24_000);
    }

    /// A small piece that takes at least so long says nothing about each item of a larger one.
    #[test]
    fn a_few_items_take_as_long_as_one() {
        let mut pace = Pace::default();
        pace.learn(64, true, 1e6, 2e6);
        assert_eq!(pace.items(PIECE), 384);
        pace.learn(384, false, 0.0, 2e6);
        assert_eq!(pace.items(PIECE), 2560);
        pace.learn(2560, false, 0.0, 2e6);
        assert_eq!(pace.items(PIECE), 18_962);
    }
}
