//! Finding what a ray meets first.

use crate::math::{Bounds, Vec3, vec3};

/// Everything in one direction from a point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ray {
    /// Where it begins.
    pub from: Vec3,
    /// Where it goes. Distances are counted in lengths of this.
    pub to: Vec3,
}

impl Ray {
    /// A point on it.
    pub fn at(&self, distance: f32) -> Vec3 {
        self.from + self.to * distance
    }
}

/// Where a ray meets a triangle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Meeting {
    /// How far along the ray.
    pub distance: f32,
    /// Which triangle.
    pub triangle: u32,
    /// The shares of its second and third corner.
    pub shares: [f32; 2],
}

/// A ray made ready to be compared with many triangles.
///
/// Woop, Benthin and Wald, "Watertight Ray/Triangle Intersection", 2013: a ray along an edge meets at least one of its
/// triangles.
pub(crate) struct Prepared {
    from: Vec3,
    inverse: Vec3,
    axes: [usize; 3],
    shear: Vec3,
    /// Leave out triangles that show their back.
    front: bool,
}

impl Prepared {
    pub fn new(ray: &Ray, front: bool) -> Self {
        let d = ray.to;
        let a = d.abs();
        let z = if a.x > a.y && a.x > a.z {
            0
        } else if a.y > a.z {
            1
        } else {
            2
        };
        let (mut x, mut y) = ((z + 1) % 3, (z + 2) % 3);
        if d[z] < 0.0 {
            // Keeps the order of corners.
            std::mem::swap(&mut x, &mut y);
        }
        // Not infinite, because zero times that isn't a number.
        let inverse = |v: f32| {
            1.0 / if v.abs() < 1e-30 {
                1e-30_f32.copysign(v)
            } else {
                v
            }
        };
        Self {
            from: ray.from,
            inverse: vec3(inverse(d.x), inverse(d.y), inverse(d.z)),
            axes: [x, y, z],
            shear: vec3(d[x] / d[z], d[y] / d[z], 1.0 / d[z]),
            front,
        }
    }

    /// Distance and shares of the second and third corner.
    pub fn triangle(&self, corners: [Vec3; 3], farthest: f32) -> Option<(f32, [f32; 2])> {
        let [kx, ky, kz] = self.axes;
        let s = self.shear;
        let p = corners.map(|c| {
            let c = c - self.from;
            vec3(c[kx] - s.x * c[kz], c[ky] - s.y * c[kz], c[kz])
        });
        let edge = |a: Vec3, b: Vec3| {
            let v = a.x * b.y - a.y * b.x;
            if v == 0.0 {
                // Which side it is on decides whether there are gaps.
                let (ax, ay) = (f64::from(a.x), f64::from(a.y));
                return (ax * f64::from(b.y) - ay * f64::from(b.x)) as f32;
            }
            v
        };
        let (u, v, w) = (edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1]));
        let (some_negative, some_positive) =
            (u < 0.0 || v < 0.0 || w < 0.0, u > 0.0 || v > 0.0 || w > 0.0);
        // Seen along the ray, the corners of a front go around clockwise, because x and y change with its direction.
        if some_positive && (some_negative || self.front) {
            return None;
        }
        let sum = u + v + w;
        if sum == 0.0 {
            return None;
        }
        let distance = (u * p[0].z + v * p[1].z + w * p[2].z) * s.z / sum;
        (distance >= 0.0 && distance < farthest).then_some((distance, [v / sum, w / sum]))
    }

    /// Whether it goes through a box nearer than a distance, and where it enters.
    fn enters(&self, min: Vec3, max: Vec3, farthest: f32) -> Option<f32> {
        let a = (min - self.from) * self.inverse;
        let b = (max - self.from) * self.inverse;
        let near = a.min(b).largest().max(0.0);
        // Rounding must not make it miss a flat box.
        let far = a.max(b).smallest() * 1.000_001;
        (near <= far && near < farthest).then_some(near)
    }

    /// The same for a box of its own.
    pub fn meets(&self, bounds: &Bounds, farthest: f32) -> bool {
        !bounds.is_empty() && self.enters(bounds.min, bounds.max, farthest).is_some()
    }
}

/// A box around some triangles, or around two other boxes.
#[derive(Clone, Copy)]
struct Node {
    min: Vec3,
    /// The first of both boxes, or of the triangles.
    first: u32,
    max: Vec3,
    /// The number of triangles, or 0 if there are two boxes.
    count: u32,
}

/// The triangles of a mesh, sorted into boxes within boxes.
pub(crate) struct Tree {
    nodes: Vec<Node>,
    triangles: Vec<u32>,
}

/// Where a node is cut is tried at the borders of so many equal parts.
const PARTS: usize = 12;
/// Boxes with so few triangles aren't cut.
const FEW: usize = 4;
/// After so many cuts, boxes are cut in half, whatever that costs, so that the way down stays short.
const DEEP: usize = 40;

impl Tree {
    pub fn new(indices: &[u32], position: impl Fn(u32) -> Vec3) -> Self {
        let count = indices.len() / 3;
        let bounds: Vec<Bounds> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| Bounds::of(t.iter().map(|&i| position(i))))
            .collect();
        let mut triangles: Vec<u32> = (0..count as u32).collect();
        let around = |list: &[u32]| {
            list.iter()
                .fold(Bounds::EMPTY, |b, &t| b.union(bounds[t as usize]))
        };
        let mut nodes = Vec::with_capacity(count / 2 + 1);
        let all = around(&triangles);
        // Rays along a side of a box, or through a flat one, must not miss it.
        let pad = Vec3::splat(all.min.abs().max(all.max.abs()).largest() * 1e-6);
        nodes.push(Node {
            min: all.min - pad,
            first: 0,
            max: all.max + pad,
            count: count as u32,
        });
        let mut open = vec![(0_usize, 0_usize)];
        while let Some((node, depth)) = open.pop() {
            let Node { first, count, .. } = nodes[node];
            let (first, count) = (first as usize, count as usize);
            if count <= FEW {
                continue;
            }
            let list = &mut triangles[first..first + count];
            let left = cut(list, &bounds, depth);
            let child = nodes.len() as u32;
            for (start, list) in [(first, &list[..left]), (first + left, &list[left..])] {
                let b = around(list);
                nodes.push(Node {
                    min: b.min - pad,
                    first: start as u32,
                    max: b.max + pad,
                    count: list.len() as u32,
                });
            }
            nodes[node].first = child;
            nodes[node].count = 0;
            open.extend([(child as usize, depth + 1), (child as usize + 1, depth + 1)]);
        }
        Self { nodes, triangles }
    }

    /// The first triangle that the ray meets.
    pub fn first(
        &self,
        ray: &Prepared,
        mut farthest: f32,
        corners: impl Fn(u32) -> [Vec3; 3],
    ) -> Option<Meeting> {
        let mut best = None;
        // Each cut leaves one box for later, and after `DEEP` cuts there can be no more than 32.
        let mut later = [(0.0, 0_u32); DEEP + 33];
        let mut left = 0;
        let root = self.nodes[0];
        let mut next = ray
            .enters(root.min, root.max, farthest)
            .map(|near| (near, 0));
        loop {
            let Some((near, node)) = next.take() else {
                if left == 0 {
                    return best;
                }
                left -= 1;
                next = Some(later[left]);
                continue;
            };
            if near >= farthest {
                continue;
            }
            let Node { first, count, .. } = self.nodes[node as usize];
            if count > 0 {
                for &triangle in &self.triangles[first as usize..(first + count) as usize] {
                    if let Some((distance, shares)) = ray.triangle(corners(triangle), farthest) {
                        farthest = distance;
                        best = Some(Meeting {
                            distance,
                            triangle,
                            shares,
                        });
                    }
                }
                continue;
            }
            let [a, b] = [first, first + 1].map(|n| {
                let node = &self.nodes[n as usize];
                ray.enters(node.min, node.max, farthest).map(|t| (t, n))
            });
            next = match (a, b) {
                (Some(a), Some(b)) => {
                    let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                    later[left] = far;
                    left += 1;
                    Some(near)
                }
                (one, other) => one.or(other),
            };
        }
    }
}

/// Sorts triangles into two groups that are cheap to look through, and says how many are in the first one.
fn cut(list: &mut [u32], bounds: &[Bounds], depth: usize) -> usize {
    let center = |t: u32| bounds[t as usize].min + bounds[t as usize].max;
    let centers = Bounds::of(list.iter().map(|&t| center(t)));
    let size = centers.size();
    let axis = if size.x > size.y && size.x > size.z {
        0
    } else if size.y > size.z {
        1
    } else {
        2
    };
    let half = list.len() / 2;
    let extent = size[axis];
    if depth < DEEP && extent > 0.0 && extent.is_finite() {
        let start = centers.min[axis];
        let part = |t: u32| {
            let i = (center(t)[axis] - start) / extent * PARTS as f32;
            (i as usize).min(PARTS - 1)
        };
        let mut parts = [(Bounds::EMPTY, 0_usize); PARTS];
        for &t in list.iter() {
            let p = &mut parts[part(t)];
            *p = (p.0.union(bounds[t as usize]), p.1 + 1);
        }
        // How much a group costs: how likely a ray is to come by, times what it finds there.
        let cost = |(b, n): (Bounds, usize)| {
            let s = b.size();
            if n == 0 {
                return 0.0;
            }
            (s.x * s.y + s.y * s.z + s.z * s.x) * n as f32
        };
        let add = |a: (Bounds, usize), b: (Bounds, usize)| (a.0.union(b.0), a.1 + b.1);
        let mut right = [(Bounds::EMPTY, 0); PARTS + 1];
        for i in (0..PARTS).rev() {
            right[i] = add(right[i + 1], parts[i]);
        }
        let mut left = (Bounds::EMPTY, 0);
        let mut best = (f32::INFINITY, 0);
        for i in 1..PARTS {
            left = add(left, parts[i - 1]);
            let sum = cost(left) + cost(right[i]);
            if left.1 > 0 && right[i].1 > 0 && sum < best.0 {
                best = (sum, i);
            }
        }
        if best.1 > 0 {
            // In place, from both ends.
            let mut n = 0;
            for i in 0..list.len() {
                if part(list[i]) < best.1 {
                    list.swap(n, i);
                    n += 1;
                }
            }
            return n;
        }
    }
    let key = |t: &u32| center(*t)[axis];
    list.select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)));
    half
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Mesh, Parts};

    /// Numbers that look random.
    struct Random(u32);

    impl Random {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / 16_777_216.0
        }

        fn point(&mut self, size: f32) -> Vec3 {
            (vec3(self.next(), self.next(), self.next()) - Vec3::splat(0.5)) * size
        }
    }

    fn corners(mesh: &Mesh, t: u32) -> [Vec3; 3] {
        std::array::from_fn(|i| mesh.vertices()[mesh.indices()[t as usize * 3 + i] as usize].at)
    }

    fn slow(mesh: &Mesh, ray: &Prepared) -> Option<f32> {
        (0..mesh.triangles() as u32).fold(None, |best: Option<f32>, t| {
            let farthest = best.unwrap_or(f32::INFINITY);
            ray.triangle(corners(mesh, t), farthest)
                .map(|m| m.0)
                .or(best)
        })
    }

    #[test]
    fn the_same_as_looking_at_every_triangle() {
        let mut random = Random(1);
        for round in 0..30 {
            let count = [1, 3, 20, 300, 2000][round % 5];
            let size = [0.01, 0.3, 4.0][round % 3];
            let mut positions = Vec::new();
            for _ in 0..count {
                let center = random.point(10.0);
                positions.extend([0; 3].map(|_| center + random.point(size)));
            }
            let mesh = Mesh::new(Parts {
                positions,
                ..Parts::default()
            })
            .unwrap();
            for i in 0..300 {
                let from = random.point(20.0);
                let to = if i % 10 == 0 {
                    vec3(0.0, -1.0, 0.0)
                } else {
                    random.point(8.0) - from
                };
                let ray = Prepared::new(&Ray { from, to }, i % 2 == 0);
                let found = mesh
                    .tree()
                    .first(&ray, f32::INFINITY, |t| corners(&mesh, t));
                assert_eq!(found.map(|m| m.distance), slow(&mesh, &ray));
            }
        }
    }

    #[test]
    fn no_gaps_between_triangles() {
        // Every ray from the center of a ball leaves it, also through edges and corners.
        let mesh = Mesh::sphere(1.0);
        let mut random = Random(5);
        let targets: Vec<Vec3> = mesh
            .indices()
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| {
                let [a, b, c] = std::array::from_fn(|i| mesh.vertices()[t[i] as usize].at);
                [a, (a + b) * 0.5, (b + c) * 0.5, a.mix(c, 0.3)]
            })
            .chain((0..2000).map(|_| random.point(1.0)))
            .collect();
        for to in targets {
            let ray = Ray {
                from: Vec3::ZERO,
                to: to.normalized_or(Vec3::X),
            };
            let look = |front| {
                let ray = Prepared::new(&ray, front);
                mesh.tree()
                    .first(&ray, f32::INFINITY, |t| corners(&mesh, t))
            };
            let hit = look(false).unwrap_or_else(|| panic!("{to:?}"));
            assert!((hit.distance - 1.0).abs() < 0.01);
            // From inside only backs can be seen.
            assert_eq!(look(true), None);
        }
    }

    #[test]
    fn equal_triangles_and_empty_meshes() {
        let one = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let mesh = Mesh::new(Parts {
            positions: one.repeat(1000),
            ..Parts::default()
        })
        .unwrap();
        let ray = Ray {
            from: vec3(0.2, 0.2, 5.0),
            to: vec3(0.0, 0.0, -1.0),
        };
        let ray = Prepared::new(&ray, true);
        let hit = mesh.tree().first(&ray, 9.0, |t| corners(&mesh, t));
        assert!(hit.is_some_and(|h| (h.distance - 5.0).abs() < 1e-5));
        assert_eq!(mesh.tree().first(&ray, 4.0, |t| corners(&mesh, t)), None);
        let empty = Mesh::new(Parts::default()).unwrap();
        assert_eq!(empty.tree().first(&ray, 9.0, |_| one), None);
    }
}
