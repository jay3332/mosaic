//! Scrolls, and moving pixels instead of painting them again.

use mosaic_abi::{Axis, EventId, Extent, NodeKind, PropId, ScrollAlign, ScrollGoal, Sticky};
use mosaic_paint::IRect;

use super::{Call, Spec, World, block, column, row, string, text, view};
use crate::test_util::Random;
use crate::{EventData, Input, NodeId, Point, Size, Value};

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0x00ff_00ff;
const BLUE: u32 = 0x0000_ffff;
const WHITE: u32 = 0xffff_ffff;

fn scroll(axis: Axis) -> Spec {
    view(NodeKind::Scroll).p(PropId::Axis, Value::Enum(axis as u8))
}

fn wheel(world: &mut World, x: f32, y: f32, delta: Point) {
    let time = world.now;
    world.input(Input::Wheel {
        time,
        position: Point::new(x, y),
        delta,
        precise: true,
        modifiers: Default::default(),
    });
}

fn offset(world: &World, node: NodeId) -> Point {
    world.scene.scroll_state(node).expect("a scroll").0
}

/// Rows of different colors with a word in each.
fn rows(count: usize) -> impl Iterator<Item = Spec> {
    (0..count).map(|n| {
        row()
            .wide()
            .p(PropId::Height, super::px(20.0))
            .fill(0x1020_30ff_u32.rotate_left(8 * (n as u32 % 3)) | 0xff)
            .color(WHITE)
            .with([text(["one", "two", "three"][n % 3])])
    })
}

/// The ring of a view reaches over the one after it. It stays where it is if that scrolls.
#[test]
fn under_the_ring_of_what_is_before_it() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        column().p(PropId::FocusRing, Value::Color(RED)).with([
            block(100.0, 20.0, GREEN).on(EventId::Click),
            scroll(Axis::Vertical)
                .size(100.0, 60.0)
                .fill(WHITE)
                .with([column().wide().with(rows(10))]),
        ]),
    );
    world.check();
    world.scene.focus(Some(world.child(node, 0)), true);
    world.check();
    for by in [10.0, 25.0, -5.0] {
        wheel(&mut world, 50.0, 50.0, Point::new(0.0, by));
        assert_eq!(world.check().moves.len(), 1);
    }
}

#[test]
fn stays_within_its_content() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        scroll(Axis::Both)
            .size(100.0, 50.0)
            .pad(5.0)
            .border(1.0, RED)
            .with([block(300.0, 80.0, BLUE)]),
    );
    world.check();
    let (_, viewport, content) = world.scene.scroll_state(node).unwrap();
    assert_eq!(
        (viewport, content),
        (Size::new(98.0, 48.0), Size::new(310.0, 90.0))
    );
    for (to, got) in [
        ((10.0, 20.0), (10.0, 20.0)),
        ((-10.0, 1000.0), (0.0, 42.0)),
        ((f32::INFINITY, f32::NEG_INFINITY), (212.0, 0.0)),
        ((f32::NAN, 7.0), (0.0, 7.0)),
    ] {
        world.scene.scroll_to(node, Point::new(to.0, to.1));
        world.check();
        assert_eq!(offset(&world, node), Point::new(got.0, got.1));
    }
    // Less content moves it back.
    world.scene.scroll_to(node, Point::new(212.0, 42.0));
    world.check();
    let small = world.scene.define_style(block(150.0, 10.0, BLUE).style);
    let child = world.child(node, 0);
    world.scene.add_layer(child, small);
    world.check();
    assert_eq!(offset(&world, node), Point::new(62.0, 0.0));
    // It goes as it came, and only once.
    assert!(world.scene.remove_layer(child, small));
    world.check();
    world.scene.scroll_to(node, Point::new(212.0, 42.0));
    world.check();
    assert_eq!(offset(&world, node), Point::new(212.0, 42.0));
    assert!(!world.scene.remove_layer(child, small));
}

#[test]
fn wheels_reach_the_innermost_scroll_that_can_move() {
    let mut world = World::new(200.0, 100.0);
    let outer = world.add(
        scroll(Axis::Vertical).size(100.0, 100.0).with([
            scroll(Axis::Vertical)
                .size(100.0, 40.0)
                .with([block(50.0, 60.0, BLUE)]),
            block(50.0, 200.0, GREEN),
        ]),
    );
    let inner = world.child(outer, 0);
    world.check();
    let down = Point::new(0.0, 30.0);
    wheel(&mut world, 10.0, 10.0, down);
    world.check();
    assert_eq!(
        [offset(&world, inner).y, offset(&world, outer).y],
        [20.0, 0.0]
    );
    wheel(&mut world, 10.0, 5.0, down);
    world.check();
    assert_eq!(
        [offset(&world, inner).y, offset(&world, outer).y],
        [20.0, 30.0]
    );
    wheel(&mut world, 10.0, 90.0, down);
    world.check();
    assert_eq!(
        [offset(&world, inner).y, offset(&world, outer).y],
        [20.0, 60.0]
    );
    wheel(&mut world, 150.0, 90.0, down);
    assert!(world.check().is_unchanged());
}

#[test]
fn sideways_in_both_directions_of_writing() {
    for rtl in [false, true] {
        let mut world = World::new(200.0, 100.0);
        world.scene.set_rtl(rtl);
        let node = world.add(
            scroll(Axis::Horizontal)
                .size(100.0, 50.0)
                .with([row().with([
                    block(80.0, 50.0, RED),
                    block(80.0, 50.0, GREEN),
                    block(80.0, 50.0, BLUE),
                ])]),
        );
        world.check();
        let last = world.child(world.child(node, 0), 2);
        let sign = if rtl { -1.0 } else { 1.0 };
        world.scene.scroll_to(node, Point::new(sign * 1000.0, 0.0));
        world.check();
        assert_eq!(offset(&world, node).x, sign * 140.0);
        // In a right-to-left window it starts at the right edge, so its other end is at the left one.
        let expected = if rtl { 100.0 } else { 20.0 };
        assert_eq!(world.at(last)[0], expected);
        // The other direction keeps what was in view.
        world.scene.set_rtl(!rtl);
        world.check();
        assert_eq!(offset(&world, node).x, -sign * 140.0);
    }
}

#[test]
fn sticks_to_the_end_while_it_is_there() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        scroll(Axis::Vertical)
            .size(100.0, 100.0)
            .p(PropId::StickToEnd, Value::Bool(true))
            .with(rows(3)),
    );
    let add = |world: &mut World, count| {
        for spec in rows(count) {
            world.add_to(node, spec);
        }
        world.check();
    };
    world.check();
    assert_eq!(offset(&world, node).y, 0.0);
    add(&mut world, 4);
    assert_eq!(offset(&world, node).y, 40.0);
    add(&mut world, 2);
    assert_eq!(offset(&world, node).y, 80.0);
    // Someone reads something further up.
    wheel(&mut world, 10.0, 10.0, Point::new(0.0, -30.0));
    add(&mut world, 1);
    assert_eq!(offset(&world, node).y, 50.0);
    world.scene.scroll_to(node, Point::new(0.0, 1e9));
    add(&mut world, 1);
    assert_eq!(offset(&world, node).y, 120.0);
    world.resize(200.0, 60.0, 1.0);
    world.check();
}

/// A scroll with a column of 20 rows, and its rows.
fn long_page(world: &mut World) -> (NodeId, NodeId, Vec<NodeId>) {
    let node = world.add(
        scroll(Axis::Vertical)
            .size(100.0, 100.0)
            .with([column().with(rows(20))]),
    );
    let page = world.child(node, 0);
    let all = (0..20).map(|n| world.child(page, n)).collect();
    world.check();
    (node, page, all)
}

#[test]
fn holds_on_to_what_is_seen() {
    let mut world = World::new(200.0, 100.0);
    let (node, page, rows) = long_page(&mut world);
    let head = block(100.0, 30.0, RED).build(&mut world.scene);
    // At the start it stays there.
    world.scene.insert(page, head, Some(rows[0]));
    world.check();
    assert_eq!((offset(&world, node).y, world.at(rows[0])[1]), (0.0, 30.0));
    world.scene.remove(head);
    world.check();

    world.scene.scroll_to(node, Point::new(0.0, 50.0));
    world.check();
    assert_eq!(world.at(rows[2])[1], -10.0);
    let head = block(100.0, 30.0, RED).build(&mut world.scene);
    world.scene.insert(page, head, Some(rows[0]));
    world.check();
    assert_eq!(
        (offset(&world, node).y, world.at(rows[2])[1]),
        (80.0, -10.0)
    );
    // What comes below what is seen moves nothing.
    let last = block(100.0, 30.0, RED).build(&mut world.scene);
    world.scene.insert(page, last, Some(rows[3]));
    world.check();
    assert_eq!(offset(&world, node).y, 80.0);
    world.scene.remove(head);
    world.check();
    assert_eq!(
        (offset(&world, node).y, world.at(rows[2])[1]),
        (50.0, -10.0)
    );
    // The next one takes the place of what is gone.
    let next = world.at(last)[1];
    world.scene.remove(rows[2]);
    world.check();
    assert_eq!((offset(&world, node).y, world.at(last)[1]), (30.0, next));
}

#[test]
fn holds_on_to_what_is_inside() {
    let mut world = World::new(200.0, 100.0);
    let part = |slot| {
        column().with([
            block(100.0, 10.0, RED).slot(PropId::Height, slot),
            block(100.0, 90.0, GREEN),
        ])
    };
    let node = world.add(
        scroll(Axis::Vertical)
            .size(100.0, 100.0)
            .with([column().with([part(0), part(1), part(2)])]),
    );
    let page = world.child(node, 0);
    let grow = |world: &mut World, part: usize, height: f32| {
        let head = world.child(world.child(page, part), 0);
        world.set(head, part as u8, super::px(height));
        world.check();
    };
    for part in 0..3 {
        grow(&mut world, part, 10.0);
    }
    // In the second part of the second one.
    world.scene.scroll_to(node, Point::new(0.0, 150.0));
    world.check();
    let seen = world.child(world.child(page, 1), 1);
    for (part, height, expected) in [
        (0, 50.0, 190.0),
        (1, 30.0, 210.0),
        (2, 70.0, 210.0),
        (1, 0.0, 180.0),
        (0, 10.0, 140.0),
    ] {
        grow(&mut world, part, height);
        assert_eq!(offset(&world, node).y, expected);
        assert_eq!(world.at(seen)[1], -40.0);
    }
}

#[test]
fn sorting_carries_nobody_away() {
    let mut world = World::new(200.0, 100.0);
    let (node, page, rows) = long_page(&mut world);
    world.scene.scroll_to(node, Point::new(0.0, 50.0));
    world.check();
    for &row in &rows {
        let first = world.child(page, 0);
        world.scene.insert(page, row, Some(first));
    }
    world.check();
    assert_eq!(world.child(page, 0), rows[19]);
    assert_eq!(offset(&world, node).y, 50.0);
}

#[test]
fn sticky_views_stay_in_their_section() {
    let section = || {
        column().with([
            block(100.0, 10.0, RED).p(PropId::Sticky, Value::Enum(Sticky::Top as u8)),
            block(100.0, 90.0, GREEN),
        ])
    };
    let mut world = World::new(200.0, 100.0);
    let node =
        world.add(
            scroll(Axis::Vertical)
                .size(100.0, 80.0)
                .with([section(), section(), section()]),
        );
    let heads: Vec<NodeId> = (0..3)
        .map(|n| world.child(world.child(node, n), 0))
        .collect();
    world.check();
    for (to, expected) in [
        (0.0, [0.0, 100.0, 200.0]),
        (40.0, [0.0, 60.0, 160.0]),
        // The first section leaves and takes its heading along.
        (95.0, [-5.0, 5.0, 105.0]),
        (150.0, [-60.0, 0.0, 50.0]),
    ] {
        world.scene.scroll_to(node, Point::new(0.0, to));
        world.check();
        let at: Vec<f32> = heads.iter().map(|&h| world.at(h)[1]).collect();
        assert_eq!(at, expected);
    }
}

#[test]
fn moves_pixels_instead_of_painting() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(scroll(Axis::Vertical).size(300.0, 200.0).with(rows(100)));
    world.check();
    world.scene.scroll_to(node, Point::new(0.0, 7.0));
    let frame = world.check();
    assert_eq!(frame.moves.len(), 1);
    assert_eq!((frame.moves[0].x, frame.moves[0].y), (0, -7));
    // What is new, and where the scroll bar is now or was before it was moved along.
    let bar = IRect::new(294, 0, 4, 27);
    assert_eq!(frame.damage, [bar, IRect::new(0, 193, 300, 7)]);
    world.scene.scroll_to(node, Point::new(0.0, 2.0));
    let frame = world.check();
    let painted: usize = frame.damage.iter().map(|r| r.width() * r.height()).sum();
    assert!(painted < 300 * 40, "{frame:?}");
    // Further than what is visible.
    world.scene.scroll_to(node, Point::new(0.0, 900.0));
    let frame = world.check();
    assert_eq!((frame.moves.len(), frame.damage.len()), (0, 1));
    // Less than a pixel is nothing.
    world.scene.scroll_to(node, Point::new(0.0, 900.3));
    assert!(world.check().is_unchanged());
}

#[test]
fn bars_have_the_color_of_the_text() {
    let mut world = World::new(100.0, 100.0);
    let node = world.add(
        scroll(Axis::Vertical)
            .size(100.0, 100.0)
            .slot(PropId::Color, 0)
            .with([block(50.0, 300.0, GREEN)]),
    );
    world.check();
    world.scene.scroll_to(node, Point::new(0.0, 7.0));
    world.check();
    world.set(node, 0, Value::Color(0xff00_00ff));
    // Also compares it with everything painted again.
    assert!(!world.check().is_unchanged());
}

/// Things in and over a scroll that keep pixels from being moved, or need care when they are.
#[test]
fn moves_the_right_pixels_whatever_is_around() {
    let mut random = Random::new(11);
    let r = &mut random;
    let mut moved = 0;
    for _ in 0..60 {
        let scale = [1.0, 1.25, 1.5, 2.0][r.below(4) as usize];
        let mut world = World::new(200.0, 160.0);
        world.resize(200.0, 160.0, scale);
        let mut inside: Vec<Spec> = rows(20).collect();
        let sticky = r.below(3) == 0;
        if sticky {
            inside[2] = inside[2]
                .clone()
                .p(PropId::Sticky, Value::Enum(Sticky::Top as u8));
        }
        if r.below(4) == 0 {
            inside[4] = inside[4]
                .clone()
                .f(PropId::BackdropBlur, 4.0)
                .fill(0xffff_ff40);
        }
        if r.below(4) == 0 {
            inside[5] = inside[5].clone().f(PropId::Rotate, 10.0);
            world.allowed = 1;
        }
        if r.below(4) == 0 {
            // A scroll in the scroll.
            inside[3] = scroll(Axis::Vertical)
                .size(80.0, 50.0)
                .with(rows(6).collect::<Vec<_>>());
        }
        let mut outer = scroll(Axis::Vertical)
            .size(120.0, 90.0)
            .f(PropId::OffsetX, r.below(20) as f32)
            .f(PropId::OffsetY, r.below(20) as f32 / 3.0);
        match r.below(8) {
            0 => outer = outer.radius(12.0),
            1 => outer = outer.f(PropId::Opacity, 0.5),
            2 => outer = outer.fill(0xffff_0080),
            3 => outer = outer.f(PropId::Rotate, 3.0),
            4 => outer = outer.border(3.0, RED).pad(4.0),
            5 => outer = outer.f(PropId::Blur, 2.0),
            _ => {}
        }
        let mut specs = vec![outer.with(inside)];
        if r.below(3) == 0 {
            specs.insert(0, block(60.0, 20.0, RED));
        }
        if r.below(3) == 0 {
            // Something in front of a part of it.
            specs.push(block(50.0, 30.0, BLUE).f(PropId::OffsetY, -40.0));
        }
        let node = world.add(column().with(specs));
        world.check();
        let scroll = world
            .scene
            .children(node)
            .find(|&n| world.scene.kind(n) == Some(NodeKind::Scroll))
            .unwrap();
        for _ in 0..12 {
            let y = offset(&world, scroll).y + r.below(61) as f32 - 30.0;
            world.scene.scroll_to(scroll, Point::new(0.0, y));
            if r.below(3) == 0 {
                // Something changes at the same time.
                let inner = world.child(scroll, r.below(20) as usize);
                let style = world.scene.define_style(row().fill(GREEN).style);
                world.scene.add_layer(inner, style);
            }
            moved += world.check().moves.len();
        }
    }
    assert!(moved > 200, "{moved}");
}

#[test]
fn says_when_it_scrolled() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        scroll(Axis::Vertical)
            .p(PropId::Width, Value::Extent(Extent::Px(100.0)))
            .p(PropId::Height, Value::Extent(Extent::Px(50.0)))
            .on(EventId::Scroll)
            .with([block(100.0, 200.0, RED)]),
    );
    let told = |world: &mut World| -> Vec<EventData> {
        let calls = world.host.take().into_iter();
        calls
            .filter_map(|call| match call {
                Call::Event(n, EventId::Scroll, data) if n == node => Some(data),
                _ => None,
            })
            .collect()
    };
    let at = |y: f32| EventData::Scroll {
        offset: Point::new(0.0, y),
        viewport: Size::new(100.0, 50.0),
        content: Size::new(100.0, 200.0),
    };
    // Its sizes are news, also at 0. After that, nothing has changed.
    world.check();
    assert_eq!(told(&mut world), [at(0.0)]);
    world.check();
    assert_eq!(told(&mut world), []);
    // Once in a frame, however often it moved.
    wheel(&mut world, 5.0, 5.0, Point::new(0.0, 10.0));
    wheel(&mut world, 5.0, 5.0, Point::new(0.0, 10.0));
    world.check();
    assert_eq!(told(&mut world), [at(20.0)]);
}

#[test]
fn a_page_as_high_as_the_window_scrolls() {
    let whole = |spec: Spec| {
        spec.p(PropId::Width, Value::Extent(Extent::Ratio(1.0)))
            .p(PropId::Height, Value::Extent(Extent::Ratio(1.0)))
    };
    let mut world = World::new(300.0, 400.0);
    let page = world.add(
        whole(view(NodeKind::Box))
            .with([whole(view(NodeKind::Scroll)).with([block(20.0, 960.0, RED)])]),
    );
    let scroll = world.child(page, 0);
    world.check();
    assert_eq!(world.at(page), [0.0, 0.0, 300.0, 400.0]);
    assert_eq!(world.at(scroll), [0.0, 0.0, 300.0, 400.0]);
}

/// Only one that starts somewhere else than at 0 has an event for its first layout.
#[test]
fn where_a_scroll_starts() {
    let mut world = World::new(200.0, 100.0);
    let one = |sticks: bool| {
        scroll(Axis::Vertical)
            .p(PropId::Width, Value::Extent(Extent::Px(100.0)))
            .slot(PropId::Height, 0)
            .p(PropId::StickToEnd, Value::Bool(sticks))
            .on(EventId::Scroll)
            .with([block(100.0, 200.0, RED)])
    };
    let told = |world: &mut World| -> Vec<(NodeId, f32)> {
        let calls = world.host.take().into_iter();
        let offsets = calls.filter_map(|call| match call {
            Call::Event(node, EventId::Scroll, EventData::Scroll { offset, .. }) => {
                Some((node, offset.y))
            }
            _ => None,
        });
        offsets.collect()
    };
    let at_start = world.add(one(false));
    let at_end = world.add(one(true));
    for node in [at_start, at_end] {
        world.set(node, 0, Value::Extent(Extent::Px(50.0)));
    }
    world.check();
    assert_eq!(told(&mut world), [(at_start, 0.0), (at_end, 150.0)]);
    world.check();
    assert_eq!(told(&mut world), []);
    // Later, each change of its size is told too.
    world.set(at_start, 0, Value::Extent(Extent::Px(60.0)));
    world.check();
    assert_eq!(told(&mut world), [(at_start, 0.0)]);
}

/// A scroll of 100 by 50px that tells where it is, and has a `position`.
fn placed(axis: Axis) -> Spec {
    scroll(axis)
        .size(100.0, 50.0)
        .slot(PropId::ScrollGoal, 0)
        .slot(PropId::ScrollX, 1)
        .slot(PropId::ScrollY, 2)
        .slot(PropId::ScrollName, 3)
        .slot(PropId::ScrollAlign, 4)
        .on(EventId::Scroll)
}

fn want(world: &mut World, node: NodeId, goal: ScrollGoal, x: f32, y: f32) {
    world.set(node, 0, Value::Enum(goal as u8));
    world.set(node, 1, Value::F32(x));
    world.set(node, 2, Value::F32(y));
}

fn want_view(world: &mut World, node: NodeId, name: &str, align: ScrollAlign) {
    want(world, node, ScrollGoal::Item, 0.0, 0.0);
    world.set(node, 3, string(name));
    world.set(node, 4, Value::Enum(align as u8));
}

fn told_of(world: &mut World) -> Vec<f32> {
    let calls = world.host.take().into_iter();
    let offsets = calls.filter_map(|call| match call {
        Call::Event(_, EventId::Scroll, EventData::Scroll { offset, .. }) => Some(offset.y),
        _ => None,
    });
    offsets.collect()
}

#[test]
fn goes_where_the_program_wants() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(placed(Axis::Vertical).with([block(100.0, 400.0, RED)]));
    want(&mut world, node, ScrollGoal::At, 0.0, 120.0);
    // In the first frame already.
    world.check();
    assert_eq!(offset(&world, node).y, 120.0);
    assert_eq!(told_of(&mut world), [120.0]);
    want(&mut world, node, ScrollGoal::End, 0.0, 0.0);
    world.check();
    assert_eq!(told_of(&mut world), [350.0]);
    // The program gives back what it was told, and that moves nothing, also not later.
    want(&mut world, node, ScrollGoal::Nowhere, 0.0, 350.0);
    world.check();
    wheel(&mut world, 5.0, 5.0, Point::new(0.0, -50.0));
    world.check();
    assert_eq!(told_of(&mut world), [300.0]);
    want(&mut world, node, ScrollGoal::Nowhere, 0.0, 300.0);
    world.check();
    assert_eq!(offset(&world, node).y, 300.0);
    // What another scroll has told, or this one long ago, is a place to go to. Nobody has to hear of it.
    want(&mut world, node, ScrollGoal::Nowhere, 0.0, 80.0);
    world.check();
    assert_eq!(offset(&world, node).y, 80.0);
    assert_eq!(told_of(&mut world), []);
    want(&mut world, node, ScrollGoal::Start, 0.0, 0.0);
    world.check();
    assert_eq!(offset(&world, node).y, 0.0);
}

#[test]
fn waits_for_what_is_not_there_yet() {
    for goal in [ScrollGoal::At, ScrollGoal::Nowhere] {
        let mut world = World::new(200.0, 100.0);
        let node = world.add(placed(Axis::Vertical).with([block(100.0, 60.0, RED)]));
        want(&mut world, node, goal, 0.0, 150.0);
        world.check();
        assert_eq!(offset(&world, node).y, 10.0);
        // It tells where it is, which the program gives back. It still wants to go on.
        want(&mut world, node, ScrollGoal::Nowhere, 0.0, 10.0);
        world.check();
        world.add_to(node, block(100.0, 60.0, GREEN));
        world.check();
        assert_eq!(offset(&world, node).y, 70.0);
        world.add_to(node, block(100.0, 400.0, BLUE));
        world.check();
        assert_eq!(offset(&world, node).y, 150.0);
        // Once there, it is free.
        world.add_to(node, block(100.0, 400.0, RED));
        wheel(&mut world, 5.0, 5.0, Point::new(0.0, 20.0));
        world.check();
        assert_eq!(offset(&world, node).y, 170.0);
    }
}

#[test]
fn stops_waiting_when_somebody_scrolls() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(placed(Axis::Vertical).with([block(100.0, 100.0, RED)]));
    want(&mut world, node, ScrollGoal::At, 0.0, 300.0);
    world.check();
    assert_eq!(offset(&world, node).y, 50.0);
    wheel(&mut world, 5.0, 5.0, Point::new(0.0, -20.0));
    world.check();
    world.add_to(node, block(100.0, 900.0, GREEN));
    world.check();
    assert_eq!(offset(&world, node).y, 30.0);
}

#[test]
fn goes_to_a_view() {
    let mut world = World::new(200.0, 100.0);
    let named = |id: &str| block(100.0, 20.0, GREEN).p(PropId::Id, string(id));
    let node = world.add(placed(Axis::Vertical).with([
        block(100.0, 200.0, RED),
        column().with([block(100.0, 100.0, BLUE), named("a"), named("b")]),
        block(100.0, 300.0, RED),
    ]));
    // "a" is at 300, "b" at 320.
    for (name, align, at) in [
        ("a", ScrollAlign::Nearest, 270.0),
        ("b", ScrollAlign::Nearest, 290.0),
        ("a", ScrollAlign::Start, 300.0),
        ("a", ScrollAlign::Center, 285.0),
        ("b", ScrollAlign::End, 290.0),
        // Nobody has this name yet.
        ("c", ScrollAlign::Start, 290.0),
    ] {
        want_view(&mut world, node, name, align);
        world.check();
        assert_eq!(offset(&world, node).y, at, "{name} {align:?}");
    }
    world.add_to(node, named("c"));
    world.add_to(node, block(100.0, 300.0, BLUE));
    world.check();
    assert_eq!(offset(&world, node).y, 640.0);
}

#[test]
fn a_heading_that_stays_covers_nothing_that_was_asked_for() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(placed(Axis::Vertical).with([
        block(100.0, 10.0, RED).p(PropId::Sticky, Value::Enum(Sticky::Top as u8)),
        block(100.0, 200.0, BLUE),
        block(100.0, 20.0, GREEN).p(PropId::Id, string("a")),
        block(100.0, 200.0, BLUE),
    ]));
    want_view(&mut world, node, "a", ScrollAlign::Start);
    world.check();
    assert_eq!(offset(&world, node).y, 200.0);
}

#[test]
fn counts_from_the_start_side() {
    let mut world = World::new(200.0, 100.0);
    world.scene.set_rtl(true);
    let node = world.add(placed(Axis::Horizontal).with([block(400.0, 50.0, RED)]));
    want(&mut world, node, ScrollGoal::At, 40.0, 0.0);
    world.check();
    assert_eq!(offset(&world, node).x, -40.0);
    want(&mut world, node, ScrollGoal::End, 0.0, 0.0);
    world.check();
    assert_eq!(offset(&world, node).x, -300.0);
}
