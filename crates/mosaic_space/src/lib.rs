//! The things in scenes in space: keeps them as the program describes them, finds out how much room they take, and
//! gives pictures of them.
//!
//! It knows neither the language nor the window. `mosaic_scene` has it as a [`mosaic_abi::Space`], and only in programs
//! that show a scene.
#![forbid(unsafe_code)]

mod beside;
mod camera;
#[cfg(feature = "gpu")]
mod card;
mod figure;
mod made;
mod numbers;
mod shown;

#[cfg(feature = "models")]
pub use figure::about;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use mosaic_3d::{
    Bounds, Cover, Environment, Id, Light, Line, Material, Matrix, Mesh, Model, Painter, Part,
    Place, Scene, Stand, Thing, Turn, Vec3, View, vec3,
};
use mosaic_abi::{Align, Around, Between, File, Met, NodeKind, Pixels, PropId, Shot, Spot, Take};

use beside::{Beside, Job};
use camera::{Larger, Sight};
use figure::Figure;
use made::{Film, Form, Kept, Surroundings, WHITE};
use numbers::Numbers;
use shown::{Shown as Picture, Things};

/// Everything in the scenes of one window.
#[derive(Default)]
pub struct Space {
    ones: Vec<Option<One>>,
    /// Numbers of `ones` that can be given out again.
    free: Vec<u32>,
    /// What the scenes among them are.
    worlds: HashMap<u32, World>,
    shapes: Kept<Mesh>,
    materials: Kept<Material>,
    lights: Kept<Environment>,
    pictures: Kept<Film>,
    /// Models by the numbers of their files.
    models: Kept<Model>,
    loading: Vec<Loading>,
    painter: Painter,
    beside: Option<Beside>,
    /// How many were ever made.
    made: u64,
}

/// A model that another thread reads.
struct Loading {
    /// The number of its file.
    file: u64,
    /// Gets it, or nothing if it can't be read.
    from: Receiver<Option<Arc<Model>>>,
}

/// A scene or a thing. A scene is at the origin.
#[derive(Default)]
struct One {
    /// What it is in. A list that still has it after it went elsewhere doesn't count.
    around: Option<u32>,
    inside: Vec<u32>,
    /// No other one had this number, also not if it has the place of one that is gone.
    made: u64,
    place: Place,
    /// Nothing for a group.
    shown: Option<Shown>,
    opacity: f32,
    /// What lies on it.
    picture: Option<Arc<Film>>,
    /// The point of the shape that lies at its place, and from which places in it count.
    origin: Vec3,
    /// What the renderer calls it, as soon as it has it.
    object: Option<Id>,
    /// The renderer doesn't know yet what it is now.
    changed: bool,
}

/// What a thing is by itself.
enum Shown {
    Mesh(Form, Arc<Material>),
    Light(Light),
    Line(Arc<Line>),
    Figure(Box<Figure>),
    /// The part of the figure around it that has this name.
    Limb(String),
}

/// What a scene has besides its things.
struct World {
    sight: Sight,
    light: Surroundings,
    /// What the renderer has of it.
    scene: Scene,
    lamp: Id,
    /// Something in it isn't in `scene` yet, or not as it is now.
    changed: bool,
    /// What is in what has changed too.
    arranged: bool,
    /// How many things it had, and the room that they took.
    count: usize,
    around: Option<Around>,
    /// What the renderer calls them, and the last picture.
    things: Arc<Things>,
    shown: Option<Picture>,
    /// What the last picture that was asked for is like.
    asked: Option<Shot>,
}

impl World {
    fn new(light: Surroundings) -> Self {
        let (scene, lamp) = lit(&light);
        Self {
            sight: Sight::default(),
            light,
            scene,
            lamp,
            changed: true,
            arranged: false,
            count: 0,
            around: None,
            things: Arc::default(),
            shown: None,
            asked: None,
        }
    }
}

/// A scene with nothing but light, and its lamp.
fn lit(light: &Surroundings) -> (Scene, Id) {
    let mut scene = Scene::new();
    let lamp = scene.add(light.lamp, Place::ORIGIN);
    scene.set_environment(Some(light.light.clone()), light.strength, 0.0);
    (scene, lamp)
}

impl Space {
    /// Without anything in it.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same, but another thread can paint. That is for programs that somebody looks at: their pictures come a little later.
    pub fn beside() -> Self {
        Self {
            beside: Beside::new(None),
            ..Self::default()
        }
    }

    /// The same, and it paints with a graphics card once that is worth it: where scenes take the processor much time, and there is a card that is no
    /// software. It needs the feature `gpu`, and `MOSAIC_RENDERER` in the environment must not be `cpu`.
    #[cfg(feature = "gpu")]
    pub fn beside_with_card() -> Self {
        let is_wanted = std::env::var_os("MOSAIC_RENDERER").is_none_or(|name| name != "cpu");
        Self {
            beside: Beside::new(is_wanted.then_some(card::Card::open)),
            ..Self::default()
        }
    }

    /// Lets `paint` make a picture of a scene, which all answers are about from then on. It gets how the scene is seen, and how many
    /// pixels that has more at its left and at its top than `shot`, which it can have more of at the other sides, too. Nothing if there is
    /// nothing to see.
    pub fn paint_with<T>(
        &mut self,
        scene: u32,
        shot: &Shot,
        paint: impl FnOnce(&mut Scene, &View, [usize; 2]) -> T,
    ) -> Option<T> {
        let sight = self.sight(scene)?;
        let world = self.worlds.get_mut(&scene)?;
        let (copy, things) = (world.scene.clone(), world.things.clone());
        world.shown = Some(Picture::new(copy, things, &sight, shot));
        let Larger { view, left, top } = sight.view(shot)?;
        let view = View {
            background: world.light.background,
            ..view
        };
        Some(paint(&mut world.scene, &view, [left, top]))
    }

    fn one(&mut self, number: u32) -> Option<&mut One> {
        self.ones.get_mut(number as usize)?.as_mut()
    }

    /// The scene that something is in, or that it is.
    fn world(&mut self, number: u32) -> Option<&mut World> {
        let scene = self.scene_of(number)?;
        self.worlds.get_mut(&scene)
    }

    /// The number of this scene, or of what is outermost as long as that is in none.
    fn scene_of(&mut self, mut number: u32) -> Option<u32> {
        // While things change places, two of them can be in each other for a moment. So this has to end by itself.
        for _ in 0..self.ones.len() {
            match self.one(number)?.around {
                Some(around) => number = around,
                None => break,
            }
        }
        Some(number)
    }

    /// The last picture of the scene that something is in.
    fn picture_of(&mut self, number: u32) -> Option<(&mut Picture, u64)> {
        let made = self.one(number)?.made;
        Some((self.world(number)?.shown.as_mut()?, made))
    }

    /// From where a scene is seen now that everything is where it belongs.
    fn sight(&mut self, scene: u32) -> Option<Sight> {
        let world = self.settle(scene)?;
        let mut sight = world.sight;
        if let Some((matrix, origin)) = (sight.follow)
            .and_then(|number| world.things.find(number))
            .and_then(|(id, origin)| Some((world.scene.matrix(id)?, origin)))
        {
            sight.middle += matrix.point(origin);
        }
        Some(sight)
    }

    /// Gives the renderer what has changed in a scene, and finds out how much room everything takes.
    fn settle(&mut self, scene: u32) -> Option<&mut World> {
        let world = self.worlds.get_mut(&scene)?;
        if !std::mem::take(&mut world.changed) {
            return Some(world);
        }
        // The renderer goes by the order in which things were added. So that equal scenes have equal pictures, however
        // they became what they are, all are added again in the order of the program.
        let again = std::mem::take(&mut world.arranged);
        if again {
            (world.scene, world.lamp) = lit(&world.light);
        }
        let mut open: Vec<(u32, Parent)> = Vec::new();
        let follow = |open: &mut Vec<(u32, Parent)>, one: &One, parent: Parent| {
            open.extend(one.inside.iter().rev().map(|&number| (number, parent)));
        };
        if let Some(Some(one)) = self.ones.get(scene as usize) {
            let parent = Parent {
                number: scene,
                object: None,
                matrix: Matrix::IDENTITY,
                origin: Vec3::ZERO,
                figure: None,
                is_lost: false,
                is_early: false,
            };
            follow(&mut open, one, parent);
        }
        let mut things = Things::default();
        let mut corners = Vec::new();
        let mut figures: Vec<Seen> = Vec::new();
        let (mut count, mut has_new) = (0, false);
        while let Some((number, parent)) = open.pop() {
            let one = self.ones.get_mut(number as usize).and_then(Option::as_mut);
            let Some(one) = one.filter(|one| one.around == Some(parent.number)) else {
                continue;
            };
            count += 1;
            has_new |= one.object.is_none();
            // A part of a model is where the file has it.
            let limb = match (&one.shown, parent.figure) {
                (Some(Shown::Limb(name)), Some(at)) => figures[at].limb(name),
                _ => None,
            };
            let is_limb = matches!(one.shown, Some(Shown::Limb(_)));
            let is_lost = parent.is_lost || is_limb && limb.is_none();
            let mut place = one.place;
            if limb.is_none() {
                place.at += parent.origin - place.turn.apply(one.origin * place.scale);
            }
            let is_changed = std::mem::take(&mut one.changed);
            let is_new = again || one.object.is_none();
            let object = match one.object {
                Some(object) if !again => {
                    world.scene.set_place(object, place);
                    if is_changed {
                        if !matches!(one.shown, Some(Shown::Figure(_))) {
                            world.scene.set_thing(object, one.thing());
                        }
                        one.look(&mut world.scene, object);
                    }
                    object
                }
                _ => {
                    let new = match parent.object {
                        None => world.scene.add(one.thing(), place),
                        Some(around) => {
                            let added = world.scene.add_to(around, one.thing(), place);
                            added.expect("what is around a thing was added before it")
                        }
                    };
                    one.look(&mut world.scene, new);
                    new
                }
            };
            one.object = Some(object);
            if is_limb {
                world.scene.set_visible(object, limb.is_some());
            }
            // What isn't in here has no place: pins in it aren't shown either.
            if !is_lost && !parent.is_early {
                things.add(number, one.made, object, one.origin);
            }
            let mut is_early = parent.is_early;
            let mut matrix = parent.matrix * place.matrix();
            let mut inner = parent.figure;
            if let (Some((node, rest)), Some(at)) = (limb, parent.figure) {
                figures[at].parts.push(Part {
                    node,
                    object,
                    place,
                });
                matrix = figures[at].matrix * rest * place.matrix();
            }
            if let Some(Shown::Figure(figure)) = &one.shown {
                inner = Some(figures.len());
                is_early |= figure.model.is_none();
                figures.push(Seen {
                    number,
                    object,
                    matrix,
                    model: figure.model.clone(),
                    rest: None,
                    parts: Vec::new(),
                    is_changed: is_changed || is_new,
                });
                let [low, high] = figure.room;
                let sides = |i: usize| {
                    let side =
                        |bit: usize, low: f32, high: f32| if i & bit == 0 { low } else { high };
                    vec3(
                        side(1, low.x, high.x),
                        side(2, low.y, high.y),
                        side(4, low.z, high.z),
                    )
                };
                if low != high && !is_lost {
                    let places = (0..8).map(|i| matrix.point(sides(i)));
                    corners.extend(places.filter(|c| c.is_finite()));
                }
            }
            // Lights, and floors that aren't seen, don't have to be in the picture.
            if let Some(Shown::Mesh(form, material)) = &one.shown
                && material.cover != Cover::Shadow
                && !is_lost
            {
                let matrix = matrix * form.own.matrix();
                let places = form.mesh.bounds().corners().map(|c| matrix.point(c));
                corners.extend(places.into_iter().filter(|c| c.is_finite()));
            }
            if let Some(Shown::Line(line)) = &one.shown
                && !is_lost
            {
                let places = line.points.iter().map(|point| matrix.point(*point));
                corners.extend(places.filter(|c| c.is_finite()));
            }
            let here = Parent {
                number,
                object: Some(object),
                matrix,
                origin: one.origin,
                figure: inner,
                is_lost,
                is_early,
            };
            follow(&mut open, one, here);
        }
        for seen in figures {
            let one = self.ones[seen.number as usize].as_mut();
            let Some(Some(Shown::Figure(figure))) = one.map(|one| &mut one.shown) else {
                continue;
            };
            if !seen.is_changed && figure.parts == seen.parts {
                continue;
            }
            figure.parts.clone_from(&seen.parts);
            // What is in one that isn't there yet would stand at the wrong places.
            world.scene.set_visible(seen.object, seen.model.is_some());
            let thing = seen.model.map_or(Thing::Group, |model| {
                let stand = Stand {
                    playing: figure.playing(),
                    materials: figure.dress().to_vec(),
                    parts: seen.parts,
                };
                Thing::Model(model, stand)
            });
            world.scene.set_thing(seen.object, thing);
        }
        let is_same = !has_new && count == world.count;
        world.count = count;
        world.things = Arc::new(things);
        world.around = Some(camera::around(&corners, world.around.filter(|_| is_same)));
        Some(world)
    }
}

impl Loading {
    /// Nothing if there can't be another thread, or if it isn't there anymore.
    fn begin(file: File<'_>) -> Option<Self> {
        let (to, from) = channel();
        let bytes: Vec<u8> = file.bytes.into();
        let thread = thread::Builder::new().name("model".into());
        let work = move || {
            // Nobody may want it anymore.
            let _ = to.send(figure::read(&bytes).map(Arc::new));
        };
        thread.spawn(work).ok()?;
        Some(Self {
            file: file.id,
            from,
        })
    }
}

/// What a file or a picture with a number is kept under.
fn key_of(id: u64) -> Box<[u32]> {
    Box::new([id as u32, (id >> 32) as u32])
}

impl Space {
    /// Puts models where they belong that are loaded by now, and gives the scenes that they are in. `waits` for all of them.
    fn take_loaded(&mut self, waits: bool) -> Vec<u32> {
        let mut loaded = Vec::new();
        self.loading.retain(|one| {
            let found = match waits {
                true => one.from.recv().unwrap_or(None),
                false => match one.from.try_recv() {
                    Err(TryRecvError::Empty) => return true,
                    found => found.unwrap_or(None),
                },
            };
            loaded.push((one.file, found));
            false
        });
        let mut scenes = Vec::new();
        for (file, model) in loaded {
            if let Some(model) = &model {
                self.models.by_key(key_of(file), || model.clone());
            }
            for number in 0..self.ones.len() as u32 {
                let Some(Some(one)) = self.ones.get_mut(number as usize) else {
                    continue;
                };
                let Some(Shown::Figure(figure)) = &mut one.shown else {
                    continue;
                };
                if figure.file != Some(file) {
                    continue;
                }
                figure.wear(model.clone(), &mut self.materials);
                one.changed = true;
                if let Some(scene) = self.scene_of(number)
                    && let Some(world) = self.worlds.get_mut(&scene)
                {
                    world.changed = true;
                    if !scenes.contains(&scene) {
                        scenes.push(scene);
                    }
                }
            }
        }
        scenes
    }

    /// Whether a scene can be painted: the models that it begins with come together.
    fn is_ready(&mut self, scene: u32) -> bool {
        if self.loading.is_empty() || self.worlds.get(&scene).is_none_or(|w| w.shown.is_some()) {
            return true;
        }
        let waits = |space: &Self, number: u32| {
            let one = space.ones[number as usize].as_ref();
            let Some(Some(Shown::Figure(figure))) = one.map(|one| &one.shown) else {
                return false;
            };
            space
                .loading
                .iter()
                .any(|one| figure.file == Some(one.file))
        };
        (0..self.ones.len() as u32)
            .all(|number| !waits(self, number) || self.scene_of(number) != Some(scene))
    }
}

/// What the things in a list are in.
#[derive(Clone, Copy)]
struct Parent {
    number: u32,
    /// Nothing for the scene.
    object: Option<Id>,
    matrix: Matrix,
    /// From where their places count.
    origin: Vec3,
    /// The place in the list of figures of the innermost one that they are in.
    figure: Option<usize>,
    /// Whether it is in a part that the file doesn't have, and so nowhere.
    is_lost: bool,
    /// Whether it is in a model that isn't loaded yet.
    is_early: bool,
}

/// A figure, while everything gets its place.
struct Seen {
    number: u32,
    object: Id,
    matrix: Matrix,
    model: Option<Arc<Model>>,
    /// Where its nodes are while nothing moves, once somebody asks.
    rest: Option<Vec<Matrix>>,
    parts: Vec<Part>,
    is_changed: bool,
}

impl Seen {
    /// The number of the node with this name, and where it is at rest. Nothing if there is none, or if something else is it already.
    fn limb(&mut self, name: &str) -> Option<(u32, Matrix)> {
        let model = self.model.as_ref()?;
        let node = model.node(name)?;
        if self.parts.iter().any(|part| part.node == node) {
            return None;
        }
        let rest = self.rest.get_or_insert_with(|| model.places(&[]));
        Some((node, *rest.get(node as usize)?))
    }
}

impl One {
    fn thing(&self) -> Thing {
        match &self.shown {
            Some(Shown::Mesh(form, material)) => {
                let material = match &self.picture {
                    Some(picture) => Arc::new(made::covered(material, picture)),
                    None => material.clone(),
                };
                Thing::Mesh(form.mesh.clone(), material)
            }
            Some(Shown::Light(light)) => Thing::Light(*light),
            Some(Shown::Line(line)) => Thing::Line(line.clone()),
            // The renderer gets a model once everything in it has its place.
            Some(Shown::Figure(_) | Shown::Limb(_)) | None => Thing::Group,
        }
    }

    /// Tells the renderer what doesn't belong to its thing.
    fn look(&self, scene: &mut Scene, object: Id) {
        let own = match &self.shown {
            Some(Shown::Mesh(form, _)) => form.own,
            _ => Place::ORIGIN,
        };
        scene.set_own_place(object, own);
        scene.set_opacity(object, self.opacity);
    }
}

/// The point of the box around a shape that `origin` names, with the start at the left. It is in the middle in each
/// direction that the name leaves out.
fn origin(align: Option<Align>, form: &Form) -> Vec3 {
    if align.is_none() && form.is_placed {
        return Vec3::ZERO;
    }
    point_of(align, &form.mesh.bounds().transformed(&form.own.matrix()))
}

fn point_of(align: Option<Align>, bounds: &Bounds) -> Vec3 {
    use Align::{Bottom, BottomEnd, BottomStart, End, Start, Top, TopEnd, TopStart};
    let (small, middle, large) = (bounds.min, bounds.center(), bounds.max);
    let x = match align {
        Some(Start | TopStart | BottomStart) => small.x,
        Some(End | TopEnd | BottomEnd) => large.x,
        _ => middle.x,
    };
    let y = match align {
        Some(Top | TopStart | TopEnd) => large.y,
        Some(Bottom | BottomStart | BottomEnd) => small.y,
        _ => middle.y,
    };
    let point = vec3(x, y, middle.z);
    // A shape without corners has no box.
    if point.is_finite() { point } else { Vec3::ZERO }
}

impl mosaic_abi::Space for Space {
    fn add(&mut self, kind: NodeKind) -> u32 {
        let number = self.free.pop().unwrap_or_else(|| {
            self.ones.push(None);
            self.ones.len() as u32 - 1
        });
        self.made += 1;
        self.ones[number as usize] = Some(One {
            opacity: 1.0,
            made: self.made,
            ..One::default()
        });
        if kind == NodeKind::SceneView {
            // In the dark, until it is described.
            let light = Surroundings::new(Numbers(&[]), &mut self.lights);
            self.worlds.insert(number, World::new(light));
        }
        number
    }

    fn remove(&mut self, number: u32) {
        if self.one(number).is_some() {
            self.ones[number as usize] = None;
            self.free.push(number);
            if self.worlds.remove(&number).is_some()
                && let Some(beside) = &self.beside
            {
                beside.forget(number);
            }
        }
    }

    fn arrange(&mut self, around: u32, inside: &[u32]) {
        for &number in inside {
            if let Some(one) = self.one(number)
                && one.around != Some(around)
            {
                one.around = Some(around);
                one.object = None;
            }
        }
        if let Some(one) = self.one(around) {
            one.inside.clear();
            one.inside.extend_from_slice(inside);
        }
        if let Some(world) = self.world(around) {
            (world.changed, world.arranged) = (true, true);
        }
    }

    fn describe(&mut self, number: u32, values: &[(PropId, &[f32])]) {
        let value = |wanted: PropId| {
            let found = values.iter().find(|(prop, _)| *prop == wanted);
            found.map(|(_, numbers)| Numbers(numbers))
        };
        let number_of = |prop: PropId| value(prop).map_or(0.0, |mut n| n.next());
        let place_of = |prop: PropId| value(prop).map_or(Vec3::ZERO, |mut n| n.place());
        if let Some(world) = self.worlds.get_mut(&number) {
            world.sight = Sight {
                middle: place_of(PropId::Middle),
                distance: number_of(PropId::Distance),
                turn: number_of(PropId::Turn),
                tilt: number_of(PropId::Tilt),
                parallel: number_of(PropId::Parallel) != 0.0,
                follow: value(PropId::Follow).map(|mut n| n.next() as u32),
            };
            let numbers = value(PropId::Environment).unwrap_or(Numbers(&[]));
            let light = Surroundings::new(numbers, &mut self.lights);
            let all_around = Some(light.light.clone());
            world.scene.set_thing(world.lamp, light.lamp);
            world.scene.set_environment(all_around, light.strength, 0.0);
            world.light = light;
            return;
        }
        let Some(Some(one)) = self.ones.get_mut(number as usize) else {
            return;
        };
        let turned = Turn::y(number_of(PropId::Turn)) * Turn::x(-number_of(PropId::Tilt));
        one.place = Place {
            at: place_of(PropId::At),
            turn: turned * Turn::z(-number_of(PropId::Roll)),
            scale: Vec3::ONE * value(PropId::Scale).map_or(1.0, |mut n| n.next()),
        };
        one.opacity = value(PropId::Opacity).map_or(1.0, |mut n| n.next());
        let align = value(PropId::Origin).and_then(|mut n| Align::from_u8(n.next() as u8));
        (one.shown, one.origin) = if let Some(shape) = value(PropId::Shape) {
            let form = made::form(shape, &mut self.shapes);
            let of = value(PropId::Material).map_or(&WHITE[..], |n| n.0);
            let material = self.materials.get(of, |n| Arc::new(made::material(n)));
            let origin = origin(align, &form);
            (Some(Shown::Mesh(form, material)), origin)
        } else if let Some(beam) = value(PropId::Beam) {
            let color = value(PropId::Material).unwrap_or(Numbers(&WHITE));
            let light = made::light(beam, color, place_of(PropId::Middle) - one.place.at);
            (Some(Shown::Light(light)), Vec3::ZERO)
        } else if let Some(path) = value(PropId::Path) {
            let color = value(PropId::Material).unwrap_or(Numbers(&WHITE));
            let line = Arc::new(made::line(path, color));
            (Some(Shown::Line(line)), Vec3::ZERO)
        } else if value(PropId::Room).is_some() {
            let mut figure = match one.shown.take() {
                Some(Shown::Figure(figure)) => figure,
                _ => Box::default(),
            };
            figure.describe(value, &mut self.materials);
            let [min, max] = figure.room;
            let origin = align.map_or(Vec3::ZERO, |_| point_of(align, &Bounds { min, max }));
            (Some(Shown::Figure(figure)), origin)
        } else if let Some(mut name) = value(PropId::Called) {
            (Some(Shown::Limb(name.name())), Vec3::ZERO)
        } else {
            (None, Vec3::ZERO)
        };
        one.changed = true;
        if let Some(world) = self.world(number) {
            world.changed = true;
        }
    }

    fn cover(&mut self, number: u32, picture: Option<Pixels<'_>>) {
        let picture = picture.and_then(|picture| {
            let mut is_fine = true;
            let made = self.pictures.by_key(key_of(picture.id), || {
                let made = made::film(&picture);
                is_fine = made.is_some();
                Arc::new(made.unwrap_or_default())
            });
            is_fine.then_some(made)
        });
        let Some(one) = self.one(number) else {
            return;
        };
        one.picture = picture;
        one.changed = true;
        if let Some(world) = self.world(number) {
            world.changed = true;
        }
    }

    fn load(&mut self, number: u32, file: Option<File<'_>>) {
        let Some(Some(one)) = self.ones.get_mut(number as usize) else {
            return;
        };
        let figure = one
            .shown
            .get_or_insert_with(|| Shown::Figure(Box::default()));
        let Shown::Figure(figure) = figure else {
            return;
        };
        figure.file = file.map(|file| file.id);
        let model = file.and_then(|file| {
            let key = key_of(file.id);
            if let Some(known) = self.models.known(&key) {
                return Some(known);
            }
            if self.beside.is_none() {
                let made = Arc::new(figure::read(file.bytes)?);
                return Some(self.models.by_key(key, || made));
            }
            if self.loading.iter().all(|other| other.file != file.id) {
                self.loading.extend(Loading::begin(file));
            }
            None
        });
        figure.wear(model, &mut self.materials);
        one.changed = true;
        if let Some(world) = self.world(number) {
            world.changed = true;
        }
    }

    fn play(&mut self, number: u32, now: f64) {
        if let Some(one) = self.one(number)
            && let Some(Shown::Figure(figure)) = &mut one.shown
        {
            figure.play(now);
            one.changed = true;
            if let Some(world) = self.world(number) {
                world.changed = true;
            }
        }
    }

    fn between(
        &self,
        kind: NodeKind,
        prop: PropId,
        from: &[f32],
        to: &[f32],
        add: &mut dyn FnMut(Between),
    ) {
        made::between(kind, prop, from, to)
            .into_iter()
            .for_each(add);
    }

    fn around(&mut self, scene: u32) -> Around {
        let world = self.settle(scene);
        let around = world.and_then(|world| world.around);
        around.unwrap_or_else(|| camera::around(&[], None))
    }

    fn paint(&mut self, scene: u32, shot: &Shot, to: &mut [u32]) {
        let width = shot.width as usize;
        if width == 0 || to.len() != width * shot.height as usize {
            return;
        }
        // Who paints here waits for everything.
        self.take_loaded(true);
        // Its memory is kept for the next picture.
        let mut painter = std::mem::take(&mut self.painter);
        let is_seen = self.paint_with(scene, shot, |world, view, [left, top]| {
            let picture = painter.paint(world, view);
            let larger = Larger {
                view: *view,
                left,
                top,
            };
            larger.cut(picture.pixels(), width, to);
        });
        if is_seen.is_none() {
            to.fill(0);
        }
        self.painter = painter;
    }

    fn ask(&mut self, scene: u32, shot: &Shot, is_calm: bool) -> bool {
        let Some(beside) = self.beside.take_if(|beside| beside.is_there()) else {
            return false;
        };
        let is_ready = self.is_ready(scene);
        if let Some(sight) = self.sight(scene)
            && let Some(world) = self.worlds.get_mut(&scene)
        {
            world.asked = Some(*shot);
            if !is_ready {
                self.beside = Some(beside);
                return true;
            }
            world.scene.update();
            let (copy, background) = (world.scene.clone(), world.light.background);
            let things = world.things.clone();
            let job = Job::new(scene, copy, things, sight, background, *shot);
            beside.ask(job, is_calm);
        }
        self.beside = Some(beside);
        true
    }

    fn finished(&mut self, take: &mut Take<'_>) -> bool {
        let Some(beside) = self.beside.as_ref().filter(|beside| beside.is_there()) else {
            return false;
        };
        let (all, mut more) = beside.finished();
        for done in all {
            take(done.number, done.size, &done.pixels);
            if let Some(world) = self.worlds.get_mut(&done.number) {
                world.shown = Some(done.shown);
            }
        }
        for scene in self.take_loaded(false) {
            if let Some(shot) = self.worlds.get(&scene).and_then(|world| world.asked) {
                more |= self.ask(scene, &shot, false);
            }
        }
        more || !self.loading.is_empty()
    }

    fn meet(&mut self, scene: u32, point: [f32; 2], counts: &dyn Fn(u32) -> bool) -> Option<Met> {
        let shown = self.worlds.get_mut(&scene)?.shown.as_mut()?;
        let ones = &self.ones;
        shown.meet(point, &|number, made| {
            let one = ones.get(number as usize).and_then(Option::as_ref);
            one.is_some_and(|one| one.made == made) && counts(number)
        })
    }

    fn ray(&mut self, scene: u32, point: [f32; 2], within: u32) -> Option<([f32; 3], [f32; 3])> {
        let shown = self.worlds.get_mut(&scene)?.shown.as_mut()?;
        let (from, to) = shown.ray(point)?;
        if within == scene {
            return Some((from.array(), to.array()));
        }
        let (shown, made) = self.picture_of(within)?;
        let (world, origin) = shown.matrix(within, made)?;
        let back = world.inverse()?;
        // The difference first, because both can be far away from the origin.
        let from = back.vector(from - world.at) - origin;
        Some((from.array(), back.vector(to).normalized().array()))
    }

    fn within(
        &mut self,
        thing: u32,
        at: [f32; 3],
        normal: [f32; 3],
    ) -> Option<([f32; 3], [f32; 3])> {
        if self.worlds.contains_key(&thing) {
            return Some((at, normal));
        }
        let (shown, made) = self.picture_of(thing)?;
        let (world, origin) = shown.matrix(thing, made)?;
        let (at, normal) = (Vec3::from(at), Vec3::from(normal));
        let place = world.inverse()?.vector(at - world.at) - origin;
        // Directions along the surface go back with the inverse, so what is at right angles to them doesn't.
        let turned = [world.x, world.y, world.z].map(|axis| axis.dot(normal));
        let normal = Vec3::from(turned).normalized_or(normal);
        Some((place.array(), normal.array()))
    }

    fn area(&mut self, thing: u32) -> Option<[f32; 4]> {
        let (shown, made) = self.picture_of(thing)?;
        shown.area(thing, made)
    }

    fn spot(&mut self, thing: u32) -> Option<Spot> {
        let (shown, made) = self.picture_of(thing)?;
        shown.spot(thing, made)
    }
}

#[cfg(test)]
mod tests {
    use mosaic_abi::Space as Keeps;

    use super::*;

    const BOTTOM: [f32; 1] = [Align::Bottom as u8 as f32];

    /// A scene that is seen a little from above and from the right.
    fn scene(space: &mut Space) -> u32 {
        let scene = space.add(NodeKind::SceneView);
        let values: [(PropId, &[f32]); 4] = [
            (PropId::Distance, &[9.0]),
            (PropId::Turn, &[30.0]),
            (PropId::Tilt, &[20.0]),
            (PropId::Environment, &[0.0, 1.0, 1.0, 0.0]),
        ];
        space.describe(scene, &values);
        scene
    }

    /// A box with a color, whose lower side is at a place.
    fn block(space: &mut Space, size: [f32; 3], at: [f32; 3], red: f32) -> u32 {
        let number = space.add(NodeKind::Mesh);
        put(space, number, size, at, red);
        number
    }

    fn put(space: &mut Space, number: u32, [w, h, d]: [f32; 3], at: [f32; 3], red: f32) {
        let mut material = WHITE;
        material[0] = red;
        let values: [(PropId, &[f32]); 4] = [
            (PropId::At, &at),
            (PropId::Origin, &BOTTOM),
            (PropId::Shape, &[0.0, w, h, d, 0.0]),
            (PropId::Material, &material),
        ];
        space.describe(number, &values);
    }

    fn picture(space: &mut Space, scene: u32) -> Vec<u32> {
        let shot = Shot {
            width: 64,
            height: 48,
            room: [0, 0, 64, 48],
            scale: 1.0,
        };
        let mut pixels = vec![7; 64 * 48];
        space.paint(scene, &shot, &mut pixels);
        pixels
    }

    #[test]
    fn equal_scenes_have_equal_pictures() {
        // They share a side, so the order decides what is seen there.
        let sizes = [[2.0, 1.0, 2.0], [2.0, 2.0, 2.0], [1.0, 2.0, 2.0]];
        let mut one = Space::new();
        let first = scene(&mut one);
        let blocks = sizes.map(|size| block(&mut one, size, [0.0; 3], size[0] - 1.0));
        one.arrange(first, &blocks);
        let wanted = picture(&mut one, first);
        assert!(wanted.iter().any(|p| *p != 0) && wanted.contains(&0));
        assert_eq!(picture(&mut one, first), wanted);

        // The same in another way: from the end, with some that go again, and that were something else.
        let mut two = Space::new();
        let second = scene(&mut two);
        let blocks = [2, 1, 0].map(|i| block(&mut two, [1.0; 3], [i as f32; 3], 0.5));
        two.arrange(second, &blocks[..1]);
        picture(&mut two, second);
        two.arrange(second, &blocks);
        picture(&mut two, second);
        two.remove(blocks[1]);
        let again = block(&mut two, [1.0; 3], [5.0; 3], 0.5);
        two.arrange(second, &[blocks[2], again, blocks[0]]);
        for (number, size) in [blocks[2], again, blocks[0]].into_iter().zip(sizes) {
            put(&mut two, number, size, [0.0; 3], size[0] - 1.0);
        }
        assert_eq!(picture(&mut two, second), wanted);
    }

    #[test]
    fn another_thread_paints_the_same() {
        let mut space = Space::beside();
        let scene = scene(&mut space);
        let one = block(&mut space, [2.0, 1.0, 2.0], [0.0; 3], 1.0);
        space.arrange(scene, &[one]);
        let wanted = picture(&mut space, scene);
        let shot = Shot {
            width: 64,
            height: 48,
            room: [0, 0, 64, 48],
            scale: 1.0,
        };
        // The first comes from something that isn't so anymore.
        put(&mut space, one, [1.0; 3], [5.0; 3], 0.0);
        assert!(space.ask(scene, &shot, false));
        put(&mut space, one, [2.0, 1.0, 2.0], [0.0; 3], 1.0);
        assert!(space.ask(scene, &shot, true));
        let mut last = Vec::new();
        let begun = std::time::Instant::now();
        while space.finished(&mut |number, size, pixels| {
            assert_eq!((number, size), (scene, [64, 48]));
            last = pixels.to_vec();
        }) {
            assert!(begun.elapsed().as_secs() < 50, "it never ends");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(last == wanted);
        // One that is gone gets no picture, also not if another one has its number.
        space.ask(scene, &shot, false);
        space.remove(scene);
        assert_eq!(space.add(NodeKind::SceneView), scene);
        while space.finished(&mut |_, _, _| panic!("there is none")) {}
    }

    #[test]
    fn angles_are_those_of_the_specification() {
        let mut space = Space::new();
        let number = space.add(NodeKind::Group);
        for [a, b, c] in [[90.0, 0.0, 0.0], [0.0, 90.0, 0.0], [20.0, -50.0, 160.0]] {
            let values: [(PropId, &[f32]); 3] = [
                (PropId::Turn, &[a]),
                (PropId::Tilt, &[b]),
                (PropId::Roll, &[c]),
            ];
            space.describe(number, &values);
            let turn = space.one(number).unwrap().place.turn;
            let [(sa, ca), (sb, cb), (sc, cc)] = [a, b, c].map(|v: f32| v.to_radians().sin_cos());
            for q in [Vec3::X, Vec3::Y, Vec3::Z, vec3(0.3, -2.0, 1.0)] {
                let r = vec3(q.x * cc + q.y * sc, q.y * cc - q.x * sc, q.z);
                let u = vec3(r.x, r.y * cb + r.z * sb, r.z * cb - r.y * sb);
                let t = vec3(u.x * ca + u.z * sa, u.y, u.z * ca - u.x * sa);
                assert!((turn.apply(q) - t).length() < 1e-5, "{a} {b} {c} {q:?}");
            }
        }
    }

    #[test]
    fn places_count_from_the_origin_of_what_is_around() {
        let mut space = Space::new();
        let scene = scene(&mut space);
        let low = block(&mut space, [2.0, 3.0, 2.0], [1.0, 0.0, 0.0], 1.0);
        // On the lower one: 3 above its lower side.
        let high = block(&mut space, [2.0, 1.0, 2.0], [0.0, 3.0, 0.0], 1.0);
        space.arrange(scene, &[low]);
        assert_eq!(space.around(scene).middle, [1.0, 1.5, 0.0]);
        space.arrange(low, &[high]);
        let around = space.around(scene);
        assert_eq!((around.middle, around.height), ([1.0, 2.0, 0.0], 4.0));
        // Twice as large, and lying on its side: up is to the right then, also for what is in it.
        let values: [(PropId, &[f32]); 5] = [
            (PropId::At, &[1.0, 0.0, 0.0]),
            (PropId::Scale, &[2.0]),
            (PropId::Roll, &[90.0]),
            (PropId::Origin, &BOTTOM),
            (PropId::Shape, &[0.0, 2.0, 3.0, 2.0, 0.0]),
        ];
        space.describe(low, &values);
        // The room that it had before is only forgotten when it goes.
        space.arrange(scene, &[]);
        space.around(scene);
        space.arrange(scene, &[low]);
        let around = space.around(scene);
        let far = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(far(around.middle[0], 5.0) && far(around.middle[1], 0.0));
        assert!(far(around.height, 4.0));
    }

    #[test]
    fn everything_becomes_smaller_only_when_something_goes() {
        let mut space = Space::new();
        let scene = scene(&mut space);
        let still = block(&mut space, [2.0; 3], [0.0; 3], 1.0);
        let ball = block(&mut space, [2.0; 3], [9.0, 0.0, 0.0], 1.0);
        space.arrange(scene, &[still, ball]);
        let wide = space.around(scene);
        assert_eq!(wide.middle[0], 4.5);
        put(&mut space, ball, [2.0; 3], [3.0, 0.0, 0.0], 1.0);
        assert_eq!(space.around(scene), wide);
        // Another order is no reason either.
        space.arrange(scene, &[ball, still]);
        assert_eq!(space.around(scene), wide);
        space.remove(ball);
        space.arrange(scene, &[still]);
        let narrow = space.around(scene);
        assert_eq!((narrow.middle, narrow.height), ([0.0, 1.0, 0.0], 2.0));
        space.remove(still);
        space.arrange(scene, &[]);
        let nothing = space.around(scene);
        assert_eq!((nothing.radius, nothing.height), (1.0, 0.0));
    }

    #[test]
    fn things_change_places_with_what_is_in_them() {
        let mut space = Space::new();
        let scene = scene(&mut space);
        let group = space.add(NodeKind::Group);
        let red = block(&mut space, [1.0; 3], [0.0; 3], 1.0);
        space.arrange(scene, &[group]);
        space.arrange(group, &[red]);
        let wanted = (space.around(scene), picture(&mut space, scene));
        // For a moment, each is in the other.
        space.arrange(red, &[group]);
        space.arrange(group, &[]);
        space.arrange(scene, &[red]);
        assert_eq!((space.around(scene), picture(&mut space, scene)), wanted);
    }

    #[test]
    fn a_point_of_the_picture_leads_to_a_thing() {
        for mut space in [Space::new(), Space::beside()] {
            let scene = scene(&mut space);
            let group = space.add(NodeKind::Group);
            let values: [(PropId, &[f32]); 3] = [
                (PropId::At, &[1.0, 0.0, 0.0]),
                (PropId::Turn, &[90.0]),
                (PropId::Scale, &[2.0]),
            ];
            space.describe(group, &values);
            // Its lower side is at the 0 of the group, and it is 4 high in the scene.
            let one = block(&mut space, [1.0, 2.0, 1.0], [0.0; 3], 1.0);
            space.arrange(scene, &[group]);
            space.arrange(group, &[one]);
            assert_eq!(space.meet(scene, [32.0, 24.0], &|_| true), None);
            let shot = Shot {
                width: 64,
                height: 48,
                room: [0, 0, 64, 48],
                scale: 1.0,
            };
            if space.ask(scene, &shot, false) {
                while space.finished(&mut |_, _, _| {}) {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            } else {
                picture(&mut space, scene);
            }
            let spot = space.spot(one).unwrap();
            assert_eq!(spot.place, [1.0, 0.0, 0.0]);
            // The place lies in the block's lower side, so the block hides it only from above.
            let [x, y, depth] = spot.seen.unwrap();
            assert!(depth > 7.0 && x > 32.0 && y > 20.0, "{spot:?}");
            let [left, top, right, bottom] = space.area(group).unwrap();
            assert_eq!(space.area(one), Some([left, top, right, bottom]));
            assert!(left < x && x < right && top < y && y < bottom);

            let point = [(left + right) / 2.0, (top + bottom) / 2.0];
            let met = space.meet(scene, point, &|_| true).unwrap();
            assert_eq!(met.number, one);
            assert_eq!(space.meet(scene, [0.5, 0.5], &|_| true), None);
            assert_eq!(space.meet(scene, point, &|number| number != group), None);
            // The ray through the point goes through the place, whatever it counts in.
            for number in [scene, group, one] {
                let (at, normal) = space.within(number, met.at, met.normal).unwrap();
                let (eye, way) = space.ray(scene, point, number).unwrap();
                let (at, eye, way) = (Vec3::from(at), Vec3::from(eye), Vec3::from(way));
                let beside = (at - eye).cross(way).length();
                assert!(
                    beside < 1e-4 && (at - eye).dot(way) > 0.0,
                    "{number}: {beside}"
                );
                assert!((Vec3::from(normal).length() - 1.0).abs() < 1e-5);
                assert!(Vec3::from(normal).dot(way) < 0.0);
            }
            // In the block, places count from its lower side.
            let (at, _) = space.within(one, met.at, met.normal).unwrap();
            assert!((at[1] - met.at[1] / 2.0).abs() < 1e-5, "{at:?} {met:?}");

            // It answers for the picture, also after the thing went on. But one that is gone isn't in it anymore, nor is another one
            // with its number.
            put(&mut space, one, [1.0, 2.0, 1.0], [50.0, 0.0, 0.0], 1.0);
            assert_eq!(space.meet(scene, point, &|_| true), Some(met));
            space.remove(one);
            assert_eq!(space.add(NodeKind::Mesh), one);
            assert_eq!(space.meet(scene, point, &|_| true), None);
            assert_eq!(space.area(one), None);
            assert_eq!(space.spot(one), None);
        }
    }

    #[test]
    fn numbers_that_are_not_there_have_no_effect() {
        let mut space = Space::new();
        space.describe(3, &[(PropId::Shape, &[0.0, 1.0])]);
        space.arrange(5, &[1, 2]);
        space.remove(8);
        let scene = scene(&mut space);
        space.arrange(scene, &[scene + 1, 77]);
        assert_eq!(picture(&mut space, scene), vec![0; 64 * 48]);
        // A picture without room stays as it is, and so does one of another size.
        let mut pixels = [7; 3];
        let shot = Shot {
            width: 0,
            height: 9,
            room: [0; 4],
            scale: 1.0,
        };
        space.paint(scene, &shot, &mut pixels);
        assert_eq!(pixels, [7; 3]);
        // The number of what is gone is given out again, but what had it in its list doesn't get the new one.
        let old = block(&mut space, [1.0; 3], [0.0; 3], 1.0);
        space.arrange(scene, &[old]);
        space.remove(old);
        let new = block(&mut space, [1.0; 3], [0.0; 3], 1.0);
        assert_eq!(old, new);
        assert_eq!(space.around(scene).height, 0.0);
    }

    #[test]
    fn senseless_places_show_nothing() {
        for v in [f32::NAN, f32::INFINITY, 1e38] {
            let mut space = Space::new();
            let scene = scene(&mut space);
            let one = block(&mut space, [1.0; 3], [v, 0.0, 0.0], 1.0);
            let two = space.add(NodeKind::Mesh);
            let values: [(PropId, &[f32]); 3] = [
                (PropId::Shape, &[1.0, 1.0]),
                (PropId::Scale, &[v]),
                (PropId::Turn, &[v]),
            ];
            space.describe(two, &values);
            space.arrange(scene, &[one, two]);
            let around = space.around(scene);
            assert!(around.height.is_finite() || v == 1e38);
            picture(&mut space, scene);
        }
    }
}
