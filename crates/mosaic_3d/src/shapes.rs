//! Meshes for common shapes. All of them are around the origin and have places for textures.
//!
//! Round ones know how they were made, so painters take one with fewer corners where nobody could see the difference.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::math::{Matrix, Vec3, sin_cos, vec3};
use crate::mesh::{Mesh, Parts};

/// A point of an outline that is turned around the axis that goes up.
#[derive(Clone, Copy)]
struct Ring {
    radius: f32,
    y: f32,
    /// The normal: outwards, and up.
    normal: (f32, f32),
    /// The place in textures from top to bottom.
    v: f32,
}

/// Around a full turn. Few enough that they cost little, and enough that large ones look round.
const AROUND: u32 = 64;
/// How often this is halved for small ones.
pub(crate) const LEVELS: usize = 3;
/// How far a circle may be from a shape with fewer corners, in pixels or texels. Four samples in a pixel show no less.
const OFF: f32 = 0.25;

/// How a round shape is made.
#[derive(Clone, Copy)]
pub(crate) struct Recipe {
    /// From its sizes, and how many corners there are around a full turn.
    make: fn([f32; 4], u32) -> Mesh,
    sizes: [f32; 4],
    /// The radius of its largest circle along each axis, or 0 where nothing is round.
    round: Vec3,
}

impl Recipe {
    fn mesh(self) -> Mesh {
        let mut mesh = (self.make)(self.sizes, AROUND);
        mesh.recipe = Some(self);
        mesh
    }

    /// The same shape, whose number of corners was halved so often.
    pub fn smaller(self, level: usize) -> Mesh {
        (self.make)(self.sizes, AROUND >> level)
    }

    /// How often the number of corners can be halved, if the shape is placed like this and a unit takes so many pixels.
    pub fn level(&self, world: &Matrix, size: f32) -> usize {
        // Squares, because this is asked for everything in every picture, and roots take longer than all the rest.
        let square = |v: Vec3| v.dot(v);
        let axes = vec3(square(world.x), square(world.y), square(world.z));
        let radius = (axes * self.round * self.round).largest() * size * size;
        // A line between two of n corners is r (1 - cos(pi / n)) away from the circle, which is nearly r pi^2 / (2 n^2).
        let fits = |level: usize| {
            let n = (AROUND >> level) as f32;
            let largest = OFF * 2.0 / (PI * PI) * n * n;
            radius <= largest * largest
        };
        (1..=LEVELS).rev().find(|&level| fits(level)).unwrap_or(0)
    }
}

/// Sine and cosine of an angle in degrees.
fn turn(degrees: f32) -> (f32, f32) {
    let (sin, cos) = sin_cos(f64::from(degrees));
    (sin as f32, cos as f32)
}

/// Turns pieces of an outline, each from top to bottom, around the axis that goes up.
fn lathe(pieces: &[Vec<Ring>], around: u32) -> Mesh {
    let mut parts = Parts::default();
    for piece in pieces {
        let first = parts.positions.len() as u32;
        for ring in piece {
            for i in 0..=around {
                let u = i as f32 / around as f32;
                // The seam is at the back.
                let (sin, cos) = turn(u * 360.0 + 180.0);
                parts
                    .positions
                    .push(vec3(ring.radius * sin, ring.y, ring.radius * cos));
                let (out, up) = ring.normal;
                parts.normals.push(vec3(out * sin, up, out * cos));
                // At a tip all of a row is one point. Half a step keeps textures straight there: to the right at an upper one,
                // and to the left at a lower one.
                let half = if ring.radius == 0.0 {
                    0.5 / AROUND as f32
                } else {
                    0.0
                };
                parts.uvs.push([u + half.copysign(up), ring.v]);
            }
        }
        for (row, pair) in piece.windows(2).enumerate() {
            for i in 0..around {
                let a = first + row as u32 * (around + 1) + i;
                let b = a + around + 1;
                if pair[1].radius > 0.0 {
                    parts.indices.extend([a, b, b + 1]);
                }
                if pair[0].radius > 0.0 {
                    parts.indices.extend([a, b + 1, a + 1]);
                }
            }
        }
    }
    finish(parts)
}

/// Parts that were made here fit together.
fn finish(mut parts: Parts) -> Mesh {
    if parts.indices.is_empty() {
        // A mesh without a list of triangles would take all vertices in their order.
        parts = Parts::default();
    }
    Mesh::new(parts).unwrap_or_else(|_| {
        // Sizes that aren't numbers give nothing.
        Mesh::new(Parts::default()).expect("nothing is always right")
    })
}

/// A flat circle that looks up or down, with a round hole in its middle.
fn disc(radius: f32, hole: f32, y: f32, up: bool, around: u32) -> Mesh {
    let side = if up { 1.0 } else { -1.0 };
    let mut parts = Parts::default();
    // As a part of the radius.
    let inner = if hole > 0.0 { hole / radius } else { 0.0 };
    if inner >= 1.0 {
        return finish(parts);
    }
    let mut add = |out: f32, sin: f32, cos: f32| {
        parts
            .positions
            .push(vec3(radius * out * sin, y, radius * out * cos));
        parts
            .uvs
            .push([0.5 + out * sin * 0.5, 0.5 + out * cos * side * 0.5]);
    };
    // Without a hole all of the inner circle is one point.
    let has_hole = inner > 0.0;
    if !has_hole {
        add(0.0, 0.0, 0.0);
    }
    for i in 0..=around {
        let (sin, cos) = turn(i as f32 / around as f32 * 360.0);
        if has_hole {
            add(inner, sin, cos);
        }
        add(1.0, sin, cos);
    }
    for i in 0..around {
        let mut triangle = |a: u32, b: u32, c: u32| {
            parts.indices.extend(if up { [a, b, c] } else { [a, c, b] });
        };
        if has_hole {
            triangle(2 * i, 2 * i + 1, 2 * i + 3);
            triangle(2 * i, 2 * i + 3, 2 * i + 2);
        } else {
            triangle(0, i + 1, i + 2);
        }
    }
    parts.normals = vec![vec3(0.0, side, 0.0); parts.positions.len()];
    finish(parts)
}

/// Several meshes as one.
fn join(meshes: &[Mesh]) -> Mesh {
    let mut parts = Parts::default();
    for mesh in meshes {
        let first = parts.positions.len() as u32;
        for v in mesh.vertices() {
            parts.positions.push(v.at);
            parts.normals.push(v.normal);
            parts.tangents.push(v.tangent);
            parts.uvs.push([v.uv[0], v.uv[1]]);
        }
        parts
            .indices
            .extend(mesh.indices().iter().map(|i| i + first));
    }
    finish(parts)
}

/// A quarter of a circle or more, as an outline from top to bottom, around `(center, y)`.
fn arc(
    center: f32,
    y: f32,
    radius: f32,
    from: f32,
    to: f32,
    steps: u32,
    v: (f32, f32),
) -> Vec<Ring> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            // Counted from straight up.
            let (out, up) = turn(from + (to - from) * t);
            // Exactly on the axis, so that tips are recognized.
            let r = center + radius * out;
            Ring {
                radius: if r.abs() < radius * 1e-6 { 0.0 } else { r },
                y: y + radius * up,
                normal: (out, up),
                v: v.0 + (v.1 - v.0) * t,
            }
        })
        .collect()
}

/// A box whose edges are round if the last of its sizes, the radius, isn't 0.
fn cuboid([width, height, depth, radius]: [f32; 4], around: u32) -> Mesh {
    let half = vec3(width, height, depth) * 0.5;
    // Each side is a grid, whose outer cells are bent around the edges and corners. With fewer steps, all corners are some of
    // those that there are with more.
    let steps = match around {
        _ if radius <= 0.0 => 0,
        AROUND.. => 6,
        around => (around / 8).min(3),
    };
    let mut parts = Parts::default();
    // The direction of each side, and where its texture goes to the right and down.
    for (normal, right, down) in [
        (Vec3::Z, Vec3::X, -Vec3::Y),
        (-Vec3::Z, -Vec3::X, -Vec3::Y),
        (Vec3::X, -Vec3::Z, -Vec3::Y),
        (-Vec3::X, Vec3::Z, -Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::Z),
        (-Vec3::Y, Vec3::X, -Vec3::Z),
    ] {
        let first = parts.positions.len() as u32;
        let row = 2 * steps + 2;
        // Which of both ends a step belongs to, and how far it goes to the edge: at most to the middle of the edge,
        // where the next side begins.
        let step = |i: u32| {
            let (end, k) = if i <= steps {
                (-1.0, steps - i)
            } else {
                (1.0, i - steps - 1)
            };
            let (sin, cos) = turn(45.0 * k as f32 / steps.max(1) as f32);
            (end, sin / cos)
        };
        let inner = half - Vec3::splat(radius);
        for j in 0..row {
            let (end_down, tilt_down) = step(j);
            for i in 0..row {
                let (end_right, tilt_right) = step(i);
                let out =
                    (normal + right * (end_right * tilt_right) + down * (end_down * tilt_down))
                        .normalized();
                let corner = (normal + right * end_right + down * end_down) * inner;
                let at = corner + out * radius;
                parts.positions.push(at);
                parts.normals.push(out);
                let place = |axis: Vec3| {
                    let full = (axis * half).abs();
                    let full = full.x + full.y + full.z;
                    0.5 + 0.5 * at.dot(axis) / if full > 0.0 { full } else { 1.0 }
                };
                parts.uvs.push([place(right), place(down)]);
            }
        }
        for j in 0..row - 1 {
            for i in 0..row - 1 {
                let a = first + j * row + i;
                let b = a + row;
                parts.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
            }
        }
    }
    finish(parts)
}

/// A cone with a radius at the top and one at the bottom, and a height.
fn cone([top, bottom, height, _]: [f32; 4], around: u32) -> Mesh {
    let y = height * 0.5;
    let normal = vec3(height, bottom - top, 0.0).normalized();
    let ring = |radius, y, v| Ring {
        radius,
        y,
        normal: (normal.x, normal.y),
        v,
    };
    // Textures and light are straight only if steps are small where the radius changes.
    let steps = if top == bottom { 1 } else { around / 4 };
    let side = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            ring(top + (bottom - top) * t, y - height * t, t)
        })
        .collect();
    let mut all = vec![lathe(&[side], around)];
    if top > 0.0 {
        all.push(disc(top, 0.0, y, true, around));
    }
    if bottom > 0.0 {
        all.push(disc(bottom, 0.0, -y, false, around));
    }
    join(&all)
}

fn capsule([radius, height, ..]: [f32; 4], around: u32) -> Mesh {
    let y = (height * 0.5 - radius).max(0.0);
    let bend = radius * FRAC_PI_2;
    let end = bend / (2.0 * bend + 2.0 * y).max(f32::MIN_POSITIVE);
    let steps = around / 4;
    let mut all = arc(0.0, y, radius, 0.0, 90.0, steps, (0.0, end));
    all.extend(arc(0.0, -y, radius, 90.0, 180.0, steps, (1.0 - end, 1.0)));
    lathe(&[all], around)
}

impl Mesh {
    /// A flat rectangle that looks up.
    pub fn plane(width: f32, depth: f32) -> Self {
        let (x, z) = (width * 0.5, depth * 0.5);
        finish(Parts {
            positions: vec![
                vec3(-x, 0.0, -z),
                vec3(-x, 0.0, z),
                vec3(x, 0.0, z),
                vec3(x, 0.0, -z),
            ],
            normals: vec![Vec3::Y; 4],
            uvs: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Parts::default()
        })
        .bulging(&[])
    }

    /// A flat rectangle that stands upright. It shows its front in the direction of Z.
    pub fn panel(width: f32, height: f32) -> Self {
        let (x, y) = (width * 0.5, height * 0.5);
        finish(Parts {
            positions: vec![
                vec3(-x, y, 0.0),
                vec3(-x, -y, 0.0),
                vec3(x, -y, 0.0),
                vec3(x, y, 0.0),
            ],
            normals: vec![Vec3::Z; 4],
            uvs: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Parts::default()
        })
        .bulging(&[])
    }

    /// A box. Every side has the whole texture.
    pub fn cuboid(width: f32, height: f32, depth: f32) -> Self {
        Self::rounded(width, height, depth, 0.0)
    }

    /// A box with round edges. Every side has the whole texture, without the edges.
    pub fn rounded(width: f32, height: f32, depth: f32, radius: f32) -> Self {
        let half = vec3(width, height, depth) * 0.5;
        let radius = radius.clamp(0.0, half.smallest().max(0.0));
        let sizes = [width, height, depth, radius];
        if radius > 0.0 {
            Recipe {
                make: cuboid,
                sizes,
                // As for a ball, and there are only 24 corners instead of 32.
                round: Vec3::splat(2.0 * radius * 1.8),
            }
            .mesh()
        } else {
            cuboid(sizes, AROUND)
        }
        .bulging(&sizes)
    }

    /// A ball.
    pub fn sphere(radius: f32) -> Self {
        Recipe {
            make: |[r, ..], n| lathe(&[arc(0.0, 0.0, r, 0.0, 180.0, n / 2, (0.0, 1.0))], n),
            sizes: [radius, 0.0, 0.0, 0.0],
            // Its corners are apart in two directions, so the middle between them is twice as far from it.
            round: Vec3::splat(2.0 * radius),
        }
        .mesh()
        .bulging(&[radius])
    }

    /// A cylinder that stands upright. [`Place::rod`](crate::Place::rod) lets it go from one point to another.
    pub fn cylinder(radius: f32, height: f32) -> Self {
        Self::cone(radius, radius, height)
    }

    /// A cone that stands upright, with a radius at the top, which may be 0, and one at the bottom.
    pub fn cone(top: f32, bottom: f32, height: f32) -> Self {
        let radius = top.max(bottom);
        Recipe {
            make: cone,
            sizes: [top, bottom, height, 0.0],
            round: vec3(radius, 0.0, radius),
        }
        .mesh()
        .bulging(&[top, bottom, height])
    }

    /// A cylinder with round ends that stands upright. `height` is that of all of it.
    pub fn capsule(radius: f32, height: f32) -> Self {
        Recipe {
            make: capsule,
            sizes: [radius, height, 0.0, 0.0],
            round: Vec3::splat(2.0 * radius),
        }
        .mesh()
        .bulging(&[radius])
    }

    /// A ring that lies flat: `radius` is that of the ring, `thickness` that of what it is made of.
    pub fn torus(radius: f32, thickness: f32) -> Self {
        // What it is made of has half as many corners, which counts four times.
        let (outer, tube) = (radius + thickness, 4.0 * thickness);
        Recipe {
            // From the inside over the top and back, which is from top to bottom as seen from outside.
            make: |[r, t, ..], n| lathe(&[arc(r, 0.0, t, -90.0, 270.0, n / 2, (0.0, 1.0))], n),
            sizes: [radius, thickness, 0.0, 0.0],
            round: vec3(outer + tube, tube, outer + tube),
        }
        .mesh()
    }

    /// A flat circle that looks up. With the radius of a hole in its middle, it is a flat ring.
    pub fn disc(radius: f32, hole: f32) -> Self {
        Recipe {
            make: |[r, hole, ..], n| disc(r, hole, 0.0, true, n),
            sizes: [radius, hole, 0.0, 0.0],
            round: vec3(radius, 0.0, radius),
        }
        .mesh()
        .bulging(&[])
    }

    /// Notes that no outer side of it is ever behind another one, unless one of its sizes is less than nothing.
    fn bulging(mut self, sizes: &[f32]) -> Self {
        self.bulges = sizes.iter().all(|&v| v >= 0.0);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shapes with the volume and surface that they should have.
    fn all() -> Vec<(&'static str, Mesh, f32, f32)> {
        vec![
            ("cuboid", Mesh::cuboid(2.0, 3.0, 4.0), 24.0, 52.0),
            (
                "rounded",
                Mesh::rounded(2.0, 2.0, 2.0, 0.5),
                // The inner box, six slabs, twelve quarters of cylinders and a ball.
                1.0 + 6.0 * 0.5 + 3.0 * PI * 0.25 + 4.0 / 3.0 * PI * 0.125,
                6.0 + 3.0 * PI + PI,
            ),
            ("sphere", Mesh::sphere(1.0), 4.0 / 3.0 * PI, 4.0 * PI),
            ("cylinder", Mesh::cylinder(1.0, 2.0), 2.0 * PI, 6.0 * PI),
            (
                "cone",
                Mesh::cone(0.0, 1.0, 2.0),
                2.0 / 3.0 * PI,
                PI * (1.0 + 5.0_f32.sqrt()),
            ),
            (
                "capsule",
                Mesh::capsule(1.0, 4.0),
                (2.0 + 4.0 / 3.0) * PI,
                8.0 * PI,
            ),
            ("torus", Mesh::torus(2.0, 0.5), PI * PI, 4.0 * PI * PI),
        ]
    }

    #[test]
    fn volumes_and_surfaces() {
        for (name, mesh, volume, surface) in all() {
            let (mut v, mut s) = (0.0, 0.0);
            for t in mesh.indices().as_chunks::<3>().0 {
                let [a, b, c] = std::array::from_fn(|i| mesh.vertices()[t[i] as usize]);
                let out = (b.at - a.at).cross(c.at - a.at);
                s += out.length() * 0.5;
                v += a.at.dot(b.at.cross(c.at)) / 6.0;
                // Triangles look outwards, as normals do.
                assert!(out.dot(a.normal + b.normal + c.normal) > 0.0, "{name}");
            }
            // Flat triangles inside of round shapes have a little less.
            assert!(
                v <= volume * 1.001 && v > volume * 0.985,
                "{name}: {v} {volume}"
            );
            assert!(
                s <= surface * 1.001 && s > surface * 0.985,
                "{name}: {s} {surface}"
            );
        }
    }

    #[test]
    fn closed() {
        for (name, mesh, ..) in all() {
            // Every edge has a neighbor that goes the other way.
            let key = |i: u32| {
                mesh.vertices()[i as usize]
                    .at
                    .array()
                    .map(|v| (v * 1e4).round() as i32)
            };
            let mut edges = std::collections::HashMap::new();
            for t in mesh.indices().as_chunks::<3>().0 {
                for i in 0..3 {
                    let (a, b) = (key(t[i]), key(t[(i + 1) % 3]));
                    *edges.entry((a, b)).or_insert(0) += 1;
                    *edges.entry((b, a)).or_insert(0) -= 1;
                }
            }
            assert!(edges.values().all(|&n| n == 0), "{name}");
        }
    }

    /// At a tip, the texture goes to the middle of what is on the other side of a triangle.
    #[test]
    fn straight_at_tips() {
        for mesh in [
            Mesh::sphere(1.0),
            Mesh::capsule(1.0, 3.0),
            Mesh::cone(0.0, 1.0, 2.0),
            Mesh::cone(1.0, 0.0, 2.0),
        ] {
            let mut tips = 0;
            for t in mesh.indices().as_chunks::<3>().0 {
                let corners = t.map(|i| mesh.vertices()[i as usize]);
                for i in 0..3 {
                    let [tip, a, b] = [i, (i + 1) % 3, (i + 2) % 3].map(|i| corners[i]);
                    // The middle of a flat end is no tip.
                    let is_end = tip.uv[1] == 0.0 || tip.uv[1] == 1.0;
                    if tip.at.x == 0.0 && tip.at.z == 0.0 && is_end {
                        let middle = (a.uv[0] + b.uv[0]) * 0.5;
                        assert!((tip.uv[0] - middle).abs() < 1e-6);
                        tips += 1;
                    }
                }
            }
            assert!(tips >= AROUND, "{tips}");
        }
    }

    fn area(mesh: &Mesh) -> f32 {
        let (triangles, _) = mesh.indices().as_chunks::<3>();
        let corners = |t: &[u32; 3]| t.map(|i| mesh.vertices()[i as usize].at);
        let double = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a).length();
        triangles.iter().map(|t| double(corners(t)) * 0.5).sum()
    }

    #[test]
    fn discs_with_a_hole() {
        let whole = Mesh::disc(2.0, 0.0);
        let ring = Mesh::disc(2.0, 1.5);
        assert!((area(&whole) / (4.0 * PI) - 1.0).abs() < 0.002);
        assert!((area(&ring) / ((4.0 - 2.25) * PI) - 1.0).abs() < 0.002);
        for mesh in [&whole, &ring] {
            for t in mesh.indices().as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.vertices()[i as usize]);
                assert!((b.at - a.at).cross(c.at - a.at).y > 0.0);
                assert_eq!(a.normal, Vec3::Y);
                // Textures lie on both in the same way.
                let [u, v] = [a.at.x / 4.0 + 0.5, a.at.z / 4.0 + 0.5];
                assert!((a.uv[0] - u).abs() < 1e-6 && (a.uv[1] - v).abs() < 1e-6);
            }
        }
        // Nothing is left if the hole is as large as the disc.
        for hole in [2.0, 3.0, f32::INFINITY] {
            assert_eq!(Mesh::disc(2.0, hole).triangles(), 0);
        }
        assert_eq!(Mesh::disc(2.0, f32::NAN).triangles(), whole.triangles());
    }

    /// Small shapes have fewer corners, but nobody can see that.
    #[test]
    fn fewer_corners() {
        let shapes = [
            Mesh::sphere(1.0),
            Mesh::cylinder(1.0, 2.0),
            Mesh::cone(0.0, 1.0, 2.0),
            Mesh::capsule(1.0, 4.0),
            Mesh::torus(1.0, 0.4),
            Mesh::rounded(2.0, 3.0, 2.0, 0.8),
            Mesh::disc(1.0, 0.5),
        ];
        for (number, mesh) in shapes.iter().enumerate() {
            let (mut before, mut levels) = (0, Vec::new());
            for step in 0..60 {
                let size = 0.3 * 1.15_f32.powi(step);
                let world = Matrix::IDENTITY;
                let small = mesh.sized(&world, size);
                assert!(small.triangles() >= before, "{number}");
                before = small.triangles();
                if levels.last() != Some(&before) {
                    levels.push(before);
                }
                assert_eq!(small.is_closed(), mesh.is_closed(), "{number}");
                // In every direction it reaches as far as the whole one, up to a part of a pixel, and never farther.
                for i in 0..200 {
                    let turn = |k: f32| turn(i as f32 * k);
                    let ((sin, cos), (up, out)) = (turn(137.5), turn(33.3));
                    let d = vec3(sin * out, up, cos * out);
                    let reach = |m: &Mesh| {
                        let along = m.vertices().iter().map(|v| v.at.dot(d));
                        along.fold(f32::NEG_INFINITY, f32::max)
                    };
                    let off = (reach(mesh) - reach(small)) * size;
                    assert!(off > -1e-3 && off < OFF * 1.05, "{number} {size} {off}");
                }
            }
            assert_eq!(levels.len(), LEVELS + 1, "{number}: {levels:?}");
        }
        // The size of what it is in counts, but not along an axis where it is straight.
        let rod = Mesh::cylinder(1.0, 1.0);
        let long = crate::Place::rod(Vec3::ZERO, vec3(0.0, 0.0, 900.0), 0.5).matrix();
        assert!(rod.sized(&long, 2.0).triangles() < rod.triangles() / 7);
        assert_eq!(rod.sized(&long, f32::INFINITY).id(), rod.id());
        assert_eq!(rod.sized(&long, f32::NAN).id(), rod.id());
    }

    #[test]
    fn senseless_sizes() {
        for v in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30] {
            for mesh in [
                Mesh::plane(v, 1.0),
                Mesh::rounded(1.0, v, 1.0, v),
                Mesh::sphere(v),
                Mesh::cone(v, 1.0, v),
                Mesh::capsule(v, v),
                Mesh::torus(v, v),
                Mesh::disc(v, 0.0),
                Mesh::disc(1.0, v),
                Mesh::disc(v, v),
            ] {
                assert!(mesh.vertices().iter().all(|p| p.at.is_finite()));
            }
        }
        for mesh in [
            Mesh::sphere(-1.0),
            Mesh::capsule(-1.0, 1.0),
            Mesh::torus(-2.0, 0.5),
        ] {
            assert_eq!(mesh.triangles(), 0);
        }
    }
}
