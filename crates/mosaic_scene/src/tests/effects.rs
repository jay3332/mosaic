//! Drawings that a function paints, and effects, which see what is behind them.

use std::cell::Cell;
use std::rc::Rc;

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_paint::{Backdrop, Color, IRect};

use super::{Spec, World, block, column, view};
use crate::{Input, NodeId, PixelFunction, Pixels, Point, Value};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;
const GRAY: u32 = 0x8080_80ff;

type Function = fn(mosaic_paint::Point, &Backdrop) -> Color;

fn pixels(key: u64, value: f32, is_effect: bool, function: Function) -> Pixels {
    Pixels {
        key,
        values: Rc::new([value]),
        shader: None,
        pictures: Rc::default(),
        reference: PixelFunction::Shared(Rc::new(function)),
        is_effect,
    }
}

/// What is 20px further to the right.
fn shifted(at: mosaic_paint::Point, behind: &Backdrop) -> Color {
    behind.at(mosaic_paint::Point::new(at.x + 20.0, at.y))
}

fn place(at: mosaic_paint::Point, _: &Backdrop) -> Color {
    Color::rgb(at.x as u8, at.y as u8, 9)
}

/// Views on top of each other.
fn stack(views: impl IntoIterator<Item = Spec>) -> Spec {
    view(NodeKind::Box).with(views)
}

/// Places a view with what is around it.
fn at(x: f32, y: f32, spec: Spec) -> Spec {
    let around = [(PropId::PadStart, x), (PropId::PadTop, y)];
    around
        .into_iter()
        .fold(column(), |column, (side, by)| column.f(side, by))
        .with([spec])
}

/// A window where everything in the drawings is an effect.
fn world(function: Function) -> World {
    let mut world = World::new(200.0, 100.0);
    world.host.draw = Some(Box::new(move |_, canvas, _| {
        canvas.pixels(pixels(1, 0.0, true, function));
    }));
    world
}

fn color(world: &World, x: i32, y: i32) -> Color {
    Color::from_premultiplied(world.pixels.get(x, y))
}

fn contains(areas: &[IRect], x: i32, y: i32) -> bool {
    let point = IRect::new(x, y, 1, 1);
    areas.iter().any(|area| area.contains(&point))
}

#[test]
fn a_function_paints_a_drawing() {
    for scale in [1.0, 1.5, 2.0] {
        let mut world = world(place);
        world.resize(200.0, 100.0, scale);
        world.add(at(10.0, 20.0, view(NodeKind::Canvas).size(60.0, 40.0)));
        world.check();
        for (x, y) in [(10.0, 20.0), (40.0, 33.0), (69.0, 59.0)] {
            let found = color(&world, (x * scale) as i32, (y * scale) as i32);
            let near = |found: u8, wanted: f32| (f32::from(found) - wanted).abs() <= 1.0;
            assert!(
                near(found.r, x - 10.0) && near(found.g, y - 20.0),
                "{x} {y} {found:?}"
            );
        }
        let outside = ((70.0 * scale) as i32 + 1, (30.0 * scale) as i32);
        assert_eq!(color(&world, outside.0, outside.1), Color::WHITE);
    }
}

#[test]
fn an_effect_shows_changes_behind_it() {
    let mut world = world(shifted);
    let block = |color: u32| block(10.0, 10.0, color);
    let all = world.add(stack([
        at(
            80.0,
            40.0,
            view(NodeKind::Box)
                .size(10.0, 10.0)
                .slot(PropId::Background, 0),
        ),
        at(120.0, 40.0, block(GRAY)),
        at(50.0, 20.0, view(NodeKind::Canvas).size(100.0, 60.0)),
        at(
            170.0,
            0.0,
            view(NodeKind::Box)
                .size(10.0, 10.0)
                .slot(PropId::Background, 0),
        ),
    ]));
    let changing = world.child(world.child(all, 0), 0);
    world.set(changing, 0, Value::Color(RED));
    world.check();
    // It is 20px further to the left now, and the place where it was shows what is next to it.
    assert_eq!(color(&world, 65, 45), Color::hex(RED));
    assert_eq!(color(&world, 85, 45), Color::WHITE);
    assert_eq!(color(&world, 105, 45), Color::hex(GRAY));
    world.set(changing, 0, Value::Color(BLUE));
    let frame = world.check();
    assert_eq!(color(&world, 65, 45), Color::hex(BLUE));
    // All of the effect is painted again, and nothing far from it.
    for (x, y) in [(50, 20), (149, 79)] {
        assert!(contains(&frame.damage, x, y), "{:?}", frame.damage);
    }
    assert!(!contains(&frame.damage, 180, 45), "{:?}", frame.damage);
    // What is far away doesn't concern it.
    let far = world.child(world.child(all, 3), 0);
    world.set(far, 0, Value::Color(RED));
    let frame = world.check();
    assert!(contains(&frame.damage, 175, 5), "{:?}", frame.damage);
    assert!(!contains(&frame.damage, 100, 45), "{:?}", frame.damage);
}

#[test]
fn drawings_that_look_the_same_are_not_painted_again() {
    let mut world = World::new(200.0, 100.0);
    let value = Rc::new(Cell::new(1.0));
    let seen = value.clone();
    world.host.draw = Some(Box::new(move |_, canvas, _| {
        canvas.pixels(pixels(1, seen.get(), false, place));
    }));
    let drawing = world.add(view(NodeKind::Canvas).size(60.0, 40.0));
    world.check();
    let again = |world: &mut World, new: f32| {
        value.set(new);
        world.scene.redraw(drawing);
        world.check().damage.len()
    };
    assert_eq!(again(&mut world, 1.0), 0);
    assert_eq!(again(&mut world, 2.0), 1);
    assert_eq!(again(&mut world, f32::NAN), 1);
    assert_eq!(again(&mut world, f32::NAN), 0);
}

/// A drawing that becomes an effect sees changes from then on, and one that stops being one doesn't.
#[test]
fn a_drawing_can_become_an_effect() {
    let mut world = World::new(200.0, 100.0);
    let is_effect = Rc::new(Cell::new(false));
    let seen = is_effect.clone();
    world.host.draw = Some(Box::new(move |_, canvas, _| {
        if seen.get() {
            canvas.pixels(pixels(1, 0.0, true, shifted));
        }
    }));
    let all = world.add(stack([
        at(
            80.0,
            40.0,
            view(NodeKind::Box)
                .size(10.0, 10.0)
                .slot(PropId::Background, 0),
        ),
        view(NodeKind::Canvas).size(200.0, 100.0),
    ]));
    let (changing, drawing) = (world.child(world.child(all, 0), 0), world.child(all, 1));
    for (step, now) in [false, true, true, false, true].into_iter().enumerate() {
        is_effect.set(now);
        world.scene.redraw(drawing);
        world.set(changing, 0, Value::Color([RED, BLUE][step % 2]));
        let _ = world.check();
        world.set(changing, 0, Value::Color(GRAY));
        let frame = world.check();
        assert_eq!(contains(&frame.damage, 190, 90), now, "{step}");
    }
}

/// While it fades, an effect takes the place of what is behind it only in part.
#[test]
fn effects_fade() {
    let mut world = world(shifted);
    world.add(stack([
        block(100.0, 100.0, RED),
        at(100.0, 0.0, block(100.0, 100.0, BLUE)),
        view(NodeKind::Canvas)
            .size(200.0, 100.0)
            .f(PropId::Opacity, 0.5),
    ]));
    world.check();
    assert_eq!(color(&world, 50, 50), Color::hex(RED));
    assert_eq!(color(&world, 90, 50), Color::rgb(127, 0, 128));
    assert_eq!(color(&world, 150, 50), Color::hex(BLUE));
}

fn scroll(height: f32) -> Spec {
    view(NodeKind::Scroll)
        .p(PropId::Axis, Value::Enum(Axis::Vertical as u8))
        .size(200.0, height)
        .fill(GRAY)
}

fn scroll_by(world: &mut World, y: f32) {
    let time = world.now;
    world.input(Input::Wheel {
        time,
        position: Point::new(5.0, 5.0),
        delta: Point::new(0.0, y),
        precise: true,
        modifiers: Default::default(),
    });
}

#[test]
fn effects_and_scrolls() {
    let rows = || (0..12).map(|i| block(150.0, 20.0, [RED, BLUE, GRAY][i % 3]));
    let effect = || view(NodeKind::Canvas).size(120.0, 50.0);
    // In a scroll, over one, and behind one.
    let scenes: [fn(Spec, Spec) -> Spec; 3] = [
        |rows, effect| scroll(100.0).with([stack([rows, at(10.0, 60.0, effect)])]),
        |rows, effect| stack([scroll(100.0).with([rows]), at(10.0, 30.0, effect)]),
        |rows, effect| stack([at(10.0, 30.0, effect), scroll(60.0).with([rows])]),
    ];
    for scale in [1.0, 1.25] {
        for scene in scenes {
            let mut world =
                world(|at, behind| behind.at(mosaic_paint::Point::new(at.x + 5.0, 50.0 - at.y)));
            world.resize(200.0, 100.0, scale);
            world.add(scene(column().with(rows()), effect()));
            world.check();
            for by in [7.0, 13.0, 40.0, -11.0, 5.0] {
                scroll_by(&mut world, by);
                world.check();
            }
        }
    }
}

/// Views that are turned, cut and moved, with an effect over them and in them.
#[test]
fn effects_move() {
    let mut world = world(shifted);
    let slot = |spec: Spec| spec.slot(PropId::OffsetX, 0).slot(PropId::Rotate, 1);
    let all = world.add(stack([
        at(30.0, 30.0, block(20.0, 40.0, RED)),
        at(90.0, 10.0, slot(block(30.0, 30.0, BLUE))),
        at(20.0, 20.0, slot(view(NodeKind::Canvas).size(100.0, 50.0))),
        at(70.0, 50.0, slot(view(NodeKind::Canvas).size(80.0, 40.0))),
    ]));
    let views: Vec<NodeId> = (1..4)
        .map(|n| world.child(world.child(all, n), 0))
        .collect();
    // Edges of turned views may differ a little, as elsewhere.
    world.allowed = 2;
    for step in 0..40 {
        let view = views[step % 3];
        world.set(view, 0, super::px((step * 7 % 50) as f32 * 0.7 - 10.0));
        if step % 4 == 3 {
            world.set(view, 1, Value::F32((step * 31 % 90) as f32));
        }
        world.check();
    }
}
