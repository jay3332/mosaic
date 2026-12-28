//! What is shown while something moves: nothing jumps, whatever is interrupted, and where a view is at rest.

use mosaic_abi::{Anchor, NodeKind, PropId};

use super::super::{World, px, view};
use super::{boxes, fade, linear, near, some_motions, spring, way};
use crate::test_util::Random;
use crate::{Motion, NodeId, Shown, Transition, Value};

/// Properties that change, with the number of their slot, and what they are at least and at most.
const SLOTS: [(PropId, u32, u32); 9] = [
    (PropId::Width, 10, 80),
    (PropId::Height, 10, 60),
    (PropId::OffsetX, 0, 40),
    (PropId::OffsetY, 0, 40),
    (PropId::Opacity, 0, 1),
    (PropId::Scale, 1, 2),
    (PropId::PadTop, 0, 20),
    (PropId::PadStart, 0, 20),
    (PropId::Gap, 0, 20),
];

/// Slow enough that nothing gets far in 1ms.
fn some_motion(r: &mut Random) -> Motion {
    match r.below(3) {
        0 => linear(400.0 + r.below(400) as f32),
        1 => Motion::Curve {
            duration: 500.0,
            points: [0.3, -0.4, 0.5, 1.6],
            delay: r.below(2) as f32 * 60.0,
        },
        _ => spring(100.0 + r.below(100) as f32, 5.0 + r.below(20) as f32),
    }
}

fn some_way(r: &mut Random) -> Transition {
    let motion = some_motions(r, some_motion);
    Transition {
        motion,
        opacity: r.below(2) as f32,
        offset_x: r.below(30) as f32,
        offset_y: r.below(30) as f32,
        scale: 1.0 + r.below(2) as f32 * 0.5,
        rotate: r.below(3) as f32 * 30.0,
        ..way(Motion::Instant)
    }
}

struct Stage {
    world: World,
    /// Each with its parent. Those at the front may be gone.
    nodes: Vec<(NodeId, NodeId)>,
    /// What got a new child, or its children in another order, since the last frame.
    changed: Vec<NodeId>,
}

impl Stage {
    fn add(&mut self, r: &mut Random, parent: NodeId) -> NodeId {
        let kind = [NodeKind::Row, NodeKind::Column][r.below(2) as usize];
        let animate = Value::Motions(some_motions(r, some_motion).into());
        let spec = view(kind).p(PropId::Animate, animate);
        let spec = (spec.enter(some_way(r))).exit(some_way(r));
        let slots = SLOTS.iter().enumerate();
        let spec = slots.fold(spec, |spec, (slot, (prop, ..))| {
            spec.slot(*prop, slot as u8)
        });
        let node = spec.build(&mut self.world.scene);
        for slot in 0..SLOTS.len() {
            self.set(r, node, slot);
        }
        let count = self.world.scene.children(parent).count();
        let at = r.below(count as u32 + 1) as usize;
        let before = self.world.scene.children(parent).nth(at);
        self.world.scene.insert(parent, node, before);
        self.nodes.push((node, parent));
        self.changed.push(parent);
        node
    }

    fn set(&mut self, r: &mut Random, node: NodeId, slot: usize) {
        let (prop, least, most) = SLOTS[slot];
        let value = (least + r.below(most - least + 1)) as f32;
        let value = match prop {
            PropId::Width | PropId::Height => px(value),
            _ => Value::F32(value),
        };
        self.world.set(node, slot as u8, value);
    }

    /// Whether the program has neither removed it nor something around it.
    fn is_there(&self, node: NodeId) -> bool {
        let scene = &self.world.scene;
        let around = std::iter::successors(Some(node), |node| scene.parent(*node));
        around.last() == Some(scene.root())
    }

    /// Whether a view is another one or inside of it.
    fn is_in(&self, node: NodeId, other: NodeId) -> bool {
        let scene = &self.world.scene;
        std::iter::successors(Some(node), |node| scene.parent(*node)).any(|node| node == other)
    }

    fn change(&mut self, r: &mut Random) {
        let there: Vec<(NodeId, NodeId)> = (self.nodes.iter().copied())
            .filter(|(node, _)| self.is_there(*node))
            .collect();
        let Some(&(node, parent)) = there.get(r.below(there.len().max(1) as u32) as usize) else {
            self.add(r, self.world.scene.root());
            return;
        };
        match r.below(8) {
            0 => _ = self.add(r, parent),
            1 => _ = self.add(r, node),
            // A program doesn't change what is in a view that it removes in the same turn.
            2 if !self.changed.iter().any(|at| self.is_in(*at, node)) => {
                self.world.scene.remove(node);
            }
            3 => {
                let first = self.world.scene.children(parent).next();
                let before = first.filter(|first| *first != node);
                if before.is_some() {
                    self.world.scene.insert(parent, node, before);
                    self.changed.push(parent);
                }
            }
            _ => {
                let slot = r.below(SLOTS.len() as u32) as usize;
                self.set(r, node, slot);
            }
        }
    }

    /// What is shown some time later.
    fn after(&mut self, ms: f64) -> Vec<(NodeId, Shown)> {
        self.world.now += ms;
        self.world.scene.frame(self.world.now, &mut self.world.host);
        let scene = &self.world.scene;
        let shown = self
            .nodes
            .iter()
            .map(|(node, _)| (*node, scene.shown(*node)));
        shown
            .filter_map(|(node, shown)| Some((node, shown?)))
            .collect()
    }
}

/// The largest difference between two moments among the views that are there in both.
fn jump(from: &[(NodeId, Shown)], to: &[(NodeId, Shown)]) -> (f32, f32) {
    let (mut place, mut opacity) = (0.0f32, 0.0f32);
    for (node, new) in to {
        let Some((_, old)) = from.iter().find(|(known, _)| known == node) else {
            continue;
        };
        for by in [
            new.at.x - old.at.x,
            new.at.y - old.at.y,
            new.size.width - old.size.width,
            new.size.height - old.size.height,
        ] {
            place = place.max(by.abs());
        }
        opacity = opacity.max((new.opacity - old.opacity).abs());
    }
    (place, opacity)
}

#[test]
fn nothing_jumps() {
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let r = &mut random;
        let mut stage = Stage {
            world: World::new(400.0, 400.0),
            nodes: Vec::new(),
            changed: Vec::new(),
        };
        for _ in 0..3 {
            let root = stage.world.scene.root();
            let node = stage.add(r, root);
            stage.add(r, node);
        }
        stage.after(16.0);
        for step in 0..80 {
            let by = f64::from(r.below(300));
            let before = stage.after(by);
            stage.changed.clear();
            for _ in 0..=r.below(3) {
                stage.change(r);
            }
            // At the same time, all that is new starts where the old was.
            let after = stage.after(0.0);
            let (place, opacity) = jump(&before, &after);
            assert!(
                place < 0.1 && opacity < 0.01,
                "seed {seed}, step {step}: a jump by {place}px and {opacity}"
            );
            let (place, opacity) = jump(&after, &stage.after(1.0));
            assert!(
                place < 20.0 && opacity < 0.05,
                "seed {seed}, step {step}: {place}px and {opacity} in 1ms"
            );
        }
    }
}

#[test]
fn a_view_is_shown_with_all_around_it() {
    let mut world = World::new(200.0, 200.0);
    let half = Transition {
        offset_x: 100.0,
        rotate: 90.0,
        ..fade(100.0)
    };
    let outside = world.add(view(NodeKind::Column).f(PropId::Opacity, 0.5));
    let first = world.add_to(outside, view(NodeKind::Box).size(20.0, 10.0));
    world.frame();
    let spec = view(NodeKind::Box).size(20.0, 10.0).enter(half.clone());
    let new = world.add_to(outside, spec.exit(half));
    world.scene.frame(world.now, &mut world.host);
    world.scene.frame(world.now + 50.0, &mut world.host);
    let shown = world.scene.shown(new).expect("it is there");
    near(shown.opacity, 0.25, 0.001);
    near(shown.rotate, 45.0, 0.001);
    near(shown.scale, 1.0, 0.0);
    assert!(world.scene.is_moving());
    assert_eq!(world.scene.moving_views().collect::<Vec<_>>(), [new]);
    // Where it is without motion.
    let [there, first] = [new, first].map(|node| {
        let look = |scene: &mut crate::Scene| scene.rect(node).expect("it is there");
        world.scene.at_rest(&mut world.host, look)
    });
    assert_eq!((there.0.x, there.0.y), (first.0.x, first.0.y + 10.0));
    assert_eq!((there.1.width, there.1.height), (20.0, 10.0));
    world.scene.remove(new);
    world.scene.frame(world.now + 50.0, &mut world.host);
    assert!(world.scene.rect(new).is_none());
    near(
        world.scene.shown(new).expect("it leaves").opacity,
        0.25,
        0.001,
    );
    world.scene.frame(world.now + 1000.0, &mut world.host);
    assert_eq!(world.scene.shown(new), None);
    assert!(!world.scene.is_moving());
}

/// A size on its way moves what comes after it, and a layer beside it.
#[test]
fn at_rest_around_a_size() {
    let mut world = World::new(200.0, 200.0);
    let row = world.add(view(NodeKind::Row));
    let grows = view(NodeKind::Box)
        .p(PropId::Height, px(20.0))
        .slot(PropId::Width, 0)
        .animate(linear(100.0));
    let grows = world.add_to(row, grows);
    world.set(grows, 0, px(20.0));
    let next = world.add_to(row, view(NodeKind::Box).size(10.0, 10.0));
    let layer = view(NodeKind::Layer).p(PropId::Anchor, Value::Enum(Anchor::Below as u8));
    let layer = world.add_to(next, layer);
    let inside = world.add_to(layer, view(NodeKind::Box).size(10.0, 10.0));
    world.frame();
    let before = [next, inside].map(|node| world.at(node));
    world.set(grows, 0, px(80.0));
    world.scene.frame(world.now, &mut world.host);
    world.scene.frame(world.now + 50.0, &mut world.host);
    let now = [next, inside].map(|node| world.at(node));
    let rest = [next, inside].map(|node| {
        let look = |scene: &mut crate::Scene| scene.rect(node).expect("it is there");
        let (at, size) = world.scene.at_rest(&mut world.host, look);
        [at.x, at.y, size.width, size.height]
    });
    for ((before, now), rest) in before.into_iter().zip(now).zip(rest) {
        let moved = |by: f32| [before[0] + by, before[1], before[2], before[3]];
        boxes(now, moved(30.0), 0.01);
        boxes(rest, moved(60.0), 0.01);
    }
    // Looking there has changed nothing.
    assert_eq!([next, inside].map(|node| world.at(node)), now);
    world.now += 34.0;
    world.check();
}
