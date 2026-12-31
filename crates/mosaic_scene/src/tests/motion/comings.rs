//! `enter`, `exit` and what repeats.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Repeat};

use super::super::{Spec, World, block, column, px, row, string, text, view};
use super::{BLUE, GREEN, RED, boxes, fade, linear, near, spring, way};
use crate::{NodeId, Transition, Value};

/// Three lines, the second with transitions.
fn lines(world: &mut World, second: Spec) -> [NodeId; 4] {
    let node = world.add(column().with([block(50.0, 20.0, RED), second, block(50.0, 20.0, RED)]));
    let [first, second, third] = [0, 1, 2].map(|n| world.child(node, n));
    [node, first, second, third]
}

#[test]
fn coming() {
    let mut world = World::new(200.0, 100.0);
    let comes = || block(50.0, 20.0, BLUE).enter(fade(160.0));
    // Nothing comes in the first picture.
    let node = world.add(column().with([comes()]));
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(world.child(node, 0)), 1.0);
    let new = world.add_to(node, comes());
    for step in 0..=10 {
        world.check();
        near(world.opacity(new), step as f32 / 10.0, 1e-5);
        // Its place is its own from the start.
        assert_eq!(world.at(new), [0.0, 20.0, 50.0, 20.0]);
    }
    assert!(world.scene.is_at_rest());
}

#[test]
fn coming_with_others() {
    let mut world = World::new(200.0, 100.0);
    let with_parent = Transition {
        with_parent: true,
        ..fade(160.0)
    };
    // The first picture is no exception for this.
    let first = world.add(block(10.0, 10.0, RED).enter(with_parent.clone()));
    world.check();
    assert_eq!(world.opacity(first), 0.0);
    world.rest();
    let new = world.add(column().enter(fade(160.0)).with([
        block(10.0, 10.0, RED).enter(fade(160.0)),
        row().with([block(10.0, 10.0, RED).enter(with_parent)]),
    ]));
    let plain = world.child(new, 0);
    let inner = world.child(world.child(new, 1), 0);
    world.check();
    world.check();
    near(world.opacity(new), 0.1, 1e-5);
    assert_eq!(world.opacity(plain), 1.0);
    near(world.opacity(inner), 0.1, 1e-5);
}

#[test]
fn leaving() {
    let mut world = World::new(200.0, 100.0);
    let goes = block(50.0, 20.0, BLUE)
        .on(EventId::Click)
        .exit(Transition {
            offset_x: 100.0,
            ..fade(160.0)
        })
        .with([text("x")]);
    let [node, first, second, third] = lines(&mut world, goes);
    world.check();
    world.point_at(5.0, 25.0);
    world.check();
    assert!(world.scene.is(second, Interaction::Hovered));
    let count = world.scene.node_count();
    let inner = world.child(second, 0);
    world.scene.remove(second);
    assert!(!world.scene.is_alive(second) && !world.scene.is_alive(inner));
    assert_eq!(world.scene.children(node).count(), 2);
    for step in 0..10 {
        world.check();
        near(world.opacity(second), 1.0 - step as f32 / 10.0, 1e-5);
        // Still where it was before the others moved up.
        boxes(
            world.seen(second),
            [step as f32 * 10.0, 20.0, 50.0, 20.0],
            1e-3,
        );
        assert_eq!(world.at(third), [0.0, 20.0, 50.0, 20.0]);
        assert_eq!(world.at(node)[3], 40.0);
        assert!(world.scene.is(third, Interaction::Hovered));
        assert_eq!(world.scene.node_count(), count);
    }
    // The third is in front of it.
    assert_eq!(world.pixels.get(40, 25).to_ne_bytes(), [255, 0, 0, 255]);
    // Others can come and go meanwhile.
    let new = block(50.0, 20.0, BLUE).build(&mut world.scene);
    world.scene.insert(node, new, Some(first));
    assert_eq!(world.check().next, None);
    assert_eq!(world.scene.node_count(), count - 1);
    assert!(world.scene.nodes.find_any(second).is_none());
    assert_eq!(world.at(third), [0.0, 40.0, 50.0, 20.0]);
}

/// What goes keeps no ring, also not around a part of a text, and a drawing stays although nobody draws it again.
#[test]
fn leaving_without_the_focus() {
    let mut world = World::new(200.0, 100.0);
    let slow = Transition {
        offset_x: 1.0,
        ..way(linear(16000.0))
    };
    let link = view(NodeKind::Span)
        .p(PropId::Text, string("link"))
        .p(PropId::Href, string("/there"));
    let ring = Value::Color(0x3b5b_fdff);
    let words = text("").p(PropId::FocusRing, ring).with([link]);
    let drawing = view(NodeKind::Canvas).size(40.0, 20.0);
    world.host.draw = Some(Box::new(|_, canvas, size| {
        let all = crate::Rect::new(0.0, 0.0, size.width, size.height);
        canvas.fill_rect(all, &crate::Paint::Solid(BLUE), 0.0);
    }));
    let node = world.add(
        column()
            .pad(10.0)
            .with([words.exit(slow.clone()), drawing.exit(slow)]),
    );
    let link = world.child(world.child(node, 0), 0);
    let drawing = world.child(node, 1);
    world.check();
    world.scene.focus(Some(link), true);
    world.check();
    let before = world.pixels.clone();
    world.scene.remove(world.child(node, 0));
    world.check();
    assert!(before != world.pixels);
    world.scene.remove(drawing);
    world.check();
    world.scene.fonts_changed();
    world.check();
}

/// Out by its own width, which is the one of the moment.
#[test]
fn leaving_by_its_own_size() {
    let mut world = World::new(200.0, 100.0);
    let goes = block(50.0, 20.0, BLUE)
        .slot(PropId::Width, 0)
        .exit(Transition {
            offset_x: 10.0,
            offset_x_part: 1.0,
            offset_y_part: -1.0,
            ..way(linear(160.0))
        });
    let node = world.add(column().with([goes]));
    let goes = world.child(node, 0);
    world.set(goes, 0, px(80.0));
    world.check();
    world.scene.remove(goes);
    for step in 0..10 {
        world.check();
        let part = step as f32 / 10.0;
        boxes(
            world.seen(goes),
            [part * 90.0, part * -20.0, 80.0, 20.0],
            1e-3,
        );
    }
    world.rest();
    assert_eq!(world.scene.node_count(), 2);
}

/// What is in it moves with it when it grows, although neither has a place that changed.
#[test]
fn growing_while_moved_by_a_part() {
    let mut world = World::new(200.0, 100.0);
    let moved = column()
        .slot(PropId::Width, 0)
        .f(PropId::OffsetXPart, 0.5)
        .with([block(10.0, 10.0, RED)]);
    let node = world.add(column().with([moved]));
    let moved = world.child(node, 0);
    let inner = world.child(moved, 0);
    world.set(moved, 0, px(40.0));
    world.check();
    assert_eq!(world.at(inner), [20.0, 0.0, 10.0, 10.0]);
    world.set(moved, 0, px(100.0));
    world.check();
    assert_eq!(world.at(inner), [50.0, 0.0, 10.0, 10.0]);
}

#[test]
fn folding_up() {
    let mut world = World::new(200.0, 200.0);
    let folds = |duration| Transition {
        collapse: true,
        ..way(linear(duration))
    };
    let node = world.add(
        column()
            .f(PropId::Gap, 10.0)
            .with([block(50.0, 20.0, RED), block(50.0, 20.0, RED)]),
    );
    let last = world.child(node, 1);
    world.check();
    let new = column()
        .fill(BLUE)
        .enter(folds(160.0))
        .exit(folds(320.0))
        .with([block(80.0, 40.0, GREEN)]);
    let new = new.build(&mut world.scene);
    world.scene.insert(node, new, Some(last));
    for step in 0..=10 {
        world.check();
        let part = step as f32 / 10.0;
        near(world.at(last)[1], 30.0 + 50.0 * part, 1e-3);
        let [_, y, width, height] = world.at(new);
        near(y, 20.0 + 10.0 * part, 1e-3);
        assert_eq!(width, 200.0);
        near(height, 40.0 * part, 1e-3);
        // What is inside has its full size, and is cut.
        assert_eq!(world.at(world.child(new, 0))[3], 40.0);
    }
    assert!(world.scene.is_at_rest());
    assert_eq!(world.at(new), [0.0, 30.0, 200.0, 40.0]);
    world.scene.remove(new);
    for step in 0..20 {
        world.check();
        near(world.at(last)[1], 80.0 - 50.0 * step as f32 / 20.0, 1e-3);
    }
    assert_eq!(world.check().next, None);
    assert_eq!(world.at(last)[1], 30.0);
}

#[test]
fn folding_in_a_row() {
    for rtl in [false, true] {
        let mut world = World::new(200.0, 100.0);
        world.scene.set_rtl(rtl);
        let folds = Transition {
            collapse: true,
            ..way(linear(160.0))
        };
        let node = world.add(row().wide().with([block(20.0, 20.0, RED)]));
        world.check();
        let new = world.add_to(
            node,
            row()
                .enter(folds.clone())
                .exit(folds)
                .with([text("Some words"), block(30.0, 20.0, BLUE)]),
        );
        let next = world.add_to(node, block(20.0, 20.0, RED));
        world.check();
        let full = world.node(new).cache.full_size();
        assert!(full.width > 60.0 && full.height >= 20.0);
        for step in 0..=10 {
            let shown = full.width * step as f32 / 10.0;
            let start = 20.0 + shown;
            let x = if rtl { 200.0 - start - 20.0 } else { start };
            near(world.at(next)[0], x, 1e-2);
            near(world.at(new)[2], shown, 1e-2);
            // The start of the content stays where it is.
            let words = world.at(world.child(new, 0));
            let edge = if rtl { words[0] + words[2] } else { words[0] };
            near(edge, if rtl { 180.0 } else { 20.0 }, 1e-2);
            world.check();
        }
        world.scene.remove(new);
        world.rest();
        near(world.at(next)[0], if rtl { 160.0 } else { 20.0 }, 1e-3);
    }
}

/// A view goes without its own `exit` when what is around it goes.
#[test]
fn leaving_with_others() {
    let mut world = World::new(200.0, 100.0);
    let with_parent = |duration| Transition {
        with_parent: true,
        ..fade(duration)
    };
    let inner = column().with([
        block(10.0, 10.0, RED).exit(fade(500.0)),
        row().with([block(10.0, 10.0, RED).exit(with_parent(320.0))]),
    ]);
    // It has none itself, but something in it wants to be seen leaving.
    let [_, _, second, third] = lines(&mut world, inner.clone());
    world.check();
    let plain = world.child(second, 0);
    let deep = world.child(world.child(second, 1), 0);
    world.scene.remove(second);
    world.check();
    for step in 1..20 {
        world.check();
        assert_eq!(world.opacity(second), 1.0);
        assert_eq!(world.opacity(plain), 1.0);
        near(world.opacity(deep), 1.0 - step as f32 / 20.0, 1e-5);
        assert_eq!(world.at(third)[1], 20.0);
    }
    assert_eq!(world.check().next, None);
    assert!(world.scene.nodes.find_any(second).is_none());
    // The longest decides, and with its own, too.
    let [_, _, second, _] = lines(&mut world, inner.exit(fade(160.0)));
    world.check();
    let deep = world.child(world.child(second, 1), 0);
    world.scene.remove(second);
    for _ in 0..16 {
        world.check();
    }
    assert_eq!(world.opacity(second), 0.0);
    near(world.opacity(deep), 0.25, 1e-5);
    world.rest();
    // Without any that counts, it is gone at once.
    let [_, _, second, _] = lines(
        &mut world,
        column().with([block(10.0, 10.0, RED).exit(fade(500.0))]),
    );
    world.check();
    world.scene.remove(second);
    assert!(world.scene.nodes.find_any(second).is_none());
    assert_eq!(world.check().next, None);
}

#[test]
fn what_is_around_goes_later() {
    for order in 0..3 {
        let mut world = World::new(200.0, 100.0);
        let [node, _, second, _] = lines(&mut world, block(50.0, 20.0, BLUE).exit(fade(160.0)));
        world.check();
        match order {
            // Parents first, then what is inside: that is gone already.
            0 => {
                world.scene.remove(node);
                world.scene.remove(second);
            }
            1 => {
                world.scene.remove(second);
                world.scene.remove(node);
            }
            _ => {
                world.scene.remove(second);
                world.check();
                world.scene.remove(node);
            }
        }
        assert_eq!(world.check().next, None);
        assert_eq!(world.scene.node_count(), 1);
    }
    // With its own `exit`, what is inside goes with it as it is, and doesn't start its own.
    let mut world = World::new(200.0, 100.0);
    let inner = block(50.0, 20.0, BLUE).exit(fade(160.0));
    let node = world.add(column().exit(fade(320.0)).with([inner.clone(), inner]));
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    world.check();
    world.scene.remove(first);
    world.check();
    world.check();
    world.scene.remove(second);
    world.scene.remove(node);
    world.check();
    near(world.opacity(first), 0.8, 1e-5);
    assert_eq!(world.opacity(second), 1.0);
    world.rest();
    assert_eq!(world.scene.node_count(), 1);
}

#[test]
fn leaving_while_still_coming() {
    let mut world = World::new(200.0, 100.0);
    let slides = Transition {
        offset_y: 100.0,
        ..fade(160.0)
    };
    let node = world.add(column());
    world.check();
    let new = world.add_to(
        node,
        block(50.0, 20.0, BLUE).enter(slides).exit(fade(160.0)),
    );
    for _ in 0..5 {
        world.check();
    }
    world.scene.remove(new);
    world.check();
    near(world.opacity(new), 0.5, 1e-5);
    boxes(world.seen(new), [0.0, 50.0, 50.0, 20.0], 1e-3);
    world.check();
    near(world.opacity(new), 0.45, 1e-5);
    // `exit` has no offset, so it comes back from there on the way out.
    boxes(world.seen(new), [0.0, 45.0, 50.0, 20.0], 1e-3);
    world.rest();
    // One that nobody saw goes without being seen.
    let new = world.add_to(node, block(50.0, 20.0, BLUE).exit(fade(160.0)));
    world.scene.remove(new);
    assert!(world.scene.nodes.find_any(new).is_none());
    assert_eq!(world.check().next, None);
}

/// A view that comes again before it is gone goes on from there, as fast as it was.
#[test]
fn turning_around() {
    let mut world = World::new(200.0, 100.0);
    let slides = Transition {
        offset_x: 80.0,
        ..way(spring(100.0, 20.0))
    };
    let both = block(50.0, 20.0, BLUE)
        .enter(slides.clone())
        .exit(slides.clone());
    let node = world.add(column());
    world.check();
    let old = world.add_to(node, both.clone());
    world.check();
    world.rest();
    world.scene.remove(old);
    for _ in 0..8 {
        world.check();
    }
    let x = |world: &World, node| world.seen(node)[0];
    let before = x(&world, old);
    world.check();
    let speed = x(&world, old) - before;
    let before = x(&world, old);
    assert!(speed > 1.0 && before > 10.0);
    let new = world.add_to(node, both.clone());
    assert!(world.scene.continue_from(new, old));
    assert!(world.scene.nodes.find_any(old).is_none());
    world.check();
    near(x(&world, new), before, 1e-3);
    world.check();
    // It moves on in the same direction first.
    let on = x(&world, new) - before;
    assert!(on > 0.3 * speed, "{on} after {speed}");
    world.rest();
    assert_eq!(world.at(new)[0], 0.0);
    // Before it is in the tree, and without `enter`: then it goes back the way it went.
    world.scene.remove(new);
    for _ in 0..5 {
        world.check();
    }
    let before = x(&world, new);
    let last = block(50.0, 20.0, BLUE).build(&mut world.scene);
    assert!(world.scene.continue_from(last, new));
    world.scene.insert(node, last, None);
    world.check();
    near(x(&world, last), before, 1e-3);
    assert!(world.check().next.is_some());
    world.rest();
    assert_eq!(world.at(last)[0], 0.0);
    // Nobody is leaving.
    assert!(!world.scene.continue_from(last, new));
    assert!(!world.scene.continue_from(last, node));
    // Removed and made again in the same turn: nothing happens.
    let old = world.add_to(node, both.clone());
    world.rest();
    world.scene.remove(old);
    let new = world.add_to(node, both);
    assert!(world.scene.continue_from(new, old));
    assert_eq!(world.check().next, None);
    assert_eq!(world.seen(new)[0], 0.0);
}

#[test]
fn moving_forever() {
    let mut world = World::new(200.0, 100.0);
    let turns = Transition {
        rotate: 180.0,
        repeats: Repeat::Forever,
        ..way(linear(160.0))
    };
    let swings = Transition {
        offset_y: 40.0,
        repeats: Repeat::BackAndForth,
        delay: 80.0,
        ..way(linear(160.0))
    };
    let node = world.add(column().with([
        block(10.0, 10.0, RED).enter(turns),
        block(10.0, 10.0, BLUE).enter(swings),
    ]));
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    world.check();
    let start = world.now;
    let turn = |world: &World| world.node(first).extra().map_or(0.0, |extra| extra.rotate);
    let down = |world: &World| {
        world
            .node(second)
            .extra()
            .map_or(0.0, |extra| extra.offset.y)
    };
    near(turn(&world), 180.0, 0.0);
    for _ in 0..100 {
        world.now += 7.0;
        world.allowed = 1;
        assert!(world.check().next.is_some());
        let t = (world.now - start) as f32;
        near(turn(&world), 180.0 * (1.0 - t % 160.0 / 160.0), 0.01);
        let t = (t - 80.0).max(0.0) % 320.0;
        let part = if t < 160.0 {
            t / 160.0
        } else {
            2.0 - t / 160.0
        };
        near(down(&world), 40.0 * (1.0 - part), 0.01);
    }
    // It goes on for as long as the view is there, and leaves from where it is.
    world.scene.remove(first);
    world.scene.remove(second);
    assert_eq!(world.check().next, None);
    assert!(world.scene.is_at_rest());
}

#[test]
fn what_nobody_sees_asks_for_nothing() {
    let mut world = World::new(200.0, 100.0);
    let turns = Transition {
        rotate: 360.0,
        repeats: Repeat::Forever,
        ..way(linear(1000.0))
    };
    let list = column().with([
        block(100.0, 300.0, BLUE),
        block(20.0, 20.0, RED).enter(turns),
        block(100.0, 300.0, BLUE),
    ]);
    let scroll = world.add(view(NodeKind::Scroll).size(100.0, 100.0).with([list]));
    assert_eq!(world.step(), None);
    let ix = world.scene.nodes.find(scroll).expect("there");
    world.allowed = 1;
    let to = crate::Point::new(0.0, 250.0);
    world.scene.set_offset(ix, to);
    assert!(world.step().is_some());
    world.scene.set_offset(ix, crate::Point::new(0.0, 500.0));
    assert_eq!(world.step(), None);
    world.scene.set_offset(ix, to);
    assert!(world.step().is_some());
    world.scene.set_reduced_motion(true);
    assert_eq!(world.step(), None);
    world.scene.set_reduced_motion(false);
    assert!(world.step().is_some());
}

#[test]
fn delays_add_up() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(column());
    world.check();
    let late = Transition {
        motion: crate::Motion::Curve {
            duration: 100.0,
            points: [0.0, 0.0, 1.0, 1.0],
            delay: 50.0,
        }
        .into(),
        delay: 30.0,
        ..fade(0.0)
    };
    let new = world.add_to(node, block(50.0, 20.0, BLUE).enter(late.clone()).exit(late));
    let frame = world.check();
    let start = world.now + 80.0;
    assert_eq!(frame.next, Some(start));
    assert_eq!(world.opacity(new), 0.0);
    world.now = start + 34.0;
    world.check();
    near(world.opacity(new), 0.5, 1e-5);
    world.rest();
    world.scene.remove(new);
    let frame = world.check();
    assert_eq!(frame.next, Some(world.now + 80.0));
    assert_eq!(world.opacity(new), 1.0);
    world.rest();
}

#[test]
fn less_motion() {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_reduced_motion(true);
    let node = world.add(column());
    world.check();
    let much = Transition {
        offset_x: 100.0,
        scale: 0.5,
        collapse: true,
        ..fade(160.0)
    };
    let new = world.add_to(node, block(50.0, 20.0, BLUE).enter(much.clone()).exit(much));
    world.check();
    world.check();
    near(world.opacity(new), 0.1, 1e-5);
    assert_eq!(world.at(new), [0.0, 0.0, 50.0, 20.0]);
    world.rest();
    world.scene.remove(new);
    world.check();
    world.check();
    near(world.opacity(new), 0.9, 1e-5);
    assert_eq!(world.seen(new), [0.0, 0.0, 50.0, 20.0]);
    assert_eq!(world.at(node)[3], 0.0);
    world.rest();
    // Without opacity, nothing is left of it.
    let slides = Transition {
        offset_x: 100.0,
        ..way(linear(160.0))
    };
    let new = world.add_to(
        node,
        block(50.0, 20.0, BLUE).enter(slides.clone()).exit(slides),
    );
    assert_eq!(world.check().next, None);
    world.scene.remove(new);
    assert_eq!(world.check().next, None);
}

#[test]
fn no_waiting_in_tests() {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_still(true);
    let node = world.add(column());
    world.check();
    let turns = Transition {
        rotate: 90.0,
        opacity: 0.5,
        repeats: Repeat::Forever,
        ..way(linear(160.0))
    };
    let new = world.add_to(
        node,
        block(50.0, 20.0, BLUE).enter(fade(160.0)).exit(fade(160.0)),
    );
    let forever = world.add_to(node, block(50.0, 20.0, BLUE).enter(turns));
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(new), 1.0);
    // At its start, always.
    assert_eq!(world.opacity(forever), 0.5);
    world.now += 1234.0;
    world.check();
    assert_eq!(world.opacity(forever), 0.5);
    world.scene.remove(new);
    assert!(world.scene.nodes.find_any(new).is_none());
}

/// Moving a view into another place with `insert` isn't coming.
#[test]
fn moving_a_view_is_not_coming() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(row().with([
        column().with([block(50.0, 20.0, BLUE).enter(fade(160.0)).exit(fade(160.0))]),
        column(),
    ]));
    let [from, to] = [0, 1].map(|n| world.child(node, n));
    let moved = world.child(from, 0);
    world.check();
    world.scene.insert(to, moved, None);
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(moved), 1.0);
}

#[test]
fn toward_the_end() {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_rtl(true);
    let node = world.add(column().wide());
    world.check();
    let slides = Transition {
        offset_x: 100.0,
        ..way(linear(160.0))
    };
    let new = world.add_to(node, block(50.0, 20.0, BLUE).enter(slides));
    world.check();
    let x = world.scene.nodes[world.scene.nodes.find(new).expect("there")]
        .rect()
        .x;
    near(world.seen(new)[0], x - 100.0, 1e-3);
}
