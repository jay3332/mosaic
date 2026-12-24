//! What the rest of the scene offers to `motion`, used here without it.

use mosaic_abi::{NodeKind, PropId};

use super::{World, block, column, row, view};
use crate::node::Extra;
use crate::{NodeId, Point, Value};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;

fn index(world: &World, node: NodeId) -> u32 {
    world.scene.nodes.find(node).expect("it is gone")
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
