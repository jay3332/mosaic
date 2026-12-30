//! What kernels cost here and there, which is measured while they run.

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
        let many = if self.many == 0.0 {
            self.one / threads as f64
        } else {
            self.many
        };
        one.min(START + items * many)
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

    pub fn write(&self) -> String {
        let mut out = String::new();
        for (key, cost) in &self.0 {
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

impl Cost {
    pub fn remembered(one: f64, many: f64, card: f64) -> Self {
        Self { one, many, card }
    }
}
