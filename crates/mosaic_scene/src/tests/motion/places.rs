//! Views that change places, and `shared`.

use mosaic_abi::{NodeKind, PropId};

use super::super::{World, block, column, row, view};
use super::{BLUE, GREEN, RED, boxes, fade, linear, near, spring};
use crate::{NodeId, Point, Value};

fn list(world: &mut World, count: usize) -> (NodeId, Vec<NodeId>) {
    let line = |n: usize| {
        let color = if n.is_multiple_of(2) { RED } else { BLUE };
        block(50.0, 20.0, color).animate(linear(160.0))
    };
    let node = world.add(column().with((0..count).map(line)));
    let lines = world.scene.children(node).collect();
    world.check();
    (node, lines)
}

#[test]
fn others_come_and_go() {
    let mut world = World::new(200.0, 200.0);
    let (node, lines) = list(&mut world, 3);
    let new = block(50.0, 40.0, GREEN).animate(linear(160.0));
    let new = new.build(&mut world.scene);
    world.scene.insert(node, new, Some(lines[1]));
    for step in 0..=10 {
        world.check();
        let y = step as f32 * 4.0;
        assert_eq!(world.at(lines[0])[1], 0.0);
        assert_eq!(world.at(new)[1], 20.0);
        near(world.at(lines[1])[1], 20.0 + y, 1e-3);
        near(world.at(lines[2])[1], 40.0 + y, 1e-3);
        // Layout doesn't take part in that.
        assert_eq!(world.at(node)[3], 100.0);
    }
    assert!(world.scene.is_at_rest());
    world.scene.remove(lines[0]);
    world.check();
    near(world.at(new)[1], 20.0, 1e-3);
    world.rest();
    assert_eq!(world.at(new)[1], 0.0);
}

#[test]
fn another_order() {
    let mut world = World::new(200.0, 200.0);
    let (node, lines) = list(&mut world, 3);
    world.scene.insert(node, lines[0], None);
    let y = |world: &World| [0, 1, 2].map(|n: usize| world.at(lines[n])[1]);
    for step in 0..=5 {
        world.check();
        let part = step as f32 / 10.0;
        let [a, b, c] = y(&world);
        near(a, 40.0 * part, 1e-3);
        near(b, 20.0 - 20.0 * part, 1e-3);
        near(c, 40.0 - 20.0 * part, 1e-3);
    }
    // Back again, from where they are.
    world.scene.insert(node, lines[0], Some(lines[1]));
    world.check();
    for (now, expected) in y(&world).into_iter().zip([24.0, 8.0, 28.0]) {
        near(now, expected, 1e-3);
    }
    world.rest();
    assert_eq!(y(&world), [0.0, 20.0, 40.0]);
}

/// Only the order counts. A neighbor of another size or content moves views at once, or as it moves itself.
#[test]
fn neighbors_that_grow() {
    let mut world = World::new(200.0, 200.0);
    let node = world.add(column().with([
        block(50.0, 20.0, RED).slot(PropId::Height, 0),
        block(50.0, 20.0, BLUE).animate(linear(160.0)),
    ]));
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    world.set(first, 0, super::super::px(20.0));
    world.check();
    world.set(first, 0, super::super::px(60.0));
    assert_eq!(world.check().next, None);
    assert_eq!(world.at(second)[1], 60.0);
}

#[test]
fn springs_go_on_as_fast_as_they_are() {
    let mut world = World::new(200.0, 400.0);
    let node = world.add(column().with([
        block(50.0, 20.0, RED).animate(spring(100.0, 12.0)),
        block(50.0, 100.0, BLUE),
    ]));
    let [first, _] = [0, 1].map(|n| world.child(node, n));
    world.check();
    world.scene.insert(node, first, None);
    let y = |world: &World| world.at(first)[1];
    for _ in 0..12 {
        world.check();
    }
    let before = y(&world);
    world.check();
    let speed = y(&world) - before;
    let before = y(&world) + speed;
    assert!(speed > 2.0);
    let new = block(50.0, 20.0, GREEN).build(&mut world.scene);
    world.scene.insert(node, new, Some(first));
    world.check();
    near(y(&world), before, speed * 0.3);
    let before = y(&world);
    world.check();
    let on = y(&world) - before;
    near(on, speed, speed * 0.4);
    world.rest();
}

/// The box of the new view starts as that of the old one, in another place of the tree.
#[test]
fn from_one_place_to_another() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(
        row().with([
            column()
                .pad(10.0)
                .with([block(40.0, 20.0, RED).shared("card")]),
            column().pad(30.0).with([]),
        ]),
    );
    let [from, to] = [0, 1].map(|n| world.child(node, n));
    let old = world.child(from, 0);
    world.check();
    let start = world.at(old);
    world.scene.remove(old);
    let new = block(80.0, 80.0, BLUE)
        .shared("card")
        .animate(linear(160.0))
        .enter(fade(1000.0))
        .with([block(10.0, 10.0, RED)]);
    let new = world.add_to(to, new);
    world.allowed = 1;
    let mut end = [0.0; 4];
    for step in 0..=10 {
        world.check();
        if step == 0 {
            let rect = world.node(new).rect();
            let around = world.at(to);
            end = [around[0] + rect.x, around[1] + rect.y, 80.0, 80.0];
            assert!(end[0] > 40.0);
        }
        let part = step as f32 / 10.0;
        let between = [0, 1, 2, 3].map(|n: usize| start[n] + (end[n] - start[n]) * part);
        boxes(world.seen(new), between, 0.01);
        // What is in it is stretched with it.
        let inner = world.seen(world.child(new, 0));
        near(inner[2], 10.0 * between[2] / 80.0, 0.01);
        assert_eq!(world.opacity(new), 1.0);
    }
    assert!(world.scene.is_at_rest());
}

/// Around other movements, scrolls and turns, and again before it is over.
#[test]
fn from_anywhere() {
    let mut world = World::new(300.0, 300.0);
    let shared = || {
        block(40.0, 20.0, RED)
            .shared("card")
            .f(PropId::Rotate, 0.0)
            .exit(fade(160.0))
    };
    let scroll = view(NodeKind::Scroll)
        .size(100.0, 100.0)
        .with([column().with([
            block(100.0, 90.0, GREEN),
            column().with([shared()]),
            block(100.0, 200.0, GREEN),
        ])]);
    let node = world.add(row().with([
        scroll,
        column().f(PropId::Scale, 0.5).pad(20.0),
        column().f(PropId::OffsetY, 50.0).pad(20.0),
    ]));
    let [scroll, small, low] = [0, 1, 2].map(|n| world.child(node, n));
    world.check();
    world.scene.scroll_to(scroll, Point::new(0.0, 70.0));
    world.check();
    let first = world.child(world.child(world.child(scroll, 0), 1), 0);
    let mut start = world.at(first);
    assert_eq!(start[1], 20.0);
    let mut old = first;
    world.allowed = 1;
    for (around, frames) in [(small, 9), (low, 3), (small, 5), (low, 200)] {
        world.scene.remove(old);
        let new = world.add_to(around, shared());
        world.check();
        boxes(world.seen(new), start, 0.05);
        assert_eq!(world.opacity(new), 1.0);
        assert!(world.scene.nodes.find_any(old).is_none());
        for _ in 0..frames {
            world.check();
        }
        start = world.at(new);
        old = new;
    }
    assert!(world.scene.is_at_rest());
}

/// A view that leaves with its surroundings disappears when another one takes its place. The surroundings stay.
#[test]
fn out_of_what_leaves() {
    let mut world = World::new(300.0, 200.0);
    let page = |x: f32, color| {
        column()
            .f(PropId::PadStart, x)
            .exit(fade(160.0))
            .enter(fade(160.0))
            .with([
                block(40.0, 20.0, color).shared("card"),
                block(40.0, 40.0, GREEN),
            ])
    };
    let old = world.add(page(0.0, RED));
    world.check();
    let old_card = world.child(old, 0);
    world.scene.remove(old);
    let new = world.add(page(100.0, BLUE));
    let new_card = world.child(new, 0);
    world.allowed = 1;
    world.check();
    boxes(world.seen(new_card), [0.0, 0.0, 40.0, 20.0], 0.01);
    assert_eq!(world.opacity(old_card), 0.0);
    world.check();
    near(world.opacity(old), 0.9, 1e-5);
    world.rest();
    boxes(world.at(new_card), [100.0, 0.0, 40.0, 20.0], 0.0);
}

#[test]
fn names_that_link_nothing() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(row().with([
        block(40.0, 20.0, RED).shared(""),
        block(40.0, 20.0, RED).shared("a"),
        block(40.0, 20.0, RED).shared("b"),
    ]));
    let all: Vec<NodeId> = world.scene.children(node).collect();
    world.check();
    for &old in &all {
        world.scene.remove(old);
    }
    let new = ["", "c"].map(|name| world.add(block(40.0, 20.0, BLUE).shared(name)));
    assert_eq!(world.check().next, None);
    // Not in the same frame.
    let b = world.add(block(40.0, 20.0, BLUE).shared("b"));
    assert_eq!(world.check().next, None);
    let _ = (new, b);
    // Less motion links nothing, but leaves out `enter`, too.
    world.scene.set_reduced_motion(true);
    world.scene.remove(b);
    let b = world.add(block(40.0, 20.0, BLUE).shared("b").enter(fade(160.0)));
    assert_eq!(world.check().next, None);
    assert_eq!(world.opacity(b), 1.0);
}

/// Of several with one name, the last that went and the first that came belong together.
#[test]
fn several_with_one_name() {
    let mut world = World::new(300.0, 200.0);
    let shared = || block(40.0, 20.0, RED).shared("a");
    let old = [(); 2].map(|()| world.add(column().f(PropId::PadStart, 7.0).with([shared()])));
    let cards = old.map(|node| world.child(node, 0));
    world.check();
    let from = world.at(cards[1]);
    for node in old {
        world.scene.remove(node);
    }
    let new = [(); 2].map(|()| world.add(shared()));
    world.allowed = 1;
    world.check();
    boxes(world.seen(new[0]), from, 0.01);
    boxes(world.seen(new[1]), [40.0, 0.0, 40.0, 20.0], 60.0);
    assert!(
        world.scene.nodes[world.scene.nodes.find(new[1]).expect("there")]
            .extra()
            .is_none()
    );
    world.rest();
}

#[test]
fn their_own_motion() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(row().pad(20.0).with([block(40.0, 20.0, RED).shared("a")]));
    let old = world.child(node, 0);
    world.scene.set_settle_motion(linear(320.0));
    world.check();
    world.scene.remove(old);
    let new = world.add(
        block(40.0, 20.0, RED)
            .shared("a")
            .p(PropId::Z, Value::I32(1)),
    );
    world.allowed = 1;
    let took = world.rest();
    assert_eq!(took, 16.0 * 21.0);
    assert!(world.scene.is_alive(new));
}
