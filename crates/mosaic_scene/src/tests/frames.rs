//! What a frame asks of the program, in which order, and what it gives back.

use mosaic_abi::{Align, EventId, Fit, Interaction, NodeKind, PropId};
use mosaic_paint::{IRect, Pixmap};

use super::{Call, Spec, World, block, column, px, row, text, view};
use crate::{Cond, EventData, ImageRef, NodeId, Picture, Point, Rect, Size, Value};

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0x00ff_00ff;
const BLUE: u32 = 0x0000_ffff;

fn picture(width: u32, height: u32) -> Picture {
    let mut pixels = Pixmap::new(width, height);
    pixels
        .pixels_mut()
        .fill(u32::from_ne_bytes([0, 0, 255, 255]));
    Picture::new(mosaic_paint::Image::new(pixels))
}

#[test]
fn nothing_to_do() {
    let mut world = World::new(200.0, 100.0);
    world.add(column().with([text("a"), block(5.0, 5.0, RED)]));
    let first = world.check();
    assert_eq!(first.damage, [IRect::new(0, 0, 200, 100)]);
    assert_eq!(first.next, None);
    world.host.take();
    let calls = world.host.arranged;
    for _ in 0..3 {
        let frame = world.frame();
        assert!(frame.is_unchanged());
        assert_eq!(frame.next, None);
    }
    assert_eq!(world.host.take(), vec![Call::Mounted; 3]);
    assert_eq!(world.host.arranged, calls);
}

#[test]
fn timers_wake_the_program() {
    let mut world = World::new(200.0, 100.0);
    world.host.wake = Some(1000.0);
    assert_eq!(world.frame().next, Some(1000.0));
    assert!(!world.host.take().contains(&Call::Settle));
    world.now = 990.0;
    world.host.settle = Some(Box::new(|scene| {
        let node = block(10.0, 10.0, RED).build(scene);
        scene.insert(scene.root(), node, None);
    }));
    // What the timer changes is in the same picture.
    world.frame();
    assert_eq!(world.scene.children(world.scene.root()).count(), 1);
    assert_eq!(world.host.take()[0], Call::Settle);
}

#[test]
fn time_does_not_go_back() {
    let mut world = World::new(200.0, 100.0);
    world.host.wake = Some(500.0);
    world.now = 600.0;
    world.frame();
    world.host.take();
    world.now = 100.0;
    world.frame();
    assert_eq!(world.scene.now, 616.0);
    assert_eq!(world.host.take()[0], Call::Settle);
    world.now = f64::NAN;
    world.frame();
    assert_eq!(world.scene.now, 616.0);
}

/// Sizes of all components first, then `resize` events with parents before their children, then the turn ends.
#[test]
fn sizes_are_told_in_one_turn() {
    let watched = |spec: Spec| spec.watch().on(EventId::Resize);
    let mut world = World::new(200.0, 100.0);
    let node = world.add(watched(column()).with([
        watched(block(10.0, 10.0, RED).slot(PropId::Width, 0)),
        watched(text("hello")),
        block(10.0, 10.0, RED).on(EventId::Resize),
    ]));
    let children: Vec<NodeId> = world.scene.children(node).collect();
    world.set(children[0], 0, px(20.0));
    world.check();
    let size = |world: &World, node| {
        let [_, _, w, h] = world.at(node);
        Size::new(w, h)
    };
    let event = |world: &World, node| {
        Call::Event(node, EventId::Resize, EventData::Size(size(world, node)))
    };
    let mut expected: Vec<Call> = [node, children[0], children[1]]
        .map(|n| Call::Resized(n, 0, size(&world, n)))
        .to_vec();
    expected.extend([node, children[0], children[1], children[2]].map(|n| event(&world, n)));
    expected.extend([Call::Settle, Call::Mounted]);
    assert_eq!(world.host.take(), expected);
    world.set(children[0], 0, px(30.0));
    world.check();
    let expected = [
        Call::Resized(children[0], 0, Size::new(30.0, 10.0)),
        event(&world, children[0]),
        Call::Settle,
        Call::Mounted,
    ];
    assert_eq!(world.host.take(), expected);
}

/// Each instance hears only of what it uses: a change of the other side alone is no new size for it. Handlers hear of
/// both.
#[test]
fn a_new_size_is_one_that_matters() {
    let mut world = World::new(200.0, 100.0);
    let spec = block(10.0, 10.0, RED)
        .slot(PropId::Width, 0)
        .slot(PropId::Height, 1)
        .watch_sides(true, false)
        .watch_sides(false, true)
        .on(EventId::Resize);
    let node = world.add(spec);
    let mut step = |width: f32, height: f32| {
        world.set(node, 0, px(width));
        world.set(node, 1, px(height));
        world.host.take();
        world.check();
        let mut calls = world.host.take();
        calls.retain(|call| !matches!(call, Call::Settle | Call::Mounted));
        calls
    };
    let heard = |watchers: &[usize], width: f32, height: f32| {
        let size = Size::new(width, height);
        let mut calls: Vec<Call> = watchers
            .iter()
            .map(|&watcher| Call::Resized(node, watcher, size))
            .collect();
        calls.push(Call::Event(node, EventId::Resize, EventData::Size(size)));
        calls
    };
    assert_eq!(step(20.0, 20.0), heard(&[0, 1], 20.0, 20.0));
    assert_eq!(step(30.0, 20.0), heard(&[0], 30.0, 20.0));
    assert_eq!(step(30.0, 40.0), heard(&[1], 30.0, 40.0));
    assert_eq!(step(30.0, 40.0), []);
    assert_eq!(step(10.0, 10.0), heard(&[0, 1], 10.0, 10.0));
}

/// The height changes in the same frame, after the width did. That is the first new size of the one that uses the
/// height, so it doesn't wait for the next frame.
#[test]
fn each_hears_of_one_size_in_a_frame() {
    let mut world = World::new(200.0, 100.0);
    let spec = block(10.0, 10.0, RED)
        .slot(PropId::Width, 0)
        .slot(PropId::Height, 1);
    let node = world.add(spec.watch_sides(true, false).watch_sides(false, true));
    world.set(node, 0, px(10.0));
    world.set(node, 1, px(10.0));
    world.check();
    world.host.take();
    let mut turns = 0;
    world.host.settle = Some(Box::new(move |scene| {
        turns += 1;
        match turns {
            1 => scene.set(node, 0, 1, px(30.0)),
            2 => scene.set(node, 0, 0, px(40.0)),
            _ => {}
        }
    }));
    world.set(node, 0, px(20.0));
    world.frame();
    let resized = |world: &mut World| {
        let mut calls = world.host.take();
        calls.retain(|call| matches!(call, Call::Resized(..)));
        calls
    };
    let expected = [
        Call::Resized(node, 0, Size::new(20.0, 10.0)),
        Call::Resized(node, 1, Size::new(20.0, 30.0)),
    ];
    assert_eq!(resized(&mut world), expected);
    // The width changed a second time.
    world.frame();
    let expected = [Call::Resized(node, 0, Size::new(40.0, 30.0))];
    assert_eq!(resized(&mut world), expected);
}

/// Views without a size have been laid out too, which code that waits for it has to know.
#[test]
fn no_size_is_told_as_well() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(row().with([block(0.0, 0.0, RED).watch()]));
    let node = world.child(node, 0);
    assert!(world.host.take().is_empty());
    world.check();
    let zero = Size::default();
    assert_eq!(world.host.take()[0], Call::Resized(node, 0, zero));
    world.check();
    assert_eq!(world.host.take(), [Call::Mounted]);
}

/// A program that answers each size with another one must not hang. It hears of one size in a frame, besides the first.
#[test]
fn sizes_that_never_settle() {
    let mut world = World::new(500.0, 100.0);
    let node = world.add(
        block(10.0, 10.0, RED)
            .slot(PropId::Width, 0)
            .watch()
            .on(EventId::Resize),
    );
    world.set(node, 0, px(10.0));
    world.check();
    world.host.take();
    world.set(node, 0, px(11.0));
    world.host.event = Some(Box::new(move |scene, node, event, data| {
        if let (EventId::Resize, EventData::Size(size)) = (event, data) {
            scene.set(node, 0, 0, px(size.width + 1.0));
        }
    }));
    for n in 0..5 {
        let frame = world.check();
        assert_eq!(world.at(node)[2], 12.0 + n as f32);
        // There is more to tell, so there has to be another frame.
        assert!(frame.next.is_some());
        let told = world.host.take();
        assert_eq!(
            told.iter()
                .filter(|c| matches!(c, Call::Resized(..)))
                .count(),
            1
        );
    }
}

#[test]
fn hover_is_told_from_the_inside_out_and_back() {
    let on = |spec: Spec| spec.on(EventId::Hover);
    let mut world = World::new(200.0, 100.0);
    let left = on(block(50.0, 50.0, RED)).with([on(block(50.0, 20.0, GREEN))]);
    let node = world.add(on(row()).with([left.clone(), left]));
    let [a, b] = [0, 1].map(|n| world.child(node, n));
    let [c, d] = [a, b].map(|n| world.child(n, 0));
    world.check();
    world.host.take();
    let hover = |node, on| Call::Event(node, EventId::Hover, EventData::Hover(on));
    world.point_at(5.0, 5.0);
    assert_eq!(
        world.host.take(),
        [hover(node, true), hover(a, true), hover(c, true)]
    );
    world.point_at(55.0, 5.0);
    let expected = [
        hover(c, false),
        hover(a, false),
        hover(b, true),
        hover(d, true),
    ];
    assert_eq!(world.host.take(), expected);
    world.point_at(5.0, 5.0);
    world.host.take();
    // Something else comes under the pointer.
    world.scene.remove(c);
    world.check();
    assert!(world.scene.is(a, Interaction::Hovered));
    assert_eq!(world.host.take(), [Call::Mounted]);
    world.scene.remove(a);
    world.check();
    assert_eq!(
        world.host.take(),
        [Call::Mounted, hover(b, true), hover(d, true), Call::Mounted]
    );
}

/// Handlers may take away the very views that events are for.
#[test]
fn handlers_can_change_anything() {
    let on = |spec: Spec| spec.on(EventId::Hover).on(EventId::Focus).on(EventId::Blur);
    let mut world = World::new(200.0, 100.0);
    let node = world.add(on(column()).with([on(row()).with([on(block(50.0, 50.0, RED))])]));
    let middle = world.child(node, 0);
    let inner = world.child(middle, 0);
    world.check();
    world.host.event = Some(Box::new(move |scene, at, _, _| {
        if at == node {
            scene.remove(middle);
            let new = block(30.0, 30.0, BLUE).p(PropId::Focusable, Value::Bool(true));
            let new = new.build(scene);
            scene.insert(node, new, None);
        }
    }));
    world.point_at(5.0, 5.0);
    assert!(!world.scene.is_alive(inner));
    let events: Vec<NodeId> = world
        .host
        .take()
        .into_iter()
        .filter_map(|call| match call {
            Call::Event(node, EventId::Hover, _) => Some(node),
            _ => None,
        })
        .collect();
    assert_eq!(events, [node]);
    world.check();
    world.host.event = Some(Box::new(|scene, at, _, _| {
        scene.focus(None, false);
        scene.remove(at);
    }));
    world.scene.focus(Some(world.child(node, 0)), true);
    world.check();
    assert!(!world.scene.is_alive(node));
    assert_eq!(world.scene.focused(), None);
}

#[test]
fn pictures_are_asked_for_once() {
    let mut world = World::new(200.0, 100.0);
    world.host.images.insert(1, picture(30, 20));
    let image = |n: u32| view(NodeKind::Image).p(PropId::Source, Value::Image(ImageRef(n)));
    let node = world.add(row().with([image(1), image(1), image(2)]));
    world.check();
    // One at hand is part of the first picture.
    assert_eq!(world.at(world.child(node, 0)), [0.0, 0.0, 30.0, 20.0]);
    assert_eq!(world.at(world.child(node, 2))[2..], [0.0, 0.0]);
    let asked = |world: &mut World| -> Vec<Call> {
        let calls = world.host.take().into_iter();
        calls.filter(|c| matches!(c, Call::Image(_))).collect()
    };
    assert_eq!(
        asked(&mut world),
        [Call::Image(ImageRef(1)), Call::Image(ImageRef(2))]
    );
    // The other comes later.
    world.scene.set_image(ImageRef(2), Some(picture(10, 40)));
    world.check();
    assert_eq!(world.at(world.child(node, 2)), [60.0, 0.0, 10.0, 40.0]);
    assert_eq!(asked(&mut world), []);
    world.scene.set_image(ImageRef(1), None);
    world.check();
    assert_eq!(world.at(world.child(node, 1))[2], 0.0);
}

#[test]
fn fitting_pictures() {
    let mut world = World::new(200.0, 100.0);
    world.host.images.insert(1, picture(20, 10));
    let cases = [
        (Fit::Contain, [false, true, false]),
        (Fit::Cover, [true, true, true]),
        (Fit::Fill, [true, true, true]),
        (Fit::None, [false, true, false]),
    ];
    for (fit, expected) in cases {
        let node = world.add(
            view(NodeKind::Image)
                .size(40.0, 40.0)
                .p(PropId::Fit, Value::Enum(fit as u8))
                .p(PropId::Source, Value::Image(ImageRef(1))),
        );
        world.check();
        let y = world.at(node)[1] as i32;
        let red = u32::from_ne_bytes([0, 0, 255, 255]);
        let painted = [2, 20, 37].map(|dy| world.pixels.get(20, y + dy) == red);
        assert_eq!(painted, expected, "{fit:?}");
        world.scene.remove(node);
    }
}

#[test]
fn pictures_at_an_edge() {
    let mut world = World::new(200.0, 100.0);
    world.host.images.insert(1, picture(10, 10));
    let red = u32::from_ne_bytes([0, 0, 255, 255]);
    let node = world.add(
        view(NodeKind::Image)
            .size(40.0, 40.0)
            .p(PropId::Fit, Value::Enum(Fit::None as u8))
            .slot(PropId::Align, 0)
            .p(PropId::Source, Value::Image(ImageRef(1))),
    );
    // Left, middle and right, in each of three lines.
    let mut painted = |align: Align, rtl: bool| {
        world.scene.set_rtl(rtl);
        world.set(node, 0, Value::Enum(align as u8));
        world.check();
        let [x, y] = [0, 1].map(|side| world.at(node)[side] as i32);
        [2, 20, 37].map(|dy| [2, 20, 37].map(|dx| world.pixels.get(x + dx, y + dy) == red))
    };
    let nothing = [false; 3];
    assert_eq!(
        painted(Align::Center, false),
        [nothing, [false, true, false], nothing]
    );
    assert_eq!(
        painted(Align::Top, false),
        [[false, true, false], nothing, nothing]
    );
    assert_eq!(
        painted(Align::BottomEnd, false),
        [nothing, nothing, [false, false, true]]
    );
    assert_eq!(
        painted(Align::BottomEnd, true),
        [nothing, nothing, [true, false, false]]
    );
}

/// An icon that means back or on points the other way where lines begin on the right, and one that means a side doesn't.
#[test]
fn icons_that_follow_the_line() {
    let mut world = World::new(200.0, 100.0);
    // The left half. It is one text for both, as in the library.
    let path: crate::Str = "M0 0h10v20h-10z".into();
    let icon = |mirrored: bool| crate::Icon {
        name: "test".into(),
        size: 20.0,
        path: path.clone(),
        stroke: 0.0,
        fill_rule: mosaic_paint::FillRule::NonZero,
        mirrored,
    };
    let node = world.add(
        view(NodeKind::Icon)
            .size(20.0, 20.0)
            .color(BLUE)
            .slot(PropId::Data, 0),
    );
    // The icon is only set where it changes, so that the direction alone has to change what is painted.
    let mut last = None;
    let mut is_left = |mirrored: bool, rtl: bool| {
        world.scene.set_rtl(rtl);
        if last.replace(mirrored) != Some(mirrored) {
            world.set(node, 0, Value::Icon(std::rc::Rc::new(icon(mirrored))));
        }
        world.check();
        let [x, y] = [0, 1].map(|side| world.at(node)[side] as i32);
        let empty = world.pixels.get(199, 99);
        let [left, right] = [4, 15].map(|dx| world.pixels.get(x + dx, y + 10) != empty);
        assert_ne!(left, right);
        left
    };
    assert!(is_left(true, false));
    assert!(!is_left(true, true));
    assert!(is_left(false, true));
    assert!(is_left(false, false));
    assert!(is_left(true, false));
    assert!(!is_left(true, true));
    // Two icons that look the same now, and don't after the direction has changed.
    assert!(is_left(false, false));
    assert!(is_left(true, false));
    assert!(!is_left(true, true));
}

#[test]
fn canvases_draw_when_they_have_to() {
    let mut world = World::new(200.0, 100.0);
    world.host.draw = Some(Box::new(|_, canvas, size| {
        let half = Rect {
            origin: Point::default(),
            size: Size::new(size.width / 2.0, size.height),
        };
        canvas.fill_rect(half, &crate::Paint::Solid(BLUE), 0.0);
    }));
    let node = world.add(
        view(NodeKind::Canvas)
            .size(40.0, 20.0)
            .slot(PropId::Width, 0)
            .pad(5.0)
            .when(
                Cond::Interaction(Interaction::Hovered),
                &[(PropId::Background, Value::Color(GREEN))],
            ),
    );
    world.set(node, 0, px(40.0));
    let drawn = |world: &mut World| -> Vec<Size> {
        let calls = world.host.take().into_iter();
        calls
            .filter_map(|c| match c {
                Call::Draw(_, size) => Some(size),
                _ => None,
            })
            .collect()
    };
    world.check();
    assert_eq!(drawn(&mut world), [Size::new(30.0, 10.0)]);
    let blue = u32::from_ne_bytes([0, 0, 255, 255]);
    assert_eq!([6, 19, 21].map(|x| world.pixels.get(x, 8) == blue).len(), 3);
    // Moving, scrolling and another background repeat what was drawn.
    world.point_at(5.0, 5.0);
    world.check();
    assert_eq!(drawn(&mut world), []);
    world.set(node, 0, px(60.0));
    world.check();
    assert_eq!(drawn(&mut world), [Size::new(50.0, 10.0)]);
    world.scene.redraw(node);
    let frame = world.check();
    assert_eq!(drawn(&mut world).len(), 1);
    // The same as before, so there is nothing to paint.
    assert!(frame.is_unchanged());
}

#[test]
fn damage_is_small() {
    let mut world = World::new(400.0, 300.0);
    let rows = (0..10).map(|_| {
        row().wide().with([
            block(50.0, 20.0, RED).slot(PropId::Background, 0),
            text("label"),
        ])
    });
    let node = world.add(column().with(rows));
    let blocks: Vec<NodeId> = (0..10)
        .map(|n| world.child(world.child(node, n), 0))
        .collect();
    world.check();
    world.set(blocks[2], 0, Value::Color(GREEN));
    world.set(blocks[7], 0, Value::Color(GREEN));
    let frame = world.check();
    assert_eq!(frame.damage.len(), 2);
    let area: usize = frame.damage.iter().map(|r| r.width() * r.height()).sum();
    assert_eq!(area, 2 * 50 * 20);
    // Changes outside of the window need nothing.
    let far = world.add(
        block(10.0, 10.0, RED)
            .f(PropId::OffsetY, 1000.0)
            .slot(PropId::Z, 0),
    );
    world.check();
    world.set(far, 0, Value::I32(4));
    assert!(world.check().is_unchanged());
}

#[test]
fn scale_changes_between_displays() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(column().pad(3.3).with([
        text("Some text").border(1.0, RED),
        block(33.3, 10.0, BLUE).radius(4.0),
    ]));
    world.check();
    let before = world.at(world.child(node, 1));
    for scale in [2.0, 1.25, 3.0, 0.5, 1.0] {
        world.resize(200.0, 100.0, scale);
        let frame = world.check();
        assert_eq!(frame.damage.len(), 1);
        assert_eq!(world.at(world.child(node, 1)), before);
    }
}

/// Such a view can't be right in any state. It must not keep the program busy.
#[test]
fn a_view_that_flees_from_the_pointer() {
    let mut world = World::new(200.0, 100.0);
    let hovered = Cond::Interaction(Interaction::Hovered);
    let view =
        block(50.0, 50.0, 0xff00_00ff).when(hovered, &[(PropId::OffsetX, Value::F32(100.0))]);
    let node = world.add(view);
    world.scene.listen(node, EventId::Hover);
    world.check();
    world.host.take();
    world.point_at(10.0, 10.0);
    for _ in 0..10 {
        let frame = world.check();
        assert_eq!(frame.next, None);
        let calls = world.host.take();
        assert!(calls.len() < 10, "{calls:?}");
    }
    assert!(world.frame().is_unchanged());
}

/// What sticks out on one side sticks out on the other after the direction changes, though no box moved in its parent.
#[test]
fn the_direction_changes() {
    let mut world = World::new(200.0, 60.0);
    let inner = block(100.0, 20.0, RED).f(PropId::OffsetX, 40.0);
    let half = view(NodeKind::Box).f(PropId::Opacity, 0.5);
    world.add(
        column()
            .p(PropId::Align, Value::Enum(Align::Center as u8))
            .with([half.with([inner])]),
    );
    let red = |world: &World, x: i32| world.pixels.get(x, 10) != world.pixels.get(x, 50);
    for rtl in [false, true, false] {
        world.scene.set_rtl(rtl);
        world.check();
        let (left, right) = if rtl { (10, 110) } else { (90, 190) };
        assert_eq!(
            [left - 1, left, right - 1, right].map(|x| red(&world, x)),
            [false, true, true, false]
        );
    }
}

/// Without room, a field that cuts what is in it keeps the height of a line if it has several, however high it was before.
#[test]
fn a_field_gets_several_lines() {
    let mut world = World::new(200.0, 50.0);
    let field = view(NodeKind::TextInput)
        .p(PropId::Clip, Value::Bool(true))
        .slot(PropId::Multiline, 0);
    let all = column().p(PropId::Height, px(50.0));
    let node = world.add(all.with([block(20.0, 60.0, RED), field]));
    let field = world.child(node, 1);
    world.check();
    assert_eq!(world.at(field)[3], 0.0);
    world.set(field, 0, Value::Bool(true));
    world.check();
    assert_eq!(world.at(field)[3], 24.0);
    world.set(field, 0, Value::Bool(false));
    world.check();
    assert_eq!(world.at(field)[3], 0.0);
}

#[test]
fn a_backdrop_that_is_not_opaque_stays_as_it_is() {
    let mut world = World::new(100.0, 50.0);
    let node = world.add(block(10.0, 10.0, RED).slot(PropId::Background, 0));
    world.scene.set_backdrop(0xff00_0080);
    let corner = |world: &World| world.pixels.pixels()[99].to_ne_bytes();
    for color in [GREEN, BLUE, GREEN] {
        world.set(node, 0, Value::Color(color));
        world.check();
        assert_eq!(corner(&world), [255, 127, 127, 255]);
    }
    world.paint(IRect::new(0, 0, 100, 50));
    assert_eq!(corner(&world), [255, 127, 127, 255]);
    // In the dark, there is black behind it.
    world.scene.set_theme(Vec::new(), true);
    world.check();
    assert_eq!(corner(&world), [128, 0, 0, 255]);
}
