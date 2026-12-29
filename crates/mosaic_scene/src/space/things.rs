//! What a window with scenes in space has, and what it does for them.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, Pixels, PropId, Shot, Space};
use mosaic_paint::{Image, Pixmap};

use super::Step;
use crate::motion::{Leg, Numbers};
use crate::node::{Content, Flags, Node};
use crate::picture::Shows;
use crate::sheet::Group;
use crate::{EventData, ImageRef, NodeId, Picture, Scene, Seen, Value};

/// The most pixels of a picture. That of a larger scene has these and is painted larger.
const MOST_PIXELS: f32 = 16_000_000.0;

/// The most pixels to a side of a picture on a thing.
const LONGEST: f64 = 4096.0;

/// What a window has once it shows a scene in space.
pub(crate) type Spaces = Box<Kept>;

pub(crate) struct Kept {
    keeper: Box<dyn Space>,
    /// Scenes and things that have other things in them than the keeper knows, or in another order.
    arranged: Vec<NodeId>,
    /// Scenes that are painted beside the program.
    painting: Vec<NodeId>,
}

/// What a scene or a thing in it has as a node.
pub(crate) struct ThingNode {
    /// What the keeper calls it.
    number: u32,
    /// It is in [`Kept::arranged`].
    is_listed: bool,
    /// The picture on it, and what the keeper calls the one that it has.
    pub picture: ImageRef,
    given: Option<u64>,
    /// What it shows now, without what comes and goes.
    shown: Vec<(PropId, Rc<[f32]>)>,
}

/// What a scene has besides.
pub(crate) struct SpaceNode {
    thing: ThingNode,
    /// What the picture is like, and the picture.
    shot: Option<Shot>,
    picture: Option<Picture>,
    /// What the program knows about it.
    told: Option<Seen>,
    /// Something in it changed since the last picture that isn't an endless motion.
    is_urgent: bool,
}

impl SpaceNode {
    /// What it shows, once it was painted.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }
}

impl Node {
    /// Whether it is a thing in a scene. Those have a place in space, and none in the window.
    pub fn is_thing(&self) -> bool {
        self.kind.is_thing()
    }

    /// The picture on a thing.
    pub fn picture_on(&self) -> Option<ImageRef> {
        match &self.content {
            Content::Thing(thing) => Some(thing.picture).filter(|image| image.0 != 0),
            _ => None,
        }
    }

    /// What it shows for a property.
    pub fn thing_value(&self, prop: PropId) -> Value {
        let thing = match &self.content {
            Content::Space(space) => &space.thing,
            Content::Thing(thing) => thing,
            _ => return Value::Unset,
        };
        let found = thing.shown.iter().find(|(shown, _)| *shown == prop);
        found.map_or(Value::Unset, |(_, numbers)| Value::Numbers(numbers.clone()))
    }

    fn thing(&mut self) -> Option<&mut ThingNode> {
        match &mut self.content {
            Content::Space(space) => Some(&mut space.thing),
            Content::Thing(thing) => Some(thing),
            _ => None,
        }
    }

    fn space(&mut self) -> Option<&mut SpaceNode> {
        match &mut self.content {
            Content::Space(space) => Some(space),
            _ => None,
        }
    }
}

impl Scene {
    /// Says who keeps the things in space of this window. Call it before each node for a scene is made: only the first
    /// call does something. Without one, scenes stay empty.
    pub fn use_space(&mut self, new: fn() -> Box<dyn Space>) {
        self.spaces.get_or_insert_with(|| {
            Box::new(Kept {
                keeper: new(),
                arranged: Vec::new(),
                painting: Vec::new(),
            })
        });
    }

    /// Does something for scenes in space. False if there are none, or if it isn't about one.
    pub(crate) fn in_space(&mut self, step: Step) -> bool {
        self.spaces.is_some() && run(self, step)
    }
}

fn run(scene: &mut Scene, step: Step) -> bool {
    match step {
        Step::Made(ix) => made(scene, ix),
        Step::Arranged(ix) => arranged(scene, ix),
        Step::Describe(ix) => describe(scene, ix),
        Step::Cover(ix) => cover(scene, ix),
        Step::Moved(ix) => {
            let is_urgent = !scene.is_repeating(ix);
            tell_keeper(scene, ix, is_urgent)
        }
        Step::Resized(ix) => resized(scene, ix),
        Step::Gone(ix) => gone(scene, ix),
        Step::Tell => return tell(scene),
        Step::Fetch => return fetch(scene),
        Step::Paint(ix) => return paint(scene, ix),
    }
    .is_some()
}

fn made(scene: &mut Scene, ix: u32) -> Option<()> {
    let kind = scene.nodes[ix].kind;
    let is_scene = kind == NodeKind::SceneView;
    if !is_scene && !kind.is_thing() {
        return None;
    }
    let thing = ThingNode {
        number: scene.spaces.as_mut()?.keeper.add(kind),
        is_listed: false,
        picture: ImageRef(0),
        given: None,
        shown: Vec::new(),
    };
    let node = &mut scene.nodes[ix];
    if is_scene {
        node.set(Flags::REDRAW);
        node.content = Content::Space(Box::new(SpaceNode {
            thing,
            shot: None,
            picture: None,
            told: None,
            is_urgent: true,
        }));
    } else {
        node.content = Content::Thing(Box::new(thing));
    }
    Some(())
}

fn gone(scene: &mut Scene, ix: u32) -> Option<()> {
    let number = scene.nodes[ix].thing()?.number;
    scene.spaces.as_mut()?.keeper.remove(number);
    Some(())
}

fn arranged(scene: &mut Scene, ix: u32) -> Option<()> {
    let id = scene.nodes.id(ix);
    let thing = scene.nodes[ix].thing()?;
    if !std::mem::replace(&mut thing.is_listed, true) {
        scene.spaces.as_mut()?.arranged.push(id);
    }
    mark(scene, ix, true);
    Some(())
}

/// Notes that the picture that something is in isn't right anymore. What isn't in one yet will be noted when it comes.
fn mark(scene: &mut Scene, ix: u32, is_urgent: bool) {
    let mut at = Some(ix);
    while let Some(ix) = at {
        if scene.nodes[ix].kind == NodeKind::SceneView {
            if let Some(space) = scene.nodes[ix].space() {
                space.is_urgent |= is_urgent;
            }
            return scene.mark_redraw(ix);
        }
        at = scene.nodes.parent(ix);
    }
}

/// Finds out what a scene or a thing shows now.
fn describe(scene: &mut Scene, ix: u32) -> Option<()> {
    let mut values = std::mem::take(&mut scene.nodes[ix].thing()?.shown);
    // Motions ask what was shown before.
    scene.nodes[ix].thing()?.shown.clone_from(&values);
    values.clear();
    let mut picture = ImageRef(0);
    // The strongest value of a property comes last.
    scene.build(ix, Group::Content, |_, prop, value| {
        if prop == PropId::Picture {
            picture = match value {
                Value::Image(image) => *image,
                _ => ImageRef(0),
            };
            return;
        }
        values.retain(|(other, _)| *other != prop);
        if let Value::Numbers(numbers) = value {
            values.push((prop, numbers.clone()));
        }
    });
    let thing = scene.nodes[ix].thing()?;
    thing.shown = values;
    let old = std::mem::replace(&mut thing.picture, picture);
    tell_keeper(scene, ix, true)?;
    if picture != old {
        scene.pictures.want(picture);
        let (old, new) = ([old], [picture]);
        scene.pictures.replace(ix, Shows::Content, &old, &new);
        cover(scene, ix);
    }
    Some(())
}

/// Gives the keeper the picture that a thing has now: another one until the right one is there.
fn cover(scene: &mut Scene, ix: u32) -> Option<()> {
    let thing = scene.nodes[ix].thing()?;
    let (number, given, picture) = (thing.number, thing.given, thing.picture);
    let shown = scene.pictures.shown(ix, picture);
    let image = shown.map(|(_, picture)| {
        let own = &picture.image;
        let longest = f64::from(own.width().max(own.height()).max(1));
        // It halves them, so this has to be a half of something.
        let halves = (longest / LONGEST).log2().ceil().max(0.0);
        own.for_scale(0.5_f64.powf(halves))
    });
    let new = image.map(Image::id);
    if new == given {
        return Some(());
    }
    let pixels = image.map(|image| Pixels {
        id: image.id(),
        width: image.width(),
        height: image.height(),
        pixels: image.pixmap().pixels(),
    });
    scene.spaces.as_mut()?.keeper.cover(number, pixels);
    scene.nodes[ix].thing()?.given = new;
    mark(scene, ix, true);
    Some(())
}

/// Tells the keeper what it shows, with what comes and goes.
fn tell_keeper(scene: &mut Scene, ix: u32, is_urgent: bool) -> Option<()> {
    let node = &mut scene.nodes[ix];
    let extra = node.extra().copied().unwrap_or_default();
    let (scale, opacity) = (
        [node.look.scale * extra.scale],
        [node.look.opacity * extra.opacity],
    );
    let thing = node.thing()?;
    let all = thing.shown.iter().map(|(prop, v)| (*prop, &**v));
    let mut all: Vec<(PropId, &[f32])> = all.collect();
    let mut turn = [extra.rotate];
    if extra.rotate != 0.0 {
        if let Some(at) = all.iter().position(|(prop, _)| *prop == PropId::Turn) {
            turn[0] += all.remove(at).1[0];
        }
        all.push((PropId::Turn, &turn));
    }
    all.extend([(PropId::Scale, &scale[..]), (PropId::Opacity, &opacity)]);
    let keeper = &mut scene.spaces.as_mut()?.keeper;
    keeper.describe(thing.number, &all);
    mark(scene, ix, is_urgent);
    Some(())
}

/// What there is between two values of a scene or a thing, for a motion.
pub(crate) fn between(
    scene: &Scene,
    ix: u32,
    prop: PropId,
    from: &Value,
    to: &Value,
) -> Option<Numbers> {
    // Where it is and its angles are 0 where nobody says something else.
    let zero = |other: &Value| match other {
        Value::Numbers(other)
            if matches!(
                prop,
                PropId::At | PropId::Turn | PropId::Tilt | PropId::Roll
            ) =>
        {
            Some(vec![0.0; other.len()].into())
        }
        _ => None,
    };
    let numbers = |value: &Value, other: &Value| -> Option<Rc<[f32]>> {
        match value {
            Value::Numbers(numbers) => Some(numbers.clone()),
            _ => zero(other),
        }
    };
    let (from, to) = (numbers(from, to)?, numbers(to, from)?);
    let kind = scene.nodes[ix].kind;
    let keeper = &scene.spaces.as_ref()?.keeper;
    let mut found = Vec::new();
    keeper.between(kind, prop, &from, &to, &mut |one| found.push(one));
    let is_fine = |one: &mosaic_abi::Between| one.from.is_finite() && one.to.is_finite();
    (!found.is_empty() && found.iter().all(is_fine)).then(|| Numbers {
        spots: found.iter().map(|one| (one.at, one.kept)).collect(),
        legs: found
            .iter()
            .map(|one| Leg::new(one.from, one.to, 0.0))
            .collect(),
        like: Value::Numbers(to),
    })
}

/// What the picture of a scene has to be like now. It covers the box inside of the border.
fn shot(scene: &Scene, ix: u32) -> Shot {
    let geometry = scene.geometry();
    let node = &scene.nodes[ix];
    let borders = geometry.borders(node);
    let rect = node.full_rect();
    let size = |all: f32, before: f32, after: f32| {
        ((all * geometry.scale).round() - before - after).max(0.0)
    };
    let [top, right, bottom, left] = borders;
    let (width, height) = (
        size(rect.width, left, right),
        size(rect.height, top, bottom),
    );
    let share = (MOST_PIXELS / (width * height).max(1.0)).sqrt().min(1.0);
    let pixels = |v: f32| (v * share).round().max(0.0) as u32;
    let (width, height) = (pixels(width), pixels(height));
    // From the edges of the picture to the content of the scene.
    let insets = geometry.insets(node);
    let inset = |side: usize| pixels(insets[side] * geometry.scale - borders[side]);
    let (left, top) = (inset(3).min(width), inset(0).min(height));
    let room_width = (width - left).saturating_sub(inset(1));
    let room_height = (height - top).saturating_sub(inset(2));
    Shot {
        width,
        height,
        room: [left, top, room_width, room_height],
    }
}

fn resized(scene: &mut Scene, ix: u32) -> Option<()> {
    let new = shot(scene, ix);
    if scene.nodes[ix].space()?.shot != Some(new) {
        scene.mark_redraw(ix);
    }
    Some(())
}

/// Tells the keeper what is in what, where that has changed.
fn arrange(scene: &mut Scene) {
    let Some(spaces) = &mut scene.spaces else {
        return;
    };
    for id in std::mem::take(&mut spaces.arranged) {
        let Some(ix) = scene.nodes.find_any(id) else {
            continue;
        };
        let children = scene.nodes.children(ix).iter();
        let inside: Vec<u32> = children
            .filter_map(|&child| match &scene.nodes[child].content {
                Content::Thing(thing) => Some(thing.number),
                _ => None,
            })
            .collect();
        if let Some(thing) = scene.nodes[ix].thing() {
            thing.is_listed = false;
            spaces.keeper.arrange(thing.number, &inside);
        }
    }
}

/// Whether a scene in `Scene::redraw` still has to be painted.
fn waits(node: &Node) -> bool {
    node.has(Flags::REDRAW.and(Flags::ATTACHED)) && !node.has(Flags::LEAVING)
}

fn tell(scene: &mut Scene) -> bool {
    arrange(scene);
    let mut any = false;
    for at in 0..scene.redraw.len() {
        let ix = scene.redraw[at];
        let node = &scene.nodes[ix];
        if !waits(node) || !node.listens(EventId::Measure) {
            continue;
        }
        let size = scene.drawing_size(ix);
        let (Some(space), Some(spaces)) = (scene.nodes[ix].space(), &mut scene.spaces) else {
            continue;
        };
        let seen = Seen {
            size,
            around: spaces.keeper.around(space.thing.number),
        };
        if space.told.replace(seen) != Some(seen) {
            scene.raise(ix, EventId::Measure, EventData::Seen(seen));
            any = true;
        }
    }
    any
}

fn paint(scene: &mut Scene, ix: u32) -> bool {
    arrange(scene);
    // Terminals have no place for it yet.
    let shows = !scene.in_cells();
    let shot = shot(scene, ix);
    let (Some(space), Some(spaces)) = (scene.nodes[ix].space(), &mut scene.spaces) else {
        return false;
    };
    // A scene in a window of another size is as urgent as anything.
    let is_calm = !std::mem::take(&mut space.is_urgent) && space.shot == Some(shot);
    space.shot = Some(shot);
    let number = space.thing.number;
    let has_room = shows && shot.width > 0 && shot.height > 0;
    if has_room && spaces.keeper.ask(number, &shot, is_calm) {
        // Until it comes, there is the one from before.
        let id = scene.nodes.id(ix);
        if !spaces.painting.contains(&id) {
            spaces.painting.push(id);
        }
        return true;
    }
    space.picture = has_room.then(|| {
        let mut pixels = Pixmap::new(shot.width, shot.height);
        spaces.keeper.paint(number, &shot, pixels.pixels_mut());
        Picture::new(Image::new(pixels))
    });
    scene.mark_paint(ix, Flags::REPAINT);
    true
}

/// Whether another picture will be finished.
pub(crate) fn waits_for_picture(scene: &Scene) -> bool {
    let spaces = scene.spaces.as_ref();
    spaces.is_some_and(|spaces| !spaces.painting.is_empty())
}

/// Shows the pictures that were painted beside the program.
fn fetch(scene: &mut Scene) -> bool {
    let Some(spaces) = scene.spaces.as_mut().filter(|s| !s.painting.is_empty()) else {
        return false;
    };
    let mut found = Vec::new();
    let more = (spaces.keeper).finished(&mut |number, [width, height], from| {
        let mut pixels = Pixmap::new(width, height);
        pixels.pixels_mut().copy_from_slice(from);
        found.push((number, Picture::new(Image::new(pixels))));
    });
    let asked = match more {
        true => spaces.painting.clone(),
        false => std::mem::take(&mut spaces.painting),
    };
    let has_new = !found.is_empty();
    for id in asked {
        let Some(ix) = scene.nodes.find_any(id) else {
            continue;
        };
        let shows = !scene.in_cells();
        let Some(space) = scene.nodes[ix].space() else {
            continue;
        };
        let number = space.thing.number;
        if let Some(at) = found.iter().position(|(other, _)| *other == number) {
            space.picture = shows.then(|| found.swap_remove(at).1);
            scene.mark_paint(ix, Flags::REPAINT);
        }
    }
    has_new
}
