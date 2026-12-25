//! Decisions that can be made again, so that a program that fails can be made smaller.

/// Where a generator gets its decisions from.
///
/// They are random numbers at first. All of them are remembered, and a list of them gives the same result again. A list that was changed gives
/// something else, but always something that fits: past its end, every decision is 0, which has to be the simplest one.
pub struct Choices {
    random: Option<u64>,
    list: Vec<u32>,
    at: usize,
}

impl Choices {
    pub fn random(seed: u64) -> Self {
        Self {
            random: Some(seed),
            list: Vec::new(),
            at: 0,
        }
    }

    pub fn again(list: &[u32]) -> Self {
        Self {
            random: None,
            list: list.to_vec(),
            at: 0,
        }
    }

    /// A number below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        let n = u32::try_from(n.max(1)).expect("few choices");
        let chosen = match (self.list.get(self.at), &mut self.random) {
            (Some(chosen), _) => chosen % n,
            (None, Some(state)) => {
                let chosen = (split_mix(state) >> 33) as u32 % n;
                self.list.push(chosen);
                chosen
            }
            (None, None) => 0,
        };
        self.at += 1;
        chosen as usize
    }

    /// True once in `n` times.
    pub fn once_in(&mut self, n: usize) -> bool {
        self.below(n) == n - 1
    }

    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> Option<&'a T> {
        from.get(self.below(from.len()))
    }

    /// How many decisions were made.
    pub fn made(&self) -> usize {
        self.at
    }

    /// The decisions that were made since there were so many.
    pub fn list_from(&self, start: usize) -> Vec<u32> {
        let end = self.at.min(self.list.len());
        self.list.get(start..end).unwrap_or_default().to_vec()
    }

    /// The decisions that were made.
    pub fn into_list(mut self) -> Vec<u32> {
        self.list.truncate(self.at);
        self.list
    }
}

fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The smallest list found for which something still fails.
pub fn smallest(mut list: Vec<u32>, mut fails: impl FnMut(&[u32]) -> bool) -> Vec<u32> {
    loop {
        let before = list.clone();
        let mut size = (list.len() / 2).max(1);
        loop {
            let mut at = 0;
            while at < list.len() {
                let end = (at + size).min(list.len());
                let mut shorter = list.clone();
                shorter.drain(at..end);
                if fails(&shorter) {
                    list = shorter;
                    continue;
                }
                let mut simpler = list.clone();
                simpler[at..end].fill(0);
                if simpler != list && fails(&simpler) {
                    list = simpler;
                }
                at = end;
            }
            if size == 1 {
                break;
            }
            size /= 2;
        }
        for at in 0..list.len() {
            for less in 1..list[at] {
                let mut simpler = list.clone();
                simpler[at] = less;
                if fails(&simpler) {
                    list = simpler;
                    break;
                }
            }
        }
        if list == before {
            return list;
        }
    }
}
