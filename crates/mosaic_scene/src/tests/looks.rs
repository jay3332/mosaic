//! Borders with a color for each edge, rings that aren't passed on, and views that can be cut short.

use std::rc::Rc;

use mosaic_abi::{Align, Anchor, Extent, LineStyle, NodeKind, Overflow, PropId};

use super::{Spec, World, block, column, row, string, text, view};
use crate::{Motion, NodeId, Value};

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0x00ff_00ff;
const BLUE: u32 = 0x0000_ffff;
const GRAY: u32 = 0x8080_80ff;
const WHITE: u32 = 0xffff_ffff;

fn pixel(world: &World, x: i32, y: i32) -> u32 {
    let [r, g, b, a] = world.pixels.get(x, y).to_le_bytes();
    u32::from_be_bytes([r, g, b, a])
}

fn curve(ms: f32) -> Value {
    Value::Motion(Rc::new(Motion::Curve {
        duration: ms,
        points: [0.0, 0.0, 1.0, 1.0],
        delay: 0.0,
    }))
}

/// 40 by 40 at the start of the window, with edges of 10 px: red, green, blue and gray from the top on.
fn frame_of_four() -> Spec {
    let edges = PropId::BORDER_COLORS.into_iter().zip(0..);
    let spec = block(40.0, 40.0, WHITE).border(10.0, 0);
    edges.fold(spec, |spec, (prop, slot)| spec.slot(prop, slot))
}

fn paint_four(world: &mut World, node: NodeId) {
    for (at, color) in [RED, GREEN, BLUE, GRAY].into_iter().enumerate() {
        world.set(node, at as u8, Value::Color(color));
    }
}

/// The corners are divided from the outer to the inner corner, and the logical sides follow the direction of reading.
#[test]
fn each_edge_has_its_own_color() {
    let mut world = World::new(80.0, 60.0);
    let node = world.add(frame_of_four());
    paint_four(&mut world, node);
    world.check();
    // The middles of the four edges, then both halves of each corner.
    let seen = |world: &World, x: i32| {
        let points = [
            (20, 5),
            (35, 20),
            (20, 35),
            (5, 20),
            (7, 2),
            (2, 7),
            (32, 2),
            (37, 7),
            (32, 37),
            (37, 32),
            (7, 37),
            (2, 32),
            (20, 20),
        ];
        points.map(|(px, py)| pixel(world, x + px, py))
    };
    let expected = |end: u32, start: u32| {
        // On the screen `end` is right and `start` is left, or the other way around.
        [
            RED, end, BLUE, start, RED, start, RED, end, BLUE, end, BLUE, start, WHITE,
        ]
    };
    assert_eq!(seen(&world, 0), expected(GREEN, GRAY));
    world.scene.set_rtl(true);
    world.check();
    assert_eq!(world.at(node)[0], 40.0);
    assert_eq!(seen(&world, 40), expected(GRAY, GREEN));
}

/// One edge changes its color while the others keep theirs, and only the border is painted again.
#[test]
fn the_color_of_one_edge_moves() {
    let mut world = World::new(60.0, 60.0);
    let node = world.add(frame_of_four().p(PropId::Animate, curve(160.0)));
    paint_four(&mut world, node);
    world.check();
    world.check();
    world.set(node, 0, Value::Color(BLUE));
    let mut between = 0;
    for _ in 0..14 {
        let frame = world.check();
        assert!(frame.damage.iter().all(|area| area.right <= 40));
        let top = pixel(&world, 20, 5);
        between += usize::from(top != RED && top != BLUE);
        assert_eq!(pixel(&world, 35, 20), GREEN);
        assert_eq!(pixel(&world, 5, 20), GRAY);
    }
    assert!(between > 5, "{between} steps between the colors");
    assert_eq!(pixel(&world, 20, 5), BLUE);
}

/// Dots at one edge and a line at the next. An edge without width has no part in the corner.
#[test]
fn each_edge_has_its_own_style() {
    let mut world = World::new(100.0, 60.0);
    let dashed = Value::Enum(LineStyle::Dashed as u8);
    world.add(
        block(80.0, 40.0, WHITE)
            .border(4.0, RED)
            .f(PropId::BorderStart, 0.0)
            .p(PropId::BorderTopStyle, dashed),
    );
    world.check();
    let along = |from: (i32, i32), step: (i32, i32), count: i32| {
        (0..count)
            .filter(|n| pixel(&world, from.0 + step.0 * n, from.1 + step.1 * n) == RED)
            .count() as i32
    };
    let top = along((0, 2), (1, 0), 76);
    assert!((30..60).contains(&top), "{top} of 76 are painted");
    assert_eq!(along((78, 6), (0, 1), 30), 30);
    assert_eq!(along((0, 38), (1, 0), 76), 76);
    assert_eq!(along((1, 6), (0, 1), 30), 0);
}

/// A ring that can't be seen is for the view itself. What is inside has the one from around it.
#[test]
fn a_ring_that_cant_be_seen_isnt_passed_on() {
    let mut world = World::new(100.0, 100.0);
    let node = world.add(
        column()
            .p(PropId::FocusRing, Value::Color(RED))
            .with([column()
                .slot(PropId::FocusRing, 0)
                .with([column().with([text("inside")])])]),
    );
    let middle = world.child(node, 0);
    let inner = world.child(world.child(middle, 0), 0);
    let mut rings = |ring: u32| {
        world.set(middle, 0, Value::Color(ring));
        world.check();
        [middle, inner].map(|node| world.scene.prop(node, PropId::FocusRing))
    };
    let colors = |own, inside| [Value::Color(own), Value::Color(inside)];
    assert_eq!(rings(0), colors(0, RED));
    assert_eq!(rings(GREEN), colors(GREEN, GREEN));
    assert_eq!(rings(0x1234_5600), colors(0x1234_5600, RED));
    world.scene.set(middle, 0, 0, Value::Unset);
    world.check();
    assert_eq!(
        world.scene.prop(inner, PropId::FocusRing),
        Value::Color(RED)
    );
}

/// The text paints the ring of a link in it.
#[test]
fn the_ring_of_a_link_gets_another_color() {
    let mut world = World::new(100.0, 60.0);
    let link = view(NodeKind::Span)
        .p(PropId::Text, string("link"))
        .p(PropId::Href, string("/there"));
    let node = world.add(
        column()
            .pad(10.0)
            .with([text("").slot(PropId::FocusRing, 0).with([link])]),
    );
    let words = world.child(node, 0);
    world.set(words, 0, Value::Color(RED));
    world.check();
    world.scene.focus(Some(world.child(words, 0)), true);
    world.check();
    for color in [GREEN, 0, BLUE] {
        let before = world.pixels.clone();
        world.set(words, 0, Value::Color(color));
        world.check();
        assert!(before != world.pixels);
    }
}

/// `clip` decides how small a view can be, so it is laid out again when that changes.
#[test]
fn what_is_cut_can_be_cut_short() {
    let mut world = World::new(100.0, 60.0);
    let node = world.add(
        column().size(100.0, 60.0).with([
            column()
                .slot(PropId::Clip, 0)
                .with([block(20.0, 80.0, RED), block(20.0, 80.0, GREEN)]),
            block(100.0, 20.0, BLUE),
        ]),
    );
    let cut = world.child(node, 0);
    let last = world.child(node, 1);
    world.set(cut, 0, Value::Bool(false));
    world.check();
    assert_eq!(world.at(cut)[3], 160.0);
    world.set(cut, 0, Value::Bool(true));
    world.check();
    assert_eq!((world.at(cut)[3], world.at(last)[1]), (40.0, 40.0));
    assert_eq!(pixel(&world, 10, 50), BLUE);
    world.set(cut, 0, Value::Bool(false));
    world.check();
    assert_eq!((world.at(cut)[3], world.at(last)[1]), (160.0, 160.0));
}

/// The same in a row, where the least width counts.
#[test]
fn what_is_cut_can_be_narrow() {
    let mut world = World::new(100.0, 60.0);
    let part = |clip| {
        row()
            .p(PropId::Clip, Value::Bool(clip))
            .with([block(70.0, 20.0, RED)])
    };
    let node = world.add(row().size(100.0, 60.0).with([part(true), part(false)]));
    world.check();
    let widths = [0, 1].map(|n| world.at(world.child(node, n))[2]);
    assert_eq!(widths, [30.0, 70.0]);
}

/// A field with several lines shows fewer if there is no room, and at least one.
#[test]
fn a_field_can_be_cut_short() {
    let lines = "one\ntwo\nthree\nfour\nfive\nsix";
    for (room, least) in [(70.0, false), (10.0, true)] {
        let mut world = World::new(200.0, 200.0);
        let node = world.add(
            column().size(200.0, room).with([view(NodeKind::TextInput)
                .p(PropId::Multiline, Value::Bool(true))
                .p(PropId::Value, string(lines))
                .font(16.0, 20.0, 400)
                .wide()]),
        );
        world.check();
        let height = world.at(world.child(node, 0))[3];
        assert_eq!(height, if least { 20.0 } else { room });
    }
}

/// A layer of a view is as wide as its content asks. One of the window fills it if something inside fills.
#[test]
fn layers_of_views_dont_fill_the_window() {
    for (anchor, width) in [(Anchor::Below, 60.0), (Anchor::Window, 300.0)] {
        let mut world = World::new(300.0, 200.0);
        let node = world.add(
            block(40.0, 10.0, RED).with([view(NodeKind::Layer)
                .p(PropId::Anchor, Value::Enum(anchor as u8))
                .with([column()
                    .wide()
                    .with([block(60.0, 20.0, BLUE), block(10.0, 10.0, GREEN).wide()])])]),
        );
        world.check();
        let layer = world.child(node, 0);
        assert_eq!(world.at(layer)[2], width, "{anchor:?}");
    }
}

/// A bar behind a text is as wide as the text, not as the room.
#[test]
fn what_fills_a_box_follows_the_others() {
    let mut world = World::new(300.0, 100.0);
    let bar = || block(5.0, 4.0, BLUE).wide();
    let start = |spec: Spec| spec.p(PropId::AlignSelf, Value::Enum(Align::Start as u8));
    let both = world.add(start(
        view(NodeKind::Box).with([bar(), block(90.0, 30.0, RED)]),
    ));
    let alone = world.add(start(view(NodeKind::Box).with([bar()])));
    world.check();
    assert_eq!(world.at(both)[2..], [90.0, 30.0]);
    assert_eq!(world.at(world.child(both, 0))[2], 90.0);
    assert_eq!(world.at(alone)[2], 300.0);
}

/// A word that is longer than its place in a column is broken. In a row it isn't.
#[test]
fn long_words_break_in_columns() {
    let mut world = World::new(300.0, 200.0);
    let word = || text("Donaudampfschifffahrtsgesellschaft").font(16.0, 20.0, 400);
    let node = world.add(
        column()
            .size(100.0, 200.0)
            .p(PropId::Align, Value::Enum(Align::Start as u8))
            .with([word(), row().with([word()])]),
    );
    world.check();
    let broken = world.at(world.child(node, 0));
    assert!(broken[2] <= 100.0 && broken[3] >= 60.0, "{broken:?}");
    let whole = world.at(world.child(world.child(node, 1), 0));
    assert!(whole[2] > 200.0 && whole[3] == 20.0, "{whole:?}");
}

/// The window's outermost view knows its height, so a part of it can be asked for.
#[test]
fn the_whole_height_of_the_window() {
    let mut world = World::new(300.0, 200.0);
    let part = |by| Value::Extent(Extent::Ratio(by));
    let node = world.add(
        column()
            .p(PropId::Height, part(1.0))
            .with([block(10.0, 0.0, RED).p(PropId::Height, part(0.5))]),
    );
    world.check();
    assert_eq!(world.at(node)[3], 200.0);
    assert_eq!(world.at(world.child(node, 0))[3], 100.0);
}

/// It stays the height of the window if there is more in it.
#[test]
fn the_height_of_the_window_with_too_much_in_it() {
    let mut world = World::new(300.0, 200.0);
    let whole = Value::Extent(Extent::Ratio(1.0));
    let node = world.add(
        column().p(PropId::Height, whole).with([
            column()
                .p(PropId::Clip, Value::Bool(true))
                .with([block(10.0, 900.0, RED)]),
            block(10.0, 30.0, GREEN),
        ]),
    );
    world.check();
    assert_eq!(world.at(node)[3], 200.0);
    assert_eq!(world.at(world.child(node, 0))[3], 170.0);
}

/// `size` is that of the drawing, and `pad` comes on top.
#[test]
fn the_size_of_an_icon_is_that_of_the_drawing() {
    let mut world = World::new(300.0, 200.0);
    let node = world.add(
        row()
            .p(PropId::Align, Value::Enum(Align::Start as u8))
            .with([view(NodeKind::Icon).size(24.0, 24.0).pad(6.0)]),
    );
    world.check();
    assert_eq!(world.at(world.child(node, 0))[2..], [36.0, 36.0]);
}

/// Without `max_lines`, dots at the end mean one line, and anything else any number. 0 is always any number.
#[test]
fn how_many_lines_a_text_has() {
    let mut world = World::new(100.0, 800.0);
    let words = || {
        text("one two three four five six seven eight")
            .font(16.0, 20.0, 400)
            .slot(PropId::MaxLines, 0)
    };
    let dots = Value::Enum(Overflow::Ellipsis as u8);
    let node = world.add(column().with([words(), words().p(PropId::Overflow, dots)]));
    let both = [0, 1].map(|n| world.child(node, n));
    let mut lines = |value: Value| {
        for text in both {
            world.set(text, 0, value.clone());
        }
        world.check();
        both.map(|text| world.at(text)[3] / 20.0)
    };
    let all = lines(Value::I32(0));
    assert!(all[0] > 2.0 && all[0] == all[1], "{all:?}");
    assert_eq!(lines(Value::Unset), [all[0], 1.0]);
    assert_eq!(lines(Value::I32(2)), [2.0, 2.0]);
    assert_eq!(lines(Value::Unset), [all[0], 1.0]);
}
