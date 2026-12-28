//! `animate`: changes of a view's own values.

use std::rc::Rc;

use mosaic_abi::{Extent, Interaction, NodeKind, PropId};

use super::super::{World, block, column, px, row, text, view};
use super::{BLUE, RED, boxes, linear, motion, near, spring};
use crate::test_util::Random;
use crate::{Cond, Motion, Paint, ShadowLayer, Stop, Value};

#[test]
fn a_change_takes_its_time() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::Opacity, 0)
            .animate(linear(160.0)),
    );
    // The first value isn't a change.
    world.set(node, 0, Value::F32(0.5));
    assert_eq!(world.check().next, None);
    near(world.opacity(node), 0.5, 0.0);
    world.set(node, 0, Value::F32(1.0));
    let start = world.now + 16.0;
    for step in 0..10 {
        let frame = world.check();
        assert_eq!(world.now, start + f64::from(step) * 16.0);
        near(world.opacity(node), 0.5 + step as f32 * 0.05, 1e-6);
        assert_eq!(frame.next, Some(world.now), "at {step}");
    }
    // The last picture is that of the end, and then it is over.
    let frame = world.check();
    assert_eq!(world.opacity(node), 1.0);
    assert_eq!(frame.next, None);
    assert!(world.scene.is_at_rest());
    assert!(world.check().damage.is_empty());
    // The program sees only where it goes.
    world.set(node, 0, Value::F32(0.0));
    world.check();
    assert_eq!(world.scene.prop(node, PropId::Opacity), Value::F32(0.0));
}

#[test]
fn waiting_asks_for_no_frames() {
    let mut world = World::new(200.0, 100.0);
    let delayed = Motion::Curve {
        duration: 100.0,
        points: [0.0, 0.0, 1.0, 1.0],
        delay: 300.0,
    };
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::Opacity, 0)
            .animate(delayed),
    );
    world.check();
    world.set(node, 0, Value::F32(0.0));
    let frame = world.check();
    let start = world.now + 300.0;
    assert_eq!(frame.next, Some(start));
    assert!(frame.damage.is_empty());
    world.now = start - 16.0;
    assert_eq!(world.check().next, Some(start));
    assert_eq!(world.opacity(node), 1.0);
    world.now = start + 34.0;
    world.check();
    near(world.opacity(node), 0.5, 1e-6);
    // Frames that come late or never change nothing about where it is.
    world.now = start + 1000.0;
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(node), 0.0);
}

/// Values that are only painted cause no layout, and nothing else is painted for them.
#[test]
fn painting_only() {
    let mut world = World::new(400.0, 300.0);
    let moving = block(40.0, 40.0, RED)
        .slot(PropId::OffsetX, 0)
        .slot(PropId::Opacity, 1)
        .slot(PropId::Scale, 2)
        .slot(PropId::Background, 3)
        .animate(spring(200.0, 20.0));
    let custom = view(NodeKind::Custom).with([block(10.0, 10.0, BLUE)]);
    let node = world.add(row().with([moving, custom, block(300.0, 300.0, BLUE).watch()]));
    let node = world.child(node, 0);
    world.check();
    for (slot, to) in [
        (0, Value::F32(30.0)),
        (1, Value::F32(0.5)),
        (2, Value::F32(1.5)),
        (3, Value::Color(BLUE)),
    ] {
        world.set(node, slot, to);
        world.check();
        world.host.take();
        let arranged = world.host.arranged;
        for _ in 0..10 {
            // The same steps as `frame`, up to layout.
            let now = world.now + 16.0;
            world.scene.now = now;
            crate::motion::advance(&mut world.scene, now);
            world.scene.update_styles();
            assert!(world.scene.relayout.is_empty(), "slot {slot}");
            let frame = world.check();
            assert!(!frame.damage.is_empty(), "slot {slot}");
            for area in frame.damage {
                // Its line is 300 px high, with this in the middle.
                let within = area.right <= 100 && area.top >= 110 && area.bottom <= 190;
                assert!(within, "{area:?}");
            }
        }
        assert_eq!(world.host.arranged, arranged);
        let calls = world.host.take();
        let only_mounted = |call: &super::super::Call| *call == super::super::Call::Mounted;
        assert!(calls.iter().all(only_mounted), "{calls:?}");
        world.rest();
    }
}

#[test]
fn neighbors_move_along() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(
        column().with([row().with([
            block(20.0, 20.0, RED)
                .slot(PropId::Width, 0)
                .animate(linear(160.0)),
            block(20.0, 20.0, BLUE),
        ])]),
    );
    let line = world.child(node, 0);
    let [first, second] = [0, 1].map(|n| world.child(line, n));
    world.set(first, 0, px(20.0));
    world.check();
    world.set(first, 0, px(100.0));
    for step in 0..=10 {
        world.check();
        let width = 20.0 + step as f32 * 8.0;
        boxes(world.at(first), [0.0, 0.0, width, 20.0], 1e-3);
        boxes(world.at(second), [width, 0.0, 20.0, 20.0], 1e-3);
    }
    assert!(world.scene.is_at_rest());
}

/// From a size to one that depends on the content, and back.
#[test]
fn sizes_of_different_kinds() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(
        column().with([
            column()
                .slot(PropId::Height, 0)
                .p(PropId::Clip, Value::Bool(true))
                .animate(linear(160.0))
                .with([block(50.0, 80.0, RED)]),
            block(20.0, 20.0, BLUE),
        ]),
    );
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    world.set(first, 0, px(0.0));
    world.check();
    world.set(first, 0, Value::Extent(Extent::Auto));
    for step in 0..=10 {
        world.check();
        near(world.at(second)[1], step as f32 * 8.0, 1e-3);
    }
    assert!(world.scene.is_at_rest());
    // What is inside changes at once.
    let inner = world.child(first, 0);
    world.add_to(first, block(50.0, 40.0, BLUE));
    world.check();
    assert_eq!(world.at(second)[1], 120.0);
    world.set(first, 0, Value::Extent(Extent::Ratio(0.5)));
    world.check();
    world.check();
    // That is half of the 140 px around it.
    near(world.at(second)[1], 115.0, 1e-3);
    // Turns around after a fifth of the way, to a size of the first kind, so it takes a fifth of the time.
    world.set(first, 0, Value::Extent(Extent::Auto));
    for step in 0..=2 {
        world.check();
        near(world.at(second)[1], 110.0 + step as f32 * 5.0, 1e-3);
    }
    assert!(world.scene.is_at_rest());
    assert_eq!(world.at(inner)[3], 80.0);
}

#[test]
fn rules_that_come_and_go() {
    let mut world = World::new(200.0, 100.0);
    let shadow = Value::Shadow(Rc::from([ShadowLayer {
        x: 4.0,
        y: 8.0,
        blur: 10.0,
        spread: 0.0,
        color: 0x0000_0080,
        inset: false,
    }]));
    let node = world.add(block(50.0, 50.0, RED).animate(linear(160.0)).when(
        Cond::Interaction(Interaction::Hovered),
        &[
            (PropId::Shadow, shadow),
            (PropId::OffsetY, Value::F32(10.0)),
            (PropId::RadiusTopStart, Value::F32(20.0)),
            (PropId::Background, Value::Color(BLUE)),
        ],
    ));
    world.check();
    world.point_at(25.0, 30.0);
    for _ in 0..6 {
        world.check();
    }
    let look = world.node(node).look.clone();
    near(look.offset.y, 5.0, 1e-5);
    near(look.radii[0], 10.0, 1e-5);
    let layers = look.shadow.as_ref().expect("a shadow");
    assert_eq!(
        (layers[0].x, layers[0].y, layers[0].color),
        (2.0, 4.0, 0x40)
    );
    assert_eq!(look.background, crate::Fill::Color(0x8000_80ff));
    // Back to what the style says without the rule, which is nothing.
    world.point_at(150.0, 90.0);
    world.rest();
    let look = &world.node(node).look;
    assert_eq!((look.offset.y, look.radii[0]), (0.0, 0.0));
    assert!(look.shadow.is_none());
}

#[test]
fn colors_that_others_inherit() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        column()
            .slot(PropId::Color, 0)
            .animate(linear(160.0))
            .with([
                text("a").animate(linear(160.0)),
                text("b").animate(linear(160.0)).color(BLUE),
                column().with([text("c").animate(spring(100.0, 20.0))]),
            ]),
    );
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    let third = world.child(world.child(node, 2), 0);
    world.set(node, 0, Value::Color(0x0000_00ff));
    world.check();
    world.set(node, 0, Value::Color(0xc800_00ff));
    for step in 0..=10 {
        world.check();
        let color = (step * 20) << 24 | 0xff;
        // Those inside don't come later than what they inherit from.
        for node in [node, first, third] {
            assert_eq!(world.node(node).inherited.color, color, "at {step}");
        }
        assert_eq!(world.node(second).inherited.color, BLUE);
    }
    assert!(world.scene.is_at_rest());
    // Without that, they move by themselves.
    world.scene.set(node, 0, 0, Value::Color(0x0000_00ff));
    world.rest();
}

/// Changes that nothing is between happen at once, and others in the same style don't.
#[test]
fn paints() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 50.0, RED)
            .slot(PropId::Background, 0)
            .animate(linear(160.0)),
    );
    let stops = |colors: &[u32]| -> Vec<Stop> {
        let last = (colors.len() - 1) as f32;
        let stop = |(n, &color)| Stop {
            color,
            at: n as f32 / last,
        };
        colors.iter().enumerate().map(stop).collect()
    };
    let gradient = |angle, colors: &[u32]| {
        Value::Paint(Rc::new(Paint::Linear {
            angle,
            stops: stops(colors),
        }))
    };
    world.set(node, 0, gradient(0.0, &[RED, BLUE]));
    world.check();
    world.set(node, 0, gradient(90.0, &[BLUE, BLUE]));
    for _ in 0..6 {
        world.check();
    }
    let half = gradient(45.0, &[0x8000_80ff, BLUE]);
    let Value::Paint(half) = half else { panic!() };
    assert_eq!(world.node(node).look.background, crate::Fill::Paint(half));
    world.set(node, 0, gradient(90.0, &[RED, BLUE, RED]));
    assert_eq!(world.check().next, None);
    world.set(node, 0, Value::Color(BLUE));
    assert_eq!(world.check().next, None);
    world.set(node, 0, Value::Color(RED));
    assert!(world.check().next.is_some());
}

#[test]
fn a_new_motion_counts_from_the_next_change() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::Opacity, 0)
            .slot(PropId::Animate, 1),
    );
    world.set(node, 1, motion(linear(160.0)));
    world.check();
    world.set(node, 0, Value::F32(0.0));
    world.check();
    world.set(node, 1, motion(linear(1600.0)));
    world.check();
    world.check();
    near(world.opacity(node), 0.8, 1e-5);
    // It gets to 0.7 before it turns around, so it takes 0.3 of the new time.
    world.set(node, 0, Value::F32(1.0));
    world.check();
    world.check();
    near(world.opacity(node), 0.7 + 0.01, 1e-5);
    // Without any motion, it is there at once.
    world.set(node, 1, Value::Unset);
    world.set(node, 0, Value::F32(0.25));
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(node), 0.25);
}

#[test]
fn reduced_motion_only_fades() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::Opacity, 0)
            .slot(PropId::OffsetX, 1)
            .animate(linear(160.0)),
    );
    world.check();
    world.set(node, 0, Value::F32(0.0));
    world.set(node, 1, Value::F32(100.0));
    world.check();
    world.check();
    assert_eq!(world.at(node)[0], 10.0);
    world.scene.set_reduced_motion(true);
    world.check();
    assert_eq!(world.at(node)[0], 100.0);
    near(world.opacity(node), 0.8, 1e-5);
    world.set(node, 1, Value::F32(0.0));
    world.check();
    assert_eq!(world.at(node)[0], 0.0);
    near(world.opacity(node), 0.7, 1e-5);
}

#[test]
fn tests_can_do_without_waiting() {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_still(true);
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::OffsetX, 0)
            .animate(linear(160.0)),
    );
    world.check();
    world.set(node, 0, Value::F32(100.0));
    assert_eq!(world.check().next, None);
    assert_eq!(world.at(node)[0], 100.0);
}

/// Values go on from where they are, and springs also as fast as they are, whenever something else is asked for.
#[test]
fn interruptions() {
    for seed in 0..40 {
        let mut random = Random::new(seed);
        let r = &mut random;
        let mut world = World::new(200.0, 100.0);
        let springs = seed % 2 == 0;
        let by = if springs {
            spring(50.0 + r.below(400) as f32, 5.0 + r.below(40) as f32)
        } else {
            Motion::Curve {
                duration: 100.0 + r.below(300) as f32,
                points: [0.4, 0.0, 0.2, 1.0],
                delay: 0.0,
            }
        };
        let node = world.add(
            view(NodeKind::Box)
                .slot(PropId::OffsetX, 0)
                .slot(PropId::Width, 1)
                .slot(PropId::Background, 2)
                .p(PropId::Height, px(10.0))
                .animate(by),
        );
        let ix = world.scene.nodes.find(node).expect("there");
        world.set(node, 1, px(50.0));
        world.set(node, 2, Value::Color(RED));
        let mut now = 0.0;
        let mut step = |world: &mut World| {
            now += 1.0;
            world.scene.frame(now, &mut world.host);
            let node = &world.scene.nodes[ix];
            let Extent::Px(width) = node.base_layout().width else {
                panic!("not px");
            };
            let crate::Fill::Color(color) = node.look.background else {
                panic!("not a color");
            };
            let [red, _, blue, _] = color.to_be_bytes().map(f32::from);
            [node.look.offset.x, width, red, blue]
        };
        let mut before = step(&mut world);
        let mut speeds = [0.0; 4];
        // The fastest that a curve or spring gets, for changes this large.
        let distances = [200.0, 100.0, 255.0, 255.0];
        for _ in 0..30 {
            if r.below(4) != 0 {
                world.set(node, 0, Value::F32(r.below(200) as f32 - 100.0));
            }
            if r.below(2) == 0 {
                world.set(node, 1, px(20.0 + r.below(80) as f32));
            }
            if r.below(2) == 0 {
                let color = if r.below(2) == 0 { RED } else { BLUE };
                world.set(node, 2, Value::Color(color));
            }
            for _ in 0..1 + r.below(120) {
                let new = step(&mut world);
                for n in 0..4 {
                    let speed = new[n] - before[n];
                    // Colors are whole numbers.
                    let rough = if n >= 2 { 2.0 } else { 0.01 };
                    assert!(
                        speed.abs() <= distances[n] * 0.05 + rough,
                        "seed {seed}: jumps from {} to {}",
                        before[n],
                        new[n]
                    );
                    if springs && n < 2 {
                        // Stiffness 450 moves 200 px by at most 90 px/s more in every ms.
                        let change: f32 = speed - speeds[n];
                        assert!(
                            change.abs() <= distances[n] * 1.5 * 0.0005 + 0.02 + speed.abs() * 0.05,
                            "seed {seed}: speed from {} to {speed} per ms",
                            speeds[n]
                        );
                    }
                    speeds[n] = speed;
                }
                before = new;
            }
        }
    }
}

/// What turns back halfway has less way before it, and takes less time. What goes elsewhere takes all of it.
#[test]
fn turning_back_takes_less_time() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 20.0, RED)
            .slot(PropId::Opacity, 0)
            .animate(linear(160.0)),
    );
    world.set(node, 0, Value::F32(0.0));
    world.check();
    let mut to = |goal: f32, frames: &[f32]| {
        world.set(node, 0, Value::F32(goal));
        for (at, wanted) in frames.iter().enumerate() {
            world.check();
            let shown = world.opacity(node);
            assert!((shown - wanted).abs() < 1e-5, "{shown} at {at} to {goal}");
        }
    };
    to(1.0, &[0.0, 0.1, 0.2, 0.3, 0.4]);
    // It has done half of its way when this frame comes, so there are 80 ms left.
    to(0.0, &[0.5, 0.4, 0.3]);
    // 0.6 of this way is done, and it has half of the usual time: 0.6 * 0.5 + 1 - 0.5 = 0.8 of 160 ms.
    to(1.0, &[0.2, 0.3, 0.4]);
    // Somewhere else, so it takes 160 ms.
    to(0.5, &[0.5, 0.5, 0.5]);
}

/// A spring goes exactly where the formula says, whatever frames come.
#[test]
fn springs_follow_the_formula() {
    let mut world = World::new(200.0, 100.0);
    let (k, c) = (170.0f64, 26.0f64);
    let node = world.add(
        block(10.0, 10.0, RED)
            .slot(PropId::OffsetX, 0)
            .animate(spring(k as f32, c as f32)),
    );
    world.check();
    world.set(node, 0, Value::F32(100.0));
    world.check();
    let start = world.now;
    let (swing, damping) = (k.sqrt(), c / 2.0);
    let fast = (swing * swing - damping * damping).sqrt();
    let at = |t: f64| {
        let left = (-damping * t).exp() * ((fast * t).cos() + damping / fast * (fast * t).sin());
        100.0 * (1.0 - left)
    };
    let mut random = Random::new(3);
    let mut last = 0.0;
    loop {
        world.now += f64::from(random.below(40)) / 3.0 - 10.0;
        let next = world.check().next;
        let t = (world.now - start) / 1000.0;
        let x = world.node(node).look.offset.x;
        if next.is_none() {
            assert_eq!(x, 100.0);
            // It comes to rest when a thousandth of the way is left for good.
            assert!((at(last) - 100.0).abs() < 0.3, "ended at {last}");
            break;
        }
        near(x, at(t) as f32, 1e-3);
        last = t;
    }
    let settled = |t: f64| (at(t) - 100.0).abs() < 0.1;
    let end = (0..10_000)
        .rev()
        .find(|&ms| !settled(f64::from(ms) / 1000.0));
    let end = f64::from(end.expect("it moves")) / 1000.0;
    assert!(last <= end + 0.03, "still moving at {last}, over at {end}");
}
