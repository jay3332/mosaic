//! Computes `src/tables.bin`: how rough surfaces reflect light, for every roughness and direction.
//!
//! ```sh
//! cargo run --release -p mosaic_3d --example tables
//! ```
//!
//! For each pair there are eight 16-bit floating-point numbers. Four are a matrix that bends a cosine until it looks like
//! the reflection, so that light from rectangles can be computed exactly: Heitz and others, "Real-Time Polygonal-Light
//! Shading with Linearly Transformed Cosines", 2016. Two say how much is reflected in all: times the reflection from
//! straight ahead, and in any case. Two are zero.

use std::f64::consts::PI;

use mosaic_3d::math::to_half;

/// Steps for the roughness, from 0 to 1, and for the direction, from straight ahead to along the surface.
const SIZE: usize = 16;
/// The smallest roughness, which `shade.rs` has too.
const SMOOTHEST: f64 = 0.045;
/// Samples in both directions for each integral.
const SAMPLES: usize = 48;

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scale(a: V, k: f64) -> V {
    a.map(|v| v * k)
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn unit(a: V) -> V {
    scale(a, 1.0 / dot(a, a).sqrt())
}

/// GGX with the shadows of heights that belong together, without the change of reflection with the angle, times the
/// cosine to the light. Also how likely [`sample`] is to take this direction.
fn reflect(view: V, light: V, alpha: f64) -> (f64, f64) {
    if light[2] <= 0.0 || view[2] <= 0.0 {
        return (0.0, 0.0);
    }
    let half = unit(add(view, light));
    let a2 = alpha * alpha;
    let d = half[2] * half[2] * (a2 - 1.0) + 1.0;
    let d = a2 / (PI * d * d);
    let lambda = |c: f64| (a2 + (1.0 - a2) * c * c).sqrt();
    let v = 0.5 / (light[2] * lambda(view[2]) + view[2] * lambda(light[2]));
    (d * v * light[2], d * half[2] / (4.0 * dot(view, half)))
}

/// A direction of light for two numbers between 0 and 1.
fn sample(view: V, alpha: f64, u: f64, v: f64) -> V {
    let r = alpha * (u / (1.0 - u)).sqrt();
    let angle = 2.0 * PI * v;
    let half = unit([r * angle.cos(), r * angle.sin(), 1.0]);
    add(scale(half, 2.0 * dot(view, half)), scale(view, -1.0))
}

fn grid() -> impl Iterator<Item = (f64, f64)> {
    let at = |i: usize| (i as f64 + 0.5) / SAMPLES as f64;
    (0..SAMPLES * SAMPLES).map(move |i| (at(i % SAMPLES), at(i / SAMPLES)))
}

/// How much is reflected in all: times the reflection from straight ahead, and in any case; and the mean direction.
fn total(view: V, alpha: f64) -> ([f64; 2], V) {
    let (mut one, mut two, mut mean) = (0.0, 0.0, [0.0; 3]);
    for (u, v) in grid() {
        let light = sample(view, alpha, u, v);
        let (f, p) = reflect(view, light, alpha);
        if p > 0.0 {
            let w = f / p;
            let half = unit(add(view, light));
            let edge = (1.0 - dot(view, half)).max(0.0).powi(5);
            one += w * (1.0 - edge);
            two += w * edge;
            mean = add(mean, scale(light, w));
        }
    }
    let n = (SAMPLES * SAMPLES) as f64;
    // The other direction across is as likely, so it doesn't count.
    mean[1] = 0.0;
    ([one / n, two / n], unit(mean))
}

/// A cosine that was bent by a matrix.
struct Bent {
    m: [V; 3],
    inverse: [V; 3],
    determinant: f64,
}

fn apply(m: &[V; 3], v: V) -> V {
    add(add(scale(m[0], v[0]), scale(m[1], v[1])), scale(m[2], v[2]))
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Bent {
    /// Around the mean direction, with widths along and across, and a skew.
    fn new(mean: V, p: [f64; 3]) -> Self {
        let (x, y, z) = ([mean[2], 0.0, -mean[0]], [0.0, 1.0, 0.0], mean);
        let m = [scale(x, p[0]), scale(y, p[1]), add(scale(x, p[2]), z)];
        let determinant = dot(m[0], cross(m[1], m[2]));
        let rows = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])]
            .map(|r| scale(r, 1.0 / determinant));
        let inverse = std::array::from_fn(|c| std::array::from_fn(|r| rows[r][c]));
        Self {
            m,
            inverse,
            determinant: determinant.abs(),
        }
    }

    fn density(&self, light: V) -> f64 {
        let before = unit(apply(&self.inverse, light));
        let after = apply(&self.m, before);
        let length = dot(after, after).sqrt();
        before[2].max(0.0) / PI * length.powi(3) / self.determinant
    }

    fn sample(&self, u: f64, v: f64) -> V {
        let (r, angle) = (u.sqrt(), 2.0 * PI * v);
        unit(apply(
            &self.m,
            [r * angle.cos(), r * angle.sin(), (1.0 - u).sqrt()],
        ))
    }
}

/// How different both are.
fn error(view: V, alpha: f64, mean: V, whole: f64, p: [f64; 3]) -> f64 {
    let p = [p[0].abs().max(1e-7), p[1].abs().max(1e-7), p[2]];
    let bent = Bent::new(mean, p);
    let mut sum = 0.0;
    let mut one = |light: V| {
        let (f, density) = reflect(view, light, alpha);
        let other = bent.density(light);
        let off = (f - whole * other).abs();
        if density + other > 0.0 {
            sum += off.powi(3) / (density + other);
        }
    };
    for (u, v) in grid() {
        one(sample(view, alpha, u, v));
        one(bent.sample(u, v));
    }
    sum
}

/// Nelder and Mead's method.
fn smallest(start: [f64; 3], step: f64, f: impl Fn([f64; 3]) -> f64) -> [f64; 3] {
    let mut points: Vec<([f64; 3], f64)> = (0..4)
        .map(|i| {
            let mut p = start;
            if i > 0 {
                p[i - 1] += step;
            }
            (p, f(p))
        })
        .collect();
    for _ in 0..200 {
        points.sort_by(|a, b| a.1.total_cmp(&b.1));
        if (points[3].1 - points[0].1).abs() <= 1e-7 * points[0].1.abs() {
            break;
        }
        let center: [f64; 3] =
            std::array::from_fn(|i| (points[0].0[i] + points[1].0[i] + points[2].0[i]) / 3.0);
        let toward = |k: f64| {
            let p: [f64; 3] = std::array::from_fn(|i| center[i] + k * (points[3].0[i] - center[i]));
            (p, f(p))
        };
        let across = toward(-1.0);
        let next = if across.1 < points[0].1 {
            let far = toward(-2.0);
            if far.1 < across.1 { far } else { across }
        } else if across.1 < points[2].1 {
            across
        } else {
            let near = toward(if across.1 < points[3].1 { -0.5 } else { 0.5 });
            if near.1 < points[3].1.min(across.1) {
                near
            } else {
                let best = points[0].0;
                for p in &mut points[1..] {
                    p.0 = std::array::from_fn(|i| best[i] + 0.5 * (p.0[i] - best[i]));
                    p.1 = f(p.0);
                }
                continue;
            }
        };
        points[3] = next;
    }
    points.sort_by(|a, b| a.1.total_cmp(&b.1));
    points[0].0
}

fn view(step: f64) -> V {
    // Small steps where the direction is nearly along the surface.
    let t = 1.0 - step / (SIZE - 1) as f64;
    let cos = (t * t).max(1e-4);
    [(1.0 - cos * cos).sqrt(), 0.0, cos]
}

fn alpha(step: f64) -> f64 {
    (step / (SIZE - 1) as f64).max(SMOOTHEST).powi(2)
}

fn main() {
    let mut table = vec![[0.0_f64; 8]; SIZE * SIZE];
    for r in (0..SIZE).rev() {
        let a = alpha(r as f64);
        let mut last = [1.0, 1.0, 0.0];
        for t in 0..SIZE {
            let v = view(t as f64);
            let (parts, mean) = total(v, a);
            let whole = parts[0] + parts[1];
            let mean = if t == 0 { [0.0, 0.0, 1.0] } else { mean };
            if t == 0 {
                // Begin with the result for the next rougher one.
                last = if r + 1 == SIZE {
                    [1.0, 1.0, 0.0]
                } else {
                    [a.sqrt().min(1.0), a.sqrt().min(1.0), 0.0]
                };
                // The same all around.
                let best = smallest(last, 0.05, |p| error(v, a, mean, whole, [p[0], p[0], 0.0]));
                last = [best[0].abs(), best[0].abs(), 0.0];
            } else {
                let step = last[0].min(0.05);
                let best = smallest(last, step, |p| error(v, a, mean, whole, p));
                last = [best[0].abs().max(1e-7), best[1].abs().max(1e-7), best[2]];
            }
            let i = Bent::new(mean, last).inverse;
            // Only the ratios count. Divided by the one in the middle, all change slowly.
            let k = 1.0 / i[1][1];
            table[r * SIZE + t] = [
                i[0][0] * k,
                i[2][0] * k,
                i[0][2] * k,
                i[2][2] * k,
                parts[0],
                parts[1],
                0.0,
                0.0,
            ];
        }
        eprintln!("{r:2} {:?}", table[r * SIZE + SIZE / 2].map(|v| v as f32));
    }
    let bytes: Vec<u8> = table
        .iter()
        .flatten()
        .flat_map(|&v| to_half(v as f32).to_le_bytes())
        .collect();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tables.bin");
    std::fs::write(path, bytes).expect("src/ can be written");

    // Between the entries it has to be right too.
    let mut worst = [(0.0_f64, 0, 0); 2];
    for r in 0..SIZE - 1 {
        for t in 0..SIZE - 1 {
            let (parts, _) = total(view(t as f64 + 0.5), alpha(r as f64 + 0.5));
            for i in 0..2 {
                let mean = (table[r * SIZE + t][4 + i]
                    + table[r * SIZE + t + 1][4 + i]
                    + table[(r + 1) * SIZE + t][4 + i]
                    + table[(r + 1) * SIZE + t + 1][4 + i])
                    / 4.0;
                let off = (mean - parts[i]).abs();
                if off > worst[i].0 {
                    worst[i] = (off, r, t);
                }
            }
        }
    }
    eprintln!("between entries, totals are off by {worst:.4?} at most, with the row and column");
}
