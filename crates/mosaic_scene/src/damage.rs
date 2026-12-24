//! Which parts of the window have to be painted again.

use mosaic_paint::IRect;

use crate::place::{area, overlap};

/// A few rectangles that don't overlap.
#[derive(Debug, Default)]
pub(crate) struct Damage {
    rects: Vec<IRect>,
    /// The whole window.
    all: bool,
}

/// More rectangles than this cost more than painting some pixels between them.
const MOST: usize = 8;

/// Painting something twice costs about as much as this many pixels.
const OVERHEAD: i64 = 2048;

impl Damage {
    /// For a window that was never painted.
    pub fn everything() -> Self {
        Self {
            rects: Vec::new(),
            all: true,
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.all && self.rects.is_empty()
    }

    pub fn is_all(&self) -> bool {
        self.all
    }

    /// The whole window has to be painted again.
    pub fn all(&mut self) {
        self.all = true;
        self.rects.clear();
    }

    pub fn rects(&self) -> &[IRect] {
        &self.rects
    }

    /// Adds a rectangle. Afterwards, one of the rectangles contains it.
    pub fn add(&mut self, rect: IRect) {
        if self.all || rect.is_empty() || self.rects.iter().any(|r| r.contains(&rect)) {
            return;
        }
        let mut new = rect;
        // Taking in one may make it overlap another.
        while let Some(at) = self
            .rects
            .iter()
            .position(|r| overlap(r, &new) || waste(r, &new) <= OVERHEAD)
        {
            new = new.union(&self.rects.swap_remove(at));
        }
        self.rects.push(new);
        if self.rects.len() > MOST {
            self.join_closest();
        }
    }

    /// Joins the two rectangles that cover the least in between.
    fn join_closest(&mut self) {
        let mut best = (i64::MAX, 0, 0);
        for a in 0..self.rects.len() {
            for b in a + 1..self.rects.len() {
                let cost = waste(&self.rects[a], &self.rects[b]);
                if cost < best.0 {
                    best = (cost, a, b);
                }
            }
        }
        let (_, a, b) = best;
        let second = self.rects.swap_remove(b);
        let first = self.rects.swap_remove(a);
        self.add(first.union(&second));
    }

    /// Takes the rectangles, cut to the window, and starts again.
    pub fn take(&mut self, window: IRect) -> Vec<IRect> {
        let mut rects = std::mem::take(&mut self.rects);
        if std::mem::take(&mut self.all) {
            rects = vec![window];
        }
        for r in &mut rects {
            *r = r.intersect(&window);
        }
        rects.retain(|r| !r.is_empty());
        rects
    }
}

/// How many pixels are painted for nothing when two rectangles become one.
fn waste(a: &IRect, b: &IRect) -> i64 {
    area(&a.union(b)) - area(a) - area(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    #[test]
    fn everything_added_is_inside_one() {
        let window = IRect::new(0, 0, 2000, 1000);
        for seed in 0..50 {
            let mut random = Random::new(seed);
            let mut damage = Damage::default();
            let mut added = Vec::new();
            for _ in 0..random.below(60) {
                let (x, y) = (random.below(1900) as i32, random.below(900) as i32);
                let size = 1 + random.below(120) as i32;
                let r = IRect::new(x, y, size, 1 + random.below(90) as i32);
                damage.add(r);
                added.push(r);
                let rects = damage.rects();
                assert!(rects.len() <= MOST);
                for (n, a) in rects.iter().enumerate() {
                    assert!(rects[n + 1..].iter().all(|b| !overlap(a, b)));
                }
            }
            let rects = damage.take(window);
            for r in added {
                let r = r.intersect(&window);
                assert!(r.is_empty() || rects.iter().any(|d| d.contains(&r)));
            }
            assert!(damage.is_empty());
        }
    }

    #[test]
    fn far_things_stay_apart() {
        let mut damage = Damage::default();
        damage.add(IRect::new(0, 0, 10, 10));
        damage.add(IRect::new(900, 900, 10, 10));
        damage.add(IRect::EMPTY);
        assert_eq!(damage.rects().len(), 2);
        damage.all();
        damage.add(IRect::new(0, 0, 10, 10));
        assert_eq!(
            damage.take(IRect::new(0, 0, 50, 50)),
            [IRect::new(0, 0, 50, 50)]
        );
    }
}
