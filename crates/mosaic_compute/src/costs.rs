//! What kernels cost here and there, which is measured while they run.

/// Bringing words to a card or back costs about this much, in nanoseconds per word. It is a copy in memory on some computers and goes
/// through a bus on others, which is about as fast.
const COPY: f64 = 0.4;
/// Starting threads and waiting for them, in nanoseconds.
const START: f64 = 60_000.0;

/// What is known about a kernel. All of it is in nanoseconds per item, and 0 as long as it isn't known.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Cost {
    /// On one thread.
    pub one: f64,
    /// On all threads.
    pub many: f64,
    /// On the card.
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
        let many = if self.many == 0.0 {
            self.one / threads as f64
        } else {
            self.many
        };
        one.min(START + items * many)
    }

    /// Whether the card is faster. `latency` is its shortest way there and back. If nothing is known about the card, it gets a chance as soon as
    /// it could be.
    pub fn is_for_card(&self, load: &Load, latency: f64, threads: usize) -> bool {
        let back = if load.to_processor > 0 { latency } else { 0.0 };
        let here = self.processor(load.items, threads) + back + load.to_processor as f64 * COPY;
        // The result only starts on its way when it is clear that no item stopped.
        let trips = if load.from_card > 0 { 2.0 } else { 1.0 };
        let there = trips * latency + (load.to_card + load.from_card) as f64 * COPY;
        if self.card == 0.0 {
            // One that is only a little faster isn't worth preparing the kernel for it.
            return here > 3.0 * there;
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

    pub fn write(&self) -> String {
        let mut out = String::new();
        for (key, cost) in &self.0 {
            out.push_str(&hex(*key));
            for part in [cost.one, cost.many, cost.card] {
                out.push(' ');
                out.push_str(&((part * 1000.0).round() as u64).to_string());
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
        let cost = Cost {
            one: 12.5,
            many: 1.25,
            card: 0.031,
        };
        costs.set(key(&["a", "b"], &[]), cost);
        costs.set(7, Cost::default());
        assert_eq!(Costs::read(&costs.write()), costs);
        assert_ne!(key(&["a", "b"], &[]), key(&["ab", ""], &[]));
        assert_ne!(key(&["a"], &[1]), key(&["a"], &[2]));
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
            cost.is_for_card(&load, 200_000.0, 8)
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
        assert!(!is_for_card(least / 2) && cost.is_for_card(&there, 200_000.0, 8));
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
