//! Scenes in space.
//!
//! What is in them are nodes like all others, so a program makes, changes and removes them in the same way. But layout
//! doesn't know them, and whoever asks for their box finds them hidden. They are kept as things with a place by a
//! [`Space`], which also gives the pictures.
//!
//! All of this is behind [`Scene::in_space`], so that a program that shows no scene has neither the code nor the memory.
//! Without the feature `space` it does nothing, and there is no `Scene::use_space`.
#![cfg_attr(not(feature = "space"), allow(dead_code))]

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId, Shot, Space};
use mosaic_paint::{Image, Pixmap};

use crate::node::{Content, Flags, Node};
use crate::sheet::Group;
use crate::{EventData, NodeId, Picture, Scene, Seen, Size, Value};

/// The most pixels of a picture. That of a larger scene has these and is painted larger.
const MOST_PIXELS: f32 = 16_000_000.0;

/// What a window has once it shows a scene in space.
pub(crate) struct Spaces {
    keeper: Box<dyn Space>,
    /// Scenes and things that have other things in them than the keeper knows, or in another order.
    arranged: Vec<NodeId>,
    run: fn(&mut Scene, Step) -> bool,
}

/// What there is to do for scenes. Most of it is about one node.
#[derive(Clone, Copy)]
pub(crate) enum Step {
    /// It is new.
    Made(u32),
    /// Something came into it, went, or is in another place among the others.
    Arranged(u32),
    /// Its values are new.
    Describe(u32),
    /// It may have another size.
    Resized(u32),
    /// It is about to be forgotten.
    Gone(u32),
    /// The program wants to know how much room there is, and how much the things take.
    Tell,
    /// Its picture isn't right anymore.
    Paint(u32),
}

/// What a scene or a thing in it has as a node.
#[derive(Clone, Copy)]
pub(crate) struct ThingNode {
    /// What the keeper calls it.
    number: u32,
    /// It is in [`Spaces::arranged`].
    is_listed: bool,
}

/// What a scene has besides.
pub(crate) struct SpaceNode {
    thing: ThingNode,
    /// What the picture is like, and the picture.
    shot: Option<Shot>,
    picture: Option<Picture>,
    /// What the program knows about it.
    told: Option<Seen>,
}

impl SpaceNode {
    /// What it shows, once it was painted.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref().filter(|_| cfg!(feature = "space"))
    }
}

impl Node {
    /// Whether it is a thing in a scene. Those have a place in space, and none in the window.
    pub fn is_thing(&self) -> bool {
        cfg!(feature = "space") && self.kind.is_thing()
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
    #[cfg(feature = "space")]
    pub fn use_space(&mut self, new: fn() -> Box<dyn Space>) {
        self.spaces.get_or_insert_with(|| {
            Box::new(Spaces {
                keeper: new(),
                arranged: Vec::new(),
                run,
            })
        });
    }

    /// Does something for scenes in space. False if there are none, or if it isn't about one.
    pub(crate) fn in_space(&mut self, step: Step) -> bool {
        match &self.spaces {
            Some(spaces) if cfg!(feature = "space") => (spaces.run)(self, step),
            _ => false,
        }
    }
}

fn run(scene: &mut Scene, step: Step) -> bool {
    match step {
        Step::Made(ix) => made(scene, ix),
        Step::Arranged(ix) => arranged(scene, ix),
        Step::Describe(ix) => describe(scene, ix),
        Step::Resized(ix) => resized(scene, ix),
        Step::Gone(ix) => gone(scene, ix),
        Step::Tell => return tell(scene),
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
    };
    let node = &mut scene.nodes[ix];
    if is_scene {
        node.set(Flags::REDRAW);
        node.content = Content::Space(Box::new(SpaceNode {
            thing,
            shot: None,
            picture: None,
            told: None,
        }));
    } else {
        node.content = Content::Thing(thing);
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
    mark(scene, ix);
    Some(())
}

/// Notes that the picture that something is in isn't right anymore. What isn't in one yet will be noted when it comes.
fn mark(scene: &mut Scene, ix: u32) {
    let mut at = Some(ix);
    while let Some(ix) = at {
        if scene.nodes[ix].kind == NodeKind::SceneView {
            return scene.mark_redraw(ix);
        }
        at = scene.nodes.parent(ix);
    }
}

fn describe(scene: &mut Scene, ix: u32) -> Option<()> {
    let number = scene.nodes[ix].thing()?.number;
    // The strongest value of a property comes last.
    let mut values: Vec<(PropId, Rc<[f32]>)> = Vec::new();
    scene.each_value(ix, Group::Content, |prop, value| {
        values.retain(|(other, _)| *other != prop);
        if let Value::Numbers(numbers) = value {
            values.push((prop, numbers.clone()));
        }
    });
    let scale = [scene.nodes[ix].look.scale];
    let mut all: Vec<(PropId, &[f32])> = values.iter().map(|(p, v)| (*p, &**v)).collect();
    all.push((PropId::Scale, &scale));
    scene.spaces.as_mut()?.keeper.describe(number, &all);
    mark(scene, ix);
    Some(())
}

/// What the picture of a scene has to be like now. It covers the box inside of the border.
fn shot(scene: &Scene, ix: u32) -> Shot {
    let geometry = scene.geometry();
    let node = &scene.nodes[ix];
    let borders = geometry.borders(&node.layout);
    let rect = node.full_rect(geometry.rtl);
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
    let insets = geometry.insets(&node.layout);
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
            .filter_map(|&child| match scene.nodes[child].content {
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
    space.shot = Some(shot);
    space.picture = (shows && shot.width > 0 && shot.height > 0).then(|| {
        let mut pixels = Pixmap::new(shot.width, shot.height);
        let number = space.thing.number;
        spaces.keeper.paint(number, &shot, pixels.pixels_mut());
        Picture {
            image: Rc::new(Image::new(pixels)),
            size: Size::new(shot.width as f32, shot.height as f32),
            numbers: None,
        }
    });
    scene.mark_paint(ix, Flags::REPAINT);
    true
}
