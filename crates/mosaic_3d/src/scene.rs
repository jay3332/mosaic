//! Things in space, which stay until they are changed or removed.

use std::sync::Arc;

use mosaic_paint::Rect;

use crate::environment::Environment;
use crate::hit::{Prepared, Ray, Tree};
use crate::light::Light;
use crate::line::{LaidFor, Line};
use crate::material::{Cover, Material};
use crate::math::{Bounds, Matrix, Place, Turn, Vec3, order, vec3};
use crate::mesh::{Mesh, Vertex, new_id};
use crate::model::{Model, Pose, Stance, Stand};
use crate::outline::Outline;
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
    /// A line, whose width doesn't depend on how far away it is.
    Line(Arc<Line>),
    /// A model, and how it is shown.
    Model(Arc<Model>, Stand),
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
    /// Whether they always show their front to the viewer. They can only be turned around Z then. A ray alone meets them as if
    /// it came from a viewer who looks along it. [`Scene::hit_in`] knows better how they are turned.
    pub facing: bool,
}

impl From<Light> for Thing {
    fn from(light: Light) -> Self {
        Self::Light(light)
    }
}

impl From<Arc<Model>> for Thing {
    fn from(model: Arc<Model>) -> Self {
        Self::Model(model, Stand::default())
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
    /// Where it is in the thing.
    own: Matrix,
    /// Bones have taken it to its place in the model, so it is in that and not in the part that it belongs to.
    is_bent: bool,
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

    fn triangle(&self, number: u32) -> [&Vertex; 3] {
        let (vertices, i) = (self.vertices(), number as usize * 3);
        std::array::from_fn(|k| &vertices[self.mesh.indices()[i + k] as usize])
    }

    /// For finding its triangles.
    fn tree(&self) -> &Tree {
        match &self.pose {
            None => self.mesh.tree(),
            Some(pose) => pose.tree(&self.mesh),
        }
    }
}

/// How much of something is there, because of its own opacity and that of everything that it is in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Fade {
    /// All of these multiplied.
    pub part: f32,
    /// The number of the innermost object of these that isn't there completely, or 0 without one.
    pub layer: u32,
}

impl Fade {
    /// All of it is there.
    pub const NONE: Self = Self {
        part: 1.0,
        layer: 0,
    };
}

/// Objects one after the other: the first and the last one.
#[derive(Clone, Copy, Default)]
struct List {
    first: Option<u32>,
    last: Option<u32>,
}

#[derive(Clone)]
struct Object {
    thing: Thing,
    place: Place,
    /// Where the thing is in the object.
    own_place: Place,
    opacity: f32,
    /// How much there is of a line, for the last view.
    part: f32,
    /// For what a line was laid, since it was changed.
    laid: Option<LaidFor>,
    visible: bool,
    parent: Option<u32>,
    /// The ones before and after it in the same object.
    previous: Option<u32>,
    next: Option<u32>,
    children: List,
    /// Its matrix is out of date, also for its children.
    moved: bool,
    /// What it is has changed.
    new: bool,
    world: Matrix,
    fade: Fade,
    items: Vec<Item>,
    /// Lights, and where they are in the thing.
    lights: Vec<(Light, Matrix)>,
    /// The model that it is a part of, and where it is in that.
    held: Option<(u32, Matrix)>,
    /// The parts of a model that belong to other objects.
    holds: Vec<Id>,
}

#[derive(Clone)]
struct Slot {
    round: u32,
    object: Option<Object>,
}

/// One of the meshes to paint: the object, which of its items, and which copy of that.
type Which = (u32, u32, u32);

/// Boxes around everything that rays can meet.
struct Boxes {
    tree: Tree,
    around: Vec<Which>,
}

/// After so many rays, those that follow are worth a tree. Until then every box is looked at.
const SEVERAL: u32 = 16;
/// How far something has to be before a place to hide it, as a part of the distance from the viewer. Numbers aren't exact
/// enough to say which of two things is in front if they are nearer to each other.
const BEFORE: f32 = 0.01;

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

impl Hit {
    /// The place and the normal as something with this matrix sees them, such as [`Scene::matrix`] of an object. Nothing if it
    /// is flat.
    pub fn within(&self, world: &Matrix) -> Option<(Vec3, Vec3)> {
        let back = world.inverse()?;
        // Directions along the surface go back with the inverse, so what is at right angles to them doesn't.
        let n = [world.x, world.y, world.z].map(|axis| axis.dot(self.normal));
        let normal = Vec3::from(n).normalized_or(self.normal);
        Some((back.vector(self.at - world.at), normal))
    }
}

/// Things in space.
///
/// A copy is made quickly, because meshes, materials and models are shared, and another thread can paint it while this one
/// changes.
#[derive(Clone)]
pub struct Scene {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// Objects that aren't in others.
    roots: List,
    /// Light from all around, if there is any.
    environment: Option<Arc<Environment>>,
    environment_strength: f32,
    environment_turn: f32,
    version: u64,
    /// Something changed since `update`.
    changed: bool,
    /// For each object with an opacity, the number of the one that it is in, or 0 without one. Outer ones come first, and the
    /// first one of all stands for the whole scene.
    layers: Vec<u32>,
    /// How many rays there were since the last change, and what is made for more of them.
    rays: u32,
    boxes: Option<Arc<Boxes>>,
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
            roots: List::default(),
            environment: None,
            environment_strength: 1.0,
            environment_turn: 0.0,
            version: new_id(),
            changed: false,
            layers: vec![0],
            rays: 0,
            boxes: None,
        }
    }

    /// A number that is different after every change, and in every scene. A copy has the same one until either is changed.
    pub fn version(&self) -> u64 {
        self.version
    }

    fn touch(&mut self) {
        self.version = new_id();
        self.changed = true;
        self.rays = 0;
        self.boxes = None;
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

    fn at_mut(&mut self, index: u32) -> &mut Object {
        let slot = &mut self.slots[index as usize];
        slot.object.as_mut().expect("listed objects are there")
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
        let previous = self.list(parent).last;
        let object = Object {
            thing,
            place,
            own_place: Place::ORIGIN,
            opacity: 1.0,
            part: 1.0,
            laid: None,
            visible: true,
            parent,
            previous,
            next: None,
            children: List::default(),
            moved: true,
            new: true,
            world: Matrix::IDENTITY,
            fade: Fade::NONE,
            items: Vec::new(),
            lights: Vec::new(),
            held: None,
            holds: Vec::new(),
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
        self.join(parent, previous, Some(index));
        self.join(parent, Some(index), None);
        self.touch();
        Id { index, round }
    }

    /// The list that objects with this parent are in.
    fn list(&mut self, parent: Option<u32>) -> &mut List {
        match parent {
            None => &mut self.roots,
            Some(p) => &mut self.at_mut(p).children,
        }
    }

    /// Makes two objects with the same parent neighbors. Without one of them, the other one is the first or the last.
    fn join(&mut self, parent: Option<u32>, one: Option<u32>, next: Option<u32>) {
        match one {
            None => self.list(parent).first = next,
            Some(i) => self.at_mut(i).next = next,
        }
        match next {
            None => self.list(parent).last = one,
            Some(i) => self.at_mut(i).previous = one,
        }
    }

    /// Removes an object and everything in it. How long that takes doesn't depend on what else is there.
    pub fn remove(&mut self, id: Id) {
        let Some(object) = self.get(id) else { return };
        let (parent, previous, next) = (object.parent, object.previous, object.next);
        self.join(parent, previous, next);
        let mut open = vec![id.index];
        while let Some(i) = open.pop() {
            let slot = &mut self.slots[i as usize];
            if let Some(object) = slot.object.take() {
                slot.round = slot.round.wrapping_add(1);
                self.free.push(i);
                open.extend(object.children.first);
                if i != id.index {
                    open.extend(object.next);
                }
            }
        }
        self.touch();
    }

    /// Puts an object right before another one that is in the same object, or after all others there. Without this they come in
    /// the order in which they were added. It only matters where the rest is equal, such as for two surfaces in the same place.
    /// But scenes with the same things in the same order have the same picture.
    pub fn set_before(&mut self, id: Id, next: Option<Id>) {
        let Some(object) = self.get(id) else { return };
        let (parent, previous, now) = (object.parent, object.previous, object.next);
        let next = match next {
            None => None,
            Some(n) if n != id && self.get(n).is_some_and(|o| o.parent == parent) => Some(n.index),
            Some(_) => return,
        };
        if next == now {
            return;
        }
        self.join(parent, previous, now);
        let before = match next {
            None => self.list(parent).last,
            Some(n) => self.at(n).previous,
        };
        self.join(parent, before, Some(id.index));
        self.join(parent, Some(id.index), next);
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
            object.part = 1.0;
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

    /// Moves, turns and scales only what the object itself is, and not what is in it: for the size of a shape, or for another
    /// point around which it turns. One [`Mesh::sphere`] with a radius of 1 is enough for all balls this way, whatever their
    /// size, and all of them are painted at once.
    pub fn set_own_place(&mut self, id: Id, place: impl Into<Place>) {
        let place = place.into();
        if let Some(object) = self.get_mut(id)
            && object.own_place != place
        {
            object.own_place = place;
            object.moved = true;
            self.touch();
        }
    }

    /// How much of an object is there, from 0 to 1, with everything in it together: nothing of the inside shows through what
    /// is around it. Its lights get weaker too, and so does its shadow. Rays meet it all the same.
    pub fn set_opacity(&mut self, id: Id, opacity: f32) {
        // Also for what isn't a number.
        let opacity = if opacity > 0.0 { opacity.min(1.0) } else { 0.0 };
        if let Some(object) = self.get_mut(id)
            && object.opacity != opacity
        {
            object.opacity = opacity;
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
        self.layers.truncate(1);
        // Parents before children.
        let mut open = vec![(self.roots.first, Matrix::IDENTITY, false, Fade::NONE)];
        while let Some((next, parent, moved, fade)) = open.pop() {
            let Some(index) = next else { continue };
            let slot = &self.slots[index as usize];
            let id = Id {
                index,
                round: slot.round,
            };
            let Some(object) = &slot.object else {
                continue;
            };
            let new = object.new;
            if new {
                self.refresh(id);
            }
            // The model was here before what is in it, so its place is right.
            let held = self.at(index).held.map(|(model, own)| {
                let model = self.at(model);
                let thing = model.world * model.own_place.matrix();
                (thing, thing * own)
            });
            let slot = &mut self.slots[index as usize];
            let object = slot.object.as_mut().expect("it was there");
            open.push((object.next, parent, moved, fade));
            object.fade = fade;
            let opacity = object.opacity * object.part;
            if opacity < 1.0 {
                object.fade = Fade {
                    part: fade.part * opacity,
                    layer: self.layers.len() as u32,
                };
                self.layers.push(fade.layer);
            }
            let moved = std::mem::take(&mut object.moved) || moved;
            if moved {
                object.world =
                    held.map_or_else(|| parent * object.place.matrix(), |(_, world)| world);
            }
            object.new = false;
            if new || moved {
                object.laid = None;
                let thing = object.world * object.own_place.matrix();
                let model = held.map_or(thing, |(model, _)| model);
                for item in &mut object.items {
                    item.settle(if item.is_bent { &model } else { &thing });
                }
            }
            let children = (object.children.first, object.world, moved, object.fade);
            open.push(children);
        }
    }

    /// The same for a picture: lines get the triangles that they have in this view.
    pub(crate) fn prepare(&mut self, view: &View) {
        for slot in &mut self.slots {
            if let Some(object) = &mut slot.object
                && let Thing::Line(line) = &object.thing
            {
                let part = line.part(view);
                self.changed |= object.part != part;
                object.part = part;
            }
        }
        self.update();
        for slot in &mut self.slots {
            if let Some(object) = &mut slot.object
                && let Thing::Line(line) = &object.thing
                && let Some(item) = object.items.first_mut()
            {
                let world = object.world * object.own_place.matrix();
                let wanted = LaidFor::new(view, &world);
                if object.laid.as_ref() != Some(&wanted) {
                    item.mesh = Arc::new(line.lay(view, &world));
                    (item.world, item.bounds) = (Matrix::IDENTITY, item.mesh.bounds());
                    object.laid = Some(wanted);
                }
            }
        }
    }

    /// Everything that isn't hidden, in the order of the scene, or only one object and what is in it. Needs `update` before.
    fn visible(&self, within: Option<u32>) -> impl Iterator<Item = (u32, &Object)> {
        let mut next = within.or(self.roots.first);
        std::iter::from_fn(move || {
            loop {
                let index = next?;
                let object = self.at(index);
                next = object.children.first.filter(|_| object.visible);
                // After the last one in something comes what is after that.
                let mut last = index;
                while next.is_none() && Some(last) != within {
                    let object = self.at(last);
                    next = object.next;
                    let Some(parent) = object.parent else { break };
                    last = parent;
                }
                if object.visible {
                    return Some((index, object));
                }
            }
        })
    }

    /// For each object with an opacity that isn't 1, in which of these it is: see [`Fade::layer`]. Needs `update` before.
    pub(crate) fn layers(&self) -> &[u32] {
        &self.layers
    }

    /// All meshes to paint, and how much of them is there. Needs `update` before.
    pub(crate) fn items(&self) -> impl Iterator<Item = (&Item, Fade)> {
        let all = self.visible(None);
        all.flat_map(|(_, o)| o.items.iter().map(|item| (item, o.fade)))
    }

    /// All lights, with their matrices. Needs `update` before.
    pub(crate) fn lights(&self) -> impl Iterator<Item = (Light, Matrix)> {
        self.visible(None).flat_map(|(_, o)| {
            o.lights.iter().map(|(light, own)| {
                let light = Light {
                    strength: light.strength * o.fade.part,
                    ..*light
                };
                (light, o.world * o.own_place.matrix() * *own)
            })
        })
    }

    /// Whether something is there, and neither it nor anything that it is in is hidden.
    fn is_shown(&self, id: Id) -> bool {
        let mut next = self.get(id);
        while let Some(object) = next {
            if !object.visible {
                return false;
            }
            next = object.parent.map(|p| self.at(p));
        }
        self.contains(id)
    }

    /// The box around everything that isn't hidden, apart from what shows only shadows.
    pub fn bounds(&mut self) -> Bounds {
        self.update();
        self.around(None)
    }

    /// The box around an object and everything in it, in the world, as in [`Scene::bounds`].
    pub fn bounds_of(&mut self, id: Id) -> Bounds {
        self.update();
        if self.is_shown(id) {
            self.around(Some(id.index))
        } else {
            Bounds::EMPTY
        }
    }

    fn around(&self, within: Option<u32>) -> Bounds {
        let items = self.visible(within).flat_map(|(_, o)| &o.items);
        items
            .filter(|item| item.material.cover != Cover::Shadow)
            .fold(Bounds::EMPTY, |b, item| b.union(item.bounds))
    }

    /// The smallest upright rectangle around what a picture shows of an object and everything in it, if nothing else is
    /// before it: in pixels from the upper left corner, and never beyond the edges. Nothing if none of it can be seen there.
    /// What shows only shadows doesn't count, but holes and what has no opacity do.
    pub fn area_in(&mut self, id: Id, view: &View) -> Option<Rect> {
        self.update();
        if !self.is_shown(id) {
            return None;
        }
        let mut outline = Outline::new(view);
        let toward = view.camera.place.turn.normalized();
        for item in self.visible(Some(id.index)).flat_map(|(_, o)| &o.items) {
            if item.material.cover == Cover::Shadow {
                continue;
            }
            for copy in 0..item.copies() {
                let world = item.matrix(copy, toward);
                outline.add(item.tree(), &world, item.material.both_sides, |t| {
                    item.triangle(t).map(|v| v.at)
                });
            }
        }
        outline.rect()
    }

    /// Takes places in an object to the world, however it and everything that it is in are placed. [`Hit::within`] goes the other
    /// way.
    pub fn matrix(&mut self, id: Id) -> Option<Matrix> {
        self.update();
        self.get(id).map(|o| o.world)
    }

    /// The first thing that a ray meets, however little opacity it has. A ray goes through sides that can't be seen, holes,
    /// particles, and what shows only shadows.
    pub fn hit(&mut self, ray: &Ray) -> Option<Hit> {
        self.hit_where(ray, &|_| true)
    }

    /// The same, but the ray also goes through every object that doesn't count, with everything in it.
    pub fn hit_where(&mut self, ray: &Ray, counts: &dyn Fn(Id) -> bool) -> Option<Hit> {
        self.first(ray, None, counts)
    }

    /// What is at a point of a picture, counted in pixels from its upper left corner.
    pub fn hit_in(&mut self, view: &View, x: f32, y: f32) -> Option<Hit> {
        self.first(&view.ray(x, y), Some(view.camera.place.turn), &|_| true)
    }

    /// The first thing that counts and that a ray meets, for a viewer who is turned like this, or who looks along the ray.
    fn first(
        &mut self,
        ray: &Ray,
        toward: Option<Turn>,
        counts: &dyn Fn(Id) -> bool,
    ) -> Option<Hit> {
        let to = ray.to.normalized();
        if to == Vec3::ZERO || !ray.from.is_finite() {
            return None;
        }
        let ray = Ray { to, ..*ray };
        let toward = toward.map_or_else(|| Turn::looking(to, Vec3::Y), Turn::normalized);
        let mut best = None;
        self.along(&ray, f32::INFINITY, &mut |scene, item, copy, farthest| {
            if !scene.counts(item.object, counts) {
                return farthest;
            }
            let Some(hit) = item.hit(copy, &item.matrix(copy, toward), &ray, farthest) else {
                return farthest;
            };
            best = Some(hit);
            hit.distance
        });
        best
    }

    /// Whether the viewer can see a place, because it is ahead and nothing is before it: nothing that is at least 1 % nearer,
    /// because numbers aren't exact enough to say more. What can be seen through hides nothing, and neither does something
    /// closed that the place is in, if it is as far from the surface. The place may be beside the picture.
    pub fn is_seen(&mut self, at: Vec3, view: &View) -> bool {
        let Some(point) = view.point(at) else {
            return false;
        };
        let toward = view.camera.place.turn.normalized();
        // To the viewer, from as far behind the place as something has to be before it.
        let to = if view.is_wide() {
            view.camera.place.at - at
        } else {
            toward.apply(Vec3::Z) * point.z
        };
        let ray = Ray {
            from: at - to * BEFORE,
            to,
        };
        let mut seen = true;
        self.along(&ray, 1.0 + BEFORE, &mut |scene, item, copy, farthest| {
            let covers = matches!(item.material.cover, Cover::Whole | Cover::Cut(_));
            let whole = scene.at(item.object.index).fade.layer == 0;
            seen &= !(covers && whole && item.hides(copy, &item.matrix(copy, toward), &ray));
            // Nothing is nearer than nothing, so this is the end.
            if seen { farthest } else { 0.0 }
        });
        seen
    }

    /// Whether an object and everything that it is in count.
    fn counts(&self, id: Id, counts: &dyn Fn(Id) -> bool) -> bool {
        let mut next = Some(id.index);
        while let Some(index) = next {
            let round = self.slots[index as usize].round;
            if !counts(Id { index, round }) {
                return false;
            }
            next = self.at(index).parent;
        }
        true
    }

    /// Calls `look` with everything whose box a ray goes through nearer than a distance, and with which of its copies that is.
    /// `look` gets this distance, and returns it or a smaller one for the rest.
    fn along(
        &mut self,
        ray: &Ray,
        mut farthest: f32,
        look: &mut dyn FnMut(&Self, &Item, usize, f32) -> f32,
    ) {
        self.update();
        self.rays = self.rays.saturating_add(1);
        if self.rays == SEVERAL {
            self.boxes = Some(Arc::new(self.all_boxes()));
        }
        let ray = Prepared::new(ray, false);
        if let Some(boxes) = &self.boxes {
            boxes.tree.along(&ray, farthest, |i, farthest| {
                let (object, item, copy) = boxes.around[i as usize];
                let item = &self.at(object).items[item as usize];
                look(self, item, copy as usize, farthest)
            });
            return;
        }
        for item in self.visible(None).flat_map(|(_, o)| &o.items) {
            if item.is_passed() || !ray.meets(&item.bounds, farthest) {
                continue;
            }
            for copy in 0..item.copies() {
                if item.stamps.is_none() || ray.meets(&item.bounds_of(copy), farthest) {
                    farthest = look(self, item, copy, farthest);
                }
            }
        }
    }

    fn all_boxes(&self) -> Boxes {
        let (mut around, mut bounds) = (Vec::new(), Vec::new());
        for (index, object) in self.visible(None) {
            for (i, item) in object.items.iter().enumerate() {
                if item.is_passed() {
                    continue;
                }
                for copy in 0..item.copies() {
                    let b = item.bounds_of(copy);
                    if !b.is_empty() {
                        around.push((index, i as u32, copy as u32));
                        bounds.push(b);
                    }
                }
            }
        }
        Boxes {
            tree: Tree::over(&bounds),
            around,
        }
    }
}

impl Item {
    /// Finds its place in the world, where its thing has this matrix.
    fn settle(&mut self, thing: &Matrix) {
        self.world = *thing * self.own;
        self.bounds = match &self.stamps {
            None => self.around(&self.world),
            Some(stamps) => {
                let all = stamps.iter().map(|(m, _)| self.around(&(self.world * *m)));
                all.fold(Bounds::EMPTY, Bounds::union)
            }
        };
    }

    /// Before it is moved into the world.
    pub fn own_bounds(&self) -> Bounds {
        self.pose.as_ref().map_or(self.mesh.bounds(), |p| p.bounds)
    }

    /// The box around a copy that has this matrix in the world. If it faces the viewer, it is large enough for all of them. It is
    /// empty where numbers end, because nothing is painted there.
    fn around(&self, world: &Matrix) -> Bounds {
        let own = self.own_bounds();
        let b = if self.facing {
            // [`facing`] keeps the lengths of the axes. How they are turned isn't known, so this is a ball.
            let far = own.min.abs().max(own.max.abs());
            let size = vec3(world.x.length(), world.y.length(), world.z.length());
            let r = Vec3::splat((far * size).length());
            Bounds {
                min: world.at - r,
                max: world.at + r,
            }
        } else {
            own.transformed(world)
        };
        if b.min.is_finite() && b.max.is_finite() {
            b
        } else {
            Bounds::EMPTY
        }
    }

    /// How many of it there are.
    fn copies(&self) -> usize {
        self.stamps.as_ref().map_or(1, |s| s.len())
    }

    /// Whether rays go through all of it.
    fn is_passed(&self) -> bool {
        self.passable || self.material.cover == Cover::Shadow
    }

    /// Where a copy is in the world. Those that show their front to the viewer are turned like this.
    fn matrix(&self, copy: usize, toward: Turn) -> Matrix {
        let Some(stamps) = &self.stamps else {
            return self.world;
        };
        let own = &stamps[copy].0;
        let world = self.world * *own;
        if self.facing {
            facing(&world, own, toward.apply(Vec3::X), toward.apply(Vec3::Y))
        } else {
            world
        }
    }

    /// The box around a copy in the world.
    fn bounds_of(&self, copy: usize) -> Bounds {
        match &self.stamps {
            None => self.bounds,
            Some(stamps) => self.around(&(self.world * stamps[copy].0)),
        }
    }

    /// Whether a point of a triangle isn't in a hole.
    fn is_there(&self, triangle: u32, [b, c]: [f32; 2], copy: usize) -> bool {
        let Cover::Cut(least) = self.material.cover else {
            return true;
        };
        let color = self.stamps.as_ref().map_or(1.0, |s| s[copy].1[3]);
        let shares = [1.0 - b - c, b, c];
        color * self.material.opacity(self.triangle(triangle), shares, 0.0) >= least
    }

    /// Where a ray meets one of its copies, which has this matrix.
    fn hit(&self, copy: usize, world: &Matrix, ray: &Ray, farthest: f32) -> Option<Hit> {
        let one_side = !self.material.both_sides;
        let near = Near::new(self, world, ray);
        let prepared = Prepared::new(&near.ray, one_side);
        let mut first = None;
        near.along(&prepared, farthest, |t, farthest| {
            match prepared.triangle(near.corners(t), farthest) {
                Some((distance, shares)) if self.is_there(t, shares, copy) => {
                    first = Some((t, distance, shares));
                    distance
                }
                _ => farthest,
            }
        });
        let (triangle, distance, [b, c]) = first?;
        let v = self.triangle(triangle);
        let shares = [1.0 - b - c, b, c];
        let normal = v[0].normal * shares[0] + v[1].normal * b + v[2].normal * c;
        let sign = if world.determinant() < 0.0 { -1.0 } else { 1.0 };
        let normal = (world.normals().vector(normal) * sign).normalized_or(-ray.to);
        Some(Hit {
            object: self.object,
            part: if self.stamps.is_some() {
                copy as u32
            } else {
                self.part
            },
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

    /// Whether it is before a place, where a ray goes from [`BEFORE`] behind that to the viewer.
    fn hides(&self, copy: usize, world: &Matrix, ray: &Ray) -> bool {
        let near = Near::new(self, world, ray);
        let (any, inner) = (
            Prepared::new(&near.ray, false),
            Prepared::new(&near.ray, true),
        );
        // Everything that the ray meets, also behind the viewer: how far away that is, and whether it leaves the inside there.
        // Then the viewer sees an outer side.
        let mut met: Vec<(f32, bool)> = Vec::new();
        near.along(&any, f32::INFINITY, |t, farthest| {
            let corners = near.corners(t);
            if let Some((distance, shares)) = any.triangle(corners, farthest)
                && self.is_there(t, shares, copy)
            {
                met.push((distance, inner.triangle(corners, farthest).is_none()));
            }
            farthest
        });
        let both = self.material.both_sides;
        let before = |&(distance, leaves): &(f32, bool)| {
            distance > 2.0 * BEFORE && distance < 1.0 + BEFORE && (leaves || both)
        };
        if !met.iter().any(before) {
            return false;
        }
        if self.material.cover != Cover::Whole || !self.mesh.is_closed() {
            return true;
        }
        // A place is in something closed if a ray from there leaves it once more than it goes in. That has to be so on both
        // sides of the place, because one that is on the surface isn't in it. On an edge a ray meets several triangles.
        let mut met: Vec<_> = order(met.iter().map(|m| m.0))
            .into_iter()
            .map(|i| met[i])
            .collect();
        met.dedup_by(|b, a| a.1 == b.1 && b.0 - a.0 < 1e-5);
        let leaves = |from: f32| -> i32 {
            let after = met.iter().filter(|m| m.0 > from);
            after.map(|m| if m.1 { 1 } else { -1 }).sum()
        };
        leaves(0.0) <= 0 || leaves(2.0 * BEFORE) <= 0
    }
}

/// A ray and a mesh in the same space, which is that of the mesh. If that is flat in the world, there is no way back, and it is
/// the world, but with the origin of the mesh, and mirrored if the mesh is, so that its outer sides are the outer ones there.
struct Near<'a> {
    item: &'a Item,
    ray: Ray,
    flat: Option<Matrix>,
}

impl<'a> Near<'a> {
    fn new(item: &'a Item, world: &Matrix, ray: &Ray) -> Self {
        if let Some(ray) = ray.within(world) {
            return Self {
                item,
                ray,
                flat: None,
            };
        }
        // Painters go by the same sign, also where only rounding decides it.
        let side = if world.determinant() < 0.0 { -1.0 } else { 1.0 };
        let own = |v: Vec3| v * vec3(side, 1.0, 1.0);
        Self {
            item,
            ray: Ray {
                from: own(ray.from - world.at),
                to: own(ray.to),
            },
            flat: Some(Matrix {
                x: own(world.x),
                y: own(world.y),
                z: own(world.z),
                at: Vec3::ZERO,
            }),
        }
    }

    fn corners(&self, triangle: u32) -> [Vec3; 3] {
        let corners = self.item.triangle(triangle).map(|v| v.at);
        match &self.flat {
            None => corners,
            Some(world) => corners.map(|c| world.vector(c)),
        }
    }

    /// Calls `look` with the triangles that a ray may meet, as [`Tree::along`]. Where a tree is of no use, those are all.
    fn along(&self, ray: &Prepared, farthest: f32, mut look: impl FnMut(u32, f32) -> f32) {
        if self.flat.is_none() {
            self.item.tree().along(ray, farthest, look);
        } else {
            let all = 0..self.item.mesh.triangles() as u32;
            all.fold(farthest, |farthest, t| look(t, farthest));
        }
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

impl Scene {
    /// Makes the items and lights of an object anew, without their places in the world. Those of a model can belong to objects
    /// in it.
    fn refresh(&mut self, id: Id) {
        let object = self.at_mut(id.index);
        let before = std::mem::take(&mut object.holds);
        // What a model has given it stays, as long as it is nothing by itself.
        if object.held.is_none() || !matches!(object.thing, Thing::Group) {
            object.held = None;
            object.items.clear();
            object.lights.clear();
        }
        for part in before {
            if let Some(part) = self.get_mut(part) {
                part.held = None;
                part.items.clear();
                part.lights.clear();
                part.moved = true;
            }
        }
        let item = |mesh: &Arc<Mesh>, material: &Arc<Material>| Item {
            object: id,
            part: 0,
            mesh: mesh.clone(),
            pose: None,
            material: material.clone(),
            own: Matrix::IDENTITY,
            is_bent: false,
            world: Matrix::IDENTITY,
            bounds: Bounds::EMPTY,
            stamps: None,
            facing: false,
            passable: false,
        };
        let object = self.at_mut(id.index);
        match &object.thing {
            Thing::Group => {}
            Thing::Light(light) => object.lights.push((*light, Matrix::IDENTITY)),
            Thing::Mesh(mesh, material) => object.items.push(item(mesh, material)),
            Thing::Line(line) => object.items.push(Item {
                passable: true,
                ..item(&Arc::new(Mesh::nothing()), &Arc::new(line.material()))
            }),
            Thing::Many(many) => object.items.push(Item {
                stamps: Some(many.places.iter().map(|(p, c)| (p.matrix(), *c)).collect()),
                facing: many.facing,
                ..item(&many.mesh, &many.material)
            }),
            Thing::Particles(particles, time) => object.items.push(Item {
                stamps: Some(particles.at(*time).into()),
                facing: particles.bearing == Bearing::Facing,
                passable: true,
                ..item(&particles.mesh, &particles.material)
            }),
            Thing::Model(model, stand) => {
                let (model, stand) = (model.clone(), stand.clone());
                self.stand(id, &model, &stand, &item);
            }
        }
    }

    /// Gives a model and its parts what they show.
    fn stand(
        &mut self,
        id: Id,
        model: &Model,
        stand: &Stand,
        item: &dyn Fn(&Arc<Mesh>, &Arc<Material>) -> Item,
    ) {
        let nodes = model.nodes();
        // For each node the object that it belongs to by itself, and how it is moved.
        let mut parts: Vec<Option<Id>> = vec![None; nodes.len()];
        let mut moved = Vec::new();
        for part in &stand.parts {
            let is_free = parts.get(part.node as usize) == Some(&None);
            if is_free && self.can_hold(id, part.object) {
                parts[part.node as usize] = Some(part.object);
                moved.push((part.node, part.place));
            }
        }
        let stance = model.stance(&stand.playing, &moved);
        // For each node the object that has it, and where it is in that.
        let mut owners: Vec<(Id, Matrix)> = Vec::with_capacity(nodes.len());
        for (i, node) in nodes.iter().enumerate() {
            let owner = if let Some(part) = parts[i] {
                let object = self.at_mut(part.index);
                object.held = Some((id.index, stance.nodes[i]));
                object.moved = true;
                self.at_mut(id.index).holds.push(part);
                (part, Matrix::IDENTITY)
            } else {
                match node.parent.map(|p| owners[p as usize]) {
                    Some((owner, around)) if owner != id => (owner, around * stance.own[i]),
                    _ => (id, stance.nodes[i]),
                }
            };
            owners.push(owner);
            let (owner, own) = owner;
            if let Some(light) = node.light {
                self.at_mut(owner.index).lights.push((light, own));
            }
            for new in model_items(model, i, &stance, own) {
                let other = |(old, _): &&(Arc<Material>, _)| Arc::ptr_eq(old, new.material);
                let material = stand.materials.iter().find(other);
                let object = self.at_mut(owner.index);
                object.items.push(Item {
                    object: owner,
                    part: i as u32,
                    pose: new.pose,
                    own: new.own,
                    is_bent: new.is_bent,
                    ..item(new.mesh, material.map_or(new.material, |(_, new)| new))
                });
            }
        }
    }

    /// Whether an object can stand for a part of a model: it is in that, and nothing by itself.
    fn can_hold(&self, model: Id, part: Id) -> bool {
        let Some(object) = self.get(part) else {
            return false;
        };
        let mut next = object.parent;
        while let Some(index) = next.filter(|index| *index != model.index) {
            next = self.at(index).parent;
        }
        let is_free = object.held.is_none() && matches!(object.thing, Thing::Group);
        next.is_some() && is_free
    }
}

/// A mesh of a node, as it is at some time.
struct Bent<'a> {
    mesh: &'a Arc<Mesh>,
    material: &'a Arc<Material>,
    pose: Option<Arc<Pose>>,
    own: Matrix,
    is_bent: bool,
}

/// The meshes of a node that is somewhere in the object that has it.
fn model_items<'a>(model: &'a Model, i: usize, stance: &Stance, own: Matrix) -> Vec<Bent<'a>> {
    let node = &model.nodes()[i];
    if node.parts.is_empty() {
        return Vec::new();
    }
    let mut bones = model.bones(node, stance);
    let is_bent = !bones.is_empty();
    // Bones have taken it to its place already. If that mirrored it, this is undone and left to the matrix, so that everything
    // knows which sides are the outer ones.
    let own = if !is_bent {
        own
    } else if model.is_mirrored(node, stance) {
        let mirror = Matrix {
            x: -Vec3::X,
            ..Matrix::IDENTITY
        };
        bones.iter_mut().for_each(|b| *b = mirror * *b);
        mirror
    } else {
        Matrix::IDENTITY
    };
    let bent = |(mesh, material): &'a (Arc<Mesh>, Arc<Material>)| Bent {
        mesh,
        material,
        pose: mesh.bend(&stance.forms[i], &bones).map(Arc::new),
        own,
        is_bent,
    };
    node.parts.iter().map(bent).collect()
}

#[cfg(test)]
mod slow;

#[cfg(test)]
mod tests {
    use super::*;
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

    /// The place and the normal of a hit, as everything that it is in sees them.
    #[test]
    fn hits_as_things_see_them() {
        let mut scene = Scene::new();
        let place = Place {
            at: vec3(5.0, -1.0, 2.0),
            turn: Turn::z(90.0) * Turn::y(30.0),
            scale: vec3(2.0, 0.5, -3.0),
        };
        let group = scene.add(Thing::Group, place);
        let inner = Place::at(0.0, 1.0, 0.0).turned(Turn::x(50.0));
        let id = scene.add_to(group, ball(), inner).unwrap();
        // The shape itself is larger and elsewhere, which doesn't change what its object sees.
        let own = Place::at(0.0, 0.0, 0.5).scaled(2.0);
        scene.set_own_place(id, own);
        let world = scene.matrix(id).unwrap();
        for i in 0..50 {
            let to = vec3((i % 7) as f32 - 3.0, (i % 5) as f32 - 2.0, 1.3).normalized();
            let on = own.at + to * 2.0;
            let from = world.point(own.at + to * 9.0);
            let ray = Ray {
                from,
                to: world.point(on) - from,
            };
            let hit = scene.hit(&ray).unwrap();
            assert_eq!(hit.object, id);
            let (at, normal) = hit.within(&world).unwrap();
            assert!((at - on).length() < 0.02, "{at:?} {on:?}");
            assert!((normal - to).length() < 0.05, "{normal:?} {to:?}");
            // And for the one that it is in.
            let outer = scene.matrix(group).unwrap();
            let (at, normal) = hit.within(&outer).unwrap();
            let inner = inner.matrix();
            assert!((at - inner.point(on)).length() < 0.02);
            assert!((normal - inner.vector(to)).length() < 0.05);
        }
        assert_eq!(scene.matrix(id).map(|m| m.at), Some(world.at));
        scene.remove(group);
        assert_eq!(scene.matrix(id), None);
    }

    /// Something has the opacity of everything that it is in, and lights get weaker by it.
    #[test]
    fn lights_fade_with_others() {
        let mut scene = Scene::new();
        let group = scene.add(Thing::Group, Place::ORIGIN);
        let light = Light::point(8.0);
        let id = scene.add_to(group, light, Place::ORIGIN).unwrap();
        scene.add(light, Place::ORIGIN);
        scene.set_opacity(group, 0.5);
        scene.set_opacity(id, 0.25);
        scene.update();
        let strengths: Vec<f32> = scene.lights().map(|(light, _)| light.strength).collect();
        assert_eq!(strengths, [1.0, 8.0]);
    }

    /// Lists stay right whatever is removed from them, and how long that takes doesn't depend on what is left.
    #[test]
    fn removing_many() {
        let mut scene = Scene::new();
        let group = scene.add(Thing::Group, Place::ORIGIN);
        let ids: Vec<Id> = (0..50_000)
            .map(|i| {
                let place = Place::at(i as f32, 0.0, 0.0);
                match i % 2 {
                    0 => scene.add(Thing::Group, place),
                    _ => scene.add_to(group, Thing::Group, place).unwrap(),
                }
            })
            .collect();
        let start = std::time::Instant::now();
        // From the front, from the back, and from the middle.
        for i in 0..20_000 {
            let i = [i / 3, 49_999 - i / 3, 25_000 - i / 3][i % 3];
            scene.remove(ids[i]);
            assert!(!scene.contains(ids[i]));
        }
        // With lists that have to be looked through this took 20 seconds.
        assert!(start.elapsed().as_secs() < 5);
        let left: Vec<Id> = scene
            .visible(None)
            .map(|(index, _)| Id {
                index,
                round: scene.slots[index as usize].round,
            })
            .collect();
        assert_eq!(left.len(), scene.len());
        // The order in both lists is that in which they came.
        let is_left = |id: &&Id| scene.contains(**id);
        let right: Vec<Id> = [1, 0]
            .iter()
            .flat_map(|k| ids.iter().skip(*k).step_by(2).filter(is_left))
            .copied()
            .collect();
        assert_eq!(left[1..], right);
        scene.remove(group);
        assert_eq!(scene.len(), right.len() - right.len() / 2);
    }

    /// The order in an object is any that one wants, whatever is tried.
    #[test]
    fn another_order() {
        let mut scene = Scene::new();
        let group = scene.add(Thing::Group, Place::ORIGIN);
        let mut lists: [Vec<Id>; 2] = [vec![group], Vec::new()];
        for _ in 0..5 {
            lists[0].push(scene.add(Thing::Group, Place::ORIGIN));
            lists[1].push(scene.add_to(group, Thing::Group, Place::ORIGIN).unwrap());
        }
        let gone = scene.add(Thing::Group, Place::ORIGIN);
        scene.remove(gone);
        for i in 0..2000_usize {
            // Numbers without a pattern, the same each time.
            let random = |k: usize| i.wrapping_mul(2_654_435_761 + 2 * k) >> 7;
            let (which, version) = (random(0) % 2, scene.version());
            let list = &mut lists[which];
            let (from, to) = (random(1) % list.len(), random(2) % (list.len() + 1));
            let id = list[from];
            let next = list.get(to).copied();
            scene.set_before(id, next);
            if next != Some(id) {
                list.remove(from);
                list.insert(to - usize::from(to > from), id);
            }
            let same = to == from || to == from + 1;
            assert_eq!(scene.version() == version, same);
            // Nothing happens with one that is somewhere else, or nowhere.
            let version = scene.version();
            scene.set_before(id, Some(lists[1 - which][random(3) % 5]));
            scene.set_before(id, Some(gone));
            scene.set_before(gone, Some(id));
            assert_eq!(scene.version(), version);
            let order: Vec<u32> = scene.visible(None).map(|(index, _)| index).collect();
            let own = |list: &[Id]| list.iter().map(|id| id.index).collect::<Vec<_>>();
            // What is in the group comes right after it.
            let mut right = own(&lists[0]);
            let at = right.iter().position(|&i| i == group.index).unwrap();
            right.splice(at + 1..at + 1, own(&lists[1]));
            assert_eq!(order, right, "{i}");
        }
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
