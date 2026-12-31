//! Lazy containers.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{Align, Extent, NodeKind, PropId};

use super::{Call, Spec, World, block, column, px, row, view};
use crate::test_util::Random;
use crate::{NodeId, Point, StyleDef, StyleValue, Value};

/// What a list shows: a number that names each item, and its height.
type Items = Rc<RefCell<Vec<(u32, f32)>>>;

fn lazy() -> Spec {
    column().wide().p(PropId::Lazy, Value::Bool(true))
}

fn item(name: u32, height: f32) -> Spec {
    block(
        50.0,
        height,
        0x0000_00ff | name.wrapping_mul(0x9e37_79b9) << 8,
    )
}

/// A program that keeps the children of a lazy container up to date, reusing those that stay by their name.
fn follow(world: &mut World, items: &Items) {
    let items = Rc::clone(items);
    let mut made: Vec<(u32, NodeId)> = Vec::new();
    world.host.items = Some(Box::new(move |scene, node, ranges: &[Range<u32>]| {
        let items = items.borrow();
        let wanted = ranges.iter().cloned().flatten();
        let wanted: Vec<_> = wanted.map(|item| items[item as usize]).collect();
        made.retain(|&(name, child)| {
            let stays = wanted.iter().any(|&(n, _)| n == name);
            if !stays {
                scene.remove(child);
            }
            stays
        });
        let mut new = Vec::new();
        for &(name, height) in &wanted {
            let child = match made.iter().find(|&&(n, _)| n == name) {
                Some(&(_, child)) => child,
                None => item(name, height).build(scene),
            };
            new.push((name, child));
        }
        made = new;
        for &(_, child) in &made {
            scene.insert(node, child, None);
            // Appending each in turn puts them in order.
            let last = scene.children(node).last();
            assert_eq!(last, Some(child));
        }
    }));
}

struct List {
    world: World,
    scroll: NodeId,
    node: NodeId,
    items: Items,
    gap: f32,
}

fn list(items: Vec<(u32, f32)>, gap: f32) -> List {
    let mut world = World::new(100.0, 200.0);
    let count = items.len() as u32;
    let items = Rc::new(RefCell::new(items));
    follow(&mut world, &items);
    let scroll = world.add(
        view(NodeKind::Scroll)
            .size(100.0, 200.0)
            .with([block(50.0, 30.0, 0xff), lazy().f(PropId::Gap, gap).pad(3.0)]),
    );
    let node = world.child(scroll, 1);
    world.scene.set_items(node, count);
    world.check();
    List {
        world,
        scroll,
        node,
        items,
        gap,
    }
}

impl List {
    /// The first item that is visible, and where its top is.
    fn first(&self) -> (u32, f32) {
        let range = self.world.scene.items(self.node).unwrap();
        let children = self.world.scene.children(self.node);
        for (n, child) in range.zip(children) {
            let [_, y, _, height] = self.world.at(child);
            if y + height > 0.0 {
                return (n, y);
            }
        }
        panic!("nothing is visible");
    }

    fn offset(&self) -> f32 {
        self.world.scene.scroll_state(self.scroll).unwrap().0.y
    }

    fn scroll_to(&mut self, y: f32) {
        self.world.scene.scroll_to(self.scroll, Point::new(0.0, y));
        self.world.check();
        self.is_filled();
    }

    /// Items cover everything that is visible of the container.
    fn is_filled(&self) {
        let range = self.world.scene.items(self.node).unwrap();
        let children: Vec<NodeId> = self.world.scene.children(self.node).collect();
        assert_eq!(children.len(), range.len());
        let [_, top, _, height] = self.world.at(self.node);
        let (top, bottom) = (top + 3.0, top + height - 3.0);
        let Some((&first, &last)) = children.first().zip(children.last()) else {
            assert!(
                top >= 200.0 || bottom <= 0.0 || height <= 6.0,
                "{top} {bottom}"
            );
            return;
        };
        let from = self.world.at(first)[1];
        let [_, y, _, h] = self.world.at(last);
        assert!(
            from <= top.max(self.gap) + 0.01,
            "starts at {from}, not {top}"
        );
        assert!(
            y + h + self.gap >= bottom.min(200.0) - 0.01,
            "ends at {}, not {bottom}",
            y + h
        );
        // The space for those that aren't there fits.
        if range.start == 0 {
            assert!((from - top).abs() < 0.01, "{from} {top}");
        }
        if range.end as usize == self.items.borrow().len() {
            assert!((y + h - bottom).abs() < 0.01, "{} {bottom}", y + h);
        }
        for (n, &child) in range.zip(&children) {
            assert_eq!(self.world.at(child)[3], self.items.borrow()[n as usize].1);
        }
    }
}

#[test]
fn only_what_is_visible_exists() {
    let mut l = list((0..10_000).map(|n| (n, 20.0)).collect(), 0.0);
    l.is_filled();
    assert!(
        l.world.scene.node_count() < 40,
        "{}",
        l.world.scene.node_count()
    );
    let content = l.world.scene.scroll_state(l.scroll).unwrap().2.height;
    assert_eq!(content, 30.0 + 6.0 + 10_000.0 * 20.0);
    l.world.host.take();
    // Small steps need nothing new most of the time.
    let mut asked = 0;
    for step in 0..100 {
        l.scroll_to(step as f32 * 5.0);
        asked += l
            .world
            .host
            .take()
            .iter()
            .filter(|c| matches!(c, Call::Items(..)))
            .count();
    }
    assert!((1..10).contains(&asked), "{asked}");
    l.scroll_to(1e9);
    assert_eq!(l.world.scene.items(l.node).unwrap().end, 10_000);
    assert_eq!(l.offset(), 200_036.0 - 200.0);
    l.scroll_to(100_000.0);
    assert!(l.world.scene.node_count() < 50);
}

#[test]
fn wrong_estimates_do_not_move_what_is_visible() {
    let mut random = Random::new(5);
    for _ in 0..10 {
        let gap = random.below(3) as f32 * 2.0;
        let items = (0..500)
            .map(|n| (n, 5.0 + random.below(90) as f32))
            .collect();
        let mut l = list(items, gap);
        let mut at = 0.0f32;
        for _ in 0..40 {
            // Heights above become known, but what is seen moves only by what was scrolled.
            let before = l.first();
            let by = random.below(160) as f32 - 80.0;
            let offset = l.offset();
            at = (at + by).max(0.0);
            l.world
                .scene
                .scroll_to(l.scroll, Point::new(0.0, offset + by));
            let now = l.world.scene.scroll_state(l.scroll).unwrap().0.y - offset;
            l.world.check();
            l.is_filled();
            let range = l.world.scene.items(l.node).unwrap();
            if range.contains(&before.0) {
                let child = l.world.child(l.node, (before.0 - range.start) as usize);
                let y = l.world.at(child)[1];
                assert!((y - (before.1 - now)).abs() < 0.02, "{y} {before:?} {now}");
            }
        }
        // A jump to anywhere shows items at once.
        l.scroll_to(random.below(20_000) as f32);
    }
}

#[test]
fn upward_from_the_end() {
    let mut random = Random::new(7);
    for _ in 0..20 {
        let gap = random.below(3) as f32 * 2.0;
        // Those at the start decide what is assumed for the others, and are higher or lower.
        let (first, others) = (10 + random.below(300), 10 + random.below(90));
        let height = |n: u32, random: &mut Random| {
            let most = if n < 20 { first } else { others };
            5.0 + random.below(most) as f32
        };
        let items: Vec<(u32, f32)> = (0..200).map(|n| (n, height(n, &mut random))).collect();
        let mut l = list(items.clone(), gap);
        for _ in 0..5 {
            l.scroll_to(1e9);
        }
        let mut up = 0.0;
        loop {
            let by = 1.0 + random.below(180) as f32;
            if l.offset() < by {
                break;
            }
            l.scroll_to(l.offset() - by);
            up += by;
            // The end of the last item, and from there upward.
            let mut y = 200.0 - 3.0 + up;
            let mut expected = (0, 0.0);
            for &(n, height) in items.iter().rev() {
                if y <= 0.0 {
                    break;
                }
                y -= height;
                expected = (n, y);
                y -= gap;
            }
            if expected.0 == 0 {
                break;
            }
            let found = l.first();
            assert_eq!(found.0, expected.0, "{up} above the end");
            assert!(
                (found.1 - expected.1).abs() < 0.02,
                "{found:?} {expected:?}"
            );
        }
        assert!(up > 500.0, "{up}");
    }
}

#[test]
fn items_come_and_go_above() {
    let mut random = Random::new(9);
    let r = &mut random;
    for _ in 0..15 {
        let mut name = 1000;
        let items = (0..200).map(|n| (n, 10.0 + r.below(50) as f32)).collect();
        let mut l = list(items, 4.0);
        for _ in 0..30 {
            l.scroll_to(l.offset() + r.below(400) as f32 - 150.0);
            let count = l.items.borrow().len() as u32;
            let (first, y) = l.first();
            let watched = l.items.borrow()[first as usize].0;
            let at = r.below(count + 1);
            let removed = r.below(4).min(count - at);
            let added = r.below(4);
            let new: Vec<(u32, f32)> = (0..added)
                .map(|_| {
                    name += 1;
                    (name, 10.0 + r.below(50) as f32)
                })
                .collect();
            l.items
                .borrow_mut()
                .splice(at as usize..(at + removed) as usize, new);
            l.world.scene.splice_items(l.node, at, removed, added);
            let far_from_the_end = {
                let (offset, viewport, content) = l.world.scene.scroll_state(l.scroll).unwrap();
                offset.y > 0.0 && offset.y + viewport.height + 200.0 < content.height
            };
            l.world.check();
            l.is_filled();
            let place = l.items.borrow().iter().position(|&(n, _)| n == watched);
            let range = l.world.scene.items(l.node).unwrap();
            if let Some(place) = place.filter(|&p| far_from_the_end && range.contains(&(p as u32)))
            {
                let child = l.world.child(l.node, place - range.start as usize);
                let now = l.world.at(child)[1];
                assert!((now - y).abs() < 0.02, "{now} instead of {y}");
            }
        }
    }
}

/// With the upper edge in the gap after an item, nothing is seen of that one. So the next one stays where it is.
#[test]
fn something_comes_right_above_what_is_seen() {
    let mut l = list((0..200).map(|n| (n, 20.0)).collect(), 10.0);
    l.scroll_to(30.0 + 3.0 + 50.0 * 30.0 + 25.0);
    assert_eq!(l.first(), (51, 5.0));
    l.items.borrow_mut().insert(51, (1000, 40.0));
    l.world.scene.splice_items(l.node, 51, 0, 1);
    l.world.check();
    l.is_filled();
    let range = l.world.scene.items(l.node).unwrap();
    let child = l.world.child(l.node, (52 - range.start) as usize);
    assert_eq!(l.world.at(child)[1], 5.0);
}

#[test]
fn something_above_the_list_changes() {
    let mut l = list((0..200).map(|n| (n, 20.0 + (n % 7) as f32)).collect(), 4.0);
    l.scroll_to(1000.0);
    let (offset, first) = (l.offset(), l.first());
    let head = block(50.0, 70.0, 0xff).build(&mut l.world.scene);
    let next = l.world.child(l.scroll, 0);
    l.world.scene.insert(l.scroll, head, Some(next));
    l.world.check();
    l.is_filled();
    assert_eq!((l.offset(), l.first()), (offset + 70.0, first));
    l.world.scene.remove(head);
    l.world.check();
    l.is_filled();
    assert_eq!((l.offset(), l.first()), (offset, first));
}

/// Then only what is below it is seen, and that stays where it is.
#[test]
fn a_list_changes_above_what_is_seen() {
    let mut l = list((0..60).map(|n| (n, 20.0)).collect(), 0.0);
    let below = l.world.add_to(l.scroll, block(50.0, 1000.0, 0xff));
    l.world.check();
    // The items that exist are those from the start, because none can be seen here.
    let end = 30.0 + 6.0 + 60.0 * 20.0;
    l.world
        .scene
        .scroll_to(l.scroll, Point::new(0.0, end + 100.0));
    l.world.check();
    assert_eq!(l.world.at(below)[1], -100.0);
    for (at, removed, added, height) in [(60, 0, 2, 50.0), (0, 0, 3, 35.0), (57, 4, 0, 0.0)] {
        let new = (0..added).map(|n| (1000 + n, height));
        let gone = at as usize..(at + removed) as usize;
        l.items.borrow_mut().splice(gone, new);
        l.world.scene.splice_items(l.node, at, removed, added);
        l.world.check();
        assert_eq!(l.world.at(below)[1], -100.0);
    }
    // On the way back they are there in the first frame that shows the list.
    l.scroll_to(1000.0);
    assert!(l.first().0 > 0);
}

#[test]
fn counts_can_change() {
    let mut l = list(Vec::new(), 0.0);
    l.is_filled();
    assert_eq!(l.world.at(l.node)[3], 6.0);
    for count in [3, 1000, 5, 0, 40] {
        *l.items.borrow_mut() = (0..count).map(|n| (n, 25.0)).collect();
        l.world.scene.set_items(l.node, count);
        l.world.check();
        l.is_filled();
        l.scroll_to(1e9);
    }
}

#[test]
fn without_a_scroll_the_window_counts() {
    let mut world = World::new(100.0, 200.0);
    let items = Rc::new(RefCell::new((0..1000).map(|n| (n, 20.0)).collect()));
    follow(&mut world, &items);
    let node = world.add(lazy());
    world.scene.set_items(node, 1000);
    world.check();
    let range = world.scene.items(node).unwrap();
    assert_eq!(range.start, 0);
    assert!((10..40).contains(&range.end), "{range:?}");
}

#[test]
fn a_program_that_makes_too_few_items() {
    let mut world = World::new(100.0, 200.0);
    let node = world.add(lazy());
    world.host.items = Some(Box::new(|scene, node, _| {
        if scene.children(node).next().is_none() {
            let child = item(1, 10.0).build(scene);
            scene.insert(node, child, None);
        }
    }));
    world.scene.set_items(node, 1000);
    let frame = world.check();
    assert_eq!(frame.next, None);
    assert!(world.frame().is_unchanged());
}

/// The height of such an item depends on the space that is left for others, which depends on its height. The sums are
/// rounded, but that is no reason to go on forever.
#[test]
fn an_item_that_is_as_high_as_a_part_of_all() {
    let mut r = Random::new(3);
    for _ in 0..40 {
        let items = (0..60).map(|n| (n, 5.0 + r.below(200) as f32 / 4.0));
        let mut l = list(items.collect(), 2.0);
        let part = l.world.scene.define_style(StyleDef {
            base: vec![(
                PropId::Height,
                StyleValue::Const(Value::Extent(Extent::Ratio(0.75))),
            )],
            rules: Vec::new(),
        });
        let child = l.world.child(l.node, 6);
        l.world.scene.add_layer(child, part);
        let rests = (0..40).any(|_| l.world.check().next.is_none());
        assert!(rests);
        assert!(l.world.frame().is_unchanged());
    }
}

/// Items get their real heights, which moves the others, but what is around the list has a height of its own. So there is nothing to scroll to.
#[test]
fn beyond_what_is_around_it() {
    for (tall, count) in [(2, 30), (3, 60), (5, 90)] {
        let mut world = World::new(100.0, 200.0);
        let items = (0..count).map(|n| (n, if n % tall == 0 { 70.0 } else { 10.0 }));
        follow(&mut world, &Rc::new(RefCell::new(items.collect())));
        let around = row()
            .size(100.0, 0.0)
            .p(PropId::Align, Value::Enum(Align::Center as u8));
        let scroll = view(NodeKind::Scroll)
            .size(100.0, 0.0)
            .slot(PropId::Height, 0);
        let scroll = world.add(scroll.with([around.with([lazy()])]));
        let node = world.child(world.child(scroll, 0), 0);
        world.scene.set_items(node, count);
        world.check();
        for height in [200.0, 100.0, 180.0] {
            world.set(scroll, 0, px(height));
            world.check();
            let (offset, viewport, content) = world.scene.scroll_state(scroll).unwrap();
            assert_eq!((offset.y, content.height), (0.0, viewport.height));
        }
    }
}
