//! Where the parts of the scene meet: views that go, move or are told something new while another part is busy with
//! them. Most of these were found by [`torture`](super::torture).

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind, Overflow, PropId, Repeat};
use mosaic_text::FontDb;

use super::{Call, Spec, World, block, column, fonts, px, string, text, view};
use crate::look::Fill;
use crate::node::Extra;
use crate::{
    Cond, EventData, Input, Key, Modifiers, Motion, NodeId, Point, PointerAction, PointerKind,
    Scene, Size, Transition, Value,
};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;

/// To or from a transparent copy, in some ms.
fn fade(duration: f32) -> Value {
    Value::Transition(Rc::new(Transition {
        opacity: 0.0,
        offset_x: 0.0,
        offset_y: 0.0,
        offset_x_part: 0.0,
        offset_y_part: 0.0,
        scale: 1.0,
        rotate: 0.0,
        collapse: false,
        motion: Motion::Curve {
            duration,
            points: [0.0, 0.0, 1.0, 1.0],
            delay: 0.0,
        }
        .into(),
        delay: 0.0,
        repeats: Repeat::Once,
        with_parent: false,
    }))
}

fn field(value: &str) -> Spec {
    view(NodeKind::TextInput)
        .size(80.0, 20.0)
        .p(PropId::Value, string(value))
}

fn typed(world: &mut World, text: &str) {
    world.input(Input::Text(text.into()));
}

fn changes(world: &mut World) -> Vec<String> {
    let calls = world.host.take();
    let text = |call| match call {
        Call::Event(_, EventId::Change, EventData::Text(text)) => Some(text.to_string()),
        _ => None,
    };
    calls.into_iter().filter_map(text).collect()
}

fn pointer(time: f64, action: PointerAction, x: f32, y: f32) -> Input {
    Input::Pointer {
        time,
        action,
        position: Point::new(x, y),
        kind: PointerKind::Mouse,
        id: 0,
        button: crate::Button::Primary,
        pressure: 0.5,
        modifiers: Modifiers::default(),
    }
}

// What is leaving.

#[test]
fn what_leaves_a_view_that_moves_is_gone() {
    let mut world = World::new(200.0, 100.0);
    let list = world.add(column().with([
        block(20.0, 20.0, RED).p(PropId::Exit, fade(500.0)),
        block(20.0, 20.0, BLUE),
    ]));
    let other = world.add(column());
    world.check();
    world.scene.remove(world.child(list, 0));
    world.check();
    // Nothing would ever remove it in the new place.
    world.scene.insert(other, list, None);
    world.check();
    assert_eq!(world.scene.node_count(), 4);
    assert!(world.scene.is_at_rest());
}

#[test]
fn views_come_where_one_was_leaving() {
    let mut world = World::new(200.0, 100.0);
    let list = world.add(column().with([
        block(20.0, 20.0, RED).p(PropId::Exit, fade(500.0)),
        block(20.0, 20.0, BLUE),
    ]));
    let away = column().build(&mut world.scene);
    world.check();
    world.scene.remove(world.child(list, 0));
    world.check();
    world.scene.insert(away, list, None);
    // The list of those that layout works with is the one from before.
    let new = world.add_to(list, block(20.0, 20.0, RED));
    world.check();
    world.scene.insert(world.scene.root(), list, None);
    world.check();
    assert_eq!(world.at(new), [0.0, 20.0, 20.0, 20.0]);
}

#[test]
fn views_that_place_others_are_not_asked_while_they_leave() {
    let mut world = World::new(200.0, 100.0);
    let custom = view(NodeKind::Custom).p(PropId::Exit, fade(500.0));
    let custom = world.add(custom.with([block(30.0, 20.0, RED), block(40.0, 20.0, BLUE)]));
    let drawing = view(NodeKind::Canvas).size(30.0, 30.0);
    let drawing = world.add(drawing.p(PropId::Exit, fade(500.0)));
    world.check();
    world.scene.remove(custom);
    world.scene.remove(drawing);
    world.check();
    world.host.take();
    let asked = world.host.arranged;
    // All of it is laid out again and drawn in another size, and looks the same.
    world.resize(200.0, 100.0, 1.5);
    world.scene.set_rtl(true);
    world.scene.set_rtl(false);
    world.check();
    assert_eq!(world.host.arranged, asked);
    let calls = world.host.take();
    assert!(!calls.iter().any(|call| matches!(call, Call::Draw(..))));
    let ix = world.scene.nodes.find_any(custom).expect("on the screen");
    let inside = world.scene.nodes.children(ix).to_vec();
    let boxes: Vec<_> = (inside.iter())
        .map(|&ix| world.scene.nodes[ix].rect())
        .map(|r| (r.x, r.y, r.width, r.height))
        .collect();
    assert_eq!(boxes, [(0.0, 0.0, 30.0, 20.0), (30.0, 5.0, 40.0, 20.0)]);
}

/// Slots of removed views aren't used again while a frame has their numbers in its lists.
#[test]
fn thousands_of_views_come_and_go_in_a_handler() {
    let mut world = World::new(200.0, 100.0);
    let list = world.add(column().on(EventId::Resize));
    for _ in 0..50 {
        world.add_to(list, block(5.0, 1.0, RED).watch());
    }
    let kept = Rc::new(RefCell::new(Vec::new()));
    let made = Rc::clone(&kept);
    let style = block(5.0, 2.0, BLUE).style;
    world.host.event = Some(Box::new(move |scene: &mut Scene, node, _, _| {
        if made.borrow().len() > 100 {
            return;
        }
        let style = scene.define_style(style.clone());
        for _ in 0..20 {
            let old: Vec<NodeId> = scene.children(node).collect();
            old.into_iter().for_each(|child| scene.remove(child));
            for _ in 0..5 {
                let child = scene.create(NodeKind::Box, style);
                scene.insert(node, child, None);
                made.borrow_mut().push(child);
            }
        }
    }));
    world.check();
    world.check();
    let kept = kept.borrow();
    let there: Vec<NodeId> = world.scene.children(list).collect();
    assert_eq!(there, kept[kept.len() - 5..]);
    assert_eq!(world.at(list), [0.0, 0.0, 200.0, 10.0]);
}

// Fields.

#[test]
fn typing_goes_on_in_a_field_that_moves() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(field("ab").on(EventId::Change));
    let other = world.add(column());
    world.check();
    world.scene.focus(Some(node), false);
    world.scene.select(node, 2, 2);
    world.check();
    world.scene.insert(other, node, None);
    world.check();
    assert!(world.scene.is(node, Interaction::Focused));
    typed(&mut world, "c");
    assert_eq!(changes(&mut world), ["abc"]);
    // It ends when the focus goes, like in a field that didn't move.
    let compose = |text: &str| Input::Compose {
        text: text.into(),
        over: None,
        selection: None,
    };
    world.input(compose("x"));
    world.check();
    world.scene.focus(None, false);
    world.check();
    let shown = world.scene.dump(node);
    assert!(shown.contains("value \"ab\""), "{shown}");
}

/// What is selected in a field with the focus can be seen in a window without the keyboard, too.
#[test]
fn a_field_loses_the_focus_in_another_window() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(field("some words"));
    world.check();
    world.input(Input::WindowFocus(false));
    world.scene.focus(Some(node), false);
    world.scene.select(node, 0, 4);
    world.check();
    world.scene.focus(None, false);
    world.check();
    // The same if it goes away with the focus.
    let away = field("other words").p(PropId::Exit, fade(1600.0));
    let away = world.add(away);
    world.check();
    world.scene.focus(Some(away), false);
    world.scene.select(away, 0, 4);
    world.check();
    world.scene.remove(away);
    world.check();
    // Nothing would end what is composed there.
    world.scene.focus(Some(node), false);
    let composed = Input::Compose {
        text: "x".into(),
        over: None,
        selection: None,
    };
    assert!(!world.scene.input(composed, &mut world.host));
}

/// A `layout` may place a view in one frame and not in the next.
#[test]
fn views_that_are_not_placed_anymore_are_gone() {
    let mut world = World::new(200.0, 100.0);
    let shown = Rc::new(RefCell::new(true));
    let on = Rc::clone(&shown);
    world.host.arrange = Some(Box::new(move |host, cx, _, _| {
        if *on.borrow() {
            cx.place(host, 0, 0.0, 0.0, None, None);
        }
        Size::new(100.0, 50.0)
    }));
    world.check();
    let empty = world.pixels.clone();
    // The first is seen itself, the next isn't, and the last has the box of views that aren't placed.
    for (width, fill) in [(30.0, RED), (30.0, 0), (0.0, 0)] {
        *shown.borrow_mut() = true;
        let inside = block(20.0, 20.0, BLUE);
        let part = block(width, width, fill).with([inside]);
        let node = world.add(view(NodeKind::Custom).with([part]));
        world.check();
        for on in [false, true, false] {
            *shown.borrow_mut() = on;
            world.scene.redraw(node);
            world.check();
            let is_empty = super::difference(&world.pixels, &empty).is_none();
            assert_eq!(is_empty, !on, "{width} {fill:x}");
        }
        world.scene.remove(node);
        world.check();
    }
}

/// It appears where it is placed, and doesn't come from the corner.
#[test]
fn views_that_are_placed_again_do_not_move_there() {
    let mut world = World::new(200.0, 100.0);
    let shown = Rc::new(RefCell::new(true));
    let on = Rc::clone(&shown);
    world.host.arrange = Some(Box::new(move |host, cx, _, _| {
        if *on.borrow() {
            cx.place(host, 0, 50.0, 0.0, None, None);
        }
        Size::new(100.0, 50.0)
    }));
    let motion = Value::Motion(Rc::new(Motion::Curve {
        duration: 100.0,
        points: [0.0, 0.0, 1.0, 1.0],
        delay: 0.0,
    }));
    let part = block(20.0, 20.0, RED).p(PropId::Animate, motion);
    let node = world.add(view(NodeKind::Custom).with([part]));
    let part = world.child(node, 0);
    world.check();
    for on in [false, true] {
        *shown.borrow_mut() = on;
        world.scene.redraw(node);
        world.check();
    }
    assert_eq!(world.at(part), [50.0, 0.0, 20.0, 20.0]);
    assert!(world.scene.is_at_rest());
}

// Sizes.

#[test]
fn drawings_have_a_size_like_others() {
    let mut world = World::new(200.0, 100.0);
    let node = view(NodeKind::Canvas)
        .slot(PropId::Width, 0)
        .on(EventId::Resize)
        .watch()
        .p(PropId::Height, super::px(20.0))
        .f(PropId::Opacity, 1.0)
        .when(
            Cond::SelfWidth(0.0, 60.0),
            &[(PropId::Opacity, Value::F32(0.5))],
        );
    let node = world.add(node);
    world.set(node, 0, super::px(100.0));
    world.check();
    let told = |calls: Vec<Call>| {
        let told =
            |call: &Call| matches!(call, Call::Resized(..) | Call::Event(_, EventId::Resize, _));
        calls.iter().filter(|call| told(call)).count()
    };
    assert_eq!(told(world.host.take()), 2);
    let opacity = |world: &World| world.scene.value(1, PropId::Opacity);
    assert_eq!(world.scene.nodes.find(node), Some(1));
    assert_eq!(opacity(&world), Value::F32(1.0));
    world.set(node, 0, super::px(50.0));
    world.check();
    assert_eq!(told(world.host.take()), 2);
    assert_eq!(opacity(&world), Value::F32(0.5));
}

/// Such a view has no size that is right. That may not keep the program from doing anything else.
#[test]
fn a_view_that_is_wide_while_it_is_narrow() {
    let mut world = World::new(200.0, 100.0);
    let narrow = Cond::SelfWidth(0.0, 60.0);
    let wide = block(50.0, 10.0, RED).when(narrow, &[(PropId::Width, super::px(100.0))]);
    let node = world.add(wide.watch().with([view(NodeKind::Custom)]));
    let other = world.add(block(5.0, 5.0, RED).slot(PropId::Width, 0));
    for n in 0..5 {
        world.set(other, 0, super::px(10.0 + n as f32));
        world.host.arranged = 0;
        world.frame();
        assert!(world.host.arranged < 50, "{} times", world.host.arranged);
        assert_eq!(world.at(other)[2], 10.0 + n as f32);
    }
    world.scene.remove(node);
    assert_eq!(world.check().next, None);
}

/// A condition about the size of a component holds or not by its size in the new place.
#[test]
fn a_component_that_moves_knows_its_size() {
    let mut world = World::new(200.0, 100.0);
    let narrow = Cond::SelfWidth(0.0, 60.0);
    let part = block(10.0, 10.0, RED).when(narrow, &[(PropId::Background, Value::Color(BLUE))]);
    let whole = column().wide().watch().with([part]);
    let node = world.add(whole);
    let part = world.child(node, 0);
    let color = |world: &World| {
        let ix = world.scene.nodes.find(part).expect("there");
        world.scene.value(ix, PropId::Background)
    };
    world.check();
    assert_eq!(color(&world), Value::Color(RED));
    let other = world.add(column().p(PropId::Width, super::px(150.0)));
    world.scene.insert(other, node, None);
    world.check();
    assert_eq!(color(&world), Value::Color(RED));
    let away = column().build(&mut world.scene);
    world.scene.insert(away, node, None);
    world.check();
    world.scene.insert(world.scene.root(), node, None);
    world.check();
    assert_eq!(color(&world), Value::Color(RED));
}

#[test]
fn a_view_becomes_a_component() {
    let mut world = World::new(200.0, 100.0);
    let narrow = Cond::SelfWidth(0.0, 60.0);
    let node = block(10.0, 10.0, RED).when(narrow, &[(PropId::Background, Value::Color(BLUE))]);
    let node = world.add(node);
    world.check();
    let ix = world.scene.nodes.find(node).expect("there");
    assert_eq!(world.scene.value(ix, PropId::Background), Value::Color(RED));
    world.scene.watch_size(node, true, false);
    world.check();
    let other = world.add(block(10.0, 10.0, BLUE));
    world.check();
    let other = world.scene.nodes.find(other).expect("there");
    let nodes = &world.scene.nodes;
    assert_eq!(nodes[ix].look.background, nodes[other].look.background);
}

#[test]
fn layers_in_a_window_without_room() {
    let mut world = World::new(0.0, 0.0);
    let layer = world.add(view(NodeKind::Layer).with([block(50.0, 50.0, RED)]));
    world.check();
    assert_eq!(world.at(layer)[2..], [0.0, 0.0]);
    world.resize(100.0, 100.0, 1.0);
    world.check();
    assert_eq!(world.at(layer)[2..], [50.0, 50.0]);
    world.resize(0.0, 0.0, 1.0);
    world.check();
    assert_eq!(world.at(layer)[2..], [0.0, 0.0]);
}

// Text.

#[test]
fn drawings_have_the_letters_of_new_fonts() {
    for change in 0..2 {
        let empty = change == 0;
        let fonts = if empty { FontDb::new() } else { fonts() };
        let mut world = World::with(fonts, 100.0, 50.0);
        let font = Rc::new(crate::Font::default());
        world.host.draw = Some(Box::new(move |_, canvas, _| {
            let align = mosaic_abi::TextAlign::Start;
            canvas.text(&"Drawn".into(), Point::new(50.0, 25.0), &font, 0xff, align);
        }));
        world.add(view(NodeKind::Canvas).size(100.0, 50.0));
        world.check();
        let before = world.pixels.clone();
        if empty {
            world.scene.fonts().add_bundled();
            world.scene.fonts_changed();
        } else {
            world.scene.set_rtl(true);
        }
        world.check();
        assert!(super::difference(&before, &world.pixels).is_some());
    }
}

/// Fonts and families have numbers in the order in which they are used.
#[test]
fn other_fonts_with_the_same_numbers() {
    let show = |world: &mut World| {
        let font = crate::Font {
            family: "mono".into(),
            ..crate::Font::default()
        };
        let mono = text("in columns").p(PropId::Font, Value::Font(Rc::new(font)));
        world.add(column().with([text("Some words"), mono, field("typed")]));
        world.check();
    };
    let mut world = World::new(200.0, 100.0);
    show(&mut world);
    let others = || {
        let mut others = FontDb::new();
        let family = others.family("JetBrains Mono");
        others.add_bundled();
        // What was used second before is used first, and the other way round.
        others.set_generic(mosaic_text::Generic::System, "JetBrains Mono");
        others.set_generic(mosaic_text::Generic::Mono, "Inter");
        others.find(&mosaic_text::TextStyle {
            family,
            ..Default::default()
        });
        others
    };
    let mut expected = World::with(others(), 200.0, 100.0);
    show(&mut expected);
    *world.scene.fonts() = others();
    world.scene.fonts_changed();
    world.check();
    let difference = super::difference(&world.pixels, &expected.pixels);
    assert!(difference.is_none(), "{difference:?}");
}

/// Assistive technology hears where letters are, and what is selected of them.
#[test]
fn letters_move_in_a_box_that_stays() {
    let mut world = World::new(200.0, 100.0);
    let words = text("some words")
        .size(150.0, 40.0)
        .slot(PropId::PadStart, 0)
        .p(PropId::Selectable, Value::Bool(true));
    let node = world.add(words);
    world.check();
    world.scene.access_update();
    let look = |world: &mut World| {
        world.check();
        let new = world.scene.access_update();
        let whole = world.scene.access_tree();
        let new = new.expect("something is different");
        assert_eq!(whole.get(node), new.changed.iter().find(|n| n.node == node));
    };
    world.set(node, 0, Value::F32(10.0));
    look(&mut world);
    world.scene.select(node, 0, 4);
    look(&mut world);
    world.scene.select(node, 0, 0);
    look(&mut world);
}

#[test]
fn values_that_are_no_numbers_are_none() {
    let mut world = World::new(200.0, 100.0);
    let slider = block(50.0, 10.0, RED)
        .p(PropId::Role, Value::Enum(mosaic_abi::Role::Slider as u8))
        .f(PropId::ValueMax, f32::NAN)
        .f(PropId::ValueNow, 5.0);
    world.add(slider);
    world.check();
    assert!(world.scene.access_update().is_some());
    world.scene.set_rtl(true);
    world.scene.set_rtl(false);
    world.check();
    // A number that isn't equal to itself would be news forever.
    assert_eq!(world.scene.access_update(), None);
}

// Time.

#[test]
fn time_stands_still_or_goes_back() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(50.0, 50.0, RED)
            .p(
                PropId::Animate,
                Value::Motion(Rc::new(Motion::Curve {
                    duration: 100.0,
                    points: [0.0, 0.0, 1.0, 1.0],
                    delay: 0.0,
                })),
            )
            .slot(PropId::OffsetX, 0),
    );
    world.check();
    world.set(node, 0, Value::F32(100.0));
    world.check();
    let x = |world: &World| world.at(node)[0];
    world.now += 34.0;
    world.check();
    assert_eq!(x(&world), 50.0);
    for time in [f64::NEG_INFINITY, f64::NAN, -1e9, 0.0, f64::INFINITY] {
        world.now = time;
        world.check();
        assert_eq!(x(&world), 50.0, "at {time}");
    }
    world.now = 1000.0;
    let frame = world.check();
    assert_eq!((x(&world), frame.next), (100.0, None));
}

/// Speeds are divided by the time between two points.
#[test]
fn pointers_at_impossible_times() {
    let mut world = World::new(200.0, 100.0);
    world.add(block(200.0, 100.0, RED).on(EventId::Drag));
    world.check();
    let times = [f64::NAN, 5.0, 5.0, f64::INFINITY, -1e300, 1e300, 0.0];
    for from in 0..times.len() {
        let time = |at: usize| times[(from + at) % times.len()];
        world.input(pointer(time(0), PointerAction::Down, 10.0, 10.0));
        for n in 1..5 {
            let at = 10.0 + 20.0 * n as f32;
            world.input(pointer(time(n), PointerAction::Move, at, at));
            world.check();
        }
        world.input(pointer(time(5), PointerAction::Up, 95.0, 95.0));
        world.check();
    }
    let calls = world.host.take();
    let mut ends = 0;
    for call in calls {
        if let Call::Event(_, EventId::Drag, EventData::Drag(drag)) = call {
            assert!(drag.velocity.x.is_finite() && drag.velocity.y.is_finite());
            ends += usize::from(drag.phase == crate::DragPhase::Ended);
        }
    }
    assert_eq!(ends, times.len());
}

// Everything at once.

/// Handlers that take away what the input is about, at every moment of a press.
#[test]
fn the_view_goes_in_the_middle_of_input() {
    let events = [
        EventId::PointerDown,
        EventId::PointerMove,
        EventId::PointerUp,
        EventId::Click,
        EventId::DoubleClick,
        EventId::ContextMenu,
        EventId::Hover,
        EventId::Drag,
        EventId::Focus,
        EventId::Blur,
        EventId::Key,
        EventId::Change,
        EventId::Submit,
        EventId::Wheel,
    ];
    for when in events {
        for how in 0..4 {
            let mut world = World::new(200.0, 100.0);
            let all = |spec: Spec| events.iter().fold(spec, |spec, &event| spec.on(event));
            let inner = all(field("words")).p(PropId::Exit, fade(100.0));
            let outer = all(column().size(150.0, 80.0)).p(PropId::Focusable, Value::Bool(true));
            let outer = world.add(view(NodeKind::Layer).with([outer.with([inner])]));
            let around = world.child(outer, 0);
            let inner = world.child(around, 0);
            let other = world.add(column());
            world.check();
            world.host.event = Some(Box::new(move |scene: &mut Scene, _, event, _| {
                if event != when {
                    return;
                }
                match how {
                    0 => scene.remove(inner),
                    1 => scene.remove(outer),
                    2 => scene.insert(other, inner, None),
                    _ => {
                        scene.insert(other, around, None);
                        scene.insert(scene.root(), around, None);
                    }
                }
            }));
            let at = world.at(inner);
            let (x, y) = (at[0] + 10.0, at[1] + 10.0);
            for step in 0..12 {
                let time = f64::from(step) * 50.0;
                let key = |named| Input::Key {
                    time,
                    key: Key {
                        named,
                        ..Key::default()
                    },
                };
                world.input(match step {
                    0 | 5 => pointer(time, PointerAction::Down, x, y),
                    1 => pointer(time, PointerAction::Move, x + 2.0, y),
                    2 | 6 | 8 => pointer(time, PointerAction::Up, x, y),
                    3 => Input::Text("a".into()),
                    4 => key(crate::NamedKey::Enter),
                    7 => Input::Pointer {
                        time,
                        action: PointerAction::Down,
                        position: Point::new(x, y),
                        kind: PointerKind::Pen,
                        id: 3,
                        button: crate::Button::Secondary,
                        pressure: 0.5,
                        modifiers: Modifiers::default(),
                    },
                    9 => Input::Wheel {
                        time,
                        position: Point::new(x, y),
                        delta: Point::new(0.0, 30.0),
                        precise: false,
                        modifiers: Modifiers::default(),
                    },
                    10 => key(crate::NamedKey::Tab),
                    _ => Input::WindowFocus(false),
                });
                if step % 2 == 1 {
                    world.check();
                }
            }
            world.scene.focus(None, false);
            world.now += 1000.0;
            world.check();
            let gone = [inner, outer][how.min(1)];
            let went = !world.scene.is_alive(gone);
            assert!(
                how > 1 || went || world.scene.is_at_rest(),
                "{when:?} {how}"
            );
        }
    }
}

// Layers that close while something else changes.

fn hint(world: &mut World, inside: Spec) -> (NodeId, NodeId) {
    let hint = view(NodeKind::Layer)
        .p(PropId::HoverOnly, Value::Bool(true))
        .slot(PropId::Exit, 0)
        .with([inside]);
    let node = world.add(block(50.0, 20.0, RED).with([hint]));
    let hint = world.child(node, 0);
    world.set(hint, 0, fade(300.0));
    world.check();
    (hint, world.child(hint, 0))
}

/// Goes on until nothing moves.
fn rest(world: &mut World) {
    for _ in 0..200 {
        world.now += 100.0;
        if world.check().next.is_none() {
            return;
        }
    }
    panic!("it never comes to rest");
}

#[test]
fn a_view_removed_from_a_layer_that_closes_is_gone() {
    let mut world = World::new(200.0, 100.0);
    let inside = block(30.0, 30.0, BLUE).p(PropId::Exit, fade(5000.0));
    let (_, child) = hint(&mut world, inside);
    world.point_at(10.0, 10.0);
    rest(&mut world);
    let count = world.scene.node_count();
    world.scene.remove(child);
    world.check();
    world.point_at(150.0, 90.0);
    rest(&mut world);
    assert_eq!(world.scene.node_count(), count - 1);
    assert!(world.scene.nodes.find_any(child).is_none());
}

#[test]
fn a_layer_that_forgets_how_it_closes_comes_back_whole() {
    let mut world = World::new(200.0, 100.0);
    let (layer, _) = hint(&mut world, block(30.0, 30.0, BLUE));
    world.point_at(10.0, 10.0);
    rest(&mut world);
    let open = world.whole();
    world.point_at(150.0, 90.0);
    world.check();
    world.now += 150.0;
    world.check();
    world.set(layer, 0, Value::Unset);
    world.point_at(10.0, 10.0);
    rest(&mut world);
    assert_eq!(super::difference(&open, &world.pixels), None);
    assert!(world.scene.kept_motions().is_empty());
}

// Painting only a part.

/// Letters are painted where they are, not where their lines are.
#[test]
fn letters_that_are_higher_than_their_lines() {
    let mut world = World::new(200.0, 100.0);
    let words = text("A\nB\nC\nD\nE\nF").font(30.0, 1.0, 400);
    let words = words.color(0xff).f(PropId::PadTop, 40.0);
    world.add(words);
    let small = block(200.0, 0.0, RED).slot(PropId::Height, 0);
    let bar = view(NodeKind::Layer).with([small]);
    let bar = world.add(bar);
    let small = world.child(bar, 0);
    for height in 0..60 {
        world.set(small, 0, super::px(height as f32));
        world.check();
    }
    for height in (0..60).rev() {
        world.set(small, 0, super::px(height as f32));
        world.check();
    }
}

/// The color of what is selected follows from that of the ring, which nothing else of a text has.
#[test]
fn what_is_selected_has_the_color_of_a_new_theme() {
    let mut world = World::new(200.0, 100.0);
    world
        .scene
        .set_theme(vec![Value::Color(0x0000_ffff)], false);
    let words = text("some words").p(PropId::Selectable, Value::Bool(true));
    let node = world.add(column().token(PropId::FocusRing, 0).with([words]));
    world.check();
    world.scene.select(world.child(node, 0), 0, 6);
    world.check();
    let before = world.pixels.clone();
    world.scene.set_theme(vec![Value::Color(0xff00_00ff)], true);
    world.check();
    assert!(super::difference(&before, &world.pixels).is_some());
}

/// One backend gives a color as a token, and another one computes it. A view that is leaving gets no new value from either.
#[test]
fn what_leaves_keeps_the_colors_of_its_theme() {
    let mut world = World::new(200.0, 100.0);
    world
        .scene
        .set_theme(vec![Value::Color(0x0000_ffff)], false);
    let leaves = block(20.0, 20.0, BLUE).p(PropId::Exit, fade(500.0));
    let stays = column().size(20.0, 20.0).token(PropId::Background, 0);
    let list = world.add(column().with([leaves.token(PropId::Background, 0), stays]));
    let (leaves, stays) = (world.child(list, 0), world.child(list, 1));
    world.check();
    world.scene.remove(leaves);
    world.check();
    world.scene.set_theme(vec![Value::Color(0xff00_00ff)], true);
    world.check();
    let color = |node| {
        let ix = world.scene.nodes.find_any(node).expect("on the screen");
        world.scene.nodes[ix].look.background.clone()
    };
    assert_eq!(color(leaves), Fill::Color(0x0000_ffff));
    assert_eq!(color(stays), Fill::Color(0xff00_00ff));
}

/// A blur stays as wide as it is while the view that has it is stretched from the box of another one.
#[test]
fn shadows_of_what_is_stretched() {
    let mut world = World::new(300.0, 300.0);
    world.allowed = 1;
    let shadow = crate::ShadowLayer {
        x: 0.0,
        y: 0.0,
        blur: 30.0,
        spread: 0.0,
        color: 0xff,
        inset: false,
    };
    let motion = Motion::Curve {
        duration: 400.0,
        points: [0.0, 0.0, 1.0, 1.0],
        delay: 0.0,
    };
    let part = |width, height| {
        let part = block(width, height, BLUE).p(PropId::Shared, string("part"));
        part.p(PropId::Shadow, Value::Shadow([shadow].into()))
            .p(PropId::Animate, Value::Motion(Rc::new(motion)))
    };
    let old = world.add(column().pad(60.0).with([part(150.0, 10.0)]));
    world.check();
    world.scene.remove(old);
    world.add(column().pad(60.0).with([part(10.0, 150.0)]));
    for _ in 0..30 {
        world.check();
    }
    rest(&mut world);
}

/// How far a view reaches is only known roughly after something in it has moved. What is just outside of a scaled box
/// that ends within a pixel is not to be seen all the same.
#[test]
fn next_to_an_edge_within_a_pixel() {
    let mut world = World::new(100.0, 100.0);
    let child = block(20.0, 5.0, RED).slot(PropId::OffsetY, 0);
    let below = block(40.0, 20.0, BLUE).with([child]);
    let field = view(NodeKind::TextInput).size(40.0, 20.0).fill(BLUE);
    let scaled = column().size(40.0, 36.0).f(PropId::Scale, 1.25);
    let scaled = scaled.p(PropId::Clip, Value::Bool(true));
    let scaled = world.add(scaled.with([block(40.0, 36.0, 0xffff_ffff), below, field]));
    let child = world.child(world.child(scaled, 1), 0);
    world.set(child, 0, Value::F32(0.0));
    world.check();
    let before = world.whole();
    world.set(child, 0, Value::F32(-10.0));
    world.check();
    assert!(super::difference(&before, &world.whole()).is_some());
    world.set(child, 0, Value::F32(0.0));
    world.check();
    assert_eq!(super::difference(&before, &world.whole()), None);
}

/// On whole pixels, a box can be larger than it is by almost a pixel, and much more so after it was scaled.
#[test]
fn whole_pixels_of_what_is_scaled() {
    let mut world = World::new(200.0, 200.0);
    for part in 0..10 {
        let part = part as f32 / 10.0;
        for scale in [0.5, 2.0, 5.0, 12.0] {
            let one = block(10.0 + part, 10.7 - part, RED)
                .slot(PropId::Background, 0)
                .f(PropId::OffsetX, 95.5 + part)
                .f(PropId::OffsetY, 95.0 - part)
                .f(PropId::Scale, scale);
            let node = world.add(one);
            for color in [RED, BLUE, 0] {
                world.set(node, 0, Value::Color(color));
                world.check();
            }
            world.scene.remove(node);
            world.check();
        }
    }
}

/// A text that is too thin to end somewhere else than it starts shows none of its letters, which would stay when it goes.
#[test]
fn a_text_without_a_pixel_shows_nothing() {
    let mut world = World::new(140.0, 60.0);
    let words = text("Tiny")
        .p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))
        .p(PropId::Width, px(1e-7));
    let node = world.add(column().size(140.0, 60.0).pad(5.0).with([words]));
    world.check();
    let words = world.child(node, 0);
    world.scene.remove(words);
    world.check();
}

/// A box is painted in whole pixels, and what it is rounded by is stretched with it.
#[test]
fn a_stretched_box_goes_away_completely() {
    let mut world = World::new(200.0, 60.0);
    world.resize(200.0, 60.0, 1.5);
    let node = world.add(column().pad(40.0).with([block(3.0, 9.0, RED)]));
    let ix = world.scene.nodes.find(world.child(node, 0)).expect("alive");
    for wide in [10.8, 1.0, 21.6, 1.0] {
        let extra = Extra {
            stretch: (wide, 1.0),
            ..Extra::default()
        };
        world.scene.set_extra(ix, Some(extra));
        world.check();
    }
}
