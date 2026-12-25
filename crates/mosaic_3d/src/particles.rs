//! Many small things that appear, move and vanish: sparks, smoke, snow, confetti.

use std::sync::Arc;

use crate::material::Material;
use crate::math::{Matrix, Place, Turn, Vec3, exp2, sin_cos, vec3};
use crate::mesh::Mesh;

/// Where particles appear, around the origin of their object.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Source {
    /// In one point.
    #[default]
    Point,
    /// Anywhere in a ball with this radius.
    Ball(f32),
    /// Anywhere in a box of this size.
    Cuboid(Vec3),
    /// Anywhere on a disc that lies flat, with this radius.
    Disc(f32),
}

/// How particles are turned.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Bearing {
    /// They show their front to the viewer, and spin like a wheel.
    #[default]
    Facing,
    /// Their Y axis points to where they go, and they spin around it.
    Ahead,
    /// Any way, and they spin around any axis.
    Any,
}

/// What a cloud of particles does.
///
/// Where each of them is follows from the time and `seed` alone, so any moment can be shown, and is the same every time. They
/// move with their object, also after they appeared.
#[derive(Clone, Debug)]
pub struct Particles {
    /// What each of them is. [`Mesh::panel`] is enough for those that face the viewer.
    pub mesh: Arc<Mesh>,
    /// What they are made of. [`Picture::spot`](crate::Picture::spot) makes them round and soft.
    pub material: Arc<Material>,
    /// How many appear in a second.
    pub rate: f32,
    /// For how many seconds they appear. For ever if this is infinite, and at once if it is short.
    pub during: f32,
    /// How many seconds each one stays, at least and at most.
    pub life: [f32; 2],
    /// Where they appear.
    pub source: Source,
    /// Where they go at first.
    pub direction: Vec3,
    /// How far they may stray from it, in degrees: 180 for all directions.
    pub spread: f32,
    /// How many units they go in a second at first, at least and at most.
    pub speed: [f32; 2],
    /// How this changes in each second: down for weight, up for warm air, aside for wind.
    pub pull: Vec3,
    /// How much air holds them back. After one second, what is left of their speed is 1 divided by e to this power.
    pub drag: f32,
    /// How they are turned.
    pub bearing: Bearing,
    /// How many degrees they spin in a second, at least and at most.
    pub spin: [f32; 2],
    /// Their size over their life, in equal steps from the first to the last.
    pub sizes: Vec<f32>,
    /// How different their sizes are: 0.5 for half to one and a half times as large.
    pub uneven: f32,
    /// What the color of the material is multiplied with over their life, in equal steps, in linear light.
    pub colors: Vec<[f32; 4]>,
    /// Each of them also gets one of these colors, like confetti. None are needed.
    pub tints: Vec<[f32; 4]>,
    /// Another number gives other particles of the same kind.
    pub seed: u32,
}

/// More are never there at once.
const MOST: f64 = 65_536.0;

/// Different numbers from 0 to 1 for each particle: SplitMix64 by Steele and others, "Fast splittable pseudorandom number
/// generators", 2014.
struct Random(u64);

impl Random {
    fn new(seed: u32, index: u64) -> Self {
        // The upper bits of the seed go where no index comes to.
        let seed = u64::from(seed) << 40 ^ u64::from(seed >> 24) << 32;
        Self((seed ^ index).wrapping_mul(0x9e6c_63d0_676a_9a99))
    }

    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ z >> 31) >> 40) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, [least, most]: [f32; 2]) -> f32 {
        least + (most - least) * self.next()
    }

    /// Any direction at most this far from the Z axis, given as the cosine.
    fn direction(&mut self, least: f32) -> Vec3 {
        let z = least + (1.0 - least) * self.next();
        let (sin, cos) = sin_cos(f64::from(self.next()) * 360.0);
        let r = (1.0 - z * z).max(0.0).sqrt();
        vec3(cos as f32 * r, sin as f32 * r, z)
    }

    fn place(&mut self, source: Source) -> Vec3 {
        match source {
            Source::Point => Vec3::ZERO,
            Source::Ball(radius) => {
                // The largest of three has the same distribution as a distance from the middle.
                let r = self.next().max(self.next()).max(self.next());
                self.direction(-1.0) * (r * radius)
            }
            Source::Cuboid(size) => {
                let mut side = || self.next() - 0.5;
                let p = vec3(side(), side(), side());
                vec3(p.x * size.x, p.y * size.y, p.z * size.z)
            }
            Source::Disc(radius) => {
                let r = self.next().max(self.next()) * radius;
                let (sin, cos) = sin_cos(f64::from(self.next()) * 360.0);
                vec3(cos as f32 * r, 0.0, sin as f32 * r)
            }
        }
    }
}

/// Between which two items of a list with equal steps a part of it is, and how far from the first one to the second.
fn step(count: usize, part: f32) -> (usize, usize, f32) {
    let last = count.saturating_sub(1);
    let place = part * last as f32;
    let first = (place as usize).min(last);
    (first, (first + 1).min(last), place - first as f32)
}

/// How far something is after some time that air holds back, for a speed of 1 at first and for a pull of 1, and how fast
/// it is then for both.
fn held(drag: f64, time: f64) -> [f64; 4] {
    let x = drag * time;
    let left = f64::from(exp2((-x * std::f64::consts::LOG2_E) as f32));
    // (1 - e^-x) / x and (1 - that) / x, which can't be computed like this for small numbers.
    let (a, b) = if x < 0.05 {
        (
            1.0 - x / 2.0 + x * x / 6.0 - x * x * x / 24.0,
            0.5 - x / 6.0 + x * x / 24.0 - x * x * x / 120.0,
        )
    } else {
        let a = (1.0 - left) / x;
        (a, (1.0 - a) / x)
    };
    [time * a, time * time * b, left, time * a]
}

impl Particles {
    /// Ten in a second, which rise for one to two seconds and fade.
    pub fn new(mesh: Arc<Mesh>, material: Arc<Material>) -> Self {
        Self {
            mesh,
            material,
            rate: 10.0,
            during: f32::INFINITY,
            life: [1.0, 2.0],
            source: Source::Point,
            direction: Vec3::Y,
            spread: 20.0,
            speed: [0.5, 1.0],
            pull: Vec3::ZERO,
            drag: 0.0,
            bearing: Bearing::Facing,
            spin: [0.0, 0.0],
            sizes: vec![1.0],
            uneven: 0.0,
            colors: vec![[1.0; 4], [1.0, 1.0, 1.0, 0.0]],
            tints: Vec::new(),
            seed: 0,
        }
    }

    /// Those that are there at a time, counted in seconds from when the first one appeared: where, and what their color is
    /// multiplied with.
    pub(crate) fn at(&self, time: f64) -> Vec<(Matrix, [f32; 4])> {
        let rate = f64::from(self.rate);
        let longest = f64::from(self.life[0].max(self.life[1]));
        if !(time >= 0.0 && rate > 0.0 && longest > 0.0) || !(time + rate + longest).is_finite() {
            return Vec::new();
        }
        // Each appears somewhere in its own part of the time, so that they don't come like a clock.
        let all = (f64::from(self.during.max(0.0)) * rate).round();
        let last = (time * rate).ceil().min(all);
        let first = ((time - longest) * rate - 1.0).max(last - MOST).max(0.0);
        let (right, up) = self.direction.normalized_or(Vec3::Y).across();
        let ahead = self.direction.normalized_or(Vec3::Y);
        let least = sin_cos(90.0 - f64::from(self.spread.clamp(0.0, 180.0))).0 as f32;
        let mut out = Vec::new();
        for index in first as u64..last as u64 {
            let mut random = Random::new(self.seed, index);
            let age = time - (index as f64 + f64::from(random.next())) / rate;
            let life = f64::from(random.between(self.life));
            if !(age >= 0.0 && age < life) {
                continue;
            }
            let part = (age / life) as f32;
            let d = random.direction(least);
            let speed = (right * d.x + up * d.y + ahead * d.z) * random.between(self.speed);
            let [far, fall, left, fast] =
                held(f64::from(self.drag.max(0.0)), age).map(|v| v as f32);
            let at = random.place(self.source) + speed * far + self.pull * fall;
            let spin =
                f64::from(random.next()) * 360.0 + f64::from(random.between(self.spin)) * age;
            let spin = spin.rem_euclid(360.0) as f32;
            let turn = match self.bearing {
                Bearing::Facing => Turn::z(spin),
                Bearing::Ahead => {
                    let y = (speed * left + self.pull * fast).normalized_or(ahead);
                    let (z, x) = y.across();
                    Turn::from_axes(x, y, z) * Turn::y(spin)
                }
                Bearing::Any => Turn::around(random.direction(-1.0), spin),
            };
            let size = if self.sizes.is_empty() {
                1.0
            } else {
                let (a, b, k) = step(self.sizes.len(), part);
                self.sizes[a] + (self.sizes[b] - self.sizes[a]) * k
            };
            let size = size * (1.0 + self.uneven * (random.next() * 2.0 - 1.0));
            let mut color = if self.colors.is_empty() {
                [1.0; 4]
            } else {
                let (a, b, k) = step(self.colors.len(), part);
                let (a, b) = (self.colors[a], self.colors[b]);
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
            };
            let tint = (random.next() * self.tints.len() as f32) as usize;
            if let Some(tint) = self.tints.get(tint) {
                color = std::array::from_fn(|i| color[i] * tint[i]);
            }
            if size > 0.0 && color[3] > 0.0 {
                let place = Place {
                    at,
                    turn,
                    scale: Vec3::splat(size),
                };
                out.push((place.matrix(), color));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Bounds;

    fn some() -> Particles {
        let material = Arc::new(Material::new(0xff_ffff));
        Particles::new(Arc::new(Mesh::panel(0.1, 0.1)), material)
    }

    #[test]
    fn the_same_at_every_time() {
        let p = some();
        let at = |t: f64| p.at(t);
        assert_eq!(at(0.0).len(), 0);
        // Ten a second that live for 1.5 seconds on average.
        let count = |t: f64| at(t).len();
        assert!((10..=20).contains(&count(100.0)), "{}", count(100.0));
        assert!((10..=20).contains(&count(1e9)), "{}", count(1e9));
        assert_eq!(at(7.3), at(7.3));
        // Each of them goes on evenly.
        let (a, b) = (at(7.3), at(7.31));
        let moved = a.iter().filter(|a| {
            let to = b.iter().map(|b| (b.0.at - a.0.at).length());
            to.fold(f32::INFINITY, f32::min) < 0.0101
        });
        assert!(moved.count() >= a.len() - 2);
        let other = Particles { seed: 1, ..some() };
        assert_ne!(other.at(7.3), at(7.3));
    }

    #[test]
    fn every_seed_is_another_one() {
        let of = |seed: u32| Particles { seed, ..some() }.at(7.3);
        for bit in 0..32 {
            assert_ne!(of(1 << bit), of(0), "{bit}");
            assert_ne!(of(1 << bit ^ 5), of(5), "{bit}");
        }
    }

    #[test]
    fn a_limited_number() {
        let burst = Particles {
            rate: 1000.0,
            during: 0.1,
            life: [2.0, 2.0],
            ..some()
        };
        assert_eq!(burst.at(1.0).len(), 100);
        assert_eq!(burst.at(3.0).len(), 0);
        for strange in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30] {
            for t in [f64::NAN, -1.0, 0.5, 1e300, f64::INFINITY] {
                let one = Particles {
                    rate: strange,
                    ..some()
                };
                let two = Particles {
                    life: [strange; 2],
                    ..some()
                };
                let three = Particles {
                    during: strange,
                    ..some()
                };
                for p in [one, two, three] {
                    assert!(p.at(t).len() <= MOST as usize + 2);
                }
            }
        }
    }

    #[test]
    fn how_they_move() {
        // One that falls with air holding it back, compared with many small steps.
        let p = Particles {
            rate: 1.0,
            life: [100.0, 100.0],
            spread: 0.0,
            speed: [3.0, 3.0],
            pull: vec3(1.0, -9.8, 0.0),
            drag: 0.7,
            ..some()
        };
        let birth = f64::from(Random::new(0, 0).next());
        for age in [0.01, 0.06, 0.5, 3.0] {
            let (mut at, mut speed) = ([0.0_f64; 2], [0.0, 3.0]);
            let steps = 100_000;
            let dt = age / f64::from(steps);
            for _ in 0..steps {
                for (i, pull) in [1.0, -9.8].into_iter().enumerate() {
                    speed[i] += (pull - 0.7 * speed[i]) * dt;
                    at[i] += speed[i] * dt;
                }
            }
            let is = p.at(birth + age)[0].0.at;
            let right = vec3(at[0] as f32, at[1] as f32, 0.0);
            assert!((is - right).length() < 1e-3, "{age}: {is:?} {right:?}");
        }
    }

    #[test]
    fn where_they_appear() {
        for (source, size) in [
            (Source::Ball(2.0), vec3(4.0, 4.0, 4.0)),
            (Source::Cuboid(vec3(1.0, 2.0, 3.0)), vec3(1.0, 2.0, 3.0)),
            (Source::Disc(1.5), vec3(3.0, 0.0, 3.0)),
            (Source::Point, Vec3::ZERO),
        ] {
            let p = Particles {
                rate: 2000.0,
                speed: [0.0, 0.0],
                source,
                ..some()
            };
            let b = Bounds::of(p.at(9.0).iter().map(|(m, _)| m.at));
            let (is, k) = (b.size(), size * 0.5);
            assert!((is - size).abs().largest() < 0.3, "{source:?}: {is:?}");
            assert!(
                b.max.x <= k.x && b.max.y <= k.y && b.max.z <= k.z,
                "{source:?}"
            );
        }
    }

    #[test]
    fn where_they_go() {
        let p = Particles {
            rate: 2000.0,
            direction: vec3(1.0, 1.0, 0.0),
            spread: 30.0,
            speed: [1.0, 1.0],
            bearing: Bearing::Ahead,
            ..some()
        };
        let ahead = p.direction.normalized();
        let mut least = 1.0_f32;
        for (m, _) in p.at(5.0) {
            let to = m.at.normalized();
            least = least.min(to.dot(ahead));
            // Their Y axis goes ahead, and their size stays.
            assert!((m.y - to).length() < 1e-3 && (m.determinant() - 1.0).abs() < 1e-3);
        }
        assert!((least - 0.866).abs() < 0.003, "{least}");
    }
}
