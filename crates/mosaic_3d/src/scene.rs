//! Things in space, which stay until they are changed or removed.

use std::sync::Arc;

use crate::environment::Environment;
use crate::hit::{Prepared, Ray};
use crate::light::Light;
use crate::material::Material;
use crate::math::{Bounds, Matrix, Place, Turn, Vec3};
use crate::mesh::{Mesh, Vertex, new_id};
use crate::model::{Model, Playing, Pose};
use crate::particles::{Bearing, Particles};
use crate::view::View;

/// The name of an object. Those that were removed are never used again.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Id {
    index: u32,
    round: u32,
}

/// What an object is.
#[derive(Clone, Debug)]
pub enum Thing {
    /// Nothing by itself, but others can be in it.
    Group,
    /// A mesh, and what it is made of.
    Mesh(Arc<Mesh>, Arc<Material>),
    /// The same mesh in many places.
    Many(Arc<Many>),
    /// A light.
    Light(Light),
    /// A model, and which of its clips it shows.
    Model(Arc<Model>, Vec<Playing>),
    /// Many small things that move, and how many seconds ago the first of them appeared. Rays go through them.
    Particles(Arc<Particles>, f64),
}

/// The same mesh in many places. This is much faster than an object for each of them.
#[derive(Clone, Debug)]
pub struct Many {
    /// What is there.
    pub mesh: Arc<Mesh>,
    /// What it is made of.
    pub material: Arc<Material>,
    /// Where, and what the color of the material is multiplied with there.
    pub places: Vec<(Place, [f32; 4])>,
    /// Whether they always show their front to the viewer. They can only be turned around Z then.
    pub facing: bool,
}

impl From<Light> for Thing {
    fn from(light: Light) -> Self {
        Self::Light(light)
    }
}

impl From<Arc<Model>> for Thing {
    fn from(model: Arc<Model>) -> Self {
        Self::Model(model, Vec::new())
    }
}

impl From<(Arc<Mesh>, Arc<Material>)> for Thing {
    fn from((mesh, material): (Arc<Mesh>, Arc<Material>)) -> Self {
        Self::Mesh(mesh, material)
    }
}

/// One of many copies: where it is, and what the color is multiplied with.
type Stamp = (Matrix, [f32; 4]);

/// One mesh to paint.
#[derive(Clone)]
pub(crate) struct Item {
    pub object: Id,
    /// Which part of the object it is.
    pub part: u32,
    pub mesh: Arc<Mesh>,
    pub pose: Option<Arc<Pose>>,
    pub material: Arc<Material>,
    /// Where it is in the object.
    own: Matrix,
    pub world: Matrix,
    /// In the world, around all copies.
    pub bounds: Bounds,
    /// If there are many of it: where, and what the color is multiplied with.
    pub stamps: Option<Arc<[Stamp]>>,
    /// Whether these always show their front to the viewer.
    pub facing: bool,
    /// Whether rays go through it.
    passable: bool,
}

impl Item {
    pub fn vertices(&self) -> &[Vertex] {
        self.pose
            .as_ref()
            .map_or(self.mesh.vertices(), |p| &p.vertices)
    }

    /// The positions of a triangle's corners, before they are moved into the world.
    fn corners(&self, triangle: u32) -> [Vec3; 3] {
        let (vertices, i) = (self.vertices(), triangle as usize * 3);
        std::array::from_fn(|k| vertices[self.mesh.indices()[i + k] as usize].at)
    }
}

struct Object {
    thing: Thing,
    place: Place,
    visible: bool,
    parent: Option<u32>,
    children: Vec<u32>,
    /// Its matrix is out of date, also for its children.
    moved: bool,
    /// What it is has changed.
    new: bool,
    world: Matrix,
    items: Vec<Item>,
    /// Lights, and where they are in the object.
    lights: Vec<(Light, Matrix)>,
}

struct Slot {
    round: u32,
    object: Option<Object>,
}

/// Where a ray meets something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    /// What it meets.
    pub object: Id,
    /// Which part, if it is a model, or which one of many.
    pub part: u32,
    /// How far away it is.
    pub distance: f32,
    /// Where, in the world.
    pub at: Vec3,
    /// Away from the surface there, with length 1.
    pub normal: Vec3,
    /// The place in textures.
    pub uv: [f32; 2],
    /// Which triangle of the mesh.
    pub triangle: u32,
}

/// Things in space.
pub struct Scene {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// Objects that aren't in others.
    roots: Vec<u32>,
    /// Light from all around, if there is any.
    environment: Option<Arc<Environment>>,
    environment_strength: f32,
    environment_turn: f32,
    version: u64,
    /// Something changed since `update`.
    changed: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// Nothing, in the dark.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            roots: Vec::new(),
            environment: None,
            environment_strength: 1.0,
            environment_turn: 0.0,
            version: new_id(),
            changed: false,
        }
    }

    /// A number that is different after every change, and in every scene.
    pub fn version(&self) -> u64 {
        self.version
    }

    fn touch(&mut self) {
        self.version = new_id();
        self.changed = true;
    }

    fn get(&self, id: Id) -> Option<&Object> {
        let slot = self.slots.get(id.index as usize)?;
        slot.object.as_ref().filter(|_| slot.round == id.round)
    }

    fn get_mut(&mut self, id: Id) -> Option<&mut Object> {
        let slot = self.slots.get_mut(id.index as usize)?;
        slot.object.as_mut().filter(|_| slot.round == id.round)
    }

    /// An object that is there, by its place in the list.
    fn at(&self, index: u32) -> &Object {
        let slot = &self.slots[index as usize];
        slot.object.as_ref().expect("listed objects are there")
    }

    /// Adds something at the origin, or at a place.
    pub fn add(&mut self, thing: impl Into<Thing>, place: impl Into<Place>) -> Id {
        self.insert(None, thing.into(), place.into())
    }

    /// Adds something that moves, turns and grows with another object. Without that object, nothing is added.
    pub fn add_to(
        &mut self,
        parent: Id,
        thing: impl Into<Thing>,
        place: impl Into<Place>,
    ) -> Option<Id> {
        self.get(parent)?;
        Some(self.insert(Some(parent.index), thing.into(), place.into()))
    }

    fn insert(&mut self, parent: Option<u32>, thing: Thing, place: Place) -> Id {
        let object = Object {
            thing,
            place,
            visible: true,
            parent,
            children: Vec::new(),
            moved: true,
            new: true,
            world: Matrix::IDENTITY,
            items: Vec::new(),
            lights: Vec::new(),
        };
        let index = self.free.pop().unwrap_or_else(|| {
            self.slots.push(Slot {
                round: 0,
                object: None,
            });
            self.slots.len() as u32 - 1
        });
        let slot = &mut self.slots[index as usize];
        slot.object = Some(object);
        let round = slot.round;
        self.siblings(parent).push(index);
        self.touch();
        Id { index, round }
    }

    /// The list that an object with this parent is in.
    fn siblings(&mut self, parent: Option<u32>) -> &mut Vec<u32> {
        match parent {
            None => &mut self.roots,
            Some(p) => {
                let object = self.slots[p as usize].object.as_mut();
                &mut object.expect("parents are there").children
            }
        }
    }

    /// Removes an object and everything in it.
    pub fn remove(&mut self, id: Id) {
        let Some(object) = self.get(id) else { return };
        let parent = object.parent;
        self.siblings(parent).retain(|&i| i != id.index);
        let mut open = vec![id.index];
        while let Some(i) = open.pop() {
            let slot = &mut self.slots[i as usize];
            if let Some(object) = slot.object.take() {
                open.extend(object.children);
                slot.round = slot.round.wrapping_add(1);
                self.free.push(i);
            }
        }
        self.touch();
    }

    /// Whether it is still there.
    pub fn contains(&self, id: Id) -> bool {
        self.get(id).is_some()
    }

    /// The number of objects.
    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    /// Whether there are no objects.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What an object is.
    pub fn thing(&self, id: Id) -> Option<&Thing> {
        self.get(id).map(|o| &o.thing)
    }

    /// Makes an object something else. It stays where it is, with everything in it.
    pub fn set_thing(&mut self, id: Id, thing: impl Into<Thing>) {
        if let Some(object) = self.get_mut(id) {
            object.thing = thing.into();
            object.new = true;
            self.touch();
        }
    }

    /// Where an object is, seen from the one that it is in.
    pub fn place(&self, id: Id) -> Option<Place> {
        self.get(id).map(|o| o.place)
    }

    /// Moves an object, and everything in it.
    pub fn set_place(&mut self, id: Id, place: impl Into<Place>) {
        let place = place.into();
        if let Some(object) = self.get_mut(id)
            && object.place != place
        {
            object.place = place;
            object.moved = true;
            self.touch();
        }
    }

    /// Shows or hides an object, and everything in it.
    pub fn set_visible(&mut self, id: Id, visible: bool) {
        if let Some(object) = self.get_mut(id)
            && object.visible != visible
        {
            object.visible = visible;
            self.touch();
        }
    }

    /// Changes the light that comes from all around: what it is, how strong it is, and by how many degrees it is turned
    /// around the axis that goes up.
    pub fn set_environment(
        &mut self,
        environment: Option<Arc<Environment>>,
        strength: f32,
        turn: f32,
    ) {
        let id = |e: &Option<Arc<Environment>>| e.as_ref().map(|e| e.id());
        let same = id(&self.environment) == id(&environment)
            && self.environment_strength == strength
            && self.environment_turn == turn;
        if !same {
            self.environment = environment;
            self.environment_strength = strength;
            self.environment_turn = turn;
            self.touch();
        }
    }

    /// Light from all around with its strength, if there is any, and how far it is turned.
    pub(crate) fn environment(&self) -> Option<(&Environment, f32, f32)> {
        let strength = self.environment_strength;
        self.environment
            .as_deref()
            .filter(|_| strength > 0.0 && strength.is_finite())
            .map(|e| (e, strength, self.environment_turn))
    }

    /// Computes what follows from changes. Painting and hits do this themselves.
    pub fn update(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        // Parents before children.
        let mut open: Vec<(u32, Matrix, bool)> = self
            .roots
            .iter()
            .map(|&i| (i, Matrix::IDENTITY, false))
            .collect();
        while let Some((index, parent, moved)) = open.pop() {
            let slot = &mut self.slots[index as usize];
            let id = Id {
                index,
                round: slot.round,
            };
            let Some(object) = &mut slot.object else {
                continue;
            };
            let moved = std::mem::take(&mut object.moved) || moved;
            if moved {
                object.world = parent * object.place.matrix();
            }
            let new = std::mem::take(&mut object.new);
            if new {
                object.refresh(id);
            }
            let world = object.world;
            if new || moved {
                for item in &mut object.items {
                    item.settle(&world);
                }
            }
            open.extend(object.children.iter().map(|&c| (c, world, moved)));
        }
    }

    /// Everything that isn't hidden, in the order of the scene. Needs `update` before.
    fn visible(&self) -> impl Iterator<Item = &Object> {
        let mut open: Vec<u32> = self.roots.iter().rev().copied().collect();
        std::iter::from_fn(move || {
            loop {
                let object = self.at(open.pop()?);
                if object.visible {
                    open.extend(object.children.iter().rev());
                    return Some(object);
                }
            }
        })
    }

    /// All meshes to paint. Needs `update` before.
    pub(crate) fn items(&self) -> impl Iterator<Item = &Item> {
        self.visible().flat_map(|o| &o.items)
    }

    /// All lights, with their matrices. Needs `update` before.
    pub(crate) fn lights(&self) -> impl Iterator<Item = (Light, Matrix)> {
        self.visible()
            .flat_map(|o| o.lights.iter().map(|(light, own)| (*light, o.world * *own)))
    }

    /// The box around everything that can be seen.
    pub fn bounds(&mut self) -> Bounds {
        self.update();
        self.items()
            .fold(Bounds::EMPTY, |b, item| b.union(item.bounds))
    }

    /// The first thing that a ray meets. Sides that can't be seen, and what has no opacity at all, are left out. What always
    /// shows its front to the viewer shows it to where the ray comes from.
    pub fn hit(&mut self, ray: &Ray) -> Option<Hit> {
        self.find(ray, Turn::looking(ray.to, Vec3::Y))
    }

    /// What is at a point of a picture, counted in pixels from its upper left corner.
    pub fn hit_in(&mut self, view: &View, x: f32, y: f32) -> Option<Hit> {
        // Things that show their front to the viewer lie as they are painted, and not across each ray.
        self.find(&view.ray(x, y), view.camera.place.turn.normalized())
    }

    /// The first thing that a ray meets for a viewer who is turned like this.
    fn find(&mut self, ray: &Ray, viewer: Turn) -> Option<Hit> {
        self.update();
        let to = ray.to.normalized();
        if to == Vec3::ZERO || !ray.from.is_finite() {
            return None;
        }
        let ray = Ray { to, ..*ray };
        let world = Prepared::new(&ray, false);
        let mut best: Option<Hit> = None;
        for item in self.items() {
            let farthest = best.map_or(f32::INFINITY, |h| h.distance);
            let passable = item.passable || item.material.color[3] <= 0.0;
            if passable || !world.meets(&item.bounds, farthest) {
                continue;
            }
            best = item.hit(&ray, viewer, farthest).or(best);
        }
        best
    }
}

impl Item {
    /// Finds its place in the world, where its object has this matrix.
    fn settle(&mut self, object: &Matrix) {
        self.world = *object * self.own;
        let mut own = self.own_bounds();
        // Those that face the viewer can be turned in any way.
        if self.facing {
            let r = Vec3::splat(own.min.length().max(own.max.length()));
            own = Bounds { min: -r, max: r };
        }
        self.bounds = match &self.stamps {
            None => own.transformed(&self.world),
            Some(stamps) => stamps.iter().fold(Bounds::EMPTY, |b, (m, _)| {
                b.union(own.transformed(&(self.world * *m)))
            }),
        };
    }

    /// Before it is moved into the world.
    pub fn own_bounds(&self) -> Bounds {
        self.pose.as_ref().map_or(self.mesh.bounds(), |p| p.bounds)
    }

    /// The first of its copies that a ray meets, for a viewer who is turned like this.
    fn hit(&self, ray: &Ray, viewer: Turn, farthest: f32) -> Option<Hit> {
        let Some(stamps) = &self.stamps else {
            return self.hit_at(&self.world, ray, farthest);
        };
        let mut best: Option<Hit> = None;
        let own = self.own_bounds();
        let prepared = Prepared::new(ray, false);
        let (right, up) = (viewer.apply(Vec3::X), viewer.apply(Vec3::Y));
        for (index, (matrix, color)) in stamps.iter().enumerate() {
            let mut world = self.world * *matrix;
            if self.facing {
                world = facing(&world, matrix, right, up);
            }
            let farthest = best.map_or(farthest, |h| h.distance);
            if color[3] > 0.0 && prepared.meets(&own.transformed(&world), farthest) {
                let hit = self.hit_at(&world, ray, farthest);
                best = hit
                    .map(|h| Hit {
                        part: index as u32,
                        ..h
                    })
                    .or(best);
            }
        }
        best
    }

    fn hit_at(&self, world: &Matrix, ray: &Ray, farthest: f32) -> Option<Hit> {
        // In the space of the mesh, where the direction may have another length, so that distances stay the same. Nothing goes
        // back there from things without any thickness.
        let back = world.inverse();
        let own = back.map_or(*ray, |back| Ray {
            from: back.point(ray.from),
            to: back.vector(ray.to),
        });
        let one_side = !self.material.both_sides;
        let prepared = Prepared::new(&own, one_side);
        let meeting = if self.pose.is_some() || back.is_none() {
            let mut best = None;
            let mut farthest = farthest;
            for triangle in 0..self.mesh.triangles() as u32 {
                let mut corners = self.corners(triangle);
                if back.is_none() {
                    corners = corners.map(|c| world.point(c));
                }
                if let Some((distance, shares)) = prepared.triangle(corners, farthest) {
                    farthest = distance;
                    best = Some((distance, triangle, shares));
                }
            }
            best
        } else {
            let tree = self.mesh.tree();
            tree.first(&prepared, farthest, |t| self.corners(t))
                .map(|m| (m.distance, m.triangle, m.shares))
        };
        let (distance, triangle, [b, c]) = meeting?;
        let (vertices, i) = (self.vertices(), triangle as usize * 3);
        let v: [&Vertex; 3] =
            std::array::from_fn(|k| &vertices[self.mesh.indices()[i + k] as usize]);
        let shares = [1.0 - b - c, b, c];
        let normal = v[0].normal * shares[0] + v[1].normal * b + v[2].normal * c;
        let sign = if world.determinant() < 0.0 { -1.0 } else { 1.0 };
        let normal = (world.normals().vector(normal) * sign).normalized_or(-ray.to);
        Some(Hit {
            object: self.object,
            part: self.part,
            distance,
            at: ray.at(distance),
            // Of the side that was met.
            normal: if normal.dot(ray.to) > 0.0 && !one_side {
                -normal
            } else {
                normal
            },
            uv: [0, 1].map(|k| (0..3).map(|j| v[j].uv[k] * shares[j]).sum()),
            triangle,
        })
    }
}

/// A matrix that keeps its size and its turn around Z, but whose X and Y are those of a viewer. `own` is the part of it
/// that says how it is turned.
pub(crate) fn facing(world: &Matrix, own: &Matrix, right: Vec3, up: Vec3) -> Matrix {
    let turned = own.x.normalized();
    let (cos, sin) = (turned.x, turned.y);
    let (width, mut height) = (world.x.length(), world.y.length());
    if own.x.x * own.y.y < own.x.y * own.y.x && own.determinant() <= 0.0 {
        // Mirrored, and not just seen from behind. The turn has the sign of X in it, so this is the other one.
        height = -height;
    }
    Matrix {
        x: (right * cos + up * sin) * width,
        y: (up * cos - right * sin) * height,
        z: right.cross(up) * world.z.length(),
        at: world.at,
    }
}

impl Object {
    /// Makes the items and lights anew, without their places in the world.
    fn refresh(&mut self, id: Id) {
        self.items.clear();
        self.lights.clear();
        let item = |mesh: &Arc<Mesh>, material: &Arc<Material>| Item {
            object: id,
            part: 0,
            mesh: mesh.clone(),
            pose: None,
            material: material.clone(),
            own: Matrix::IDENTITY,
            world: Matrix::IDENTITY,
            bounds: Bounds::EMPTY,
            stamps: None,
            facing: false,
            passable: false,
        };
        match &self.thing {
            Thing::Group => {}
            Thing::Light(light) => self.lights.push((*light, Matrix::IDENTITY)),
            Thing::Mesh(mesh, material) => self.items.push(item(mesh, material)),
            Thing::Many(many) => self.items.push(Item {
                stamps: Some(many.places.iter().map(|(p, c)| (p.matrix(), *c)).collect()),
                facing: many.facing,
                ..item(&many.mesh, &many.material)
            }),
            Thing::Particles(particles, time) => self.items.push(Item {
                stamps: Some(particles.at(*time).into()),
                facing: particles.bearing == Bearing::Facing,
                passable: true,
                ..item(&particles.mesh, &particles.material)
            }),
            Thing::Model(model, playing) => {
                let stance = model.stance(playing);
                for (i, node) in model.nodes().iter().enumerate() {
                    let own = stance.nodes[i];
                    if let Some(light) = node.light {
                        self.lights.push((light, own));
                    }
                    if node.parts.is_empty() {
                        continue;
                    }
                    let mut bones = model.bones(node, &stance);
                    // Bones have taken it to its place already. If that mirrored it, this is undone and left to the matrix,
                    // so that everything knows which sides are the outer ones.
                    let own = if bones.is_empty() {
                        own
                    } else if model.is_mirrored(node, &stance) {
                        let mirror = Matrix {
                            x: -Vec3::X,
                            ..Matrix::IDENTITY
                        };
                        bones.iter_mut().for_each(|b| *b = mirror * *b);
                        mirror
                    } else {
                        Matrix::IDENTITY
                    };
                    for (mesh, material) in &node.parts {
                        self.items.push(Item {
                            part: i as u32,
                            pose: mesh.bend(&stance.forms[i], &bones).map(Arc::new),
                            own,
                            ..item(mesh, material)
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec3;
    use crate::view::Camera;

    fn ball() -> Thing {
        Thing::Mesh(
            Arc::new(Mesh::sphere(1.0)),
            Arc::new(Material::new(0xff_ffff)),
        )
    }

    fn down(x: f32) -> Ray {
        Ray {
            from: vec3(x, 10.0, 0.0),
            to: -Vec3::Y,
        }
    }

    #[test]
    fn objects_move_with_others() {
        let mut scene = Scene::new();
        let group = scene.add(Thing::Group, vec3(5.0, 0.0, 0.0));
        let a = scene.add_to(group, ball(), vec3(2.0, 0.0, 0.0)).unwrap();
        let b = scene.add(ball(), vec3(0.0, 0.0, 0.0));
        let object = |scene: &mut Scene, x| scene.hit(&down(x)).map(|h| h.object);
        assert_eq!(object(&mut scene, 7.0), Some(a));
        assert_eq!(object(&mut scene, 0.0), Some(b));
        let turned = Place::at(5.0, 0.0, 0.0).turned(Turn::y(180.0));
        scene.set_place(group, turned);
        assert_eq!(object(&mut scene, 7.0), None);
        assert_eq!(object(&mut scene, 3.0), Some(a));
        scene.set_visible(group, false);
        assert_eq!(object(&mut scene, 3.0), None);
        scene.set_visible(group, true);
        scene.remove(group);
        assert!(!scene.contains(a) && !scene.contains(group) && scene.contains(b));
        assert_eq!((scene.len(), object(&mut scene, 3.0)), (1, None));
        // A new object doesn't get the name of an old one.
        let c = scene.add(ball(), Place::ORIGIN);
        assert!(c != a && c != group);
        assert!(!scene.contains(a));
        assert_eq!(scene.add_to(a, ball(), Place::ORIGIN), None);
    }

    #[test]
    fn versions() {
        let mut scene = Scene::new();
        let id = scene.add(ball(), Place::ORIGIN);
        let before = scene.version();
        scene.update();
        scene.set_place(id, Place::ORIGIN);
        scene.set_visible(id, true);
        assert_eq!(scene.version(), before);
        scene.set_visible(id, false);
        assert_ne!(scene.version(), before);
    }

    #[test]
    fn what_is_met() {
        let mut scene = Scene::new();
        let place = Place {
            at: vec3(1.0, 0.0, 0.0),
            turn: Turn::z(20.0),
            scale: vec3(-2.0, 1.0, 1.0),
        };
        let id = scene.add(ball(), place);
        let view = View::new(200, 100, Camera::looking(vec3(1.0, 8.0, 0.1), Vec3::X));
        let hit = scene.hit_in(&view, 100.0, 50.0).unwrap();
        assert_eq!(hit.object, id);
        assert!(hit.at.y > 0.9 && hit.normal.y > 0.3, "{hit:?}");
        // The normal is that of the surface at this place: a bit farther along it there is nothing.
        let from = hit.at + hit.normal * 1e-3;
        let ray = Ray {
            from,
            to: hit.normal,
        };
        assert_eq!(scene.hit(&ray), None);
        assert_eq!(scene.hit_in(&view, 1.0, 1.0), None);
        // From inside nothing can be seen, unless it has two sides.
        let inside = Ray {
            from: vec3(1.0, 0.0, 0.0),
            to: Vec3::Y,
        };
        assert_eq!(scene.hit(&inside), None);
        let mut both = Material::new(0xff_ffff);
        both.both_sides = true;
        scene.set_thing(id, Thing::Mesh(Arc::new(Mesh::sphere(1.0)), Arc::new(both)));
        assert!(scene.hit(&inside).unwrap().normal.y < 0.0);
    }

    /// Also those without any thickness, one of them mirrored.
    #[test]
    fn flat_things_are_met() {
        for x in [1.0, -1.0] {
            let mut scene = Scene::new();
            let place = Place {
                scale: vec3(x, 1.0, 0.0),
                turn: Turn::y(40.0) * Turn::x(20.0),
                ..Place::ORIGIN
            };
            let id = scene.add(ball(), place);
            let at = |p| place.turn.apply(p);
            for z in [5.0, -5.0] {
                let ray = Ray {
                    from: at(vec3(0.3, 0.2, z)),
                    to: at(vec3(0.0, 0.0, -z)),
                };
                let hit = scene.hit(&ray).unwrap();
                assert_eq!(hit.object, id);
                assert!((hit.distance - 5.0).abs() < 1e-3, "{hit:?}");
                assert!(hit.normal.dot(ray.from) > 4.9, "{hit:?}");
            }
        }
    }
}
