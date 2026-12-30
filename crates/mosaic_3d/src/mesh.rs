//! Surfaces made of triangles.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::Error;
use crate::hit::Tree;
use crate::math::{Bounds, Matrix, Vec3, acos, vec3};
use crate::shapes::{LEVELS, Recipe};

/// A corner of triangles, with everything that changes along a surface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vertex {
    /// Where it is.
    pub at: Vec3,
    /// Away from the surface, with length 1.
    pub normal: Vec3,
    /// Where the first number of `uv` grows, with length 1, and 1 or -1: the side to which the second one grows is that
    /// of the normal cross this, times this number.
    pub tangent: [f32; 4],
    /// Two places in textures, one after the other. The second number of each goes down.
    pub uv: [f32; 4],
    /// A color that the material's is multiplied with, in linear light, from 0 to [`Vertex::FULL`].
    pub color: [u16; 4],
}

impl Vertex {
    /// What stands for 1 in a color.
    pub const FULL: u16 = i16::MAX as u16;
}

/// Which bones move a vertex, and how much of its movement is that of each.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bones {
    /// Positions in the list of bones.
    pub bones: [u16; 4],
    /// Their shares. If these don't add up to 1, a mesh corrects them.
    pub shares: [f32; 4],
}

/// Another form of a mesh, as differences from the usual one.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Form {
    /// For every vertex, or none at all.
    pub positions: Vec<Vec3>,
    /// For every vertex, or none at all.
    pub normals: Vec<Vec3>,
    /// For every vertex, or none at all.
    pub tangents: Vec<Vec3>,
}

/// What a mesh is made from. Lists that aren't empty have one item for every position.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Parts {
    /// Where vertices are.
    pub positions: Vec<Vec3>,
    /// Away from the surface. Without them, every triangle looks flat.
    pub normals: Vec<Vec3>,
    /// See [`Vertex::tangent`]. Computed if they are missing and there are places in textures.
    pub tangents: Vec<[f32; 4]>,
    /// Places in textures, from the upper left corner at 0 to the lower right one at 1.
    pub uvs: Vec<[f32; 2]>,
    /// Other places, for materials that use both.
    pub more_uvs: Vec<[f32; 2]>,
    /// Colors in linear light, from 0 to 1, with opacity.
    pub colors: Vec<[f32; 4]>,
    /// Three vertices for every triangle, counterclockwise as seen from outside. Without them, vertices are used in their
    /// order.
    pub indices: Vec<u32>,
    /// For skeletons.
    pub bones: Vec<Bones>,
    /// Forms between which the mesh can change.
    pub forms: Vec<Form>,
}

/// A surface made of triangles. It doesn't change, so many objects can share one.
pub struct Mesh {
    id: u64,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) bones: Vec<Bones>,
    pub(crate) forms: Vec<Form>,
    /// How many bones a skeleton has to have for it.
    pub(crate) bones_needed: usize,
    /// How it was made, if it can be made with fewer corners, and those with fewer and fewer, made when they are needed.
    pub(crate) recipe: Option<Recipe>,
    smaller: [OnceLock<Box<Self>>; LEVELS],
    /// No outer side of it is ever behind another one, from wherever one looks at it.
    pub(crate) bulges: bool,
    bounds: Bounds,
    /// Whether its vertices have colors.
    #[cfg(feature = "gpu")]
    colored: bool,
    /// Made for one view, so another picture may have another one instead.
    #[cfg(feature = "gpu")]
    pub(crate) passing: bool,
    tree: OnceLock<Tree>,
    closed: OnceLock<bool>,
}

impl std::fmt::Debug for Mesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mesh")
            .field("vertices", &self.vertices.len())
            .field("triangles", &self.triangles())
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

/// A number that nothing else in this program has.
pub(crate) fn new_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Takes items in another order, or some of them several times.
fn pick<T: Copy>(from: &mut Vec<T>, order: &[u32]) {
    if !from.is_empty() {
        *from = order.iter().map(|&i| from[i as usize]).collect();
    }
}

impl Parts {
    /// The corners of a triangle.
    fn corners(&self, triangle: &[u32]) -> [Vec3; 3] {
        std::array::from_fn(|i| self.positions[triangle[i] as usize])
    }

    /// Makes vertices from others: the new one at each place is the old one with that number.
    fn pick(&mut self, order: &[u32]) {
        pick(&mut self.positions, order);
        pick(&mut self.normals, order);
        pick(&mut self.tangents, order);
        pick(&mut self.uvs, order);
        pick(&mut self.more_uvs, order);
        pick(&mut self.colors, order);
        pick(&mut self.bones, order);
        for form in &mut self.forms {
            pick(&mut form.positions, order);
            pick(&mut form.normals, order);
            pick(&mut form.tangents, order);
        }
    }

    /// What [`Mesh::new`] needs at most for these, apart from triangles: how many vertices, and how many bytes for each.
    #[cfg(feature = "gltf")]
    pub(crate) fn needs(&self) -> (usize, usize) {
        let (is_flat, no_tangents) = (self.normals.is_empty(), self.tangents.is_empty());
        let count = if is_flat {
            self.indices.len()
        } else if no_tangents && !self.uvs.is_empty() {
            self.positions.len().saturating_mul(2)
        } else {
            self.positions.len()
        };
        let forms = self.forms.iter().map(|f| {
            let normals = !f.normals.is_empty() || is_flat;
            let lists = [!f.positions.is_empty(), normals, !f.tangents.is_empty()];
            lists.into_iter().filter(|&there| there).count()
        });
        let lists = forms.fold(0, usize::saturating_add);
        // Positions and normals, places in textures, and tangents with the sums that they are made from.
        let mut each = size_of::<Vertex>() + 24;
        for (there, bytes) in [
            (!self.uvs.is_empty(), 8 + 16 + 40),
            (!no_tangents, 16),
            (!self.more_uvs.is_empty(), 8),
            (!self.colors.is_empty(), 16),
            (!self.bones.is_empty(), size_of::<Bones>()),
        ] {
            each += if there { bytes } else { 0 };
        }
        (
            count,
            lists.saturating_mul(size_of::<Vec3>()).saturating_add(each),
        )
    }

    /// Leaves out vertices that no triangle uses. Files can have one list of them for many meshes.
    #[cfg(feature = "gltf")]
    pub(crate) fn only_used(&mut self) -> Result<(), Error> {
        self.check()?;
        let mut places = vec![u32::MAX; self.positions.len()];
        for &i in &self.indices {
            places[i as usize] = i;
        }
        let used = places.iter().filter(|&&i| i != u32::MAX);
        let order: Vec<u32> = used.copied().collect();
        if order.len() == places.len() {
            return Ok(());
        }
        for (new, &old) in (0..).zip(&order) {
            places[old as usize] = new;
        }
        for i in &mut self.indices {
            *i = places[*i as usize];
        }
        self.pick(&order);
        Ok(())
    }

    /// Whether all lists fit together.
    fn check(&self) -> Result<(), Error> {
        let n = self.positions.len();
        let fits = |len: usize| len == 0 || len == n;
        let forms = self
            .forms
            .iter()
            .all(|f| fits(f.positions.len()) && fits(f.normals.len()) && fits(f.tangents.len()));
        let lists = [
            self.normals.len(),
            self.tangents.len(),
            self.uvs.len(),
            self.more_uvs.len(),
            self.colors.len(),
            self.bones.len(),
        ];
        if !forms || !lists.into_iter().all(fits) {
            return Err(Error::Damaged("lists of vertices differ in length"));
        }
        if !self.indices.len().is_multiple_of(3) {
            return Err(Error::Damaged("a triangle has fewer than three corners"));
        }
        if self.indices.iter().any(|&i| i as usize >= n) {
            return Err(Error::Damaged("a triangle uses a vertex that isn't there"));
        }
        let positions = self.forms.iter().flat_map(|f| &f.positions);
        if !positions.chain(&self.positions).all(|p| p.is_finite()) {
            return Err(Error::Damaged("a position isn't a number"));
        }
        Ok(())
    }

    /// Gives every triangle its own vertices and one normal.
    fn make_flat(&mut self) {
        // They belong to normals that aren't there.
        self.tangents.clear();
        for form in &mut self.forms {
            form.tangents.clear();
        }
        let order = std::mem::take(&mut self.indices);
        self.pick(&order);
        self.indices = (0..order.len() as u32).collect();
        self.normals = Vec::with_capacity(order.len());
        for t in self.positions.as_chunks::<3>().0 {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalized_or(Vec3::Y);
            self.normals.extend([normal; 3]);
        }
        // Those of forms belong to normals that aren't there. The base's follow from positions, so theirs do too.
        for form in &mut self.forms {
            form.normals.clear();
            if form.positions.is_empty() {
                continue;
            }
            let base = self.positions.as_chunks::<3>().0.iter();
            let moved = form.positions.as_chunks::<3>().0;
            let old = self.normals.as_chunks::<3>().0;
            for (at, (moved, old)) in base.zip(moved.iter().zip(old)) {
                let p: [Vec3; 3] = std::array::from_fn(|i| at[i] + moved[i]);
                let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalized_or(old[0]);
                form.normals.extend([normal - old[0]; 3]);
            }
        }
    }

    /// Computes normals that make the surface look round: averages of the triangles around each position, larger angles
    /// counting more. Vertices at the same position count as one.
    pub fn smooth(&mut self) {
        let mut sums = std::collections::HashMap::new();
        let key = |p: Vec3| p.array().map(|v| (v + 0.0).to_bits());
        let count = self.positions.len() as u32;
        let own: Vec<u32>;
        let indices = if self.indices.is_empty() {
            own = (0..count - count % 3).collect();
            &own
        } else {
            &self.indices
        };
        for t in indices.as_chunks::<3>().0 {
            if t.iter().any(|&i| i >= count) {
                continue;
            }
            let p = self.corners(t);
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalized();
            for i in 0..3 {
                let weight = angle(p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
                *sums.entry(key(p[i])).or_insert(Vec3::ZERO) += normal * weight;
            }
        }
        let sum = |p: &Vec3| sums.get(&key(*p)).copied().unwrap_or_default();
        self.normals = self
            .positions
            .iter()
            .map(|p| sum(p).normalized_or(Vec3::Y))
            .collect();
    }

    /// Computes tangents from places in textures. Vertices between mirrored parts are split.
    fn make_tangents(&mut self) {
        let n = self.positions.len();
        // For each vertex, one sum for triangles whose texture isn't mirrored and one for others.
        let mut sums = vec![[Vec3::ZERO; 2]; n];
        let mut mirrored = Vec::with_capacity(self.indices.len() / 3);
        for t in self.indices.as_chunks::<3>().0 {
            let p = self.corners(t);
            let uv: [[f32; 2]; 3] = std::array::from_fn(|i| self.uvs[t[i] as usize]);
            let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
            let (u1, v1) = (uv[1][0] - uv[0][0], uv[1][1] - uv[0][1]);
            let (u2, v2) = (uv[2][0] - uv[0][0], uv[2][1] - uv[0][1]);
            let area = u1 * v2 - u2 * v1;
            // Texture places go down, and the second axis of normal maps goes up.
            let side = usize::from(area > 0.0);
            mirrored.push(side);
            let tangent = ((e1 * v2 - e2 * v1) * if area < 0.0 { -1.0 } else { 1.0 }).normalized();
            for i in 0..3 {
                let normal = self.normals[t[i] as usize];
                let flat = (tangent - normal * normal.dot(tangent)).normalized();
                let weight = angle(p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
                sums[t[i] as usize][side] += flat * weight;
            }
        }
        let mut order: Vec<u32> = (0..n as u32).collect();
        let mut other = vec![0_u32; n];
        for (t, side) in self.indices.as_chunks_mut::<3>().0.iter_mut().zip(mirrored) {
            for i in t {
                let old = *i as usize;
                if side == 1 && sums[old][0] != Vec3::ZERO {
                    if other[old] == 0 {
                        other[old] = order.len() as u32;
                        order.push(*i);
                    }
                    *i = other[old];
                }
            }
        }
        if order.len() > n {
            self.pick(&order);
        }
        self.tangents = order
            .iter()
            .enumerate()
            .map(|(new, &old)| {
                let [straight, mirror] = sums[old as usize];
                let is_mirror = new >= n || straight == Vec3::ZERO && mirror != Vec3::ZERO;
                let (sum, sign) = if is_mirror {
                    (mirror, -1.0)
                } else {
                    (straight, 1.0)
                };
                sum.normalized_or(self.normals[new].across().0).with(sign)
            })
            .collect();
    }
}

/// The angle at `p` between the directions to two other points.
fn angle(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (a, b) = ((a - p).normalized(), (b - p).normalized());
    if a == Vec3::ZERO || b == Vec3::ZERO {
        return 0.0;
    }
    acos(f64::from(a.dot(b))) as f32
}

impl Mesh {
    /// Checks the parts, and computes what is missing.
    ///
    /// # Errors
    /// If lists don't fit together, triangles use vertices that aren't there, or a position isn't a number.
    pub fn new(mut parts: Parts) -> Result<Self, Error> {
        if parts.indices.is_empty() {
            parts.indices = (0..parts.positions.len() as u32).collect();
        }
        parts.check()?;
        if parts.normals.is_empty() {
            parts.make_flat();
        }
        for (i, normal) in parts.normals.iter_mut().enumerate() {
            // Files have normals that aren't quite as long as they should be.
            *normal = normal.normalized_or(if i % 2 == 0 { Vec3::Y } else { Vec3::X });
        }
        for b in &mut parts.bones {
            let sum: f32 = b.shares.iter().map(|s| s.max(0.0)).sum();
            b.shares = if sum > 0.0 && sum.is_finite() {
                b.shares.map(|s| s.max(0.0) / sum)
            } else {
                [1.0, 0.0, 0.0, 0.0]
            };
        }
        if parts.tangents.is_empty() && !parts.uvs.is_empty() {
            parts.make_tangents();
        }
        Ok(Self::from_whole(parts))
    }

    /// Without triangles.
    pub(crate) fn nothing() -> Self {
        Self::from_whole(Parts::default())
    }

    /// For what looks different from everywhere. Nothing, if some of its places are no numbers.
    pub(crate) fn for_one_view(parts: Parts) -> Self {
        Self {
            #[cfg(feature = "gpu")]
            passing: true,
            ..Self::new(parts).unwrap_or_else(|_| Self::nothing())
        }
    }

    /// From parts that fit together and have normals.
    fn from_whole(parts: Parts) -> Self {
        let whole = |v: f32| (v.clamp(0.0, 1.0) * f32::from(Vertex::FULL) + 0.5) as u16;
        let uv = |list: &[[f32; 2]], i: usize| {
            let place = list.get(i).copied().unwrap_or_default();
            place.map(|v| if v.is_finite() { v } else { 0.0 })
        };
        let vertices: Vec<Vertex> = (0..parts.positions.len())
            .map(|i| {
                let normal = parts.normals[i];
                let across = || normal.across().0.with(1.0);
                let ([u, v], [s, t]) = (uv(&parts.uvs, i), uv(&parts.more_uvs, i));
                Vertex {
                    at: parts.positions[i],
                    normal,
                    tangent: parts.tangents.get(i).map_or_else(across, |&[x, y, z, w]| {
                        let sign = if w < 0.0 { -1.0 } else { 1.0 };
                        vec3(x, y, z).normalized_or(normal.across().0).with(sign)
                    }),
                    uv: [u, v, s, t],
                    color: parts
                        .colors
                        .get(i)
                        .map_or([Vertex::FULL; 4], |c| c.map(whole)),
                }
            })
            .collect();
        Self {
            id: new_id(),
            bounds: Bounds::of(parts.positions),
            vertices,
            indices: parts.indices,
            bones_needed: parts
                .bones
                .iter()
                .flat_map(|b| b.bones)
                .max()
                .map_or(0, |b| usize::from(b) + 1),
            bones: parts.bones,
            forms: parts.forms,
            #[cfg(feature = "gpu")]
            colored: !parts.colors.is_empty(),
            #[cfg(feature = "gpu")]
            passing: false,
            recipe: None,
            smaller: Default::default(),
            bulges: false,
            tree: OnceLock::new(),
            closed: OnceLock::new(),
        }
    }

    /// How many vertices it keeps, and how many bytes for each.
    #[cfg(feature = "gltf")]
    pub(crate) fn keeps(&self) -> (usize, usize) {
        let forms = self.forms.iter().map(|f| {
            let lists = [&f.positions, &f.normals, &f.tangents];
            lists.into_iter().filter(|l| !l.is_empty()).count()
        });
        let bones = if self.bones.is_empty() {
            0
        } else {
            size_of::<Bones>()
        };
        let each = size_of::<Vertex>() + bones + forms.sum::<usize>() * size_of::<Vec3>();
        (self.vertices.len(), each)
    }

    /// A number that no other mesh of this program has.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Its vertices.
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// Three vertices for every triangle.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// The number of triangles.
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// The box around it, without any of its other forms.
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// Whether its vertices have colors.
    #[cfg(feature = "gpu")]
    pub(crate) fn is_colored(&self) -> bool {
        self.colored
    }

    /// Whether all of it is in one plane along two of its axes, so that only one of its sides can be seen at once.
    pub(crate) fn is_flat(&self) -> bool {
        self.bounds.size().smallest() == 0.0
    }

    /// The number of forms between which it can change.
    pub fn forms(&self) -> usize {
        self.forms.len()
    }

    /// Whether it has an inside, so that its inner sides can never be seen.
    pub fn is_closed(&self) -> bool {
        *self.closed.get_or_init(|| {
            // Vertices at the same place are the same here, whatever else differs.
            let mut numbers = HashMap::new();
            let places: Vec<u32> = self
                .vertices
                .iter()
                .map(|v| {
                    let next = numbers.len() as u32;
                    // Adding 0 makes 0 out of -0.
                    let bits = v.at.array().map(|v| (v + 0.0).to_bits());
                    *numbers.entry(bits).or_insert(next)
                })
                .collect();
            // Then every edge of a triangle has to be that of another one too, in the other direction.
            let mut edges: Vec<(u32, u32, i32)> = Vec::with_capacity(self.indices.len());
            for t in self.indices.as_chunks::<3>().0 {
                let t = t.map(|i| places[i as usize]);
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if a != b {
                        edges.push((a.min(b), a.max(b), if a < b { 1 } else { -1 }));
                    }
                }
            }
            edges.sort_unstable();
            edges
                .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
                .all(|same| same.iter().map(|e| e.2).sum::<i32>() == 0)
        })
    }

    /// The same shape with only as many corners as it needs where it is placed like this and a unit takes so many pixels.
    pub(crate) fn sized(&self, world: &Matrix, size: f32) -> &Self {
        let Some(recipe) = &self.recipe else {
            return self;
        };
        let level = recipe.level(world, size);
        if level == 0 {
            return self;
        }
        self.smaller[level - 1].get_or_init(|| {
            let mut mesh = recipe.smaller(level);
            mesh.bulges = self.bulges;
            Box::new(mesh)
        })
    }

    /// For finding triangles, made when it is needed for the first time.
    pub(crate) fn tree(&self) -> &Tree {
        self.tree
            .get_or_init(|| Tree::new(&self.indices, |i| self.vertices[i as usize].at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Parts {
        Parts {
            positions: vec![
                vec3(0.0, 0.0, 0.0),
                vec3(1.0, 0.0, 0.0),
                vec3(1.0, 1.0, 0.0),
                vec3(0.0, 1.0, 0.0),
            ],
            uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Parts::default()
        }
    }

    #[test]
    fn what_is_missing_is_computed() {
        let mesh = Mesh::new(square()).unwrap();
        // Without normals every triangle has vertices of its own.
        assert_eq!((mesh.vertices().len(), mesh.triangles()), (6, 2));
        for v in mesh.vertices() {
            assert_eq!(v.normal, Vec3::Z);
            assert_eq!(v.tangent, [1.0, 0.0, 0.0, 1.0]);
            assert_eq!(v.color, [Vertex::FULL; 4]);
        }
        let mut parts = square();
        parts.normals = vec![Vec3::Z; 4];
        assert_eq!(Mesh::new(parts).unwrap().vertices().len(), 4);
    }

    #[test]
    fn mirrored_textures_split_vertices() {
        let mut parts = square();
        parts.normals = vec![Vec3::Z; 4];
        // A second square to the right, whose texture goes back.
        parts
            .positions
            .extend([vec3(2.0, 0.0, 0.0), vec3(2.0, 1.0, 0.0)]);
        parts.normals.extend([Vec3::Z; 2]);
        parts.uvs.extend([[0.0, 1.0], [0.0, 0.0]]);
        parts.indices.extend([1, 4, 5, 1, 5, 2]);
        let mesh = Mesh::new(parts).unwrap();
        assert_eq!(mesh.vertices().len(), 8);
        for (t, tangent) in mesh.indices().chunks(3).zip([
            [1.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0, -1.0],
            [-1.0, 0.0, 0.0, -1.0],
        ]) {
            for &i in t {
                assert_eq!(mesh.vertices()[i as usize].tangent, tangent);
            }
        }
    }

    #[test]
    fn smooth_normals_point_out_of_a_box() {
        let flat = Mesh::cuboid(2.0, 2.0, 2.0);
        let mut parts = Parts {
            positions: flat.vertices().iter().map(|v| v.at).collect(),
            indices: flat.indices().to_vec(),
            ..Parts::default()
        };
        parts.smooth();
        for (p, n) in parts.positions.iter().zip(&parts.normals) {
            assert!((p.normalized() - *n).length() < 1e-5, "{p:?} {n:?}");
        }
    }

    #[test]
    fn wrong_parts() {
        let mut parts = square();
        parts.indices[4] = 9;
        assert!(Mesh::new(parts).is_err());
        let mut parts = square();
        parts.indices.pop();
        assert!(Mesh::new(parts).is_err());
        let mut parts = square();
        parts.uvs.pop();
        assert!(Mesh::new(parts).is_err());
        let mut parts = square();
        parts.positions[1].x = f32::NAN;
        assert!(Mesh::new(parts).is_err());
        assert_eq!(Mesh::new(Parts::default()).unwrap().triangles(), 0);
        // Triangles without an area and places that aren't numbers do no harm.
        let mut parts = square();
        parts.positions = vec![Vec3::ZERO; 4];
        parts.uvs[0][0] = f32::NAN;
        let mesh = Mesh::new(parts).unwrap();
        assert!(mesh.vertices().iter().all(|v| v.normal.is_finite()
            && v.uv[0].is_finite()
            && v.tangent.iter().all(|t| t.is_finite())));
    }
}
