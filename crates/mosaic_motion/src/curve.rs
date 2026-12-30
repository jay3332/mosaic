//! How far a motion is at a time: Bézier curves as in CSS, and damped springs.
//!
//! All times here are in seconds, as `f64`. A [`Way`] is how one number gets from a value to another. A spring can
//! start with a speed, which each number has for itself, so [`Moment`] says how much of the distance and how much of
//! the speed are left, and the same moment works for all numbers of a motion.

use crate::Motion;

/// A distance is over once this part of it is left, and stays that small.
const REST: f64 = 0.001;

/// Distances smaller than this count as this large, so that a spring that only has speed comes to rest too.
const LEAST: f64 = 0.01;

/// How something gets from one value to another. Without waiting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    /// At once.
    Jump,
    /// Along `cubic-bezier` of CSS.
    Curve {
        /// How long.
        duration: f64,
        /// Both control points.
        points: [f64; 4],
    },
    /// How fast it would swing without damping, in radians per second, and how fast that dies away.
    Spring {
        /// In radians per second.
        swing: f64,
        /// The part that is lost, per second.
        damping: f64,
    },
    /// This many, all of the same size and length.
    Steps {
        /// How many.
        count: f64,
        /// How long all of them take.
        duration: f64,
    },
}

/// Where a motion is at a time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    /// Part of the distance that is left.
    pub left: f64,
    /// How far each unit of the speed at the start has moved it by now.
    pub push: f64,
    /// How fast `left` changes, per second.
    pub left_speed: f64,
    /// The same for `push`.
    pub push_speed: f64,
}

impl Moment {
    /// Before anything moved.
    pub const START: Self = Self {
        left: 1.0,
        push: 0.0,
        left_speed: 0.0,
        push_speed: 0.0,
    };

    /// The value of a number.
    pub fn at(&self, from: f64, to: f64, speed: f64) -> f64 {
        to + (from - to) * self.left + speed * self.push
    }

    /// How fast that number is, per second.
    pub fn speed(&self, from: f64, to: f64, speed: f64) -> f64 {
        (from - to) * self.left_speed + speed * self.push_speed
    }
}

impl Way {
    /// The way of a motion, and how long it waits before, in ms.
    pub fn of(motion: &Motion) -> (Self, f64) {
        match *motion {
            Motion::Instant => (Self::Jump, 0.0),
            Motion::Curve {
                duration,
                points,
                delay,
            } => {
                let fine = points.iter().chain([&duration, &delay]);
                if duration <= 0.0 || !fine.into_iter().all(|v| v.is_finite()) {
                    return (Self::Jump, 0.0);
                }
                let [x1, y1, x2, y2] = points.map(f64::from);
                let way = Self::Curve {
                    duration: f64::from(duration) / 1000.0,
                    points: [x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2],
                };
                (way, f64::from(delay))
            }
            Motion::Spring {
                stiffness,
                damping,
                mass,
                delay,
            } => {
                let fine = [stiffness, damping, mass].iter().all(|v| *v > 0.0)
                    && [stiffness, damping, mass, delay]
                        .iter()
                        .all(|v| v.is_finite());
                if !fine {
                    return (Self::Jump, 0.0);
                }
                let mass = f64::from(mass);
                let way = Self::Spring {
                    swing: (f64::from(stiffness) / mass).sqrt(),
                    damping: f64::from(damping) / (2.0 * mass),
                };
                (way, f64::from(delay))
            }
            Motion::Steps {
                count,
                duration,
                delay,
            } => {
                if count == 0 || duration.is_nan() || duration <= 0.0 {
                    return (Self::Jump, 0.0);
                }
                if !duration.is_finite() || !delay.is_finite() {
                    return (Self::Jump, 0.0);
                }
                let way = Self::Steps {
                    count: f64::from(count),
                    duration: f64::from(duration) / 1000.0,
                };
                (way, f64::from(delay))
            }
        }
    }

    /// Whether speed at the start matters.
    pub fn keeps_speed(&self) -> bool {
        matches!(self, Self::Spring { .. })
    }

    /// Where it is `t` seconds after its start.
    pub fn at(&self, t: f64) -> Moment {
        if t < 0.0 {
            return Moment::START;
        }
        match *self {
            Self::Jump => Moment {
                left: 0.0,
                ..Moment::START
            },
            Self::Curve { duration, points } => {
                let x = t / duration;
                if x >= 1.0 {
                    return Self::Jump.at(0.0);
                }
                let (y, slope) = bezier(points, x);
                Moment {
                    left: 1.0 - y,
                    left_speed: -slope / duration,
                    ..Moment::START
                }
            }
            Self::Spring { swing, damping } => spring(swing, damping, t),
            Self::Steps { count, duration } => {
                let done = steps_done(count, duration, t);
                if t >= duration || done >= count {
                    return Self::Jump.at(0.0);
                }
                Moment {
                    left: 1.0 - done / count,
                    ..Moment::START
                }
            }
        }
    }

    /// When it is somewhere else than `t` seconds after its start. Nothing for one that moves all the time.
    pub fn next_step(&self, t: f64) -> Option<f64> {
        match *self {
            Self::Steps { count, duration } => {
                Some((steps_done(count, duration, t) + 1.0) / count * duration)
            }
            _ => None,
        }
    }

    /// After how many seconds a number is at its end that starts this far from it, at this speed.
    pub fn length(&self, distance: f64, speed: f64) -> f64 {
        match *self {
            Self::Jump => 0.0,
            Self::Curve { duration, .. } | Self::Steps { duration, .. } => duration,
            Self::Spring { swing, damping } => rest(swing, damping, distance, speed),
        }
    }
}

/// How many steps are behind it. One counts at its own time, whatever the rounding.
fn steps_done(count: f64, duration: f64, t: f64) -> f64 {
    (count * t / duration + 1e-9).floor()
}

/// The y of the point of a `cubic-bezier` with this x, and how steep it is there.
fn bezier([x1, y1, x2, y2]: [f64; 4], x: f64) -> (f64, f64) {
    // Polynomials without a constant part, since all curves start at 0.
    let of = |a: f64, b: f64| (3.0 * a, 3.0 * (b - 2.0 * a), 1.0 - 3.0 * (b - a));
    let (cx, bx, ax) = of(x1, x2);
    let (cy, by, ay) = of(y1, y2);
    let at = |s: f64, (c, b, a): (f64, f64, f64)| ((a * s + b) * s + c) * s;
    let slope = |s: f64, (c, b, a): (f64, f64, f64)| (3.0 * a * s + 2.0 * b) * s + c;
    let (px, py) = ((cx, bx, ax), (cy, by, ay));
    // Newton's method, inside limits that get closer with every step, for where it goes astray.
    let (mut low, mut high) = (0.0, 1.0);
    let mut s = x;
    for _ in 0..64 {
        let off = at(s, px) - x;
        if off.abs() < 1e-12 {
            break;
        }
        if off > 0.0 {
            high = s;
        } else {
            low = s;
        }
        let next = s - off / slope(s, px);
        s = if next > low && next < high {
            next
        } else {
            (low + high) / 2.0
        };
        if high - low < 1e-15 {
            break;
        }
    }
    let (dx, dy) = (slope(s, px), slope(s, py));
    // Where the curve starts or ends upright, it still has a speed on the screen: that of the next moment.
    let steep = if dx > 1e-4 {
        dy / dx
    } else {
        let near = if s < 0.5 { 0.01 } else { 0.99 };
        (at(near, py) - at(s, py)) / (at(near, px) - x)
    };
    (at(s, py), steep)
}

/// Solves `x'' + 2 damping x' + swing² x = 0`, for a distance of 1 without speed, and for a speed of 1 without
/// distance.
fn spring(swing: f64, damping: f64, t: f64) -> Moment {
    let square = swing * swing;
    let beyond = damping * damping - square;
    if beyond.abs() <= 1e-10 * square {
        // Just enough damping to not swing.
        let e = (-swing * t).exp();
        return Moment {
            left: e * (1.0 + swing * t),
            push: e * t,
            left_speed: -e * square * t,
            push_speed: e * (1.0 - swing * t),
        };
    }
    if beyond < 0.0 {
        let turn = (-beyond).sqrt();
        let e = (-damping * t).exp();
        let (sin, cos) = (turn * t).sin_cos();
        return Moment {
            left: e * (cos + damping / turn * sin),
            push: e * sin / turn,
            left_speed: -e * square / turn * sin,
            push_speed: e * (cos - damping / turn * sin),
        };
    }
    let (slow, fast) = rates(swing, damping);
    let (a, b) = ((slow * t).exp(), (fast * t).exp());
    let between = slow - fast;
    Moment {
        left: (slow * b - fast * a) / between,
        push: (a - b) / between,
        left_speed: square * (b - a) / between,
        push_speed: (slow * a - fast * b) / between,
    }
}

/// How fast the two parts of the movement of a spring with much damping die away. Both are negative.
fn rates(swing: f64, damping: f64) -> (f64, f64) {
    let fast = -damping - (damping * damping - swing * swing).sqrt();
    // The other solution would lose its digits if it were computed the same way.
    (swing * swing / fast, fast)
}

/// The time after which a spring stays close to its end.
fn rest(swing: f64, damping: f64, distance: f64, speed: f64) -> f64 {
    let close = REST * distance.abs().max(LEAST);
    let value = |t: f64| {
        let m = spring(swing, damping, t);
        distance * m.left + speed * m.push
    };
    let far = |t: f64| value(t).abs() >= close;
    // It turns around at these times: the first one, and how long until each next one. Between them, and from the
    // last one on, it goes in one direction.
    let beyond = damping * damping - swing * swing;
    let (first, every) = if beyond.abs() <= 1e-10 * swing * swing {
        let b = speed + swing * distance;
        (speed / (swing * b), None)
    } else if beyond < 0.0 {
        let turn = (-beyond).sqrt();
        // The speed is 0 where `speed cos = (swing² distance + damping speed) / turn sin`.
        let angle = (speed * turn).atan2(swing * swing * distance + damping * speed);
        let half = std::f64::consts::PI;
        let angle = if angle <= 0.0 { angle + half } else { angle };
        (angle / turn, Some(half / turn))
    } else {
        let (slow, fast) = rates(swing, damping);
        let (a, b) = (speed - fast * distance, slow * distance - speed);
        ((-b * fast / (a * slow)).ln() / (slow - fast), None)
    };
    let first = if first.is_finite() && first > 0.0 {
        first
    } else {
        0.0
    };
    let (mut low, mut high) = if first > 0.0 && far(first) {
        match every {
            None => (first, None),
            Some(every) => {
                // Each turn is closer than the one before by the same factor.
                let count = ((value(first).abs() / close).ln() / (damping * every)).floor();
                let mut last = first + count.max(0.0) * every;
                // Rounding may have hit the wrong side.
                if !far(last) && last > first {
                    last -= every;
                } else if far(last + every) {
                    last += every;
                }
                (last, Some(last + every))
            }
        }
    } else if far(0.0) {
        (0.0, (first > 0.0).then_some(first))
    } else {
        return 0.0;
    };
    let mut high = match high.take() {
        Some(high) => high,
        None => {
            let mut step = 1.0 / swing;
            while far(low + step) && step < 1e12 {
                low += step;
                step *= 2.0;
            }
            low + step
        }
    };
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if far(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look random and are the same every time.
    struct Random(u64);

    impl Random {
        fn new(seed: u64) -> Self {
            Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66)
        }

        fn below(&mut self, n: u32) -> u32 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
            let next = (z ^ z >> 31) as u32;
            ((u64::from(next) * u64::from(n)) >> 32) as u32
        }
    }

    fn curve(points: [f32; 4]) -> Way {
        let motion = Motion::Curve {
            duration: 1000.0,
            points,
            delay: 0.0,
        };
        Way::of(&motion).0
    }

    fn springs() -> impl Iterator<Item = (f64, f64, Way)> {
        let mut random = Random::new(3);
        let mut any = move |low: f64, high: f64| {
            low * (high / low).powf(f64::from(random.below(10_001) as f32) / 1e4)
        };
        (0..400).map(move |n| {
            let (k, m) = (any(1.0, 5000.0), any(0.1, 10.0));
            // Little damping, just enough, almost enough, and much.
            let ratio = match n % 4 {
                0 => any(0.01, 0.9),
                1 => 1.0,
                2 => 1.0 + any(1e-9, 1e-2) * if n % 8 == 2 { 1.0 } else { -1.0 },
                _ => any(1.1, 100.0),
            };
            let c = ratio * 2.0 * (k * m).sqrt();
            let motion = Motion::Spring {
                stiffness: k as f32,
                damping: c as f32,
                mass: m as f32,
                delay: 0.0,
            };
            (k / m, c / m, Way::of(&motion).0)
        })
    }

    /// Values that Chromium computes, made by `chromium.js`.
    #[test]
    fn curves_are_those_of_a_browser() {
        let table = include_str!("chromium.txt");
        let mut count = 0;
        for line in table.lines().filter(|line| !line.starts_with('#')) {
            let numbers: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            let [x1, y1, x2, y2, values @ ..] = numbers.as_slice() else {
                panic!("{line}");
            };
            let way = curve([*x1, *y1, *x2, *y2].map(|v| v as f32));
            for (n, value) in values.iter().enumerate() {
                let t = n as f64 / (values.len() - 1) as f64;
                let own = 1.0 - way.at(t).left;
                assert!((own - value).abs() < 2e-5, "{line}: {own} at {t}");
                count += 1;
            }
        }
        assert!(count > 1000, "{count}");
    }

    #[test]
    fn curves_have_the_speed_of_their_values() {
        let mut random = Random::new(1);
        for _ in 0..500 {
            let mut any = |from: i32, to: i32| {
                (from + random.below((to - from) as u32 + 1) as i32) as f32 / 100.0
            };
            let way = curve([any(5, 95), any(-100, 200), any(5, 95), any(-100, 200)]);
            for t in [0.02, 0.1, 0.33, 0.5, 0.8, 0.97] {
                let h = 1e-6;
                let (a, b) = (way.at(t - h).left, way.at(t + h).left);
                let slope = (b - a) / (2.0 * h);
                let own = way.at(t).left_speed;
                assert!(
                    (own - slope).abs() < 1e-3 * slope.abs().max(1.0),
                    "{way:?} at {t}: {own}, {slope}"
                );
            }
        }
        // Upright at the start, and still a number.
        let upright = curve([0.0, 1.0, 0.0, 1.0]).at(0.0).left_speed;
        assert!(upright.is_finite() && upright < -10.0, "{upright}");
        assert_eq!(curve([0.3, 0.3, 0.6, 0.6]).at(0.25).left, 0.75);
    }

    /// The solutions fit the equation and what is given at the start.
    #[test]
    fn springs_solve_their_equation() {
        for (square, friction, way) in springs() {
            let start = way.at(0.0);
            assert!(
                (start.left - 1.0).abs() < 1e-9 && start.push.abs() < 1e-9,
                "{way:?}"
            );
            assert!(
                start.left_speed.abs() < 1e-9 && (start.push_speed - 1.0).abs() < 1e-6,
                "{way:?}"
            );
            let unit = 1.0 / square.sqrt();
            for t in [0.01, 0.3, 1.0, 2.5, 6.0].map(|t| t * unit) {
                let h = unit * 1e-5 / (friction * unit).max(1.0);
                let (before, now, after) = (way.at(t - h), way.at(t), way.at(t + h));
                for (x, v, bent) in [
                    (
                        now.left,
                        now.left_speed,
                        (after.left_speed - before.left_speed) / (2.0 * h),
                    ),
                    (
                        now.push,
                        now.push_speed,
                        (after.push_speed - before.push_speed) / (2.0 * h),
                    ),
                ] {
                    let off = bent + friction * v + square * x;
                    let size = bent.abs() + (friction * v).abs() + (square * x).abs();
                    assert!(
                        off.abs() <= 1e-4 * size + 1e-9,
                        "{way:?} at {t}: {off} of {size}"
                    );
                }
                let slope = (after.left - before.left) / (2.0 * h);
                let size = now.left_speed.abs().max(1e-3 / unit);
                assert!(
                    (slope - now.left_speed).abs() < 1e-3 * size,
                    "{way:?} at {t}"
                );
            }
        }
    }

    /// From then on it stays close, and right before it doesn't.
    #[test]
    fn springs_rest() {
        let mut random = Random::new(7);
        for (_, _, way) in springs() {
            for speed in [0.0, 1.0, -1.0, 30.0, -30.0, -400.0] {
                let distance = [1.0, 0.0, -20.0, 0.004][random.below(4) as usize];
                let end = way.length(distance, speed);
                let close = 0.001 * f64::abs(distance).max(0.01);
                let off = |t: f64| way.at(t).at(distance, 0.0, speed).abs();
                assert!(end.is_finite() && end >= 0.0);
                if end > 0.0 {
                    assert!(
                        off(end * (1.0 - 1e-6)) >= close * (1.0 - 1e-3),
                        "{way:?}, {distance}, {speed}"
                    );
                } else {
                    assert!(off(0.0) < close);
                }
                for step in 0..2000 {
                    let t = end + f64::from(step) * end.max(0.01) / 700.0;
                    assert!(
                        off(t) <= close * 1.000_001,
                        "{way:?}, {distance}, {speed}: {} at {t} after {end}",
                        off(t)
                    );
                }
            }
        }
    }

    #[test]
    fn steps() {
        let way = |count, duration| {
            let motion = Motion::Steps {
                count,
                duration,
                delay: 30.0,
            };
            Way::of(&motion)
        };
        let (four, delay) = way(4, 800.0);
        assert_eq!((delay, four.length(1.0, 0.0)), (30.0, 0.8));
        let left = [-0.1, 0.0, 0.19, 0.2, 0.39, 0.6, 0.79, 0.8, 2.0].map(|t| four.at(t).left);
        assert_eq!(left, [1.0, 1.0, 1.0, 0.75, 0.75, 0.25, 0.25, 0.0, 0.0]);
        assert_eq!(four.at(0.5).left_speed, 0.0);
        assert!(!four.keeps_speed());
        assert_eq!(four.next_step(0.25), Some(0.4));
        assert_eq!(way(0, 800.0), (Way::Jump, 0.0));
        assert_eq!(way(4, 0.0), (Way::Jump, 0.0));
        assert_eq!(way(4, f32::NAN), (Way::Jump, 0.0));
    }

    #[test]
    fn numbers_that_make_no_motion() {
        let odd = [f32::NAN, f32::INFINITY, 0.0, -1.0];
        for v in odd {
            let duration = Motion::Curve {
                duration: v,
                points: [0.0; 4],
                delay: 5.0,
            };
            assert_eq!(Way::of(&duration), (Way::Jump, 0.0));
            for n in 0..3 {
                let mut parts = [100.0, 10.0, 1.0];
                parts[n] = v;
                let [stiffness, damping, mass] = parts;
                let spring = Motion::Spring {
                    stiffness,
                    damping,
                    mass,
                    delay: 5.0,
                };
                assert_eq!(Way::of(&spring), (Way::Jump, 0.0));
            }
        }
        // The x of control points is limited.
        assert_eq!(curve([-3.0, 0.5, 7.0, 0.5]), curve([0.0, 0.5, 1.0, 0.5]));
        assert_eq!(Way::Jump.at(-0.1).left, 1.0);
        assert_eq!(Way::Jump.at(0.0).left, 0.0);
    }
}
