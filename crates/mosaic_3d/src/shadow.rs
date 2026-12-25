//! How much of a light reaches a place. `gpu/shadow.glsl` does the same.
//!
//! The shadow of a light with a size is soft, and softer the farther away the thing is that casts it: Fernando,
//! "Percentage-Closer Soft Shadows", 2005. What is looked up in the texture is compared with the plane of the surface at
//! exactly that texel, so surfaces don't shadow themselves, and there is no gap between things and their shadows.

use crate::frame::Shadow;
use crate::math::{Vec3, floor, vec3};
use crate::shade::{Lamp, SUN};

/// The texture with all shadows, and how to look at it.
#[derive(Clone, Copy)]
pub(crate) struct Shadows<'a> {
    pub shadows: &'a [Shadow],
    pub depths: &'a [f32],
    /// Texels to a side of the texture.
    pub size: usize,
    /// How often to look at it for soft shadows.
    pub samples: u32,
}

/// One of the shadows, for one place.
struct Look<'a> {
    all: &'a Shadows<'a>,
    shadow: &'a Shadow,
    /// The place in the tile, in texels.
    at: [f32; 2],
    /// The depth there, and how the depth of the surface changes per texel.
    depth: f32,
    slope: [f32; 2],
    /// How far off depths may be.
    slack: f32,
}

fn dot4(a: [f32; 4], p: Vec3) -> f32 {
    a[0] * p.x + a[1] * p.y + a[2] * p.z + a[3]
}

fn along(a: [f32; 4], d: Vec3) -> f32 {
    a[0] * d.x + a[1] * d.y + a[2] * d.z
}

impl Shadows<'_> {
    /// The share of a lamp's light that reaches a place, whose flat surface has this normal. `noise` is a number from 0 to 1
    /// that differs from pixel to pixel.
    pub fn light(&self, lamp: &Lamp, at: Vec3, flat: Vec3, noise: f32) -> f32 {
        if lamp.kind[1] < 0.0 {
            return 1.0;
        }
        let first = lamp.kind[1] as usize;
        let count = lamp.kind[2] as usize;
        if lamp.kind[0] == SUN {
            // The first one that has the place in it. Which one that is differs at their borders, so that nobody sees them.
            for shadow in &self.shadows[first..first + count] {
                let [k, a, b, _] = shadow.scale;
                let (x, y) = (dot4(shadow.right, at) * k, dot4(shadow.up, at) * k);
                let depth = a + b * dot4(shadow.ahead, at);
                if x.abs().max(y.abs()) <= 1.0 - shadow.tile[3] && depth <= 1.0 {
                    return self.look(shadow, at, flat, lamp.kind[3], noise);
                }
            }
            return 1.0;
        }
        let mut index = first;
        if count == 6 {
            let d = at - vec3(lamp.at[0], lamp.at[1], lamp.at[2]);
            let a = d.abs();
            index += if a.x >= a.y && a.x >= a.z {
                usize::from(d.x < 0.0)
            } else if a.y >= a.z {
                2 + usize::from(d.y < 0.0)
            } else {
                4 + usize::from(d.z < 0.0)
            };
        }
        self.look(&self.shadows[index], at, flat, lamp.kind[3], noise)
    }

    fn look(&self, shadow: &Shadow, at: Vec3, flat: Vec3, softness: f32, noise: f32) -> f32 {
        if shadow.is_empty() {
            return 1.0;
        }
        let [k, a, b, off] = shadow.scale;
        let half = shadow.tile[2] * 0.5;
        let (x, y, far) = (
            dot4(shadow.right, at),
            dot4(shadow.up, at),
            dot4(shadow.ahead, at),
        );
        // The plane of the surface, as seen from the light.
        let n = [
            along(shadow.right, flat),
            along(shadow.up, flat),
            along(shadow.ahead, flat),
        ];
        // `m` is what the depth depends on, and it changes evenly across the tile.
        let (sx, sy, m, mx, my, off) = if off < 0.0 {
            if far <= 0.0 {
                return 1.0;
            }
            let m = 1.0 / far;
            let c = n[0] * x + n[1] * y + n[2] * far;
            // The distance of the light from the plane. It isn't 0, because slopes have to end somewhere.
            let c = if c < 0.0 {
                c.min(far * -0.01)
            } else {
                c.max(far * 0.01)
            };
            (x * m, y * m, m, n[0] / c, n[1] / c, -off * m * m)
        } else {
            let c = if n[2] < 0.0 {
                n[2].min(-0.01)
            } else {
                n[2].max(0.01)
            };
            (x, y, far, -n[0] / c, -n[1] / c, off)
        };
        // From units to texels, whose rows go down.
        let texel = 1.0 / (k * half);
        let look = Look {
            all: self,
            shadow,
            at: [(sx * k + 1.0) * half, (1.0 - sy * k) * half],
            depth: a + b * m,
            slope: [b * mx * texel, -b * my * texel],
            slack: 1.5e-5 + ((mx.abs() + my.abs()) * (texel * 0.02) + off) * b.abs(),
        };
        // How wide half of the blurred edge is, in texels, for a difference in depth of 1.
        let wide = k * softness / b.abs() * half;
        look.light(wide, shadow.tile[3] * half, noise)
    }
}

impl Look<'_> {
    /// The depth of what is there, minus that of the surface.
    fn behind(&self, x: f32, y: f32) -> f32 {
        let last = self.shadow.tile[2] - 1.0;
        let whole = |v: f32| v.clamp(0.0, last) as i32 as f32;
        let (x, y) = (whole(x), whole(y));
        let (column, row) = (
            (self.shadow.tile[0] + x) as usize,
            (self.shadow.tile[1] + y) as usize,
        );
        let there = self.all.depths[row * self.all.size + column];
        let own = self.depth
            + self.slope[0] * (x + 0.5 - self.at[0])
            + self.slope[1] * (y + 0.5 - self.at[1]);
        there - own
    }

    fn light(&self, wide: f32, limit: f32, noise: f32) -> f32 {
        // Places on a disc that are equally far away from each other, turned by a different angle for each pixel: Vogel, "A
        // better way to construct the sunflower head", 1979.
        const GOLDEN: (f32, f32) = (-0.737_368_9, 0.675_490_3);
        let n = self.all.samples;
        if n == 0 || wide <= 0.0 {
            return self.sharp();
        }
        let (sin, cos) = crate::math::sin_cos(f64::from(noise) * 360.0);
        let turn = (cos as f32, sin as f32);
        let next = |t: (f32, f32)| {
            (
                t.0 * GOLDEN.0 - t.1 * GOLDEN.1,
                t.0 * GOLDEN.1 + t.1 * GOLDEN.0,
            )
        };
        let disc = |count: u32, radius: f32, each: &mut dyn FnMut(f32)| {
            let mut t = turn;
            for i in 0..count {
                let r = ((i as f32 + 0.5) / count as f32).sqrt() * radius;
                each(self.behind(self.at[0] + t.0 * r, self.at[1] + t.1 * r));
                t = next(t);
            }
        };
        // What is between here and the light, on average. The limit can be less than a texel.
        let search = (wide * self.depth).min(limit).max(1.0);
        let (mut sum, mut count) = (0.0, 0.0);
        disc(n.div_ceil(2).max(8), search, &mut |behind| {
            if behind < -self.slack {
                sum -= behind;
                count += 1.0;
            }
        });
        if count == 0.0 {
            return 1.0;
        }
        let radius = (wide * sum / count).min(limit);
        if radius <= 2.0 {
            return self.sharp();
        }
        let mut lit = 0.0;
        disc(n, radius, &mut |behind| {
            if behind >= -self.slack {
                lit += 1.0;
            }
        });
        lit / n as f32
    }

    /// An edge as sharp as the texture allows without steps: the average over a square of three texels.
    fn sharp(&self) -> f32 {
        // Four texels each way, of which the first and the last count in part. For each: where it is, how much the depth of the
        // surface changes to there, and how much it counts.
        let last = self.shadow.tile[2] - 1.0;
        let texels = |axis: usize| -> [(usize, f32, f32); 4] {
            let start = self.at[axis] - 1.5;
            let first = floor(start);
            let part = start - first;
            let counts = [1.0 - part, 1.0, 1.0, part];
            std::array::from_fn(|i| {
                let v = (first + i as f32).clamp(0.0, last);
                (
                    (self.shadow.tile[axis] + v) as usize,
                    self.slope[axis] * (v + 0.5 - self.at[axis]),
                    counts[i],
                )
            })
        };
        let (columns, rows) = (texels(0), texels(1));
        let mut sum = 0.0;
        for (row, down, count_y) in rows {
            let depths = &self.all.depths[row * self.all.size..];
            for (column, right, count_x) in columns {
                if depths[column] - (self.depth + right + down) >= -self.slack {
                    sum += count_x * count_y;
                }
            }
        }
        sum / 9.0
    }
}
