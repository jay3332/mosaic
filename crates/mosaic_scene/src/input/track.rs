//! How fast a pointer moves.

use crate::Point;

/// Speeds are about the last 100 ms.
const SPAN: f64 = 100.0;

/// Movements closer to each other than this count as one, in ms.
const STEP: f64 = 5.0;

/// Enough for `SPAN`: of three in a row, the first and the last are at least a `STEP` apart.
const MOST: usize = 42;

/// Where a pointer was in the last moments.
#[derive(Clone, Debug, Default)]
pub(super) struct Track {
    /// The oldest first.
    list: Vec<(f64, Point)>,
}

impl Track {
    pub fn add(&mut self, time: f64, at: Point) {
        let time = self.list.last().map_or(time, |last| time.max(last.0));
        if let [.., before, last] = self.list.as_mut_slice()
            && last.0 - before.0 < STEP
            && time - last.0 < STEP
        {
            *last = (time, at);
            return;
        }
        if self.list.len() == MOST {
            self.list.remove(0);
        }
        self.list.push((time, at));
    }

    /// In px per second.
    pub fn velocity(&self, now: f64) -> Point {
        let (Some(first), Some(last)) = (self.list.first(), self.list.last()) else {
            return Point::default();
        };
        let now = now.max(last.0);
        let from = first.0.max(now - SPAN);
        let time = now - from;
        if time <= 0.0 {
            return Point::default();
        }
        let start = self.at(from);
        let per_second = (1000.0 / time) as f32;
        Point {
            x: (last.1.x - start.x) * per_second,
            y: (last.1.y - start.y) * per_second,
        }
    }

    /// Where it was at a time that isn't before the first one.
    fn at(&self, time: f64) -> Point {
        let after = self.list.partition_point(|sample| sample.0 <= time);
        let Some(&(from, a)) = after.checked_sub(1).and_then(|at| self.list.get(at)) else {
            return Point::default();
        };
        let Some(&(to, b)) = self.list.get(after) else {
            return a;
        };
        let part = ((time - from) / (to - from)) as f32;
        Point {
            x: a.x + (b.x - a.x) * part,
            y: a.y + (b.y - a.y) * part,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(samples: &[(f64, f32)]) -> Track {
        let mut track = Track::default();
        for &(time, x) in samples {
            track.add(time, Point::new(x, 2.0 * x));
        }
        track
    }

    fn assert_speed(track: &Track, now: f64, x: f32) {
        let v = track.velocity(now);
        assert!(
            (v.x - x).abs() < 0.5 && (v.y - 2.0 * x).abs() < 1.0,
            "{v:?}"
        );
    }

    #[test]
    fn only_the_last_moments_count() {
        // Slow at first, then 1 px per ms.
        let mut samples: Vec<_> = (0..50)
            .map(|n| (f64::from(n) * 10.0, n as f32 * 0.1))
            .collect();
        samples.extend((1..=20).map(|n| (490.0 + f64::from(n) * 10.0, 4.9 + n as f32 * 10.0)));
        assert_speed(&track(&samples), 690.0, 1000.0);
        // Held still before letting go.
        assert_speed(&track(&samples), 740.0, 500.0);
        assert_speed(&track(&samples), 900.0, 0.0);
        // The same if it had just moved twice in one moment.
        let jump = [(480.0, 0.0), (500.0, 40.0), (500.0, 90.0), (800.0, 90.0)];
        assert_speed(&track(&jump), 800.0, 0.0);
    }

    #[test]
    fn a_short_movement_counts_for_the_time_it_took() {
        assert_speed(&track(&[(1000.0, 0.0), (1020.0, 10.0)]), 1020.0, 500.0);
        assert_speed(&track(&[(1000.0, 5.0)]), 1000.0, 0.0);
        assert_speed(&Track::default(), 0.0, 0.0);
    }

    #[test]
    fn many_movements_need_no_more_room() {
        let samples: Vec<_> = (0..10_000)
            .map(|n| (f64::from(n) * 0.25, n as f32 * 0.5))
            .collect();
        let track = track(&samples);
        assert!(track.list.len() <= MOST);
        assert_speed(&track, samples[samples.len() - 1].0, 2000.0);
        // Pairs that belong together, with more time between them.
        let far = f64::from(MOST as u32 / 2 - 1) * (STEP + 0.1);
        assert!(far >= SPAN, "{far}");
    }

    #[test]
    fn times_that_go_back_do_no_harm() {
        let track = track(&[(100.0, 0.0), (90.0, 10.0), (95.0, 20.0), (110.0, 30.0)]);
        let v = track.velocity(50.0);
        assert!(v.x.is_finite() && v.x >= 0.0);
    }
}
