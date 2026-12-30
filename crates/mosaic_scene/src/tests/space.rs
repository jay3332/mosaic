//! Scenes in space, with somebody who keeps the things in them only as numbers.

use std::cell::RefCell;
use std::collections::HashMap;

use mosaic_abi::{Around, Between, EventId, NodeKind, PropId, Role, Shot, Space, Take};

use super::{Call, Spec, World, column, row, string, view};
use crate::{EventData, NodeId, Seen, Size, Value};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;

thread_local! {
    /// What was asked of [`Toy`].
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn asked() -> Vec<String> {
    ASKED.with(RefCell::take)
}

/// Paints the room of a scene red and what is around it blue. The things take as much room as there are things.
#[derive(Default)]
struct Toy {
    count: u32,
    inside: HashMap<u32, Vec<u32>>,
}

impl Toy {
    fn note(&self, what: String) {
        ASKED.with(|asked| asked.borrow_mut().push(what));
    }
}

impl Space for Toy {
    fn add(&mut self, kind: NodeKind) -> u32 {
        self.count += 1;
        self.note(format!("{} is {}", kind.name(), self.count));
        self.count
    }

    fn remove(&mut self, number: u32) {
        self.note(format!("{number} is gone"));
    }

    fn arrange(&mut self, around: u32, inside: &[u32]) {
        self.note(format!("in {around}: {inside:?}"));
        self.inside.insert(around, inside.to_vec());
    }

    fn describe(&mut self, number: u32, values: &[(PropId, &[f32])]) {
        let values = values.iter().map(|(p, v)| format!(" {} {v:?}", p.name()));
        self.note(format!("{number}:{}", values.collect::<String>()));
    }

    fn between(
        &self,
        _: NodeKind,
        prop: PropId,
        from: &[f32],
        to: &[f32],
        add: &mut dyn FnMut(Between),
    ) {
        // Only places move here.
        for (at, (from, to)) in (0..)
            .zip(from.iter().zip(to))
            .filter(|_| prop == PropId::At)
        {
            add(Between {
                at,
                kept: mosaic_abi::Kept::Plain,
                from: *from,
                to: *to,
            });
        }
    }

    fn around(&mut self, scene: u32) -> Around {
        Around {
            middle: [0.0; 3],
            radius: self.inside.get(&scene).map_or(0, Vec::len) as f32,
            height: 1.0,
        }
    }

    fn paint(&mut self, scene: u32, shot: &Shot, to: &mut [u32]) {
        let Shot {
            width,
            height,
            room: [x, y, w, h],
            scale: _,
        } = *shot;
        self.note(format!(
            "{scene} as {width} by {height}, {w} by {h} at {x}, {y}"
        ));
        for (n, pixel) in to.iter_mut().enumerate() {
            let (px, py) = (n as u32 % width, n as u32 / width);
            let in_room = (x..x + w).contains(&px) && (y..y + h).contains(&py);
            *pixel = if in_room { 0xff00_00ff } else { 0xffff_0000 };
        }
    }
}

fn world() -> World {
    let mut world = World::new(400.0, 300.0);
    world.scene.use_space(|| Box::<Toy>::default());
    asked();
    world
}

fn numbers(values: &[f32]) -> Value {
    Value::Numbers(values.into())
}

fn scene() -> Spec {
    view(NodeKind::SceneView).size(100.0, 60.0)
}

fn mesh(at: f32) -> Spec {
    view(NodeKind::Mesh).p(PropId::At, numbers(&[at, 0.0, 0.0]))
}

fn dot(world: &World, x: u32, y: u32) -> u32 {
    let p = world.pixels.pixels()[(y * world.pixels.width() + x) as usize];
    p.swap_bytes()
}

#[test]
fn equal_numbers_are_not_new() {
    assert_eq!(numbers(&[1.0, f32::NAN]), numbers(&[1.0, f32::NAN]));
    assert_ne!(numbers(&[1.0, 2.0]), numbers(&[1.0]));
}

#[test]
fn things_are_told_once_and_in_order() {
    let mut world = world();
    let inside = view(NodeKind::Group).with([mesh(1.0), mesh(2.0)]);
    let scene = world.add(scene().with([inside, mesh(3.0)]));
    let made = [
        "SceneView is 1",
        "Group is 2",
        "Mesh is 3",
        "Mesh is 4",
        "Mesh is 5",
    ];
    assert_eq!(asked(), made);
    world.check();
    let told = [
        "1: scale [1.0] opacity [1.0]",
        "2: scale [1.0] opacity [1.0]",
        "3: at [1.0, 0.0, 0.0] scale [1.0] opacity [1.0]",
        "4: at [2.0, 0.0, 0.0] scale [1.0] opacity [1.0]",
        "5: at [3.0, 0.0, 0.0] scale [1.0] opacity [1.0]",
    ];
    let mut all = asked();
    assert_eq!(all.pop().unwrap(), "1 as 100 by 60, 100 by 60 at 0, 0");
    let (lists, mut described): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|what| what.starts_with("in"));
    described.sort();
    assert_eq!(described, told);
    assert_eq!(lists.len(), 2);
    assert!(lists.contains(&"in 1: [2, 5]".into()) && lists.contains(&"in 2: [3, 4]".into()));
    assert_eq!(dot(&world, 50, 30), RED);
    // Nothing is done again without a change, and not when something else changes.
    world.add(column().size(20.0, 20.0).fill(BLUE));
    world.check();
    assert_eq!(asked(), [""; 0]);
    // One comes before the others.
    let new = mesh(4.0).build(&mut world.scene);
    let first = world.child(scene, 0);
    world.scene.insert(scene, new, Some(first));
    world.scene.remove(first);
    world.check();
    assert_eq!(
        asked(),
        [
            "Mesh is 6",
            "2 is gone",
            "4 is gone",
            "3 is gone",
            "6: at [4.0, 0.0, 0.0] scale [1.0] opacity [1.0]",
            "in 1: [6, 5]",
            "1 as 100 by 60, 100 by 60 at 0, 0",
        ]
    );
    world.scene.remove(scene);
    world.check();
    assert_eq!(asked(), ["1 is gone", "5 is gone", "6 is gone"]);
}

#[test]
fn a_new_value_is_told_and_painted() {
    let mut world = world();
    let moving = view(NodeKind::Mesh)
        .slot(PropId::At, 0)
        .slot(PropId::Scale, 1);
    let scene = world.add(scene().slot(PropId::Turn, 0).with([moving]));
    world.frame();
    asked();
    let mesh = world.child(scene, 0);
    world.set(mesh, 0, numbers(&[7.0, 0.0, 0.0]));
    world.check();
    let picture = "1 as 100 by 60, 100 by 60 at 0, 0";
    assert_eq!(
        asked(),
        ["2: at [7.0, 0.0, 0.0] scale [1.0] opacity [1.0]", picture]
    );
    world.set(mesh, 1, Value::F32(2.0));
    world.check();
    assert_eq!(
        asked(),
        ["2: at [7.0, 0.0, 0.0] scale [2.0] opacity [1.0]", picture]
    );
    world.set(scene, 0, numbers(&[30.0]));
    world.check();
    assert_eq!(
        asked(),
        ["1: turn [30.0] scale [1.0] opacity [1.0]", picture]
    );
    // The same again.
    world.set(scene, 0, numbers(&[30.0]));
    world.check();
    assert_eq!(asked(), [""; 0]);
}

#[test]
fn a_picture_covers_the_box_inside_of_the_border() {
    let mut world = world();
    let spec = scene()
        .border(2.0, 0x00ff_00ff)
        .f(PropId::PadStart, 30.0)
        .f(PropId::PadTop, 10.0);
    let scene = world.add(spec);
    world.check();
    let picture = asked().pop().unwrap();
    assert_eq!(picture, "1 as 96 by 56, 66 by 46 at 30, 10");
    let colors = |world: &World| {
        [(1, 30), (10, 30), (40, 30), (97, 57), (98, 30)].map(|(x, y)| dot(world, x, y))
    };
    let green = 0x00ff_00ff;
    assert_eq!(colors(&world), [green, BLUE, RED, RED, green]);
    // On a sharp screen it has more pixels, and in a language that is written from the right the room is on the left.
    world.resize(400.0, 300.0, 2.0);
    world.scene.set_rtl(true);
    world.check();
    assert_eq!(
        asked().pop().unwrap(),
        "1 as 192 by 112, 132 by 92 at 0, 20"
    );
    assert_eq!(world.at(scene), [300.0, 0.0, 100.0, 60.0]);
    assert_eq!(dot(&world, 2 * 310, 60), RED);
    assert_eq!(dot(&world, 2 * 390, 60), BLUE);
}

#[test]
fn a_scene_that_only_moves_is_not_painted_again() {
    let mut world = world();
    let spec = column()
        .slot(PropId::PadTop, 0)
        .with([scene(), column().size(9.0, 9.0)]);
    let around = world.add(spec);
    world.frame();
    asked();
    for by in [20.0, 0.5, 33.3] {
        world.set(around, 0, Value::F32(by));
        world.check();
    }
    assert_eq!(asked(), [""; 0]);
}

#[test]
fn the_program_hears_how_much_room_there_is() {
    let mut world = world();
    let one = world.add(scene().pad(5.0).on(EventId::Measure).with([mesh(1.0)]));
    let quiet = world.add(scene());
    let heard = |world: &mut World| -> Vec<(NodeId, Size, f32)> {
        let calls = world.host.take().into_iter();
        let seen = calls.filter_map(|call| match call {
            Call::Event(node, EventId::Measure, EventData::Seen(Seen { size, around, .. })) => {
                Some((node, size, around.radius))
            }
            _ => None,
        });
        seen.collect()
    };
    world.check();
    assert_eq!(heard(&mut world), [(one, Size::new(90.0, 50.0), 1.0)]);
    let more = mesh(2.0).build(&mut world.scene);
    world.scene.insert(one, more, None);
    world.check();
    assert_eq!(heard(&mut world), [(one, Size::new(90.0, 50.0), 2.0)]);
    // Another order takes as much room, and what doesn't listen hears nothing.
    let first = world.child(one, 0);
    world.scene.insert(one, first, None);
    let other = mesh(3.0).build(&mut world.scene);
    world.scene.insert(quiet, other, None);
    world.check();
    assert_eq!(heard(&mut world), []);
    // What the program does with it is in the same picture.
    world.host.event = Some(Box::new(|scene, node, _, _| {
        let style = scene.define_style(crate::StyleDef {
            base: vec![(PropId::Distance, crate::StyleValue::Const(numbers(&[9.0])))],
            rules: Vec::new(),
        });
        scene.add_layer(node, style);
    }));
    world.scene.remove(first);
    asked();
    world.check();
    let all = asked();
    assert_eq!(all[1], "1: distance [9.0] scale [1.0] opacity [1.0]");
    assert_eq!(all.len(), 3);
}

#[test]
fn things_take_no_room_in_the_window() {
    let mut world = world();
    let spec = scene()
        .is(Role::Image)
        .called("Rain")
        .on(EventId::Hover)
        .with([mesh(1.0).fill(BLUE).size(50.0, 50.0).with([mesh(2.0)])]);
    let scene = world.add(spec);
    world.check();
    let thing = world.child(scene, 0);
    // Its box is that of the scene while nobody knows where it is seen.
    let around = world.scene.rect(thing);
    assert_eq!(around, world.scene.rect(scene));
    assert!(around.is_some());
    let tree = "SceneView image \"Rain\" 100x60  on hover\n  Mesh in space\n    Mesh in space\n";
    assert_eq!(world.scene.dump(scene), tree);
    assert_eq!(world.at(scene), [0.0, 0.0, 100.0, 60.0]);
    world.point_at(10.0, 10.0);
    world.check();
    let calls = world.host.take();
    assert!(calls.contains(&Call::Event(scene, EventId::Hover, EventData::Hover(true))));
    // For somebody who can't see it, it is a picture with a name.
    let tree = world.scene.access_tree();
    let roles: Vec<_> = tree
        .items
        .iter()
        .map(|item| (item.role, &*item.label))
        .collect();
    assert!(roles.contains(&(Role::Image, "Rain")), "{roles:?}");
}

#[test]
fn without_somebody_who_keeps_things_a_scene_is_empty() {
    let mut world = World::new(400.0, 300.0);
    let scene = world.add(scene().fill(BLUE).with([mesh(1.0)]));
    world.check();
    assert_eq!(dot(&world, 50, 30), BLUE);
    world.scene.remove(scene);
    world.check();
    let spec = view(NodeKind::SceneView).p(PropId::Label, string("Empty"));
    let around = world.add(row().with([spec]));
    world.check();
    assert_eq!(world.at(world.child(around, 0))[2..], [320.0, 240.0]);
}

#[test]
fn a_scene_that_is_too_large_has_fewer_pixels() {
    let mut world = world();
    world.add(view(NodeKind::SceneView).size(20_000.0, 5_000.0));
    world.check();
    assert_eq!(
        asked().pop().unwrap(),
        "1 as 8000 by 2000, 8000 by 2000 at 0, 0"
    );
    let nothing = world.add(view(NodeKind::SceneView).size(0.0, 5.0));
    world.check();
    assert_eq!(asked().len(), 2);
    assert_eq!(world.at(nothing)[2], 0.0);
}

thread_local! {
    /// The pictures that [`Late`] has finished, and whether more follow.
    static FINISHED: RefCell<(Vec<u32>, bool)> = const { RefCell::new((Vec::new(), false)) };
}

/// Paints beside the program: pictures of 2 by 1 pixels, when the test says so.
struct Late;

impl Space for Late {
    fn add(&mut self, _: NodeKind) -> u32 {
        1
    }

    fn remove(&mut self, _: u32) {}

    fn arrange(&mut self, _: u32, _: &[u32]) {}

    fn describe(&mut self, _: u32, _: &[(PropId, &[f32])]) {}

    fn between(&self, _: NodeKind, _: PropId, _: &[f32], _: &[f32], _: &mut dyn FnMut(Between)) {}

    fn around(&mut self, _: u32) -> Around {
        Around {
            middle: [0.0; 3],
            radius: 1.0,
            height: 1.0,
        }
    }

    fn paint(&mut self, _: u32, _: &Shot, _: &mut [u32]) {
        panic!("it paints beside the program");
    }

    fn ask(&mut self, _: u32, shot: &Shot, is_calm: bool) -> bool {
        ASKED.with(|asked| {
            let what = format!("{} by {}, calm: {is_calm}", shot.width, shot.height);
            asked.borrow_mut().push(what);
        });
        FINISHED.with(|finished| finished.borrow_mut().1 = true);
        true
    }

    fn finished(&mut self, take: &mut Take<'_>) -> bool {
        FINISHED.with(|finished| {
            let (pictures, more) = &mut *finished.borrow_mut();
            for color in pictures.drain(..) {
                take(1, [2, 1], &[color, color]);
            }
            *more
        })
    }
}

#[test]
fn pictures_from_another_thread_come_later() {
    let mut world = World::new(400.0, 300.0);
    world.scene.use_space(|| Box::new(Late));
    asked();
    let finish = |colors: &[u32], more: bool| {
        FINISHED.with(|finished| *finished.borrow_mut() = (colors.to_vec(), more));
    };
    let scene = world.add(scene().slot(PropId::Turn, 0).with([mesh(1.0)]));
    let first = world.frame();
    assert_eq!(asked(), ["100 by 60, calm: false"]);
    // It looks again soon, and nothing is painted until something comes.
    assert_eq!(first.next, Some(world.scene.now + 8.0));
    assert!(world.frame().damage.is_empty());
    let red = RED.swap_bytes();
    finish(&[red], true);
    let frame = world.frame();
    assert!(!frame.damage.is_empty() && frame.next.is_some());
    assert_eq!(dot(&world, 50, 30), RED);
    // While another one is painted, the last one stays.
    world.set(scene, 0, numbers(&[30.0]));
    assert!(world.frame().damage.is_empty());
    assert_eq!(asked(), ["100 by 60, calm: false"]);
    assert_eq!(dot(&world, 50, 30), RED);
    finish(&[BLUE.swap_bytes()], false);
    assert_eq!(world.frame().next, None);
    assert_eq!(dot(&world, 50, 30), BLUE);
    // One that is gone while it is painted.
    world.set(scene, 0, numbers(&[40.0]));
    world.frame();
    world.scene.remove(scene);
    finish(&[red], false);
    assert_eq!(world.frame().next, None);
}
