//! Items of lazy containers, which come and go for two reasons.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{NodeKind, PropId};

use super::super::{Spec, World, block, column, view};
use super::{BLUE, RED, fade, linear, near, way};
use crate::{NodeId, Point, Scene, Transition, Value};

/// What a program keeps about a list: a number for each item, and the views of those that exist.
#[derive(Default)]
struct List {
    keys: Vec<u32>,
    views: HashMap<u32, NodeId>,
}

fn line(key: u32) -> Spec {
    let folds = Transition {
        collapse: true,
        ..way(linear(160.0))
    };
    block(100.0, 20.0, if key.is_multiple_of(2) { RED } else { BLUE })
        .enter(folds.clone())
        .exit(folds)
        .animate(linear(160.0))
}

impl List {
    /// Brings the views up to date.
    fn show(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]) {
        let items = ranges.iter().cloned().flatten();
        let shown: Vec<u32> = items
            .filter_map(|item| self.keys.get(item as usize).copied())
            .collect();
        self.views.retain(|key, view| {
            let stays = shown.contains(key);
            if !stays {
                scene.remove(*view);
            }
            stays
        });
        for key in shown {
            let view = *(self.views.entry(key)).or_insert_with(|| line(key).build(scene));
            scene.insert(node, view, None);
        }
    }
}

fn world(count: u32) -> (World, NodeId, NodeId, Rc<RefCell<List>>) {
    let mut world = World::new(100.0, 100.0);
    let list = List {
        keys: (0..count).collect(),
        ..List::default()
    };
    let list = Rc::new(RefCell::new(list));
    let shared = list.clone();
    world.host.items = Some(Box::new(move |scene, node, ranges| {
        shared.borrow_mut().show(scene, node, ranges);
    }));
    let scroll = view(NodeKind::Scroll).size(100.0, 100.0);
    let lines = column().p(PropId::Lazy, Value::Bool(true));
    let scroll = world.add(scroll.with([lines]));
    let lines = world.child(scroll, 0);
    world.scene.set_items(lines, count);
    world.check();
    world.check();
    (world, scroll, lines, list)
}

#[test]
fn scrolling_is_not_coming() {
    let (mut world, scroll, _, list) = world(1000);
    assert!(world.scene.is_at_rest());
    for to in [300.0, 5000.0, 10.0, 19_000.0] {
        world.scene.scroll_to(scroll, Point::new(0.0, to));
        assert_eq!(world.step(), None, "to {to}");
        assert!(world.scene.is_at_rest());
        assert!(list.borrow().views.len() < 60);
    }
}

/// Items that the program adds and takes away do move, wherever the program removes their views.
#[test]
fn adding_and_removing() {
    for at_once in [false, true] {
        let (mut world, _, lines, list) = world(1000);
        let y = |world: &World, key: u32| world.at(list.borrow().views[&key])[1];
        list.borrow_mut().keys.insert(2, 5000);
        world.scene.splice_items(lines, 2, 0, 1);
        for step in 0..=10 {
            world.check();
            near(y(&world, 1), 20.0, 0.0);
            near(y(&world, 2), 40.0 + step as f32 * 2.0, 0.01);
        }
        world.rest();
        assert_eq!(y(&world, 2), 60.0);
        // Two of them go.
        let gone: Vec<u32> = list.borrow_mut().keys.drain(1..3).collect();
        if at_once {
            for key in gone {
                let view = list.borrow_mut().views.remove(&key).expect("shown");
                world.scene.remove(view);
            }
        }
        world.scene.splice_items(lines, 1, 2, 0);
        for step in 0..=10 {
            world.check();
            near(y(&world, 2), 60.0 - step as f32 * 4.0, 0.01);
        }
        world.rest();
        assert_eq!(y(&world, 2), 20.0);
        assert_eq!(world.scene.items(lines).map(|r| r.start), Some(0));
    }
}

/// What is visible stays when something above it changes, without moving there gradually.
#[test]
fn changes_above() {
    let (mut world, scroll, lines, list) = world(1000);
    world.scene.scroll_to(scroll, Point::new(0.0, 4000.0));
    world.check();
    world.check();
    let y = |world: &World, key: u32| world.at(list.borrow().views[&key])[1];
    assert_eq!(y(&world, 200), 0.0);
    list.borrow_mut().keys.splice(3..3, 6000..6005);
    world.scene.splice_items(lines, 3, 0, 5);
    for _ in 0..12 {
        world.check();
        near(y(&world, 200), 0.0, 0.01);
        near(y(&world, 203), 60.0, 0.01);
    }
    world.rest();
    near(y(&world, 200), 0.0, 0.01);
}

/// All kinds of changes in random order. In the end, the items are where they belong.
#[test]
fn random_changes() {
    for seed in 0..30 {
        let mut random = crate::test_util::Random::new(seed);
        let r = &mut random;
        let (mut world, scroll, lines, list) = world(200);
        let mut next = 10_000;
        for _ in 0..40 {
            let count = list.borrow().keys.len() as u32;
            match r.below(3) {
                0 => {
                    let to = r.below(count * 20) as f32;
                    world.scene.scroll_to(scroll, Point::new(0.0, to));
                }
                _ => {
                    let at = r.below(count + 1);
                    let removed = r.below(4).min(count - at);
                    let added = r.below(4);
                    let range = at as usize..(at + removed) as usize;
                    list.borrow_mut().keys.splice(range, next..next + added);
                    next += added;
                    world.scene.splice_items(lines, at, removed, added);
                }
            }
            for _ in 0..r.below(8) {
                world.check();
            }
        }
        world.rest();
        let range = world.scene.items(lines).expect("lazy");
        let list = list.borrow();
        let shown: Vec<NodeId> = world.scene.children(lines).collect();
        let expected: Vec<NodeId> = range
            .clone()
            .map(|item| list.views[&list.keys[item as usize]])
            .collect();
        assert_eq!(shown, expected, "seed {seed}");
        let top = world.at(lines)[1];
        for (item, view) in range.zip(shown) {
            let rect = world.at(view);
            near(rect[1], top + item as f32 * 20.0, 0.02);
            assert_eq!(rect[3], 20.0);
        }
        assert_eq!(world.at(lines)[3], list.keys.len() as f32 * 20.0);
    }
}

/// A list that was empty for a while.
#[test]
fn the_first_items() {
    let mut world = World::new(100.0, 100.0);
    let lines = world.add(column().p(PropId::Lazy, Value::Bool(true)).wide());
    world.host.items = Some(Box::new(move |scene, node, ranges| {
        for key in ranges.iter().cloned().flatten() {
            let view = block(100.0, 20.0, if key % 2 == 0 { RED } else { BLUE });
            let view = view.enter(fade(160.0)).build(scene);
            scene.insert(node, view, None);
        }
    }));
    world.check();
    world.scene.set_items(lines, 3);
    world.check();
    world.check();
    for n in 0..3 {
        near(world.opacity(world.child(lines, n)), 0.1, 1e-5);
    }
    world.rest();
}
