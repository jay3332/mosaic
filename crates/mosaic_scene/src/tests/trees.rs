//! Trees of unusual shapes, and what happens to ids.

use mosaic_abi::{EventId, NodeKind, PropId};

use super::{Spec, World, block, column, row, text, view};
use crate::{NodeId, Point, StyleDef, Value};

const RED: u32 = 0xff00_00ff;

/// One view in another, `depth` times, from the outside in.
fn nest(world: &mut World, depth: usize, spec: impl Fn(usize) -> Spec) -> Vec<NodeId> {
    let mut all = Vec::new();
    let mut parent = world.scene.root();
    for n in 0..depth {
        parent = world.add_to(parent, spec(n));
        all.push(parent);
    }
    all
}

#[test]
fn very_deep() {
    const DEPTH: usize = 10_000;
    let mut world = World::new(200.0, 100.0);
    let nodes = nest(&mut world, DEPTH, |n| {
        let spec = match n % 7 {
            0 => row(),
            1 => view(NodeKind::Box),
            2 => column().f(PropId::Opacity, if n == 2 { 0.5 } else { 1.0 }),
            3 => column().on(EventId::Hover),
            _ => column(),
        };
        if n + 1 == DEPTH {
            block(20.0, 20.0, RED).slot(PropId::Background, 0)
        } else {
            spec
        }
    });
    let last = nodes[DEPTH - 1];
    world.set(last, 0, Value::Color(RED));
    world.check();
    assert_eq!(world.at(last)[2..], [20.0, 20.0]);
    world.point_at(5.0, 5.0);
    world.set(last, 0, Value::Color(0xff));
    let frame = world.check();
    assert_eq!(frame.damage.len(), 1);
    // Another place for all but the first few.
    world.scene.insert(world.scene.root(), nodes[10], None);
    world.check();
    // The innermost becomes the outermost.
    world.scene.insert(world.scene.root(), last, None);
    world.scene.insert(last, nodes[10], None);
    world.check();
    assert!(!world.scene.dump(world.scene.root()).is_empty());
    world.scene.remove(nodes[0]);
    world.scene.remove(last);
    world.check();
    assert!(nodes.iter().all(|&n| !world.scene.is_alive(n)));
    assert_eq!(world.scene.node_count(), 1);
}

/// Many scrolls and layers in each other.
#[test]
fn deep_with_clips_and_layers() {
    let mut world = World::new(200.0, 100.0);
    let nodes = nest(&mut world, 600, |n| match n % 3 {
        0 => view(NodeKind::Scroll).size(150.0, 80.0).radius(9.0),
        1 => view(NodeKind::Layer),
        _ => column().f(PropId::Rotate, 1.0).f(PropId::Scale, 0.99),
    });
    world.add_to(nodes[599], block(50.0, 200.0, RED));
    world.check();
    world.point_at(100.0, 50.0);
    world.scene.scroll_to(nodes[597], Point::new(0.0, 30.0));
    world.check();
    world.scene.remove(nodes[300]);
    world.check();
}

#[test]
fn very_wide() {
    const COUNT: usize = 100_000;
    let mut world = World::new(200.0, 100.0);
    let scroll = world.add(view(NodeKind::Scroll).size(200.0, 100.0));
    let list = world.add_to(scroll, column());
    let style = world
        .scene
        .define_style(block(30.0, 10.0, RED).slot(PropId::Height, 0).style);
    let nodes: Vec<NodeId> = (0..COUNT)
        .map(|_| {
            let node = world.scene.create(NodeKind::Box, style);
            world.scene.set(node, 0, 0, super::px(10.0));
            world.scene.insert(list, node, None);
            node
        })
        .collect();
    world.check();
    assert_eq!(world.at(nodes[COUNT - 1])[1], (COUNT as f32 - 1.0) * 10.0);
    world.scene.scroll_to(scroll, Point::new(0.0, 500_000.0));
    world.check();
    assert_eq!(world.at(nodes[50_000])[1], 0.0);
    world.set(nodes[50_002], 0, super::px(25.0));
    world.check();
    assert_eq!(world.at(nodes[50_003])[1], 45.0);
    world.point_at(5.0, 22.0);
    assert!(
        world
            .scene
            .is(nodes[50_002], mosaic_abi::Interaction::Hovered)
    );
    // Taking all away from the front.
    for &node in &nodes {
        world.scene.remove(node);
    }
    world.check();
    assert_eq!(world.scene.node_count(), 3);
}

#[test]
fn ids_are_not_used_again() {
    let mut world = World::new(200.0, 100.0);
    let style = world.scene.define_style(StyleDef::default());
    let mut old = Vec::new();
    for _ in 0..20 {
        for _ in 0..50 {
            let node = world.scene.create(NodeKind::Box, style);
            assert!(!old.contains(&node));
            world.scene.insert(world.scene.root(), node, None);
            old.push(node);
        }
        world.frame();
        let nodes: Vec<NodeId> = world.scene.children(world.scene.root()).collect();
        nodes.iter().for_each(|&node| world.scene.remove(node));
        world.frame();
    }
    assert!(old.iter().all(|&n| !world.scene.is_alive(n)));
    // Slots are, though.
    assert!(world.scene.nodes.alive().max().unwrap_or(0) < 200);
}

/// All calls with ids that are gone do nothing.
#[test]
fn ids_that_are_gone() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(column().with([text("inside")]));
    let inner = world.child(node, 0);
    let other = world.add(block(5.0, 5.0, RED));
    world.check();
    world.scene.remove(node);
    let style = world.scene.define_style(StyleDef::default());
    let s = &mut world.scene;
    for gone in [node, inner] {
        assert_eq!(s.add_layer(gone, style), 0);
        s.set(gone, 0, 0, Value::Bool(true));
        s.listen(gone, EventId::Click);
        s.watch_size(gone);
        s.insert(gone, other, None);
        s.insert(other, gone, None);
        s.insert(s.root(), other, Some(gone));
        s.remove(gone);
        s.redraw(gone);
        s.focus(Some(gone), true);
        s.scroll_to(gone, Point::new(1.0, 1.0));
        s.set_items(gone, 5);
        s.splice_items(gone, 0, 1, 2);
        assert_eq!(s.rect(gone), None);
        assert_eq!((s.parent(gone), s.kind(gone)), (None, None));
        assert_eq!(s.children(gone).count(), 0);
        assert_eq!(s.dump(gone), "");
    }
    assert_eq!(s.parent(other), Some(s.root()));
    world.check();
}

#[test]
fn a_view_never_goes_into_itself() {
    let mut world = World::new(200.0, 100.0);
    let a = world.add(column().with([column().with([block(5.0, 5.0, RED)])]));
    let b = world.child(a, 0);
    let c = world.child(b, 0);
    let root = world.scene.root();
    world.scene.insert(c, a, None);
    world.scene.insert(a, a, None);
    world.scene.insert(a, root, None);
    world.scene.remove(root);
    assert_eq!(world.scene.parent(a), Some(root));
    assert_eq!(world.scene.parent(c), Some(b));
    // Before itself is where it is.
    world.scene.insert(a, b, Some(b));
    world.check();
    assert_eq!(world.at(c), [0.0, 0.0, 5.0, 5.0]);
}

/// What isn't in the window costs nothing until it is, and comes in as if it had always been there.
#[test]
fn views_can_be_changed_before_they_are_shown() {
    let mut world = World::new(200.0, 100.0);
    world.check();
    let node = column()
        .with([
            block(5.0, 5.0, RED).slot(PropId::Height, 0),
            text("a").slot(PropId::Text, 0),
        ])
        .build(&mut world.scene);
    let [a, b] = [0, 1].map(|n| world.child(node, n));
    world.set(a, 0, super::px(12.0));
    world.set(b, 0, super::string("longer"));
    assert!(world.check().is_unchanged());
    assert_eq!(world.scene.rect(node), None);
    world.scene.insert(world.scene.root(), node, None);
    world.check();
    assert_eq!(world.at(a)[3], 12.0);
    let width = world.at(b)[2];
    // Taken out and changed.
    let other = world.add(row());
    world.scene.insert(other, node, None);
    world.set(b, 0, super::string("x"));
    world.check();
    assert!(world.at(b)[2] < width);
}

#[test]
fn huge_sizes() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(view(NodeKind::Scroll).size(200.0, 100.0).with([
        block(3e7, 3e7, RED).radius(1e6).border(5.0, 0xff),
        block(f32::MAX, f32::MAX, 0xff_00ff).radius(f32::MAX),
        block(20.0, 1e30, 0xffff).f(PropId::OffsetX, 1e30),
        text("far away").f(PropId::OffsetY, -1e12),
    ]));
    world.check();
    for y in [1e6, 2e7, 1e9, 1e30, f32::MAX] {
        world.scene.scroll_to(node, Point::new(y, y));
        world.check();
        world.point_at(100.0, 50.0);
    }
    world.resize(1e4, 1e2, 1.0);
    world.check();
}
