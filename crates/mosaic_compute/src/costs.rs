//! What kernels cost here and there, which is measured while they run.

use std::sync::atomic::{AtomicU32, Ordering};

/// Bringing words to a card or back costs about this much, in nanoseconds per word. It is a copy in memory on some computers and goes
/// through a bus on others, which is about as fast.
const COPY: f64 = 0.4;
/// Starting threads and waiting for them, in nanoseconds.
const START: f64 = 60_000.0;
/// What a card has to save each time to get a kernel for the first time, in nanoseconds. Preparing one takes 2 to 30 ms, but a card that
/// never gets it may be several times faster without anybody finding out.
const SAVED: f64 = 25_000.0;

/// What is known about a kernel. All of it is in nanoseconds per item, and 0 as long as it isn't known.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Cost {
    /// On one thread.
    pub one: f64,
    /// On all threads.
    pub many: f64,
    /// On the card, besides the time that it works however few items there are.
    pub card: f64,
}

/// Puts a new measurement into an old one. Computers are sometimes busy with other things, so that something seems to take longer than it
/// does, but never shorter. So better results count at once, and worse ones slowly.
pub(crate) fn learn(known: &mut f64, now: f64) {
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

impl Cost {
    /// How long the processor takes, in nanoseconds.
    pub fn processor(&self, items: usize, threads: usize) -> f64 {
        let items = items as f64;
        let one = items * self.one;
        if threads < 2 || one < crate::processor::WORTH_THREADS {
            return one;
        }
        one.min(START + items * self.on_all(threads))
    }

    /// Nanoseconds for each item on all threads. If nobody knows, the best that is possible.
    pub fn on_all(&self, threads: usize) -> f64 {
        if self.many == 0.0 {
            self.one / threads as f64
        } else {
            self.many
        }
    }

    /// How long a piece should take on so many threads. Nothing is done before one item is.
    pub fn piece(&self, items: usize, threads: usize) -> f64 {
        if threads > 1 {
            self.one.max(items as f64 * self.on_all(threads))
        } else {
            items as f64 * self.one
        }
    }

    /// Whether the card is faster. `latency` is its shortest way there and back, and `start` the time that it works however few items there are, or
    /// 0. If nothing is known about the card, it gets a chance as soon as it could be.
    pub fn is_for_card(&self, load: &Load, latency: f64, start: f64, threads: usize) -> bool {
        let back = if load.to_processor > 0 { latency } else { 0.0 };
        let here = self.processor(load.items, threads) + back + load.to_processor as f64 * COPY;
        // The result only starts on its way when it is clear that no item stopped.
        let back = if load.from_card > 0 { latency } else { 0.0 };
        // The way there and back leaves time for a little work.
        let there = latency.max(start) + back + (load.to_card + load.from_card) as f64 * COPY;
        if self.card == 0.0 && start == 0.0 {
            return here > there + SAVED;
        }
        there + load.items as f64 * self.card < here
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
                all.set(key, Cost { one, many, card });
            }
        }
        all
    }

    /// Without those of kernels that only have a number for now.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (key, cost) in self.0.iter().filter(|(key, _)| *key < FOR_NOW) {
            out.push_str(&hex(*key));
            for part in [cost.one, cost.many, cost.card] {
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

/// A number that stands for some texts. It is the same in every run.
pub(crate) fn key(texts: &[&str]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for text in texts {
        for byte in text.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_survive_a_text() {
        let mut costs = Costs::default();
        let cost = Cost {
            one: 12.5,
            many: 1.25,
            card: 0.031,
        };
        costs.set(key(&["a", "b"]), cost);
        costs.set(7, Cost::default());
        assert_eq!(Costs::read(&costs.write()), costs);
        assert_ne!(key(&["a", "b"]), key(&["ab", ""]));
        // What takes hardly any time is still known.
        costs.set(
            8,
            Cost {
                card: 0.0001,
                ..cost
            },
        );
        assert_eq!(Costs::read(&costs.write()).get(8).card, 0.001);
        let odd = "nonsense\n0000000000000009 1 2\n00000000000000a0 1000 -5 3\n0000000000000008 1000 2000 3000";
        let read = Costs::read(odd);
        assert_eq!(read.0.len(), 1);
        assert_eq!(read.get(8).card, 3.0);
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

    #[test]
    fn long_lists_are_for_the_card() {
        let cost = Cost {
            one: 100.0,
            many: 12.0,
            card: 1.0,
        };
        let is_for_card = |items: usize| {
            let load = Load {
                items,
                to_card: items,
                from_card: items,
                to_processor: 0,
            };
            cost.is_for_card(&load, 200_000.0, 0.0, 8)
        };
        assert!(!is_for_card(1000) && is_for_card(1_000_000));
        let least = (1..1_000_000).find(|n| is_for_card(*n)).unwrap();
        assert!((least..least + 1000).all(is_for_card));
        // What is there already stays there earlier.
        let there = Load {
            items: least / 2,
            to_processor: least / 2,
            ..Load::default()
        };
        assert!(!is_for_card(least / 2) && cost.is_for_card(&there, 200_000.0, 0.0, 8));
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

    /// In everything that was measured, the choice is at most about twice as slow as the best one.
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
                // A card that is known, and one that has never run the kernel.
                for card in [card, 0.0] {
                    let cost = Cost { one, many, card };
                    let is_small =
                        cost.processor(items, 12) < crate::processor::WORTH_THREADS / 2.0;
                    for (load, on_processor, on_card) in &choices {
                        if is_small && (load.to_processor == 0 || cost.card == 0.0) {
                            // Nobody asks for so little if it is here, or prepares a kernel for it.
                            continue;
                        }
                        let is_for_card = cost.is_for_card(load, 10_500.0, 0.0, 12);
                        let time = if is_for_card { on_card } else { on_processor };
                        let times = time / on_card.min(*on_processor);
                        if times > worst.0 {
                            worst = (times, format!("{name}, {cost:?}, {load:?}"));
                        }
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
}
