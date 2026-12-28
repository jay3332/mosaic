//! Trees of unusual shapes, and what happens to ids.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId, Repeat};

use super::{Spec, World, block, column, row, text, view};
use crate::{
    Button, Input, Key, Modifiers, Motion, NamedKey, NodeId, Point, PointerAction, PointerKind,
    StyleDef, Transition, Value,
};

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

/// Compared with a plain list, most of the time at its start.
#[test]
fn children_come_and_go_anywhere() {
    let mut r = crate::test_util::Random::new(5);
    let mut world = World::new(100.0, 100.0);
    let node = world.add(column());
    let mut all: Vec<NodeId> = Vec::new();
    for step in 0..3000 {
        let count = all.len() as u32;
        let near = |r: &mut crate::test_util::Random, count: u32| match r.below(4) {
            0 => r.below(count),
            1 => count - 1,
            _ => 0,
        };
        // More and more of them, and then fewer.
        if count == 0 || r.below(5) < if step % 1000 < 500 { 3 } else { 1 } {
            let at = if count == 0 {
                0
            } else {
                near(&mut r, count + 1)
            } as usize;
            let new = block(5.0, 2.0, RED).build(&mut world.scene);
            world.scene.insert(node, new, all.get(at).copied());
            all.insert(at, new);
        } else if r.below(3) == 0 {
            let (from, to) = (near(&mut r, count) as usize, near(&mut r, count) as usize);
            let moved = all.remove(from);
            world.scene.insert(node, moved, all.get(to).copied());
            all.insert(to, moved);
        } else {
            world.scene.remove(all.remove(near(&mut r, count) as usize));
        }
        assert!(world.scene.children(node).eq(all.iter().copied()));
        if step % 50 == 0 {
            world.check();
            for (n, &child) in all.iter().enumerate() {
                assert_eq!(world.at(child)[1], n as f32 * 2.0);
            }
        }
    }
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
        s.watch_size(gone, true, true);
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

/// Every part of the scene once, in a tree with this many views. Prints how long each takes.
fn use_everything(world: &mut World, nodes: &[NodeId], name: &str) {
    let mut before = std::time::Instant::now();
    let mut done = |what: &str| {
        let now = std::time::Instant::now();
        println!("{name}: {what} {:?}", now - before);
        before = now;
    };
    let last = nodes[nodes.len() - 1];
    world.check();
    done("first frame");
    for named in [
        NamedKey::Tab,
        NamedKey::Tab,
        NamedKey::Down,
        NamedKey::Enter,
    ] {
        let key = Key {
            named,
            ..Key::default()
        };
        let time = world.now;
        world.input(Input::Key { time, key });
    }
    world.check();
    done("keys");
    world.scene.focus(Some(last), true);
    world.check();
    done("focus");
    for (action, y) in [
        (PointerAction::Down, 5.0),
        (PointerAction::Move, 9.0),
        (PointerAction::Up, 9.0),
    ] {
        world.input(Input::Pointer {
            time: world.now,
            action,
            position: Point::new(5.0, y),
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
        world.check();
    }
    done("press");
    world.input(Input::Wheel {
        time: world.now,
        position: Point::new(5.0, 5.0),
        delta: Point::new(0.0, 100.0),
        precise: false,
        modifiers: Modifiers::default(),
    });
    world.check();
    done("wheel");
    world.scene.access_update();
    done("first access tree");
    world.scene.focus(Some(nodes[0]), false);
    world.check();
    assert!(world.scene.access_update().is_some());
    done("access update");
    world.scene.focus(None, false);
    for text in ["a", "c"] {
        let command = Key {
            named: NamedKey::Character,
            text: text.into(),
            command: true,
            ..Key::default()
        };
        world.scene.select(last, 0, 1);
        let time = world.now;
        world.input(Input::Key { time, key: command });
        world.check();
    }
    done("select and copy");
    world.scene.set_theme(vec![Value::Color(0x1234_56ff)], true);
    world.check();
    done("theme");
    world.scene.set_rtl(true);
    world.check();
    done("rtl");
    world.scene.fonts_changed();
    world.check();
    done("fonts");
    world.resize(210.0, 100.0, 2.0);
    world.check();
    done("window");
    world.scene.set_reduced_motion(true);
    world.scene.set_reduced_motion(false);
    world.check();
    done("motion");
    let _ = world.scene.dump(world.scene.root());
    done("dump");
    // From the end, which is where what comes after changes places least.
    let some: Vec<NodeId> = nodes.iter().rev().step_by(2).copied().take(5000).collect();
    let parent = world.scene.parent(some[0]).expect("a parent");
    for &node in &some {
        world.scene.insert(parent, node, Some(last));
    }
    world.check();
    done("moves");
    world.scene.remove(nodes[1]);
    world.check();
    world.now += 1000.0;
    world.check();
    done("one goes");
    world.scene.remove(world.child(world.scene.root(), 0));
    world.check();
    world.now += 1000.0;
    world.check();
    done("all go");
    assert_eq!(world.scene.nodes.alive().count(), 1);
}

/// A button with everything that costs something.
fn busy(n: usize) -> Spec {
    let way = Value::Transition(Rc::new(Transition {
        opacity: 0.0,
        offset_x: 0.0,
        offset_y: 4.0,
        offset_x_part: 0.0,
        offset_y_part: 0.0,
        scale: 1.0,
        rotate: 0.0,
        collapse: n.is_multiple_of(2),
        motion: Motion::Curve {
            duration: 100.0,
            points: [0.0, 0.0, 1.0, 1.0],
            delay: 0.0,
        }
        .into(),
        delay: 0.0,
        repeats: Repeat::Once,
        with_parent: true,
    }));
    column()
        .token(PropId::Color, 0)
        .p(PropId::Enter, way.clone())
        .p(PropId::Exit, way)
        .p(
            PropId::Animate,
            Value::Motion(Rc::new(Motion::Curve {
                duration: 100.0,
                points: [0.0, 0.0, 1.0, 1.0],
                delay: 0.0,
            })),
        )
        .on(EventId::Click)
        .on(EventId::Hover)
        .on(EventId::Focus)
}

#[test]
fn everything_in_a_deep_tree() {
    let mut world = World::new(200.0, 100.0);
    world.allowed = 255;
    let nodes = nest(&mut world, 10_000, |n| match n {
        9_999 => text("the end").on(EventId::Click),
        _ if n % 100 == 0 => busy(n),
        _ => column().on(EventId::PointerDown),
    });
    use_everything(&mut world, &nodes, "deep");
}

#[test]
fn everything_in_a_wide_tree() {
    let mut world = World::new(200.0, 100.0);
    world.allowed = 255;
    let scroll = world.add(view(NodeKind::Scroll).size(200.0, 100.0));
    let list = world.add_to(scroll, column().with([block(10.0, 10.0, RED)]));
    let nodes: Vec<NodeId> = (0..20_000)
        .map(|n| match n % 4 {
            0 => world.add_to(list, busy(n).size(20.0, 10.0)),
            1 => world.add_to(list, block(20.0, 10.0, RED).on(EventId::Click)),
            2 => world.add_to(list, text("word").p(PropId::Selectable, Value::Bool(true))),
            _ => world.add_to(
                list,
                block(20.0, 10.0, RED).p(PropId::Focusable, Value::Bool(true)),
            ),
        })
        .collect();
    use_everything(&mut world, &nodes, "wide");
}
