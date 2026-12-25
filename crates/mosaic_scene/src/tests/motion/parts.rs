//! A motion for each part of a view, and motions in steps.

use mosaic_abi::{NodeKind, PropId, Repeat};

use super::super::{World, px, view};
use super::{fade, linear, near, way};
use crate::{Motion, Motions, Transition, Value};

/// Each part takes another time.
fn four() -> Motions {
    Motions {
        place: linear(100.0),
        size: linear(200.0),
        color: linear(400.0),
        opacity: linear(800.0),
    }
}

#[test]
fn each_value_goes_by_its_part() {
    let mut world = World::new(200.0, 200.0);
    let spec = view(NodeKind::Box)
        .p(PropId::Height, px(10.0))
        .slot(PropId::OffsetX, 0)
        .slot(PropId::Width, 1)
        .slot(PropId::Background, 2)
        .slot(PropId::Opacity, 3)
        .p(PropId::Animate, Value::Motions(four().into()));
    let node = world.add(spec);
    let set = |world: &mut World, part: f32| {
        world.set(node, 0, Value::F32(80.0 * part));
        world.set(node, 1, px(80.0 * part));
        world.set(node, 2, Value::Color(((160.0 * part) as u32) << 24 | 0xff));
        world.set(node, 3, Value::F32(1.0 - part));
    };
    set(&mut world, 0.0);
    world.frame();
    set(&mut world, 1.0);
    world.scene.frame(world.now, &mut world.host);
    world.scene.frame(world.now + 50.0, &mut world.host);
    let shown = world.scene.shown(node).expect("it is there");
    near(shown.at.x, 40.0, 0.01);
    near(shown.size.width, 20.0, 0.01);
    near(shown.opacity, 1.0 - 1.0 / 16.0, 0.001);
    let color = &world.node(node).look.background;
    assert_eq!(
        format!("{color:?}"),
        format!("{:?}", crate::Fill::Color(0x1400_00ff))
    );
    // Those that are at their end don't wait for the others.
    world.scene.frame(world.now + 300.0, &mut world.host);
    let shown = world.scene.shown(node).expect("it is there");
    assert_eq!((shown.at.x, shown.size.width), (80.0, 80.0));
    near(shown.opacity, 1.0 - 3.0 / 8.0, 0.001);
    assert!(world.scene.is_moving());
    world.scene.frame(world.now + 800.0, &mut world.host);
    assert!(!world.scene.is_moving());
}

#[test]
fn coming_and_going_have_parts() {
    let mut world = World::new(200.0, 200.0);
    let outside = world.add(view(NodeKind::Column));
    world.frame();
    let slides = Transition {
        offset_x: 100.0,
        collapse: true,
        motion: four(),
        ..fade(0.0)
    };
    let spec = view(NodeKind::Box).size(20.0, 40.0);
    let new = world.add_to(outside, spec.enter(slides.clone()).exit(slides));
    let next = world.add_to(outside, view(NodeKind::Box).size(20.0, 10.0));
    let look = |world: &mut World, after: f64| {
        world.scene.frame(world.now + after, &mut world.host);
        let shown = world.scene.shown(new).expect("it is there");
        (shown.at.x, world.at(next)[1], shown.opacity)
    };
    let same = |(x, y, opacity): (f32, f32, f32), wanted: [f32; 3]| {
        near(x, wanted[0], 0.01);
        near(y, wanted[1], 0.01);
        near(opacity, wanted[2], 0.001);
    };
    same(look(&mut world, 0.0), [100.0, 0.0, 0.0]);
    same(look(&mut world, 50.0), [50.0, 10.0, 1.0 / 16.0]);
    same(look(&mut world, 150.0), [0.0, 30.0, 3.0 / 16.0]);
    same(look(&mut world, 800.0), [0.0, 40.0, 1.0]);
    // It is gone when the last part is over.
    world.now += 1000.0;
    world.scene.remove(new);
    same(look(&mut world, 0.0), [0.0, 40.0, 1.0]);
    same(look(&mut world, 400.0), [100.0, 0.0, 0.5]);
    world.scene.frame(world.now + 800.0, &mut world.host);
    assert_eq!(world.scene.shown(new), None);
}

/// Parts with the same motion are one: what repeats starts over in all of them at once.
#[test]
fn parts_with_one_motion_stay_together() {
    let mut world = World::new(200.0, 200.0);
    let bouncy = super::spring(300.0, 5.0);
    let swings = Transition {
        offset_x: 40.0,
        opacity: 0.5,
        repeats: Repeat::Forever,
        ..way(bouncy)
    };
    let node = world.add(view(NodeKind::Box).size(10.0, 10.0).enter(swings));
    world.frame();
    let start = world.now;
    for step in 0..400 {
        world
            .scene
            .frame(start + f64::from(step) * 13.0, &mut world.host);
        let shown = world.scene.shown(node).expect("it is there");
        // Both have the same part of their way behind them, as long as the opacity isn't cut off.
        if shown.opacity < 1.0 {
            near(shown.at.x / 40.0, (1.0 - shown.opacity) / 0.5, 0.001);
        }
    }
}

#[test]
fn steps_ask_for_a_frame_each() {
    let mut world = World::new(200.0, 200.0);
    let steps = Motion::Steps {
        count: 4,
        duration: 800.0,
        delay: 100.0,
    };
    let spec = view(NodeKind::Box)
        .size(10.0, 10.0)
        .slot(PropId::OffsetX, 0);
    let node = world.add(spec.animate(steps));
    world.set(node, 0, Value::F32(0.0));
    world.frame();
    world.set(node, 0, Value::F32(40.0));
    let start = world.now + 16.0;
    let mut now = start;
    let mut seen = Vec::new();
    loop {
        let frame = world.scene.frame(now, &mut world.host);
        seen.push((now - start, world.at(node)[0]));
        let Some(next) = frame.next else { break };
        now = next.max(now);
        assert!(seen.len() < 20, "{seen:?}");
    }
    seen.dedup_by_key(|(_, x)| *x);
    let wanted = [
        (0.0, 0.0),
        (300.0, 10.0),
        (500.0, 20.0),
        (700.0, 30.0),
        (900.0, 40.0),
    ];
    assert_eq!(seen.len(), wanted.len(), "{seen:?}");
    for ((at, x), (wanted_at, wanted_x)) in seen.into_iter().zip(wanted) {
        assert!(
            (at - wanted_at).abs() < 0.001 && x == wanted_x,
            "{x} at {at}"
        );
    }
}
