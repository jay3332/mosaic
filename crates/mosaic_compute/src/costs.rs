//! What kernels cost here and there, which is measured while they run, and where they run because of that.
//!
//! Two things can go wrong. A computer is busy with other things now and then, and a kernel seems to take much longer than it does. So nothing is known
//! after one measurement. And only the place that is used is measured, so that a wrong cost of the other one would stay forever. So the other place gets a
//! try now and then. That may be for nothing, just as preparing a kernel for a card may be. So it waits until the other place could have saved as much.
//! Then a program never loses more with a card than the card could have saved.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::pace::{GLANCE, PIECE};
use crate::processor::WORTH_THREADS;

/// Bringing words to a card or back costs about this much, in nanoseconds per word. It is a copy in memory on some computers and goes
/// through a bus on others, which is about as fast.
const COPY: f64 = 0.4;
/// Starting threads and waiting for them, in nanoseconds.
const START: f64 = 60_000.0;
/// The longest that it took to find a card and to prepare a kernel for it, in nanoseconds. If the driver has kept the kernel, it takes 2 to 3 ms.
pub(crate) const PREPARING: f64 = 30_000_000.0;
/// What a try of the other place costs at most, in nanoseconds: after two pieces it is clear how fast a card is.
const TRY: f64 = 2.0 * PIECE;
/// Each time that a try was for nothing, or showed what was known, the next one has to wait twice as long, but not longer after so many. Then tries take
/// at most a 64th of what the other place could have saved.
const SURE: u32 = 6;

/// A time that is measured again and again, in nanoseconds.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Time {
    /// What is known, or 0 after fewer than two measurements.
    pub known: f64,
    /// The last measurement.
    pub last: f64,
}

impl Time {
    pub fn new(known: f64) -> Self {
        Self { known, last: known }
    }

    /// Something else may have made a measurement too long, but hardly two in a row. So the least of the last two counts, which this gives.
    pub fn learn(&mut self, now: f64) -> f64 {
        if !now.is_finite() || now <= 0.0 {
            return 0.0;
        }
        let least = now.min(std::mem::replace(&mut self.last, now));
        learn(&mut self.known, least);
        least
    }

    /// It is clear that it isn't longer than this.
    pub fn at_most(&mut self, most: f64) {
        self.known = self.known.min(most);
        self.last = self.last.min(most);
    }

    /// What is known, or the only measurement: that is better than none, but may be much too long.
    pub fn guess(&self) -> f64 {
        if self.known > 0.0 {
            self.known
        } else {
            self.last
        }
    }
}

/// What is known about a kernel, for each item. All of it is 0 as long as nobody knows.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Cost {
    /// On one thread.
    pub one: Time,
    /// On all threads.
    pub many: Time,
    /// On the card, besides the time that it works however few items there are.
    pub card: Time,
    /// Items and their nanoseconds on one thread and on all, as long as these are too few for a measurement.
    seen: [(f64, f64); 2],
    /// How many nanoseconds the card could have saved at most since it was tried, and the processor since it was looked at.
    pub saved: [f64; 2],
    /// How many of these were for nothing or showed what was known.
    tries: u32,
}

/// Puts a new measurement into an old one. Computers are sometimes busy with other things, so that something seems to take longer than it
/// does, but never shorter. So better results count at once, and worse ones slowly.
fn learn(known: &mut f64, now: f64) {
    if !now.is_finite() || now <= 0.0 {
        return;
    }
    *known = if *known == 0.0 || now < *known {
        now
    } else {
        *known + (now - *known).min(*known) / 8.0
    };
}

/// Where the arguments are, in words.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Load {
    pub items: usize,
    /// Words to bring to the card, and back from there: of the result, if somebody will want to have it here.
    pub to_card: usize,
    pub from_card: usize,
    /// Words that have to come from the card for the processor.
    pub to_processor: usize,
}

/// Where a list is computed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Choice {
    /// Here, where the card could save so many nanoseconds at most. They belong into [`Cost::saved`] when the list is done.
    Here(f64),
    /// On the card, until what is left takes longer there than this, which is what the processor needs for everything.
    Card(f64),
}

impl Cost {
    /// What was known when the program ran before, or 0 for what wasn't. That may have been long ago, so it counts like one measurement.
    pub fn remembered(one: f64, many: f64, card: f64) -> Self {
        let [one, many, card] = [one, many, card].map(Time::new);
        Self {
            one,
            many,
            card,
            tries: if card.known > 0.0 { SURE / 2 } else { 0 },
            ..Self::default()
        }
    }

    /// How long the processor takes, in nanoseconds.
    pub fn processor(&self, items: usize, threads: usize) -> f64 {
        let items = items as f64;
        let one = items * self.one.known;
        if threads < 2 || one < WORTH_THREADS {
            return one;
        }
        START + items * self.on_all(threads)
    }

    /// How long a piece should take on so many threads. Nothing is done before one item is.
    pub fn piece(&self, items: usize, threads: usize) -> f64 {
        if threads > 1 {
            self.one.known.max(items as f64 * self.on_all(threads))
        } else {
            items as f64 * self.one.known
        }
    }

    /// Whether it was measured how long the processor takes for so many items, where it computes them: on one thread or on all.
    pub fn is_measured(&self, items: usize, threads: usize) -> bool {
        let one = self.one.known;
        let is_short = one * (items as f64) < WORTH_THREADS;
        one > 0.0 && (self.many.known > 0.0 || threads < 2 || is_short)
    }

    /// Nanoseconds for each item on all threads. If nobody knows, the best that is possible, so that it gets known.
    pub fn on_all(&self, threads: usize) -> f64 {
        if self.many.known == 0.0 {
            self.one.known / threads as f64
        } else {
            self.many.known
        }
    }

    /// The processor needed a time for some items. Short times are added up, because many clocks are too coarse for them.
    pub fn here(&mut self, items: usize, threads: usize, time: f64) {
        let (which, start) = if threads > 1 { (1, START) } else { (0, 0.0) };
        let seen = &mut self.seen[which];
        seen.0 += items as f64;
        seen.1 += (time - start).max(time / 2.0);
        if seen.1 < GLANCE / 2.0 {
            return;
        }
        let each = seen.1 / seen.0;
        *seen = (0.0, 0.0);
        if threads == 1 {
            self.one.learn(each);
            return;
        }
        self.many.learn(each);
        if self.one.known > 0.0 && self.many.known > 0.0 {
            // On all threads nobody measures what one takes, but it is between these two.
            let most = self.many.known * threads as f64;
            self.one.known = self.one.known.clamp(self.many.known, most);
        }
    }

    /// The card needed a time between these two for each item.
    pub fn there(&mut self, least: f64, most: f64) {
        // What is between them is as good as what was known.
        self.card.learn(self.card.guess().max(least).min(most));
    }

    /// Where a list is computed, for which the processor needs a time if its arguments are here. `latency` is the shortest way to the card and back,
    /// `start` the time that it works however few items there are, and `preparing` how long it takes until it has the kernel, or 0 if it has it.
    pub fn choose(
        &mut self,
        load: &Load,
        processor: f64,
        latency: f64,
        start: Time,
        preparing: f64,
    ) -> Choice {
        let back = if load.to_processor > 0 { latency } else { 0.0 };
        let here = processor + back + load.to_processor as f64 * COPY;
        // The result only starts on its way when it is clear that no item stopped.
        let back = if load.from_card > 0 { latency } else { 0.0 };
        let ways = back + (load.to_card + load.from_card) as f64 * COPY;
        // At best the items take the card no time beyond the least that it needs.
        let saves = here - latency.max(start.known) - ways;
        if saves <= 0.0 {
            return Choice::Here(0.0);
        }
        let (each, least) = (self.card.guess(), start.guess());
        let there = latency.max(least) + ways + load.items as f64 * each;
        // A card that has the kernel has shown how fast it is, even if that was too fast to be measured.
        let is_known = each > 0.0 || preparing == 0.0;
        let loss = if is_known {
            (there - here).min(TRY)
        } else {
            TRY
        };
        // The more often something was confirmed, the longer it takes until the next try.
        let times = f64::from(1u32 << self.tries.min(SURE));
        if loss <= 0.0 && preparing == 0.0 {
            if load.to_processor == 0 && self.saved[1] >= times * TRY {
                // The first items of this list show again what the processor needs, which takes a small part of a millisecond.
                (self.one, self.many, self.seen) =
                    (Time::default(), Time::default(), [(0.0, 0.0); 2]);
                (self.saved[1], self.tries) = (0.0, self.tries + 1);
                return Choice::Here(0.0);
            }
            // At best the processor would have needed no time.
            self.saved[1] += there;
            return Choice::Card(here);
        }
        let price = if loss <= 0.0 {
            preparing
        } else {
            times * (preparing + loss)
        };
        if self.saved[0] + saves < price {
            return Choice::Here(saves);
        }
        self.saved[0] = 0.0;
        self.tries += u32::from(loss > 0.0);
        Choice::Card(here)
    }
}

/// Costs of kernels on this computer, by the numbers that stand for them.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Costs(Vec<(u64, Cost)>);

/// How many kernels are remembered.
const MOST: usize = 1000;

impl Costs {
    pub fn get(&self, key: u64) -> Cost {
        let found = self.0.iter().find(|(k, _)| *k == key);
        found.map_or_else(Cost::default, |(_, cost)| *cost)
    }

    pub fn set(&mut self, key: u64, cost: Cost) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, old)) => *old = cost,
            None => {
                if self.0.len() == MOST {
                    self.0.remove(0);
                }
                self.0.push((key, cost));
            }
        }
    }

    /// Reads what [`write`](Self::write) gave. Lines that make no sense are left out.
    pub fn read(text: &str) -> Self {
        let mut all = Self::default();
        for line in text.lines().take(MOST) {
            let mut parts = line.split(' ');
            let Some(key) = parts
                .next()
                .and_then(|key| u64::from_str_radix(key, 16).ok())
            else {
                continue;
            };
            // Whole picoseconds.
            let numbers: Vec<f64> = parts
                .filter_map(|part| part.parse::<u64>().ok())
                .map(|part| part as f64 / 1000.0)
                .collect();
            if let [one, many, card] = numbers[..] {
                all.set(key, Cost::remembered(one, many, card));
            }
        }
        all
    }

    /// Without those of kernels that only have a number for now.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (key, cost) in self.0.iter().filter(|(key, _)| *key < FOR_NOW) {
            out.push_str(&hex(*key));
            for part in [cost.one, cost.many, cost.card].map(|time| time.known) {
                out.push(' ');
                // 0 means that it isn't known, so what is known is at least 1.
                let least = u64::from(part > 0.0);
                out.push_str(&((part * 1000.0).round() as u64).max(least).to_string());
            }
            out.push('\n');
        }
        out
    }
}

fn hex(mut value: u64) -> String {
    let mut out = String::new();
    for _ in 0..16 {
        value = value.rotate_left(4);
        out.push(char::from_digit((value & 15) as u32, 16).unwrap_or('0'));
    }
    out
}

/// From here on, numbers stand for kernels only until the program ends.
const FOR_NOW: u64 = u64::MAX - u32::MAX as u64;

/// A number for a kernel without any text: nothing tells it from others, and nobody will know it again when the program runs the next time.
pub(crate) fn key_for_now() -> u64 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    FOR_NOW + u64::from(NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A number that stands for some texts and words. It is the same in every run.
pub(crate) fn key(texts: &[&str], words: &[u32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let texts = texts.iter().flat_map(|text| text.bytes().chain([0]));
    for part in texts.map(u32::from).chain(words.iter().copied()) {
        hash = (hash ^ u64::from(part)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_survive_a_text() {
        let mut costs = Costs::default();
        let cost = Cost::remembered(12.5, 1.25, 0.031);
        costs.set(key(&["a", "b"], &[]), cost);
        costs.set(7, Cost::default());
        let read = Costs::read(&costs.write());
        assert_eq!(read.write(), costs.write());
        let read = read.get(key(&["a", "b"], &[]));
        let known = [read.one, read.many, read.card].map(|time| time.known);
        assert_eq!(known, [12.5, 1.25, 0.031]);
        assert_ne!(key(&["a", "b"], &[]), key(&["ab", ""], &[]));
        assert_ne!(key(&["a"], &[1]), key(&["a"], &[2]));
        // What takes hardly any time is still known.
        costs.set(
            8,
            Cost {
                card: Time::new(0.0001),
                ..cost
            },
        );
        assert_eq!(Costs::read(&costs.write()).get(8).card.known, 0.001);
        let odd = "nonsense\n0000000000000009 1 2\n00000000000000a0 1000 -5 3\n0000000000000008 1000 2000 3000";
        let read = Costs::read(odd);
        assert_eq!(read.0.len(), 1);
        assert_eq!(read.get(8).card.known, 3.0);
        for i in 0..2000 {
            costs.set(i, cost);
        }
        assert_eq!(costs.0.len(), MOST);
    }

    /// Numbers that are read and written again and again stay the same.
    #[test]
    fn a_text_stays_as_it_is() {
        for picoseconds in (2_053_000..2_054_000).chain(0..1000) {
            let text = format!("0000000000000007 {picoseconds} 0 1000\n");
            assert_eq!(Costs::read(&text).write(), text);
        }
    }

    /// Where a list is computed if all costs are known for good.
    fn is_for_card(cost: Cost, load: &Load, latency: f64, threads: usize) -> bool {
        let mut cost = Cost {
            tries: SURE,
            ..cost
        };
        let time = cost.processor(load.items, threads);
        let choice = cost.choose(load, time, latency, Time::default(), 0.0);
        matches!(choice, Choice::Card(_))
    }

    #[test]
    fn long_lists_are_for_the_card() {
        let cost = Cost::remembered(100.0, 12.0, 1.0);
        let sent = |items: usize| {
            let load = Load {
                items,
                to_card: items,
                from_card: items,
                to_processor: 0,
            };
            is_for_card(cost, &load, 200_000.0, 8)
        };
        assert!(!sent(1000) && sent(1_000_000));
        let least = (1..1_000_000).find(|n| sent(*n)).unwrap();
        assert!((least..least + 1000).all(sent));
        // What is there already stays there earlier.
        let there = Load {
            items: least / 2,
            to_processor: least / 2,
            ..Load::default()
        };
        assert!(!sent(least / 2) && is_for_card(cost, &there, 200_000.0, 8));
    }

    /// A kernel, how many lists it has, what is known about it (nanoseconds per item on one thread, on all, and on the card), and
    /// microseconds for so many items: on the processor; on the card, with sending the lists and reading the result; reading a list; on the
    /// card if everything stays there. These are middles of ten runs of the example `speed`, with OpenGL, an RTX PRO 6000 Blackwell that
    /// answers after 10.5 µs, and 12 threads of a Xeon w5-2465X. A card with little to do sleeps: it keeps a low clock and a slow bus.
    type Measured = (&'static str, usize, [f64; 3], [[f64; ITEMS.len()]; 4]);

    const ITEMS: [usize; 10] = [
        2_000, 5_000, 10_000, 20_000, 50_000, 100_000, 200_000, 500_000, 1_000_000, 10_000_000,
    ];

    #[rustfmt::skip]
    const MEASURED: [Measured; 8] = [
        ("add, awake", 1, [0.405, 0.251, 0.012], [
            [2.9, 5.5, 10.5, 19.5, 47.5, 79.9, 193.0, 486.0, 1770.0, 24000.0],
            [43.2, 44.9, 48.0, 54.4, 83.0, 103.0, 211.0, 492.0, 2450.0, 59400.0],
            [23.4, 24.6, 26.8, 31.2, 51.2, 62.9, 142.0, 336.0, 2080.0, 55800.0],
            [17.9, 17.7, 17.5, 17.9, 18.5, 19.2, 20.4, 23.2, 28.1, 140.0],
        ]),
        ("blur, awake", 2, [5.955, 1.573, 0.013], [
            [13.3, 33.1, 65.8, 126.0, 327.0, 581.0, 648.0, 1180.0, 3500.0, 39300.0],
            [47.6, 50.6, 55.2, 66.4, 126.0, 181.0, 299.0, 733.0, 2760.0, 58000.0],
            [24.0, 25.5, 29.1, 36.0, 53.1, 82.9, 164.0, 362.0, 2180.0, 51300.0],
            [19.2, 19.1, 19.2, 19.2, 20.1, 20.6, 24.8, 26.5, 34.1, 152.0],
        ]),
        ("hash, awake", 1, [5.821, 1.296, 0.012], [
            [13.4, 32.6, 64.2, 128.0, 325.0, 1400.0, 607.0, 1190.0, 2000.0, 35100.0],
            [43.9, 45.7, 48.6, 58.6, 86.3, 187.0, 290.0, 585.0, 1500.0, 57900.0],
            [23.4, 25.3, 26.8, 31.7, 53.7, 87.1, 162.0, 330.0, 920.0, 54300.0],
            [18.2, 17.9, 17.7, 18.2, 19.3, 20.3, 24.5, 27.3, 30.0, 142.0],
        ]),
        ("rounds, awake", 1, [168.211, 41.284, 0.041], [
            [339.0, 459.0, 483.0, 762.0, 1670.0, 3300.0, 6430.0, 16900.0, 29500.0, 342_000.0],
            [44.7, 108.0, 82.3, 75.4, 110.0, 149.0, 276.0, 611.0, 1340.0, 59800.0],
            [23.1, 31.9, 31.2, 35.8, 55.0, 74.2, 161.0, 333.0, 735.0, 55700.0],
            [19.5, 20.5, 20.0, 20.2, 23.0, 26.3, 28.1, 43.9, 58.4, 430.0],
        ]),
        ("add, asleep", 1, [0.397, 0.191, 0.065], [
            [2.2, 5.6, 10.1, 19.3, 41.8, 91.8, 162.0, 468.0, 1180.0, 28900.0],
            [57.9, 71.9, 84.7, 120.0, 215.0, 479.0, 791.0, 1870.0, 3720.0, 72100.0],
            [30.3, 37.2, 42.4, 58.6, 108.0, 178.0, 341.0, 854.0, 1710.0, 56200.0],
            [27.3, 28.4, 29.6, 32.0, 31.9, 27.6, 32.0, 32.0, 67.1, 682.0],
        ]),
        ("blur, asleep", 2, [7.031, 1.677, 0.178], [
            [13.4, 33.7, 65.8, 126.0, 326.0, 604.0, 640.0, 1440.0, 3770.0, 40700.0],
            [63.2, 80.3, 105.0, 160.0, 414.0, 700.0, 1300.0, 2590.0, 6460.0, 88400.0],
            [31.5, 36.3, 44.1, 64.9, 119.0, 214.0, 376.0, 853.0, 1740.0, 56300.0],
            [27.0, 29.2, 30.3, 31.4, 32.4, 31.3, 32.1, 36.7, 43.1, 1810.0],
        ]),
        ("hash, asleep", 1, [5.811, 1.472, 0.065], [
            [15.8, 37.3, 73.8, 146.0, 363.0, 1300.0, 580.0, 1570.0, 2250.0, 34900.0],
            [62.5, 72.5, 90.2, 130.0, 378.0, 753.0, 994.0, 1960.0, 4600.0, 73600.0],
            [31.1, 37.8, 43.3, 59.4, 118.0, 197.0, 377.0, 856.0, 1760.0, 55700.0],
            [29.1, 28.6, 32.5, 34.9, 34.3, 30.4, 31.4, 35.8, 41.0, 676.0],
        ]),
        ("rounds, asleep", 1, [168.336, 26.084, 0.071], [
            [339.0, 644.0, 513.0, 731.0, 1600.0, 3180.0, 6510.0, 16000.0, 31200.0, 342_000.0],
            [203.0, 344.0, 302.0, 376.0, 496.0, 780.0, 1090.0, 2350.0, 5220.0, 70700.0],
            [33.7, 43.6, 50.5, 65.4, 116.0, 198.0, 376.0, 830.0, 1750.0, 54300.0],
            [28.4, 30.1, 31.0, 33.6, 35.6, 34.2, 40.4, 47.9, 70.0, 738.0],
        ]),
    ];

    /// In everything that was measured, the choice is at most about twice as slow as the best one, once the costs are known.
    #[test]
    fn the_choice_is_never_far_from_the_best() {
        let mut worst = (0.0, String::new());
        for (name, lists, [one, many, card], [processor, both, reading, stays]) in MEASURED {
            for (i, items) in ITEMS.into_iter().enumerate() {
                let sent = Load {
                    items,
                    to_card: lists * items,
                    from_card: items,
                    to_processor: 0,
                };
                let there = Load {
                    items,
                    to_processor: lists * items,
                    ..Load::default()
                };
                let read = processor[i] + lists as f64 * reading[i];
                let choices = [(sent, processor[i], both[i]), (there, read, stays[i])];
                let cost = Cost::remembered(one, many, card);
                let is_small = cost.processor(items, 12) < WORTH_THREADS / 2.0;
                for (load, on_processor, on_card) in &choices {
                    if is_small && load.to_processor == 0 {
                        // Nobody asks for so little if it is here.
                        continue;
                    }
                    let is_there = is_for_card(cost, load, 10_500.0, 12);
                    let time = if is_there { on_card } else { on_processor };
                    let times = time / on_card.min(*on_processor);
                    if times > worst.0 {
                        worst = (times, format!("{name}, {cost:?}, {load:?}"));
                    }
                }
            }
        }
        assert!(worst.0 < 2.5, "{worst:?}");
    }

    #[test]
    fn a_busy_moment_changes_little() {
        let mut known = 0.0;
        learn(&mut known, 10.0);
        learn(&mut known, 1000.0);
        assert_eq!(known, 11.25);
        learn(&mut known, 9.0);
        learn(&mut known, f64::NAN);
        assert_eq!(known, 9.0);
    }

    /// Whenever something else comes in between: nothing is known after one measurement, and later it changes nothing.
    #[test]
    fn one_pause_is_never_believed() {
        for pause in 0..200 {
            // Lists of 5000 items: 2 µs on one thread, and 100 µs on all.
            for (threads, time, each) in [(1, 2e3, 0.4), (12, START + 1e5, 20.0)] {
                let mut cost = Cost::default();
                for list in 0..200 {
                    let more = if list == pause { 5e6 } else { 0.0 };
                    cost.here(5000, threads, time + more);
                    let known = if threads == 1 { cost.one } else { cost.many }.known;
                    assert!(known == 0.0 || (known - each).abs() < 1e-9, "{known}");
                }
                let is_known = [cost.one, cost.many].map(|time| time.known > 0.0);
                assert_eq!(is_known, [threads == 1, threads > 1]);
            }
            let mut cost = Cost::default();
            for piece in 0..200 {
                let time = if piece == pause { 1000.0 } else { 1.0 };
                cost.there(time, time);
                assert!([0.0, 1.0].contains(&cost.card.known), "{:?}", cost.card);
                // What isn't sure isn't remembered.
                let is_known = Costs(vec![(1, cost)]).write().ends_with(" 1000\n");
                assert_eq!(is_known, piece > 0);
            }
        }
    }

    /// What was remembered is as good as one measurement: if it was too high, the next one corrects it.
    #[test]
    fn a_wrong_memory_is_corrected() {
        let read = || Costs::read("0000000000000001 500000 90000 70000\n").get(1);
        let mut cost = read();
        cost.here(1000, 1, 6e6);
        cost.here(10_000, 12, START + 10e6);
        cost.there(2.0, 2.0);
        let known = |cost: Cost| [cost.one, cost.many, cost.card].map(|time| time.known);
        assert_eq!(known(cost), [500.0, 90.0, 2.0]);
        cost = read();
        cost.here(100_000, 1, 600e3);
        cost.here(1_000_000, 12, START + 1e6);
        // A larger piece didn't take longer than the smallest.
        cost.there(0.0, 0.01);
        assert_eq!(known(cost), [6.0, 1.0, 0.01]);
    }

    /// A card gets a kernel when it could have saved what that costs. If it is slower, it gets it more and more rarely.
    #[test]
    fn tries_are_paid_for_and_get_rare() {
        let load = Load {
            items: 10_000,
            to_card: 10_000,
            from_card: 10_000,
            to_processor: 0,
        };
        // Milliseconds for a list there, if it takes one here.
        for there in [0.5, 1.2, 3.0, 50.0] {
            let mut cost = Cost::default();
            let mut tries = Vec::new();
            for list in 0..100_000 {
                let (start, preparing) = if tries.is_empty() {
                    (Time::default(), PREPARING)
                } else {
                    (Time::new(5e3), 0.0)
                };
                cost.one = Time::new(100.0);
                match cost.choose(&load, 1e6, 1e4, start, preparing) {
                    Choice::Card(limit) => {
                        assert_eq!(limit, 1e6);
                        tries.push(list);
                        cost.there(there * 100.0, there * 100.0);
                    }
                    Choice::Here(saves) => cost.saved[0] += saves,
                }
            }
            // Preparing and a try that fails are 42 ms.
            assert!((42..46).contains(&tries[0]), "{there}: {}", tries[0]);
            if there < 1.0 {
                // The processor is looked at now and then.
                let looks = 100_000 - tries[0] - tries.len();
                assert!((60..80).contains(&looks), "{looks}");
                continue;
            }
            let lost = |tries: usize| tries as f64 * (there - 1.0).min(12.0);
            for (i, list) in tries.iter().enumerate().skip(1) {
                assert!(lost(i) < *list as f64, "{there}: {tries:?}");
            }
            // All of it together is less than two hundredths of what the card could have saved.
            assert!(lost(tries.len()) < 2000.0, "{there}: {tries:?}");
        }
    }
}
