//! Triangles on a grid of pixels, without a graphics card, by the same rules: corners are rounded to 256ths of a pixel, and a
//! sample on an edge that two triangles share belongs to exactly one of them.

use crate::math::Projection;
use crate::math::Vec3;

/// Pixels to a side of the squares that a picture is divided into.
pub(crate) const TILE: usize = 64;

/// Where the four samples of a pixel are, in 256ths from its upper left corner, as all graphics devices have them.
pub(crate) const SAMPLES: [[i64; 2]; 4] = [[96, 32], [224, 96], [32, 160], [160, 224]];
/// The same for one sample.
pub(crate) const MIDDLE: [[i64; 2]; 1] = [[128, 128]];

/// A triangle in a picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Triangle {
    /// Its corners in 256ths of a pixel, clockwise as seen on the screen.
    at: [[i32; 2]; 3],
    depth: [f32; 3],
}

/// An area of pixels: the first column and row, and those after the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    pub const NONE: Self = Self {
        x0: i32::MAX,
        y0: i32::MAX,
        x1: i32::MIN,
        y1: i32::MIN,
    };

    /// What is around both.
    pub fn or(self, o: Self) -> Self {
        if o.is_empty() {
            return self;
        }
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    /// How many pixels are in it.
    pub fn pixels(self) -> usize {
        if self.is_empty() {
            0
        } else {
            (self.x1 - self.x0) as usize * (self.y1 - self.y0) as usize
        }
    }

    /// What is in both.
    pub fn and(self, o: Self) -> Self {
        Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    pub fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

/// Where points of the space of a [`Projection`] are on the grid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    pub area: Area,
    half: [f32; 2],
    middle: [f32; 2],
    /// How far beyond the edges corners can be, as a factor.
    guard: f32,
}

impl Screen {
    pub fn new(area: Area) -> Self {
        let size = [(area.x1 - area.x0) as f32, (area.y1 - area.y0) as f32];
        Self {
            area,
            half: size.map(|v| v * 0.5),
            middle: [
                area.x0 as f32 + size[0] * 0.5,
                area.y0 as f32 + size[1] * 0.5,
            ],
            // Never less than the picture, also if that is larger. Numbers are large enough for it.
            guard: (16384.0 / size[0].max(size[1]).max(1.0)).max(1.0),
        }
    }

    /// Pixels to the right and down, times `w`.
    pub fn times_w(&self, [x, y, _, w]: [f32; 4]) -> [f64; 3] {
        let at = |v: f32, half: f32, middle: f32| {
            f64::from(v) * f64::from(half) + f64::from(middle) * f64::from(w)
        };
        [
            at(x, self.half[0], self.middle[0]),
            at(-y, self.half[1], self.middle[1]),
            f64::from(w),
        ]
    }

    fn place(&self, [x, y, z, w]: [f32; 4]) -> ([i32; 2], f32) {
        let k = 1.0 / w;
        let at = |v: f32, half: f32, middle: f32| ((v * k * half + middle) * 256.0).round() as i32;
        (
            [
                at(x, self.half[0], self.middle[0]),
                at(-y, self.half[1], self.middle[1]),
            ],
            z * k,
        )
    }

    /// Adds what can be seen of a triangle, given by its corners times `w`. `side` says which side has to be seen: the front
    /// if it is 1, whose corners go around counterclockwise, the back if it is -1, and any if it is 0.
    pub fn add(&self, corners: [[f32; 4]; 3], side: i32, out: &mut Vec<Triangle>) {
        let inside = |[x, y, z, w]: [f32; 4]| {
            let g = self.guard * w;
            z >= 0.0 && w > 0.0 && x.abs() <= g && y.abs() <= g
        };
        if corners.iter().all(|&c| inside(c)) {
            let [a, b, c] = corners.map(|c| self.place(c));
            out.extend(Triangle::new([a, b, c], side));
            return;
        }
        // Cuts off what is too near, or too far beyond the edges.
        let g = self.guard;
        let planes: [fn([f32; 4], f32) -> f32; 5] = [
            |[_, _, z, _], _| z,
            |[x, _, _, w], g| g * w - x,
            |[x, _, _, w], g| g * w + x,
            |[_, y, _, w], g| g * w - y,
            |[_, y, _, w], g| g * w + y,
        ];
        let mut shape = corners.to_vec();
        for plane in planes {
            let n = shape.len();
            let mut cut = Vec::with_capacity(n + 1);
            for i in 0..n {
                let (p, q) = (shape[i], shape[(i + 1) % n]);
                let (a, b) = (plane(p, g), plane(q, g));
                if a >= 0.0 {
                    cut.push(p);
                }
                if (a >= 0.0) != (b >= 0.0) {
                    // Always from the same side, so that neighbors get the same point.
                    let (p, q, a, b) = if a >= 0.0 { (p, q, a, b) } else { (q, p, b, a) };
                    let t = a / (a - b);
                    cut.push(std::array::from_fn(|k| p[k] + (q[k] - p[k]) * t));
                }
            }
            shape = cut;
        }
        if shape.len() < 3 || shape.iter().any(|p| p[3] <= 0.0 || !p[3].is_finite()) {
            return;
        }
        let places: Vec<_> = shape.into_iter().map(|c| self.place(c)).collect();
        for i in 2..places.len() {
            out.extend(Triangle::new([places[0], places[i - 1], places[i]], side));
        }
    }

    /// Whether all corners are beyond the same edge.
    pub fn misses(corners: &[[f32; 4]; 3]) -> bool {
        let all = |f: fn(&[f32; 4]) -> bool| corners.iter().all(f);
        all(|c| c[0] > c[3])
            || all(|c| c[0] < -c[3])
            || all(|c| c[1] > c[3])
            || all(|c| c[1] < -c[3])
            || all(|c| c[2] < 0.0)
    }
}

impl Triangle {
    fn new(corners: [([i32; 2], f32); 3], side: i32) -> Option<Self> {
        let [(a, z0), (mut b, mut z1), (mut c, mut z2)] = corners;
        let area = cross(a, b, c);
        // Rows go down, so what is counterclockwise has a negative area.
        if area == 0 || side != 0 && (area < 0) != (side > 0) {
            return None;
        }
        if area < 0 {
            std::mem::swap(&mut b, &mut c);
            std::mem::swap(&mut z1, &mut z2);
        }
        Some(Self {
            at: [a, b, c],
            depth: [z0, z1, z2],
        })
    }

    /// The pixels that it may touch.
    pub fn area(&self) -> Area {
        let [a, b, c] = self.at;
        let low = |i: usize| a[i].min(b[i]).min(c[i]) >> 8;
        let high = |i: usize| (a[i].max(b[i]).max(c[i]) >> 8) + 1;
        Area {
            x0: low(0),
            y0: low(1),
            x1: high(0),
            y1: high(1),
        }
    }

    /// The depth at the middle of a pixel, and how it changes to the right and down.
    pub fn depth_at(&self, x: i32, y: i32) -> [f32; 3] {
        let [a, b, c] = self.at.map(|p| p.map(f64::from));
        let [z0, z1, z2] = self.depth.map(f64::from);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let k = 1.0 / (u[0] * v[1] - u[1] * v[0]);
        let (dz1, dz2) = (z1 - z0, z2 - z0);
        let dx = (dz1 * v[1] - dz2 * u[1]) * k;
        let dy = (dz2 * u[0] - dz1 * v[0]) * k;
        let (px, py) = (
            f64::from(x) * 256.0 + 128.0 - a[0],
            f64::from(y) * 256.0 + 128.0 - a[1],
        );
        [
            (z0 + dx * px + dy * py) as f32,
            (dx * 256.0) as f32,
            (dy * 256.0) as f32,
        ]
    }

    /// Calls `row(sample, y, from, to)` for the pixels of each row whose sample is in the triangle.
    pub fn rows(
        &self,
        samples: &[[i64; 2]],
        area: Area,
        mut row: impl FnMut(usize, i32, i32, i32),
    ) {
        let own = self.area().and(area);
        if own.is_empty() {
            return;
        }
        let [a, b, c] = self.at.map(|p| p.map(i64::from));
        // For each edge how its function changes with x and y, and its value at the origin. Points on the inner side have
        // values above 0, and those on it count if it is an upper or a left edge.
        let edge = |p: [i64; 2], q: [i64; 2]| {
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let upper_left = dy < 0 || dy == 0 && dx > 0;
            [-dy, dx, dy * p[0] - dx * p[1] - i64::from(!upper_left)]
        };
        let edges = [edge(a, b), edge(b, c), edge(c, a)];
        for (s, [sx, sy]) in samples.iter().enumerate() {
            for y in own.y0..own.y1 {
                let py = i64::from(y) * 256 + sy;
                let (mut from, mut to) = (i64::from(own.x0), i64::from(own.x1));
                for [ex, ey, e] in edges {
                    // Where `value + step * x >= 0`.
                    let (value, step) = (ex * sx + ey * py + e, ex * 256);
                    if step > 0 {
                        if value + step * from < 0 {
                            from = from.max((-value + step - 1).div_euclid(step));
                        }
                    } else if step < 0 {
                        if value + step * (to - 1) < 0 {
                            to = to.min(value.div_euclid(-step) + 1);
                        }
                    } else if value < 0 {
                        to = from;
                    }
                    if from >= to {
                        break;
                    }
                }
                if from < to {
                    row(s, y, from as i32, to as i32);
                }
            }
        }
    }
}

fn cross(a: [i32; 2], b: [i32; 2], c: [i32; 2]) -> i64 {
    let [ax, ay, bx, by, cx, cy] = [a[0], a[1], b[0], b[1], c[0], c[1]].map(i64::from);
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

/// How much each corner of a triangle counts at a point of the screen, seen with perspective.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shares([[f64; 3]; 3]);

impl Shares {
    pub fn new(screen: &Screen, corners: [[f32; 4]; 3]) -> Self {
        // Olano and Greer, "Triangle Scan Conversion using 2D Homogeneous Coordinates", 1997: this also works for corners
        // behind the viewer.
        let [a, b, c] = corners.map(|c| screen.times_w(c));
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        Self([cross(b, c), cross(c, a), cross(a, b)])
    }

    /// At a point in pixels.
    pub fn at(&self, x: f64, y: f64) -> [f32; 3] {
        let v = self.0.map(|e| e[0] * x + e[1] * y + e[2]);
        let sum = v[0] + v[1] + v[2];
        let k = if sum == 0.0 { 0.0 } else { 1.0 / sum };
        v.map(|v| (v * k) as f32)
    }
}

/// Points of a mesh, taken to a picture.
pub(crate) fn corners(p: &Projection, at: [Vec3; 3]) -> [[f32; 4]; 3] {
    at.map(|v| p.apply(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        x0: 0,
        y0: 0,
        x1: 64,
        y1: 48,
    };

    fn random(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1 << 24) as f32
    }

    /// Triangles around a point cover everything around it once, whatever they are.
    #[test]
    fn neighbors_share_no_sample_and_leave_none_out() {
        let screen = Screen::new(AREA);
        let mut seed = 5;
        for round in 0..200 {
            let corner = |x: f32, y: f32| [x, y, 0.5, 1.0];
            let on_grid = |v: f32| (v * 24.0).round() / 24.0;
            let mut middle = [random(&mut seed) * 1.6 - 0.8, random(&mut seed) * 1.6 - 0.8];
            if round % 2 == 0 {
                // Edges through samples.
                middle = [on_grid(middle[0]), on_grid(middle[1])];
            }
            let around = [
                corner(-3.0, -1.0),
                corner(1.0, -2.0),
                corner(2.5, 0.3),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ];
            let mut counts = vec![0; 64 * 48 * 4];
            let mut triangles = Vec::new();
            for i in 0..5 {
                let c = [corner(middle[0], middle[1]), around[i], around[(i + 1) % 5]];
                screen.add(c, 0, &mut triangles);
            }
            for t in &triangles {
                t.rows(&SAMPLES, AREA, |s, y, from, to| {
                    for x in from..to {
                        counts[(y as usize * 64 + x as usize) * 4 + s] += 1;
                    }
                });
            }
            assert!(counts.iter().all(|&c| c == 1), "round {round}");
        }
    }

    /// Compares rows with a test of every sample.
    #[test]
    fn rows_are_what_edges_say() {
        let screen = Screen::new(AREA);
        let mut seed = 9;
        for _ in 0..300 {
            let mut corner = || {
                [
                    random(&mut seed) * 3.0 - 1.5,
                    random(&mut seed) * 3.0 - 1.5,
                    0.5,
                    1.0,
                ]
            };
            let c = [corner(), corner(), corner()];
            let mut out = Vec::new();
            screen.add(c, 0, &mut out);
            let Some(t) = out.first() else { continue };
            let mut got = vec![false; 64 * 48];
            t.rows(&MIDDLE, AREA, |_, y, from, to| {
                got[y as usize * 64 + from as usize..y as usize * 64 + to as usize].fill(true);
            });
            for y in 0..48 {
                for x in 0..64 {
                    let p = [x * 256 + 128, y * 256 + 128];
                    let [a, b, c] = t.at;
                    let e = [cross(a, b, p), cross(b, c, p), cross(c, a, p)];
                    let right = got[(y * 64 + x) as usize];
                    if e.iter().all(|&e| e > 0) {
                        assert!(right, "{x} {y} {t:?}");
                    }
                    if e.iter().any(|&e| e < 0) {
                        assert!(!right, "{x} {y} {t:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn corners_behind_the_viewer() {
        let screen = Screen::new(AREA);
        // A floor that goes on behind the viewer, one unit below: it covers the lower half.
        let p = |x: f32, z: f32| {
            let (near, far) = (0.1, 100.0);
            [x, -1.0, (z - near) * far / (far - near), z]
        };
        let (a, b, c, d) = (
            p(-1000.0, -50.0),
            p(1000.0, -50.0),
            p(1000.0, 99.0),
            p(-1000.0, 99.0),
        );
        let mut out = Vec::new();
        screen.add([a, b, c], 0, &mut out);
        screen.add([a, c, d], 0, &mut out);
        let mut counts = vec![0; 64 * 48];
        for t in &out {
            t.rows(&MIDDLE, AREA, |_, y, from, to| {
                for x in from..to {
                    counts[y as usize * 64 + x as usize] += 1;
                    let [z, dx, dy] = t.depth_at(0, 0);
                    let z = z + dx * x as f32 + dy * y as f32;
                    // The distance there.
                    let own = 24.0 / (y as f32 + 0.5 - 24.0);
                    let right = (own - 0.1) * 100.0 / 99.9 / own;
                    assert!((z - right).abs() < 1e-3, "{x} {y} {z} {right}");
                }
            });
        }
        assert!(counts[..64 * 24].iter().all(|&c| c == 0));
        assert!(counts[64 * 25..].iter().all(|&c| c == 1));
        // And what counts at a pixel gives the point there.
        let shares = Shares::new(&screen, [a, b, c]);
        let s = shares.at(40.5, 40.5);
        let z: f32 = s.iter().zip([a, b, c]).map(|(s, c)| s * c[3]).sum();
        assert!((z - 24.0 / 16.5).abs() < 1e-4, "{z}");
    }
}
