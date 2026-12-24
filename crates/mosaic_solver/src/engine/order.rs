//! Which proposition to decide next.

const ABSENT: u32 = u32::MAX;

/// A binary heap of propositions: those that took part in recent conflicts come first, then older ones.
#[derive(Clone, Default)]
pub(crate) struct Order {
    heap: Vec<u32>,
    /// Position in the heap by proposition.
    places: Vec<u32>,
    activity: Vec<f64>,
    increment: f64,
}

impl Order {
    pub(crate) fn add(&mut self) {
        let prop = self.places.len() as u32;
        self.places.push(ABSENT);
        self.activity.push(0.0);
        self.insert(prop);
    }

    /// How much the proposition took part in recent conflicts.
    pub(crate) fn activity(&self, prop: usize) -> f64 {
        self.activity[prop]
    }

    /// Makes sure that the proposition can be picked.
    pub(crate) fn insert(&mut self, prop: u32) {
        if self.places[prop as usize] == ABSENT {
            self.places[prop as usize] = self.heap.len() as u32;
            self.heap.push(prop);
            self.rise(self.heap.len() - 1);
        }
    }

    pub(crate) fn pop(&mut self) -> Option<u32> {
        let top = *self.heap.first()?;
        self.places[top as usize] = ABSENT;
        let last = self.heap.pop()?;
        if last != top {
            self.heap[0] = last;
            self.places[last as usize] = 0;
            self.sink(0);
        }
        Some(top)
    }

    /// Moves a proposition up because it took part in a conflict.
    pub(crate) fn bump(&mut self, prop: usize) {
        self.activity[prop] += 1.0 + self.increment;
        if self.places[prop] != ABSENT {
            self.rise(self.places[prop] as usize);
        }
    }

    /// Makes past conflicts count less.
    pub(crate) fn decay(&mut self) {
        self.increment += 0.05 * (1.0 + self.increment);
        if self.increment > 1e100 {
            for activity in &mut self.activity {
                *activity *= 1e-100;
            }
            self.increment *= 1e-100;
        }
    }

    fn before(&self, a: u32, b: u32) -> bool {
        let (x, y) = (self.activity[a as usize], self.activity[b as usize]);
        x > y || x == y && a < b
    }

    fn set(&mut self, at: usize, prop: u32) {
        self.heap[at] = prop;
        self.places[prop as usize] = at as u32;
    }

    fn rise(&mut self, mut at: usize) {
        let prop = self.heap[at];
        while at > 0 {
            let parent = (at - 1) / 2;
            if !self.before(prop, self.heap[parent]) {
                break;
            }
            self.set(at, self.heap[parent]);
            at = parent;
        }
        self.set(at, prop);
    }

    fn sink(&mut self, mut at: usize) {
        let prop = self.heap[at];
        loop {
            let mut child = at * 2 + 1;
            if child >= self.heap.len() {
                break;
            }
            if child + 1 < self.heap.len() && self.before(self.heap[child + 1], self.heap[child]) {
                child += 1;
            }
            if !self.before(self.heap[child], prop) {
                break;
            }
            self.set(at, self.heap[child]);
            at = child;
        }
        self.set(at, prop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    #[test]
    fn pops_by_activity_then_age() {
        let mut random = Random::new(9);
        for _ in 0..200 {
            let mut order = Order::default();
            for _ in 0..20 {
                order.add();
            }
            for _ in 0..random.below(60) {
                match random.below(4) {
                    0 => order.decay(),
                    1 => {
                        order.pop();
                    }
                    2 => order.insert(random.below(20) as u32),
                    _ => order.bump(random.below(20) as usize),
                }
            }
            let mut previous: Option<u32> = None;
            while let Some(prop) = order.pop() {
                assert!(previous.is_none_or(|previous| order.before(previous, prop)));
                previous = Some(prop);
            }
        }
    }
}
