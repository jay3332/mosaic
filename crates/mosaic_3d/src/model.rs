//! Models: meshes in a hierarchy, with skeletons and movements.

use std::sync::{Arc, OnceLock};

use crate::Error;
use crate::hit::Tree;
use crate::light::Light;
use crate::material::Material;
use crate::math::{Bounds, Matrix, Place, Turn, Vec3, vec3};
use crate::mesh::{Mesh, Vertex, new_id};
use crate::scene::Id;
use crate::view::{Camera, Lens};

/// A part of a model that can move by itself.
#[derive(Clone, Debug, Default)]
pub struct Node {
    /// What the file calls it.
    pub name: String,
    /// The one that it is in, which comes earlier in the list.
    pub parent: Option<u32>,
    /// Where it is in that one, unless a clip moves it.
    pub place: Place,
    /// What can be seen of it.
    pub parts: Vec<(Arc<Mesh>, Arc<Material>)>,
    /// Which skeleton bends its meshes. They are where that is then, wherever the node is.
    pub skin: Option<u32>,
    /// How much its meshes have of each of their other forms, unless a clip changes it.
    pub forms: Vec<f32>,
    /// A light, if it is one.
    pub light: Option<Light>,
    /// The lens, if it is a camera.
    pub camera: Option<Lens>,
}

/// A skeleton.
#[derive(Clone, Debug, Default)]
pub struct Skin {
    /// The nodes that are its bones.
    pub bones: Vec<u32>,
    /// For each of them the matrix that takes the mesh to the space of the bone.
    pub back: Vec<Matrix>,
    /// The node that the whole skeleton is in. If this one is mirrored, so are the meshes: what was the outer side of a
    /// triangle, by the order of its corners, is the inner one then.
    pub root: Option<u32>,
}

/// What a channel changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// The position of a node: three numbers.
    At,
    /// How it is turned: the four numbers of a [`Turn`].
    Turn,
    /// Its size: three numbers.
    Scale,
    /// How much meshes have of their other forms: a number for each.
    Forms,
}

/// What happens between two times of a channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Between {
    /// Nothing: the first value stays until the next time.
    Jump,
    /// It moves with an even speed.
    Straight,
    /// It moves on a curve. Each time has three values: the speed before, the value itself, and the speed after.
    Curved,
}

/// How one thing of one node changes.
#[derive(Clone, Debug)]
pub struct Channel {
    /// The node.
    pub node: u32,
    /// What changes.
    pub change: Change,
    /// How it gets from each value to the next one.
    pub between: Between,
    /// Times in seconds, from the first to the last.
    pub times: Vec<f32>,
    /// The values for these times, one after the other.
    pub values: Vec<f32>,
}

/// A movement, such as walking.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// What the file calls it.
    pub name: String,
    /// What it changes.
    pub channels: Vec<Channel>,
}

/// A clip that a model shows, and where in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Playing {
    /// The number of the clip.
    pub clip: usize,
    /// The time in it, in seconds. Before its beginning and after its end the model holds still, unless it repeats.
    pub time: f32,
    /// How much this one counts among several, which are mixed. If all together have less than 1, the rest is how the model
    /// is without any.
    pub share: f32,
    /// Whether the clip begins again after its end.
    pub repeat: bool,
}

impl Playing {
    /// A single clip that repeats.
    pub const fn new(clip: usize, time: f32) -> Self {
        Self {
            clip,
            time,
            share: 1.0,
            repeat: true,
        }
    }

    /// The same, but it counts this much.
    #[must_use]
    pub const fn with_share(self, share: f32) -> Self {
        Self { share, ..self }
    }
}

/// Meshes that belong together, with skeletons and movements. It doesn't change, so many objects can share one.
#[derive(Debug, Default)]
pub struct Model {
    nodes: Vec<Node>,
    skins: Vec<Skin>,
    clips: Vec<Clip>,
    materials: Vec<(String, Arc<Material>)>,
}

/// How an object shows a model.
#[derive(Clone, Debug, Default)]
pub struct Stand {
    /// Which of its clips play.
    pub playing: Vec<Playing>,
    /// Others in the place of its own materials: each time the one that is replaced, and the new one.
    pub materials: Vec<(Arc<Material>, Arc<Material>)>,
    /// What belongs to other objects.
    pub parts: Vec<Part>,
}

impl From<Vec<Playing>> for Stand {
    fn from(playing: Vec<Playing>) -> Self {
        Self {
            playing,
            ..Self::default()
        }
    }
}

/// A node that an object in the model stands for, with everything in it that no other one stands for. Rays meet that object
/// then, it can have an opacity, and what is added to it goes where the node goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    /// The number of the node. If two have the same one, the first counts.
    pub node: u32,
    /// The object: a [`Thing::Group`](crate::Thing::Group) that is somewhere in the model. Its own place doesn't count.
    pub object: Id,
    /// How the node is moved, turned and scaled in addition to what the file and the clips say, around its own origin.
    pub place: Place,
}

/// How a model is at some time.
pub(crate) struct Stance {
    /// The matrices of all nodes, seen from the model.
    pub nodes: Vec<Matrix>,
    /// The same, seen from the node that each is in.
    pub own: Vec<Matrix>,
    /// How much each has of its other forms.
    pub forms: Vec<Vec<f32>>,
}

/// Vertices of a mesh that was bent.
pub(crate) struct Pose {
    /// A number that nothing else has, also no earlier pose.
    pub id: u64,
    pub vertices: Vec<Vertex>,
    pub bounds: Bounds,
    tree: OnceLock<Tree>,
}

impl Pose {
    /// For finding triangles of the mesh that was bent, made when it is needed for the first time.
    pub fn tree(&self, mesh: &Mesh) -> &Tree {
        self.tree.get_or_init(|| {
            let (triangles, _) = mesh.indices().as_chunks::<3>();
            mesh.tree().moved(|t| {
                let corners = triangles[t as usize];
                Bounds::of(corners.map(|i| self.vertices[i as usize].at))
            })
        })
    }
}

impl Clip {
    /// How long it is, in seconds.
    pub fn length(&self) -> f32 {
        let last = self.channels.iter().filter_map(|c| c.times.last());
        last.copied().fold(0.0, f32::max)
    }
}

impl Channel {
    /// Writes the values at a time. `out` has as many as belong together.
    fn sample(&self, time: f32, out: &mut [f32]) {
        let n = out.len();
        // Of a curve, the one before is at 0, the one after at 2.
        let value = |key: usize, which: usize| {
            let place = if self.between == Between::Curved {
                key * 3 + which
            } else {
                key
            };
            &self.values[place * n..][..n]
        };
        let next = self.times.partition_point(|&t| t <= time);
        let last = next.max(1) - 1;
        if next == 0 || next == self.times.len() || self.between == Between::Jump {
            return out.copy_from_slice(value(last, 1));
        }
        let step = self.times[next] - self.times[last];
        let t = (time - self.times[last]) / step;
        let (a, b) = (value(last, 1), value(next, 1));
        if self.between == Between::Straight {
            if self.change == Change::Turn {
                let turn = |v: &[f32]| Turn([v[0], v[1], v[2], v[3]]);
                return out.copy_from_slice(&turn(a).mix(turn(b), t).0);
            }
            for i in 0..n {
                out[i] = a[i] + (b[i] - a[i]) * t;
            }
            return;
        }
        // Hermite's curve.
        let (after, before) = (value(last, 2), value(next, 0));
        let (t2, t3) = (t * t, t * t * t);
        let k = 3.0 * t2 - 2.0 * t3;
        for i in 0..n {
            let speed = after[i] * (t3 - 2.0 * t2 + t) + before[i] * (t3 - t2);
            out[i] = a[i] * (1.0 - k) + b[i] * k + speed * step;
        }
    }
}

/// What clips say about a node, added up.
#[derive(Clone, Default)]
struct Sum {
    at: Vec3,
    turn: [f32; 4],
    scale: Vec3,
    /// How much was added to each of them, and to the forms.
    shares: [f32; 4],
}

impl Model {
    /// Checks whether everything fits together.
    ///
    /// # Errors
    /// If a node is in one that comes later, or something names what isn't there, or a list is too short.
    pub fn new(nodes: Vec<Node>, skins: Vec<Skin>, clips: Vec<Clip>) -> Result<Self, Error> {
        let known = |n: u32| (n as usize) < nodes.len();
        for (i, node) in nodes.iter().enumerate() {
            if node.parent.is_some_and(|p| p as usize >= i) {
                return Err(Error::Damaged("a node comes before the one that it is in"));
            }
            let Some(skin) = node.skin else { continue };
            let Some(skin) = skins.get(skin as usize) else {
                return Err(Error::Damaged("a node uses a skeleton that isn't there"));
            };
            let needed = node.parts.iter().map(|(mesh, _)| mesh.bones_needed);
            if needed.max().unwrap_or(0) > skin.bones.len() {
                return Err(Error::Damaged("a mesh uses a bone that isn't there"));
            }
        }
        for skin in &skins {
            let mut nodes = skin.bones.iter().chain(&skin.root);
            if skin.bones.len() != skin.back.len() || !nodes.all(|&n| known(n)) {
                return Err(Error::Damaged("a skeleton has the wrong bones"));
            }
        }
        for c in clips.iter().flat_map(|c| &c.channels) {
            let width = match c.change {
                Change::At | Change::Scale => 3,
                Change::Turn => 4,
                Change::Forms => nodes.get(c.node as usize).map_or(0, |n| n.forms.len()),
            };
            let each = if c.between == Between::Curved { 3 } else { 1 };
            // With 32 bits, the product could be too large and look right.
            let values = c.times.len().checked_mul(width * each);
            let sorted = c.times.is_sorted() && c.times.iter().all(|t| t.is_finite());
            if !known(c.node) || c.times.is_empty() || !sorted || values != Some(c.values.len()) {
                return Err(Error::Damaged("a movement has the wrong times or values"));
            }
        }
        Ok(Self {
            nodes,
            skins,
            clips,
            materials: Vec::new(),
        })
    }

    /// The same, with names for some of the materials that its nodes have.
    #[must_use]
    pub fn with_materials(mut self, materials: Vec<(String, Arc<Material>)>) -> Self {
        self.materials = materials;
        self
    }

    /// Those of its materials that have a name.
    pub fn materials(&self) -> &[(String, Arc<Material>)] {
        &self.materials
    }

    /// The number of the first node with this name.
    pub fn node(&self, name: &str) -> Option<u32> {
        let found = self.nodes.iter().position(|node| node.name == name)?;
        Some(found as u32)
    }

    /// Its parts. The number of one is what [`Hit::part`](crate::Hit::part) gives.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The movements that it knows.
    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// The number of the movement with this name.
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }

    /// Where all its nodes are, seen from the model. Something that is in its hand belongs where the hand is.
    pub fn places(&self, playing: &[Playing]) -> Vec<Matrix> {
        self.stance(playing, &[]).nodes
    }

    /// Its cameras: the number of the node, and what it sees, seen from the model.
    pub fn cameras(&self, playing: &[Playing]) -> Vec<(usize, Camera)> {
        let places = self.places(playing);
        let cameras = self.nodes.iter().zip(places).enumerate();
        cameras
            .filter_map(|(i, (node, m))| {
                let place = Place {
                    scale: Vec3::ONE,
                    ..Place::from_matrix(&m)
                };
                let lens = node.camera?;
                Some((i, Camera { place, lens }))
            })
            .collect()
    }

    /// How it is while it plays these.
    pub(crate) fn stance(&self, playing: &[Playing], moved: &[(u32, Place)]) -> Stance {
        let mut sums = vec![Sum::default(); self.nodes.len()];
        let mut forms: Vec<Vec<f32>> = self
            .nodes
            .iter()
            .map(|n| vec![0.0; n.forms.len()])
            .collect();
        let mut values = Vec::new();
        for p in playing {
            let Some(clip) = self.clips.get(p.clip) else {
                continue;
            };
            if !(p.share > 0.0 && p.share.is_finite()) {
                continue;
            }
            let length = clip.length();
            let time = if p.repeat && length > 0.0 {
                p.time.rem_euclid(length)
            } else {
                p.time
            };
            for c in &clip.channels {
                let (sum, forms) = (&mut sums[c.node as usize], &mut forms[c.node as usize]);
                let (width, slot) = match c.change {
                    Change::At => (3, 0),
                    Change::Turn => (4, 1),
                    Change::Scale => (3, 2),
                    Change::Forms => (forms.len(), 3),
                };
                values.clear();
                values.resize(width, 0.0);
                c.sample(time, &mut values);
                sum.shares[slot] += p.share;
                match c.change {
                    Change::At => sum.at += vec3(values[0], values[1], values[2]) * p.share,
                    Change::Scale => sum.scale += vec3(values[0], values[1], values[2]) * p.share,
                    Change::Turn => {
                        sum.add_turn(Turn([values[0], values[1], values[2], values[3]]), p.share)
                    }
                    Change::Forms => {
                        for (sum, v) in forms.iter_mut().zip(&values) {
                            *sum += v * p.share;
                        }
                    }
                }
            }
        }
        let mut nodes: Vec<Matrix> = Vec::with_capacity(self.nodes.len());
        let mut all = Vec::with_capacity(self.nodes.len());
        for ((node, mut sum), forms) in self.nodes.iter().zip(sums).zip(&mut forms) {
            // What clips leave is how it is by itself.
            let [at, turn, scale, form] = sum.shares.map(|s| (1.0 - s).max(0.0));
            sum.at += node.place.at * at;
            sum.scale += node.place.scale * scale;
            if turn > 0.0 {
                sum.add_turn(node.place.turn, turn);
            }
            let whole = |i: usize| 1.0 / sum.shares[i].max(1.0);
            let place = Place {
                at: sum.at * whole(0),
                turn: Turn(sum.turn).normalized(),
                scale: sum.scale * whole(2),
            };
            for (sum, own) in forms.iter_mut().zip(&node.forms) {
                *sum = (*sum + own * form) * whole(3);
            }
            let mut own = place.matrix();
            for (_, more) in moved.iter().filter(|(n, _)| *n as usize == nodes.len()) {
                own = own * more.matrix();
            }
            all.push(own);
            nodes.push(node.parent.map_or(own, |p| nodes[p as usize] * own));
        }
        Stance {
            nodes,
            own: all,
            forms,
        }
    }

    /// Whether the skeleton of a node is mirrored.
    pub(crate) fn is_mirrored(&self, node: &Node, stance: &Stance) -> bool {
        let skin = node.skin.and_then(|s| self.skins.get(s as usize));
        let root = skin.and_then(|s| s.root);
        root.is_some_and(|r| stance.nodes[r as usize].determinant() < 0.0)
    }

    /// The matrices for the bones of a node's meshes, and none if it has no skeleton.
    pub(crate) fn bones(&self, node: &Node, stance: &Stance) -> Vec<Matrix> {
        let Some(skin) = node.skin.and_then(|s| self.skins.get(s as usize)) else {
            return Vec::new();
        };
        let bones = skin.bones.iter().zip(&skin.back);
        bones
            .map(|(&b, back)| stance.nodes[b as usize] * *back)
            .collect()
    }
}

impl Sum {
    fn add_turn(&mut self, turn: Turn, share: f32) {
        // Each turn has two quaternions. The nearer one counts.
        let sign = if turn.dot(Turn(self.turn)) < 0.0 {
            -share
        } else {
            share
        };
        for (sum, v) in self.turn.iter_mut().zip(turn.0) {
            *sum += v * sign;
        }
    }
}

impl Mesh {
    /// With a part of its other forms, and moved by bones. Nothing if that changes nothing.
    pub(crate) fn bend(&self, forms: &[f32], bones: &[Matrix]) -> Option<Pose> {
        let forms: Vec<_> = self
            .forms
            .iter()
            .zip(forms)
            .filter(|(_, k)| **k != 0.0)
            .collect();
        let bones = if self.bones.is_empty() { &[] } else { bones };
        if forms.is_empty() && bones.is_empty() {
            return None;
        }
        let moves_tangents = forms.iter().any(|(form, _)| !form.tangents.is_empty());
        let mut vertices = self.vertices.clone();
        for (form, k) in forms {
            for (v, d) in vertices.iter_mut().zip(&form.positions) {
                v.at += *d * *k;
            }
            for (v, d) in vertices.iter_mut().zip(&form.normals) {
                v.normal += *d * *k;
            }
            for (v, d) in vertices.iter_mut().zip(&form.tangents) {
                let [x, y, z, sign] = v.tangent;
                v.tangent = (vec3(x, y, z) + *d * *k).with(sign);
            }
        }
        if bones.is_empty() {
            for (v, old) in vertices.iter_mut().zip(&self.vertices) {
                v.normal = v.normal.normalized_or(old.normal);
            }
            if moves_tangents {
                for v in &mut vertices {
                    let [x, y, z, sign] = v.tangent;
                    let tangent = vec3(x, y, z).normalized_or(v.normal.across().0);
                    v.tangent = tangent.with(sign);
                }
            }
        } else {
            for (v, b) in vertices.iter_mut().zip(&self.bones) {
                let mut m = Matrix {
                    x: Vec3::ZERO,
                    y: Vec3::ZERO,
                    z: Vec3::ZERO,
                    at: Vec3::ZERO,
                };
                for (&bone, &k) in b.bones.iter().zip(&b.shares) {
                    if k > 0.0 {
                        let bone = &bones[usize::from(bone)];
                        m.x += bone.x * k;
                        m.y += bone.y * k;
                        m.z += bone.z * k;
                        m.at += bone.at * k;
                    }
                }
                let sign = if m.determinant() < 0.0 { -1.0 } else { 1.0 };
                let [x, y, z, side] = v.tangent;
                v.at = m.point(v.at);
                v.normal = (m.normals().vector(v.normal) * sign).normalized_or(v.normal);
                let tangent = m.vector(vec3(x, y, z));
                v.tangent = tangent.normalized_or(v.normal.across().0).with(side * sign);
            }
        }
        Some(Pose {
            id: new_id(),
            bounds: Bounds::of(vertices.iter().map(|v| v.at)),
            vertices,
            tree: OnceLock::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Bones, Form, Parts};

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    fn channel(node: u32, change: Change, between: Between, values: &[f32]) -> Channel {
        Channel {
            node,
            change,
            between,
            times: vec![1.0, 3.0],
            values: values.to_vec(),
        }
    }

    fn arm() -> Model {
        let node = |name: &str, parent, y| Node {
            name: name.into(),
            parent,
            place: Place::at(0.0, y, 0.0),
            ..Node::default()
        };
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let bend = Clip {
            name: "bend".into(),
            channels: vec![
                channel(
                    1,
                    Change::Turn,
                    Between::Straight,
                    &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half, half],
                ),
                channel(
                    0,
                    Change::At,
                    Between::Jump,
                    &[5.0, 0.0, 0.0, 6.0, 0.0, 0.0],
                ),
            ],
        };
        let grow = Clip {
            name: "grow".into(),
            channels: vec![channel(
                1,
                Change::Scale,
                Between::Curved,
                // Starts with a speed, and ends without one.
                &[
                    0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, //
                    0.0, 0.0, 0.0, 3.0, 3.0, 3.0, 0.0, 0.0, 0.0,
                ],
            )],
        };
        let nodes = vec![
            node("shoulder", None, 0.0),
            node("elbow", Some(0), 1.0),
            node("hand", Some(1), 1.0),
        ];
        Model::new(nodes, Vec::new(), vec![bend, grow]).unwrap()
    }

    #[test]
    fn clips_move_nodes() {
        let model = arm();
        let hand = |playing: &[Playing]| model.places(playing)[2].at;
        assert!(near(hand(&[]), vec3(0.0, 2.0, 0.0)));
        let bend = |time| Playing {
            repeat: false,
            ..Playing::new(0, time)
        };
        // Still before the first time, and after the last one.
        assert!(near(hand(&[bend(0.0)]), vec3(5.0, 2.0, 0.0)));
        assert!(near(hand(&[bend(9.0)]), vec3(5.0, 1.0, 0.0)));
        // Turned by 45 degrees in the middle, and the first jump hasn't come.
        let r = std::f32::consts::FRAC_1_SQRT_2;
        assert!(near(hand(&[bend(2.0)]), vec3(5.0 - r, 1.0 + r, 0.0)));
        assert_eq!(model.clips()[0].length(), 3.0);
        assert!(near(hand(&[Playing::new(0, 5.0)]), hand(&[bend(2.0)])));
        assert_eq!((model.clip("grow"), model.clip("other")), (Some(1), None));
    }

    #[test]
    fn curves() {
        let model = arm();
        let size = |time| model.places(&[Playing::new(1, time)])[1].x.x;
        assert_eq!(size(1.0), 1.0);
        // In the middle of a curve from 1 with a speed of 1 to 3 with none, in 2 seconds.
        assert!((size(2.0) - 2.25).abs() < 1e-6);
        assert!((size(1.001) - 1.001).abs() < 1e-5);
    }

    #[test]
    fn clips_are_mixed() {
        let model = arm();
        let hand = |playing: &[Playing]| model.places(playing)[2].at;
        let still = |share| Playing {
            share,
            repeat: false,
            ..Playing::new(0, 0.0)
        };
        // Half of it, and half of how it is by itself.
        assert!(near(hand(&[still(0.5)]), vec3(2.5, 2.0, 0.0)));
        // Shares that are more than 1 together are made smaller.
        assert!(near(hand(&[still(2.0), still(2.0)]), vec3(5.0, 2.0, 0.0)));
        assert!(near(
            hand(&[still(f32::NAN), Playing::new(7, 0.0)]),
            vec3(0.0, 2.0, 0.0)
        ));
        // One clip turns, the other one grows: both do what they do.
        let both = model.places(&[
            Playing {
                repeat: false,
                ..Playing::new(0, 3.0)
            },
            Playing {
                repeat: false,
                ..Playing::new(1, 3.0)
            },
        ]);
        assert!(near(both[2].at, vec3(6.0 - 3.0, 1.0, 0.0)));
    }

    #[test]
    fn meshes_bend() {
        let parts = Parts {
            positions: vec![
                vec3(0.0, 0.0, 0.0),
                vec3(1.0, 0.0, 0.0),
                vec3(0.0, 2.0, 0.0),
            ],
            normals: vec![Vec3::Z; 3],
            bones: [[1.0, 0.0], [0.5, 0.5], [0.0, 1.0]]
                .map(|[a, b]| Bones {
                    bones: [0, 1, 0, 0],
                    shares: [a, b, 0.0, 0.0],
                })
                .to_vec(),
            forms: vec![Form {
                positions: vec![Vec3::X; 3],
                normals: vec![Vec3::X; 3],
                tangents: Vec::new(),
            }],
            ..Parts::default()
        };
        let mesh = Mesh::new(parts).unwrap();
        assert!(mesh.bend(&[0.0], &[]).is_none());
        let pose = mesh.bend(&[0.5], &[]).unwrap();
        assert_eq!(pose.vertices[1].at, vec3(1.5, 0.0, 0.0));
        assert!(near(
            pose.vertices[1].normal,
            vec3(1.0, 0.0, 2.0).normalized()
        ));
        assert_eq!(pose.bounds.max, vec3(1.5, 2.0, 0.0));
        // The second bone goes up and turns to the side.
        let second = Place::at(0.0, 0.0, 4.0).turned(Turn::y(90.0)).matrix();
        let pose = mesh.bend(&[], &[Matrix::IDENTITY, second]).unwrap();
        assert_eq!(pose.vertices[0].at, Vec3::ZERO);
        assert!(near(pose.vertices[1].at, vec3(0.5, 0.0, 1.5)));
        assert!(near(pose.vertices[2].at, vec3(0.0, 2.0, 4.0)));
        assert!(near(pose.vertices[2].normal, Vec3::X));
        assert!(near(
            pose.vertices[1].normal,
            vec3(1.0, 0.0, 1.0).normalized()
        ));
    }

    /// Painters expect tangents with length 1.
    #[test]
    fn tangents_of_forms() {
        let form = |tangents| Form {
            positions: vec![Vec3::X; 3],
            normals: Vec::new(),
            tangents,
        };
        let mesh = |tangents| {
            let parts = Parts {
                positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
                normals: vec![Vec3::Z; 3],
                tangents: vec![[1.0, 0.0, 0.0, -1.0]; 3],
                forms: vec![form(tangents)],
                ..Parts::default()
            };
            Mesh::new(parts).unwrap()
        };
        let tangent = |mesh: Mesh| mesh.bend(&[0.5], &[]).unwrap().vertices[0].tangent;
        let [x, y, z, sign] = tangent(mesh(vec![vec3(1.0, 2.0, 0.0); 3]));
        assert!(
            near(vec3(x, y, z), vec3(1.5, 1.0, 0.0).normalized()),
            "{x} {y} {z}"
        );
        assert_eq!(sign, -1.0);
        assert_eq!(tangent(mesh(Vec::new())), [1.0, 0.0, 0.0, -1.0]);
    }

    #[test]
    fn wrong_models() {
        let node = |parent| Node {
            parent,
            ..Node::default()
        };
        let new = |nodes, skins, channels| {
            let clip = Clip {
                name: String::new(),
                channels,
            };
            Model::new(nodes, skins, vec![clip]).is_ok()
        };
        assert!(new(vec![node(None), node(Some(0))], vec![], vec![]));
        assert!(!new(vec![node(Some(0))], vec![], vec![]));
        let skin = |bone| Skin {
            bones: vec![bone],
            back: vec![Matrix::IDENTITY],
            root: None,
        };
        assert!(new(vec![node(None)], vec![skin(0)], vec![]));
        assert!(!new(vec![node(None)], vec![skin(1)], vec![]));
        let still = |node, values: &[f32]| channel(node, Change::At, Between::Straight, values);
        assert!(new(vec![node(None)], vec![], vec![still(0, &[0.0; 6])]));
        assert!(!new(vec![node(None)], vec![], vec![still(0, &[0.0; 5])]));
        assert!(!new(vec![node(None)], vec![], vec![still(1, &[0.0; 6])]));
        let mut back = still(0, &[0.0; 6]);
        back.times.reverse();
        assert!(!new(vec![node(None)], vec![], vec![back]));
    }
}
