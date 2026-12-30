//! Layers that come and go.

use mosaic_abi::{Anchor, PropId, Role};

use super::super::{Spec, World, block, column, difference, view};
use super::{BLUE, GREEN, RED, boxes, fade, linear, near, way};
use crate::{Transition, Value};

fn layer(anchor: Anchor) -> Spec {
    view(mosaic_abi::NodeKind::Layer).p(PropId::Anchor, Value::Enum(anchor as u8))
}

/// One that is shown while the pointer is on what it is attached to.
#[test]
fn hints() {
    let mut world = World::new(300.0, 200.0);
    let hint = layer(Anchor::Below)
        .p(PropId::HoverOnly, Value::Bool(true))
        .enter(fade(160.0))
        .exit(fade(320.0))
        .with([block(60.0, 20.0, GREEN)]);
    let node = world.add(block(50.0, 20.0, RED).with([hint]));
    let hint = world.child(node, 0);
    assert_eq!(world.check().next, None);
    let open = |world: &World| world.node(hint).layer().is_some_and(|layer| layer.open);
    world.point_at(10.0, 10.0);
    world.check();
    assert!(!open(&world));
    world.now += 500.0;
    world.check();
    assert!(open(&world));
    assert_eq!(world.opacity(hint), 0.0);
    for _ in 0..4 {
        world.check();
    }
    near(world.opacity(hint), 0.4, 1e-5);
    // It goes before it is there, from where it is.
    world.point_at(200.0, 150.0);
    world.check();
    near(world.opacity(hint), 0.5, 1e-5);
    world.check();
    near(world.opacity(hint), 0.475, 1e-5);
    // And comes back the same way.
    world.point_at(10.0, 10.0);
    world.now += 100.0;
    world.check();
    let before = world.opacity(hint);
    world.now += 320.0;
    world.rest();
    assert!(before < 0.475);
    world.point_at(200.0, 150.0);
    world.rest();
    assert!(!open(&world));
    // The next time is like the first.
    world.point_at(10.0, 10.0);
    world.check();
    world.now += 500.0;
    world.check();
    assert!(open(&world));
    assert_eq!(world.opacity(hint), 0.0);
    // Away with what it is attached to.
    world.scene.remove(node);
    assert_eq!(world.check().next, None);
}

#[test]
fn dialogs() {
    let mut world = World::new(300.0, 200.0);
    let button = Value::Enum(Role::Button as u8);
    let node = world.add(column().with([block(50.0, 20.0, RED).p(PropId::Role, button)]));
    world.check();
    // For assistive technology, and for tools.
    let is_behind = |world: &World| {
        let tree = world.scene.access_tree();
        let is_behind = !tree.items.iter().any(|item| item.role == Role::Button);
        assert_eq!(world.scene.dump(node).contains(" behind"), is_behind);
        is_behind
    };
    let dialog = layer(Anchor::Window)
        .p(PropId::Modal, Value::Bool(true))
        .p(PropId::Scrim, Value::Color(0x0000_0080))
        .enter(Transition {
            offset_y: 40.0,
            ..fade(160.0)
        })
        .exit(fade(160.0))
        .with([block(100.0, 60.0, GREEN)]);
    let dialog = world.add_to(node, dialog);
    for step in 0..=10 {
        world.check();
        let part = step as f32 / 10.0;
        near(world.opacity(dialog), part, 1e-5);
        boxes(
            world.seen(dialog),
            [100.0, 70.0 + 40.0 * (1.0 - part), 100.0, 60.0],
            1e-3,
        );
        // What is behind it gets darker along with it.
        let red = world.pixels.get(299, 199).to_ne_bytes()[0];
        near(f32::from(red), 255.0 - 127.5 * part, 2.0);
    }
    assert!(world.scene.is_at_rest());
    assert!(is_behind(&world));
    world.scene.remove(dialog);
    for _ in 0..6 {
        world.check();
    }
    near(world.opacity(dialog), 0.5, 1e-5);
    // Nothing blocks what is behind it anymore.
    assert!(!is_behind(&world));
    world.point_at(10.0, 10.0);
    world.check();
    let behind = world.child(node, 0);
    assert!(world.scene.is(behind, mosaic_abi::Interaction::Hovered));
    world.rest();
}

/// Whoever looks at everything at rest sees what is there in the end: neither what is on its way out, nor what a dialog
/// has made darker.
#[test]
fn what_goes_is_gone_at_rest() {
    let goes = |layer: Spec| layer.exit(fade(160.0)).with([block(60.0, 20.0, GREEN)]);
    let hint = goes(layer(Anchor::Below).p(PropId::HoverOnly, Value::Bool(true)));
    let dialog = goes(
        layer(Anchor::Window)
            .p(PropId::Modal, Value::Bool(true))
            .p(PropId::Scrim, Value::Color(0x0000_0080)),
    );
    // Nothing says how the layer in it goes, so it stays as it is until the box is gone.
    let inside = layer(Anchor::Below).with([block(60.0, 20.0, GREEN)]);
    let outside = block(50.0, 20.0, BLUE).exit(fade(160.0)).with([inside]);
    for removed in [None, Some(dialog), Some(outside)] {
        let mut world = World::new(300.0, 200.0);
        let node = world.add(column().with([block(50.0, 20.0, RED).with([hint.clone()])]));
        let removed = removed.map(|spec| world.add_to(node, spec));
        world.check();
        if removed.is_none() {
            world.point_at(10.0, 10.0);
        }
        world.rest();
        let open = world.scene.open_layers().count();
        assert_eq!(open, 1);
        let before = world.pixels.clone();
        match removed {
            Some(node) => world.scene.remove(node),
            None => world.point_at(290.0, 190.0),
        }
        let area = world.pixels.bounds();
        let mut seen = Vec::new();
        for _ in 0..3 {
            world.check();
            assert!(!world.scene.is_at_rest());
            let mut pixels = before.clone();
            let renderer = &mut world.renderer;
            let open = world.scene.at_rest(&mut world.host, |scene| {
                scene.paint(&mut renderer.paint(&mut pixels, area), area);
                scene.open_layers().count()
            });
            assert_eq!(open, 0);
            seen.push(pixels);
        }
        world.rest();
        assert!(difference(&before, &world.pixels).is_some());
        for pixels in seen {
            assert_eq!(difference(&pixels, &world.pixels), None);
        }
    }
}

/// A hint that is on its way out when motion no longer takes time is gone at once.
#[test]
fn one_that_goes_when_motion_stops() {
    let mut world = World::new(300.0, 200.0);
    let hint = layer(Anchor::Below)
        .p(PropId::HoverOnly, Value::Bool(true))
        .exit(fade(1e9))
        .with([block(60.0, 20.0, GREEN)]);
    world.add(block(50.0, 20.0, RED).with([hint]));
    world.check();
    world.point_at(10.0, 10.0);
    world.rest();
    world.point_at(290.0, 190.0);
    world.check();
    assert_eq!(world.scene.open_layers().count(), 1);
    world.scene.set_still(true);
    world.check();
    assert_eq!(world.scene.open_layers().count(), 0);
    assert_eq!(world.check().next, None);
}

/// A layer stays with what it is attached to while that moves.
#[test]
fn attached_to_something_that_moves() {
    let mut world = World::new(300.0, 200.0);
    let menu = layer(Anchor::Below).with([block(60.0, 20.0, GREEN)]);
    let slides = Transition {
        offset_x: 100.0,
        ..way(linear(160.0))
    };
    let node = world.add(column());
    world.check();
    let new = world.add_to(
        node,
        block(50.0, 20.0, BLUE)
            .enter(slides.clone())
            .exit(slides)
            .with([menu]),
    );
    let menu = world.child(new, 0);
    for step in 0..=10 {
        world.check();
        let x = 100.0 - step as f32 * 10.0;
        near(world.seen(new)[0], x, 1e-3);
        near(world.seen(menu)[0] - world.seen(new)[0], 0.0, 1.0);
        assert_eq!(world.seen(menu)[1], 20.0);
    }
    // It leaves together with that, too.
    world.scene.remove(new);
    for _ in 0..6 {
        world.check();
    }
    near(world.seen(menu)[0], 50.0, 1.0);
    world.rest();
    assert_eq!(world.scene.node_count(), 2);
}
