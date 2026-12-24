//! What the rest of the scene offers to `motion.rs`, used here the way it will.

use mosaic_abi::{Interaction, NodeKind, PropId};

use super::{World, block, column, row, text, view};
use crate::node::{Extra, Flags};
use crate::{NodeId, Point, Value};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;

fn index(world: &World, node: NodeId) -> u32 {
    world.scene.nodes.find(node).expect("it is gone")
}

fn painted(world: &World, x: i32, y: i32) -> [u8; 4] {
    world.pixels.get(x, y).to_ne_bytes()
}

/// A view that leaves takes up no room, but is painted where it was, among its siblings.
#[test]
fn leaving() {
    let mut world = World::new(200.0, 100.0);
    let lines = [RED, BLUE, RED].map(|color| block(50.0, 20.0, color).with([text("x")]));
    let node = world.add(column().with(lines));
    let [first, second, third] = [0, 1, 2].map(|n| world.child(node, n));
    world.check();
    world.point_at(5.0, 25.0);
    assert!(world.scene.is(second, Interaction::Hovered));
    let (ix, parent) = (index(&world, second), index(&world, node));
    let scene = &mut world.scene;
    scene.nodes[ix].set(Flags::LEAVING);
    scene.nodes[parent].set(Flags::LIST_CHANGED);
    scene.mark_layout(parent, false);
    world.check();
    assert_eq!(world.at(third), [0.0, 20.0, 50.0, 20.0]);
    assert_eq!(world.at(node)[3], 40.0);
    // The third is in front of it.
    assert_eq!(painted(&world, 40, 25), [255, 0, 0, 255]);
    assert!(world.scene.is(third, Interaction::Hovered));
    // It moves away to the side, without any layout.
    for step in 1..=4 {
        let extra = Extra {
            offset: Point::new(step as f32 * 20.0, 0.0),
            opacity: 1.0 - step as f32 * 0.2,
            ..Extra::default()
        };
        world.scene.set_extra(ix, Some(extra));
        world.check();
        assert_eq!(world.at(third), [0.0, 20.0, 50.0, 20.0]);
    }
    assert_ne!(painted(&world, 120, 25), [255; 4]);
    // Others can still come and go.
    let new = world.add_to(node, block(50.0, 20.0, BLUE));
    world.scene.insert(node, new, Some(first));
    world.check();
    world.scene.remove_now(ix);
    world.check();
    assert_eq!(painted(&world, 120, 25), painted(&world, 199, 99));
    assert_eq!(world.scene.children(node).count(), 3);
    assert_eq!(world.at(third), [0.0, 40.0, 50.0, 20.0]);
}

/// Views that fold up take up less and less room.
#[test]
fn folding() {
    let mut world = World::new(200.0, 100.0);
    let lines = [RED, BLUE].map(|color| block(50.0, 20.0, color));
    let node = world.add(column().with(lines));
    let [first, second] = [0, 1].map(|n| world.child(node, n));
    world.check();
    let ix = index(&world, first);
    for (room, y) in [(0.75, 15.0), (0.25, 5.0), (0.0, 0.0), (1.0, 20.0)] {
        let extra = Extra {
            room,
            ..Extra::default()
        };
        world.scene.set_extra(ix, Some(extra));
        world.check();
        assert_eq!(world.at(second)[1], y);
    }
}

#[test]
fn pulling_a_scroll_too_far() {
    let mut world = World::new(200.0, 100.0);
    let lines = [RED, BLUE, RED].map(|color| block(50.0, 50.0, color));
    let scroll = view(NodeKind::Scroll).size(60.0, 100.0).fill(0xff);
    let scroll = world.add(
        row()
            .p(PropId::Clip, Value::Bool(true))
            .with([scroll.with([column().with(lines)])]),
    );
    let scroll = world.child(scroll, 0);
    world.check();
    let ix = index(&world, scroll);
    for pull in [-10.0, -30.0, -5.25, 0.0] {
        world.scene.set_pull(ix, Point::new(0.0, pull));
        world.check();
        let first = world.child(world.child(scroll, 0), 0);
        assert_eq!(world.at(first)[1], (-pull).round());
        // What the program knows of stays where it is.
        assert_eq!(
            world.scene.scroll_state(scroll).map(|s| s.0),
            Some(Point::default())
        );
    }
}
