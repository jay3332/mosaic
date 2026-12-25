//! Meshes for common shapes. All of them are around the origin and have places for textures.

use crate::math::{Vec3, sin_cos, vec3};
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

/// Around a full turn. Few enough that small ones cost little, and enough that large ones look round.
const AROUND: u32 = 64;

/// Sine and cosine of an angle in degrees.
fn turn(degrees: f32) -> (f32, f32) {
    let (sin, cos) = sin_cos(f64::from(degrees));
    (sin as f32, cos as f32)
}

/// Turns pieces of an outline, each from top to bottom, around the axis that goes up.
fn lathe(pieces: &[Vec<Ring>]) -> Mesh {
    let mut parts = Parts::default();
    for piece in pieces {
        let first = parts.positions.len() as u32;
        for ring in piece {
            for i in 0..=AROUND {
                let u = i as f32 / AROUND as f32;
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
            for i in 0..AROUND {
                let a = first + row as u32 * (AROUND + 1) + i;
                let b = a + AROUND + 1;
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

/// A flat end that looks up or down.
fn cap(radius: f32, y: f32, up: bool) -> Mesh {
    disc_at(radius, y, up)
}

fn disc_at(radius: f32, y: f32, up: bool) -> Mesh {
    finish(disc_parts(radius, y, up))
}

fn disc_parts(radius: f32, y: f32, up: bool) -> Parts {
    let side = if up { 1.0 } else { -1.0 };
    let mut parts = Parts {
        positions: vec![vec3(0.0, y, 0.0)],
        normals: vec![vec3(0.0, side, 0.0)],
        uvs: vec![[0.5, 0.5]],
        ..Parts::default()
    };
    for i in 0..=AROUND {
        let (sin, cos) = turn(i as f32 / AROUND as f32 * 360.0);
        parts.positions.push(vec3(radius * sin, y, radius * cos));
        parts.normals.push(vec3(0.0, side, 0.0));
        parts.uvs.push([0.5 + sin * 0.5, 0.5 + cos * side * 0.5]);
    }
    for i in 1..=AROUND {
        parts
            .indices
            .extend(if up { [0, i, i + 1] } else { [0, i + 1, i] });
    }
    parts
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
    }

    /// A box. Every side has the whole texture.
    pub fn cuboid(width: f32, height: f32, depth: f32) -> Self {
        Self::rounded(width, height, depth, 0.0)
    }

    /// A box with round edges. Every side has the whole texture, without the edges.
    pub fn rounded(width: f32, height: f32, depth: f32, radius: f32) -> Self {
        let half = vec3(width, height, depth) * 0.5;
        let radius = radius.clamp(0.0, half.smallest().max(0.0));
        // Each side is a grid, whose outer cells are bent around the edges and corners.
        let steps = if radius > 0.0 { 6 } else { 0 };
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

    /// A ball.
    pub fn sphere(radius: f32) -> Self {
        lathe(&[arc(0.0, 0.0, radius, 0.0, 180.0, AROUND / 2, (0.0, 1.0))])
    }

    /// A cylinder that stands upright.
    pub fn cylinder(radius: f32, height: f32) -> Self {
        Self::cone(radius, radius, height)
    }

    /// A cone that stands upright, with a radius at the top, which may be 0, and one at the bottom.
    pub fn cone(top: f32, bottom: f32, height: f32) -> Self {
        let y = height * 0.5;
        let normal = vec3(height, bottom - top, 0.0).normalized();
        let ring = |radius, y, v| Ring {
            radius,
            y,
            normal: (normal.x, normal.y),
            v,
        };
        // Textures and light are straight only if steps are small where the radius changes.
        let steps = if top == bottom { 1 } else { 16 };
        let side = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                ring(top + (bottom - top) * t, y - height * t, t)
            })
            .collect();
        let mut all = vec![lathe(&[side])];
        if top > 0.0 {
            all.push(cap(top, y, true));
        }
        if bottom > 0.0 {
            all.push(cap(bottom, -y, false));
        }
        join(&all)
    }

    /// A cylinder with round ends that stands upright. `height` is that of all of it.
    pub fn capsule(radius: f32, height: f32) -> Self {
        let y = (height * 0.5 - radius).max(0.0);
        let bend = radius * std::f32::consts::FRAC_PI_2;
        let end = bend / (2.0 * bend + 2.0 * y).max(f32::MIN_POSITIVE);
        let steps = AROUND / 4;
        let mut all = arc(0.0, y, radius, 0.0, 90.0, steps, (0.0, end));
        all.extend(arc(0.0, -y, radius, 90.0, 180.0, steps, (1.0 - end, 1.0)));
        lathe(&[all])
    }

    /// A ring that lies flat: `radius` is that of the ring, `thickness` that of what it is made of.
    pub fn torus(radius: f32, thickness: f32) -> Self {
        // From the inside over the top and back, which is from top to bottom as seen from outside.
        lathe(&[arc(radius, 0.0, thickness, -90.0, 270.0, 32, (0.0, 1.0))])
    }

    /// A flat circle that looks up.
    pub fn disc(radius: f32) -> Self {
        disc_at(radius, 0.0, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shapes with the volume and surface that they should have.
    fn all() -> Vec<(&'static str, Mesh, f32, f32)> {
        use std::f32::consts::PI;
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
                Mesh::disc(v),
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
