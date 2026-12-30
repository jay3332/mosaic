//! Pictures that come later than they are shown, and drawings that are shown larger than they are.

use std::rc::Rc;

use mosaic_abi::{Fit, NodeKind, PropId};
use mosaic_paint::{Image, Pixmap};

use super::{Call, Spec, World, block, column, row, view};
use crate::{ImageRef, NodeId, Paint, Picture, Point, Rect, Size, Value};

const NONE: u32 = 0xffff_ffff;

/// A picture of one color, which is its number.
fn picture(number: u32, width: u32, height: u32) -> Picture {
    Picture::new(plain(number, width, height))
}

fn plain(number: u32, width: u32, height: u32) -> Image {
    let mut pixels = Pixmap::new(width, height);
    pixels.pixels_mut().fill(0xff00_0000 | number);
    Image::new(pixels)
}

fn image(number: u32) -> Value {
    Value::Image(ImageRef(number))
}

fn back(number: u32) -> Value {
    Value::Paint(Rc::new(Paint::Picture(ImageRef(number))))
}

fn shown() -> Spec {
    view(NodeKind::Image).slot(PropId::Source, 0)
}

fn come(world: &mut World, number: u32, side: u32) {
    let picture = picture(number, side, side);
    world.scene.set_image(ImageRef(number), Some(picture));
    world.check();
}

/// The number of the picture in the corner of a node.
fn seen(world: &World, node: NodeId) -> u32 {
    let [x, y, ..] = world.at(node);
    match world.pixels.get(x as i32, y as i32) {
        NONE => 0,
        color => color & 0xff_ffff,
    }
}

fn window() -> World {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_backdrop(0xffff_ffff);
    world
}

#[test]
fn the_last_picture_stays_until_the_next_one_is_there() {
    let mut world = window();
    let node = world.add(row().with([shown(), shown(), shown()]));
    let [a, b, c] = [0, 1, 2].map(|at| world.child(node, at));
    world.set(a, 0, image(1));
    world.set(b, 0, image(2));
    world.check();
    come(&mut world, 1, 10);
    come(&mut world, 2, 20);
    for node in [a, b, c] {
        world.set(node, 0, image(3));
    }
    world.check();
    // Each has its own, with its size, and one that had none has nothing.
    assert_eq!([a, b, c].map(|node| seen(&world, node)), [1, 2, 0]);
    assert_eq!([a, b, c].map(|node| world.at(node)[2]), [10.0, 20.0, 0.0]);
    // Even if the program doesn't have it any more.
    world.scene.set_image(ImageRef(1), None);
    world.check();
    assert_eq!(seen(&world, a), 1);
    come(&mut world, 3, 30);
    assert_eq!([a, b, c].map(|node| seen(&world, node)), [3, 3, 3]);
    assert_eq!([a, b, c].map(|node| world.at(node)[2]), [30.0; 3]);
    // Nothing stays when there shouldn't be a picture, or when it can't be shown.
    world.set(a, 0, image(0));
    world.set(b, 0, image(4));
    world.check();
    assert_eq!([a, b].map(|node| world.at(node)[2]), [0.0, 30.0]);
    world.scene.no_image(ImageRef(4));
    world.check();
    assert_eq!(world.at(b)[2], 0.0);
    world.set(b, 0, image(3));
    world.check();
    world.set(b, 0, image(4));
    world.check();
    assert_eq!(world.at(b)[2], 0.0);
}

#[test]
fn pictures_that_change_faster_than_they_come() {
    let mut world = window();
    let node = world.add(shown());
    // Each comes three frames after it was shown, when others are shown already.
    for number in 1..20 {
        world.set(node, 0, image(number));
        world.check();
        if number > 3 {
            come(&mut world, number - 3, 10);
            assert_eq!(seen(&world, node), number - 3);
        }
    }
    // One that is older than what is shown comes too late, and one that can't be shown changes nothing.
    come(&mut world, 18, 10);
    come(&mut world, 17, 10);
    assert_eq!(seen(&world, node), 18);
    world.set(node, 0, image(20));
    world.check();
    world.scene.no_image(ImageRef(19));
    world.check();
    assert_eq!(seen(&world, node), 18);
    come(&mut world, 20, 10);
    assert_eq!(seen(&world, node), 20);
}

#[test]
fn the_last_background_stays_too() {
    let mut world = window();
    let node = world.add(block(20.0, 20.0, 0).slot(PropId::Background, 0));
    world.set(node, 0, back(1));
    world.check();
    come(&mut world, 1, 10);
    world.set(node, 0, back(2));
    world.check();
    assert_eq!(seen(&world, node), 1);
    come(&mut world, 2, 10);
    assert_eq!(seen(&world, node), 2);
    world.set(node, 0, back(3));
    world.check();
    world.set(node, 0, Value::Color(0));
    world.check();
    assert_eq!(seen(&world, node), 0);
    // It isn't there anymore when a picture is next.
    world.set(node, 0, back(4));
    world.check();
    assert_eq!(seen(&world, node), 0);
    // A new node with the place of this one has nothing of it.
    world.set(node, 0, back(2));
    world.check();
    world.set(node, 0, back(5));
    world.check();
    world.scene.remove(node);
    let next = world.add(block(20.0, 20.0, 0).slot(PropId::Background, 0));
    world.set(next, 0, back(5));
    world.check();
    assert_eq!(seen(&world, next), 0);
}

/// What the host was asked for since the last time.
fn asked(world: &mut World) -> Vec<(u32, u32, u32)> {
    let calls = world.host.take().into_iter();
    let larger = calls.filter_map(|call| match call {
        Call::Larger(image, width, height) => Some((image.0, width, height)),
        _ => None,
    });
    larger.collect()
}

fn drawing(larger: Option<(u32, u32)>) -> Picture {
    Picture {
        drawing: Some(Vec::new().into()),
        larger: larger.map(|(width, height)| Rc::new(plain(2, width, height))),
        ..picture(1, 20, 10)
    }
}

#[test]
fn drawings_get_the_pixels_that_they_need() {
    let mut world = window();
    let node = world.add(column().with([
        shown().size(20.0, 10.0),
        shown().size(80.0, 40.0),
        shown().size(21.0, 10.0),
    ]));
    let all = [0, 1, 2].map(|at| world.child(node, at));
    for node in all {
        world.set(node, 0, image(1));
    }
    world.host.images.insert(1, drawing(None));
    world.check();
    assert_eq!(asked(&mut world), [(1, 80, 40)]);
    assert_eq!(all.map(|node| seen(&world, node)), [1, 1, 1]);
    // Only once, however long it takes.
    world.set(all[1], 0, image(0));
    world.check();
    world.set(all[1], 0, image(1));
    world.check();
    assert_eq!(asked(&mut world), []);
    let sizes = all.map(|node| world.at(node));
    let there = drawing(Some((80, 40)));
    world.scene.set_image(ImageRef(1), Some(there));
    world.check();
    // Where it has its own size it stays as it is, and no box changes.
    assert_eq!([0, 1].map(|at| seen(&world, all[at])), [1, 2]);
    assert_eq!(all.map(|node| world.at(node)), sizes);
    assert_eq!(asked(&mut world), []);
    // On a sharper screen it needs more.
    world.resize(200.0, 100.0, 2.0);
    world.check();
    assert_eq!(asked(&mut world), [(1, 160, 80)]);
}

#[test]
fn a_growing_drawing_is_not_asked_for_in_each_frame() {
    let mut world = World::new(400.0, 300.0);
    let node = world.add(shown().slot(PropId::Width, 1).slot(PropId::Height, 2));
    world.host.images.insert(1, drawing(None));
    world.set(node, 0, image(1));
    let mut times = 0;
    for width in 20..=300u16 {
        world.set(node, 1, super::px(f32::from(width)));
        world.set(node, 2, super::px(f32::from(width) / 2.0));
        world.check();
        for (_, width, height) in asked(&mut world) {
            times += 1;
            let there = drawing(Some((width, height)));
            world.scene.set_image(ImageRef(1), Some(there));
        }
    }
    assert!((2..=8).contains(&times), "{times}");
    // Never more than some screens can show.
    world.set(node, 1, super::px(100_000.0));
    world.set(node, 2, super::px(50_000.0));
    world.check();
    assert_eq!(asked(&mut world), [(1, 4096, 2048)]);
    let there = drawing(Some((4096, 2048)));
    world.scene.set_image(ImageRef(1), Some(there));
    world.check();
    assert_eq!(asked(&mut world), []);
}

#[test]
fn drawings_in_all_places() {
    let place = |spec: Spec| {
        let mut world = window();
        world.host.images.insert(1, drawing(None));
        world.host.draw = Some(Box::new(|_, canvas, size| {
            let origin = Point::default();
            canvas.scale(2.0);
            canvas.image(ImageRef(1), Rect { origin, size });
        }));
        world.add(spec);
        world.check();
        asked(&mut world)
    };
    let fit = |fit| {
        let spec = view(NodeKind::Image).p(PropId::Source, image(1));
        spec.size(60.0, 60.0).p(PropId::Fit, Value::Enum(fit as u8))
    };
    assert_eq!(place(fit(Fit::Contain)), [(1, 60, 30)]);
    assert_eq!(place(fit(Fit::Cover)), [(1, 120, 60)]);
    assert_eq!(place(fit(Fit::None)), []);
    assert_eq!(place(fit(Fit::Contain).pad(10.0)), [(1, 40, 20)]);
    // What is around it enlarges it too.
    let scaled = column().f(PropId::Scale, 1.5).with([fit(Fit::Contain)]);
    assert_eq!(place(scaled), [(1, 90, 45)]);
    let back = block(40.0, 20.0, 0).p(PropId::Background, back(1));
    assert_eq!(place(back), [(1, 40, 20)]);
    let canvas = view(NodeKind::Canvas).size(30.0, 15.0);
    assert_eq!(place(canvas), [(1, 60, 30)]);
    assert_eq!(Size::new(20.0, 10.0), drawing(None).size);
}
