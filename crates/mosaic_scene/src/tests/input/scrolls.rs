//! Scrolling with wheels, fingers and keys.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{Anchor, Axis, EventId, Interaction, NodeKind, PropId};

use super::super::{Call, Spec, block, column, row, string, view};
use super::{POINTER, Stage, hears, yes};
use crate::PointerAction::{Down, Move, Up};
use crate::{EventData, Input, Key, Modifiers, NamedKey, NodeId, Point, System, Value};

const RED: u32 = 0xff00_00ff;

const NOTHING: [&str; 0] = [];

fn scroll(axis: Axis, inside: Spec) -> Spec {
    view(NodeKind::Scroll)
        .p(PropId::Axis, Value::Enum(axis as u8))
        .size(200.0, 100.0)
        .with([inside])
}

fn tall() -> Spec {
    block(200.0, 1000.0, RED)
}

/// Frames until nothing moves. How far each scrolled.
fn settle(stage: &mut Stage, name: &str) -> Vec<f32> {
    let mut seen = Vec::new();
    for _ in 0..1000 {
        let before = stage.offset(name);
        stage.check();
        let now = stage.offset(name);
        if now == before && seen.len() > 3 {
            return seen;
        }
        seen.push(now.x + now.y);
    }
    panic!("still moves: {seen:?}");
}

#[test]
fn nested_scrolls_take_turns() {
    let inner = scroll(Axis::Vertical, block(200.0, 130.0, RED));
    let outer = column().with([inner, tall()]);
    let mut stage = Stage::new(scroll(Axis::Vertical, outer).on(EventId::Wheel));
    // The one around it has a handler. What is further inside comes before that.
    stage.wheel(10.0, 10.0, 0.0, 20.0);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (20.0, 0.0));
    stage.wheel(10.0, 10.0, 0.0, 20.0);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (30.0, 0.0));
    assert_eq!(stage.log(), NOTHING);
    stage.wheel(10.0, 10.0, 0.0, 20.0);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (30.0, 0.0));
    assert_eq!(stage.log(), ["a wheel"]);
    // Up again.
    stage.wheel(10.0, 10.0, 0.0, -50.0);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (0.0, 0.0));
}

/// A handler that doesn't use it leaves it to what is around it, and then to a scroll.
#[test]
fn a_wheel_that_is_not_used_goes_on() {
    let inner = block(200.0, 50.0, RED).on(EventId::Wheel);
    let middle = column().on(EventId::Wheel).with([inner, tall()]);
    let mut stage = Stage::new(scroll(Axis::Vertical, middle));
    stage.wheel(10.0, 10.0, 0.0, 5.0);
    assert_eq!(stage.log(), ["c wheel"]);
    let [middle, inner] = ["b", "c"].map(|name| stage.node(name));
    stage.host.passes = vec![inner];
    stage.wheel(10.0, 10.0, 0.0, 5.0);
    assert_eq!(stage.log(), ["c wheel", "b wheel"]);
    assert_eq!(stage.offset("a").y, 0.0);
    stage.host.passes = vec![inner, middle];
    stage.wheel(10.0, 10.0, 0.0, 5.0);
    assert_eq!(stage.log(), ["c wheel", "b wheel"]);
    assert_eq!(stage.offset("a").y, 5.0);
}

/// Two fingers on a trackpad are such a wheel, and nothing scrolls because they move apart.
#[test]
fn a_wheel_with_control_scrolls_nothing() {
    let inner = block(100.0, 50.0, RED).on(EventId::Wheel);
    let mut stage = Stage::new(scroll(Axis::Vertical, column().with([inner, tall()])));
    let node = stage.node("c");
    stage.host.passes = vec![node];
    let input = Input::Wheel {
        time: stage.now,
        position: Point::new(30.0, 20.0),
        delta: Point::new(0.0, 40.0),
        precise: true,
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
    };
    stage.input(input);
    assert_eq!(stage.offset("a").y, 0.0);
    let calls = stage.host.take();
    let place = calls.iter().find_map(|call| match call {
        Call::Event(_, _, EventData::Wheel { position, .. }) => Some(*position),
        _ => None,
    });
    assert_eq!(place, Some(Point::new(30.0, 20.0)));
}

#[test]
fn a_wheel_goes_by_its_larger_direction() {
    let inner = scroll(Axis::Horizontal, block(1000.0, 100.0, RED));
    let outer = column().with([inner, tall()]);
    let mut stage = Stage::new(scroll(Axis::Vertical, outer));
    stage.wheel(10.0, 10.0, 5.0, 20.0);
    assert_eq!((stage.offset("c").x, stage.offset("a").y), (0.0, 20.0));
    stage.wheel(10.0, 10.0, 20.0, 5.0);
    assert_eq!((stage.offset("c").x, stage.offset("a").y), (20.0, 20.0));
}

fn steps(stage: &mut Stage, dy: f32, shift: bool) -> bool {
    let time = stage.now;
    let world = &mut stage.world;
    let input = Input::Wheel {
        time,
        position: Point::new(10.0, 10.0),
        delta: Point::new(0.0, dy),
        precise: false,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
    };
    world.scene.input(input, &mut world.host)
}

/// A wheel with steps. Each adds to where the last ones go.
#[test]
fn steps_of_a_wheel_are_smooth() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    assert!(steps(&mut stage, 100.0, false));
    stage.check();
    stage.check();
    let first = stage.offset("a").y;
    assert!(first > 0.0 && first < 90.0, "{first}");
    assert!(steps(&mut stage, 100.0, false));
    let seen = settle(&mut stage, "a");
    assert_eq!(stage.offset("a").y, 200.0);
    assert!(seen.windows(2).all(|two| two[0] <= two[1]), "{seen:?}");
    assert!(!steps(&mut stage, 100.0, true), "nothing to the side");
    // The pointer is over other things, frame by frame, without moving.
    stage.scene.set_reduced_motion(true);
    assert!(steps(&mut stage, 100.0, false));
    stage.check();
    assert_eq!(stage.offset("a").y, 300.0);
}

#[test]
fn shift_turns_a_wheel_sideways() {
    for rtl in [false, true] {
        let mut stage = Stage::new(scroll(Axis::Horizontal, block(1000.0, 100.0, RED)));
        stage.scene.set_rtl(rtl);
        stage.scene.set_reduced_motion(true);
        stage.check();
        let time = stage.now;
        let input = Input::Wheel {
            time,
            position: Point::new(200.0, 10.0),
            delta: Point::new(0.0, 100.0),
            precise: false,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        };
        stage.pointer(
            Down,
            (crate::PointerKind::Touch, 1),
            crate::Button::Primary,
            0.0,
            290.0,
        );
        stage.input(input);
        let by = if rtl { -100.0 } else { 100.0 };
        let x = stage.offset("a").x;
        // At x = 200 there is nothing in a window from left to right.
        assert_eq!(x, if rtl { by } else { 0.0 });
    }
}

#[test]
fn a_wheel_handler_gets_all_of_it() {
    let inner = row().on(EventId::Wheel).with([block(200.0, 1000.0, RED)]);
    let mut stage = Stage::new(scroll(Axis::Vertical, inner));
    stage.wheel(10.0, 10.0, 3.0, 20.0);
    let calls = stage.host.take();
    assert!(matches!(
        calls[..],
        [Call::Event(
            _,
            EventId::Wheel,
            EventData::Wheel {
                delta: Point { x: 3.0, y: 20.0 },
                ..
            }
        )]
    ));
    assert_eq!(stage.offset("a").y, 0.0);
}

/// Moves a finger in steps of 10 ms.
fn swipe(stage: &mut Stage, from: f32, to: f32, steps: usize) {
    stage.finger(1, Down, 50.0, from);
    for n in 1..=steps {
        stage.wait(10.0);
        let y = from + (to - from) * n as f32 / steps as f32;
        stage.finger(1, Move, 50.0, y);
    }
}

#[test]
fn a_scroll_goes_on_when_a_finger_lets_go() {
    for system in [System::Apple, System::Other] {
        let mut stage = Stage::new(scroll(Axis::Vertical, tall().on(EventId::Click)));
        stage.scene.set_system(system);
        swipe(&mut stage, 90.0, 10.0, 8);
        let held = stage.offset("a").y;
        // 10 px were needed to know that it isn't a tap.
        assert!((held - 70.0).abs() < 0.01, "{held}");
        stage.finger(1, Up, 50.0, 10.0);
        let seen = settle(&mut stage, "a");
        assert!(seen.windows(2).all(|two| two[0] <= two[1]), "{seen:?}");
        let end = stage.offset("a").y;
        assert!(end > held + 60.0, "{system:?}: {end}");
        assert_eq!(stage.log(), NOTHING);
        // The other way, stopped by a tap that does nothing else.
        stage.wait(1000.0);
        swipe(&mut stage, 10.0, 90.0, 8);
        stage.finger(1, Up, 50.0, 90.0);
        stage.check();
        stage.check();
        let at = stage.offset("a").y;
        assert!(at > 5.0, "{system:?}: {at}");
        stage.finger(1, Down, 50.0, 50.0);
        stage.check();
        stage.finger(1, Up, 50.0, 50.0);
        stage.check();
        assert_eq!(stage.offset("a").y, at);
        assert_eq!(stage.log(), NOTHING);
        stage.tap(50.0, 50.0);
        assert_eq!(stage.log(), ["b click #1"]);
    }
}

/// A finger that rested before it was lifted throws nothing.
#[test]
fn a_finger_that_rests() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    swipe(&mut stage, 90.0, 10.0, 8);
    let at = stage.offset("a").y;
    stage.wait(300.0);
    stage.finger(1, Up, 50.0, 10.0);
    settle(&mut stage, "a");
    assert_eq!(stage.offset("a").y, at);
}

fn pull(stage: &Stage, name: &str) -> f32 {
    let ix = stage.scene.nodes.find(stage.node(name)).expect("there");
    stage.scene.nodes[ix].scroll().expect("a scroll").pull.y
}

#[test]
fn pulled_beyond_the_end() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    swipe(&mut stage, 20.0, 60.0, 4);
    // At its start it leaves the finger to others. It is alone here, but nobody scrolls the other way by accident.
    assert_eq!((stage.offset("a").y, pull(&stage, "a")), (0.0, 0.0));
    stage.finger(1, Up, 50.0, 60.0);
    // Down a little first, and then far back.
    swipe(&mut stage, 60.0, 40.0, 2);
    assert_eq!(stage.offset("a").y, 10.0);
    stage.finger(1, Move, 50.0, 90.0);
    let far = pull(&stage, "a");
    assert_eq!(stage.offset("a").y, 0.0);
    assert!(far < -10.0 && far > -40.0, "{far}");
    stage.check();
    // Back at the edge, it scrolls again: nothing of the way is lost.
    stage.finger(1, Move, 50.0, 40.0);
    assert!((stage.offset("a").y - 10.0).abs() < 0.01);
    assert_eq!(pull(&stage, "a"), 0.0);
    stage.finger(1, Move, 50.0, 90.0);
    stage.wait(300.0);
    let mut last = pull(&stage, "a");
    assert!(last < -10.0, "{last}");
    stage.finger(1, Up, 50.0, 90.0);
    for _ in 0..200 {
        stage.check();
        let now = pull(&stage, "a");
        assert!(now >= last - 0.001 && now <= 0.0, "{last} {now}");
        last = now;
    }
    assert_eq!(last, 0.0);
    // Not for those who don't want things to move.
    stage.scene.set_reduced_motion(true);
    swipe(&mut stage, 60.0, 40.0, 2);
    stage.finger(1, Move, 50.0, 90.0);
    assert_eq!(pull(&stage, "a"), 0.0);
}

/// Nothing would let go of it in the new place.
#[test]
fn taken_out_while_it_is_pulled() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    swipe(&mut stage, 60.0, 40.0, 2);
    stage.finger(1, Move, 50.0, 90.0);
    assert!(pull(&stage, "a") < 0.0);
    let node = stage.node("a");
    let parent = stage.scene.parent(node).expect("it is in the window");
    let loose = column().build(&mut stage.scene);
    stage.scene.insert(loose, node, None);
    stage.check();
    stage.scene.insert(parent, node, None);
    stage.check();
    assert_eq!(pull(&stage, "a"), 0.0);
    stage.finger(1, Up, 50.0, 90.0);
    stage.check();
}

#[test]
fn fingers_take_turns() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    swipe(&mut stage, 90.0, 50.0, 4);
    assert_eq!(stage.offset("a").y, 30.0);
    // The second finger does nothing while the first is there.
    stage.finger(2, Down, 80.0, 90.0);
    stage.finger(2, Move, 80.0, 60.0);
    assert_eq!(stage.offset("a").y, 30.0);
    stage.finger(1, Move, 50.0, 40.0);
    assert_eq!(stage.offset("a").y, 40.0);
    // It goes on where the second one is, without a jump, and nothing is thrown.
    stage.finger(1, Up, 50.0, 40.0);
    stage.check();
    assert_eq!(stage.offset("a").y, 40.0);
    stage.finger(2, Move, 80.0, 50.0);
    assert_eq!(stage.offset("a").y, 50.0);
    stage.wait(300.0);
    stage.finger(2, Up, 80.0, 50.0);
    stage.check();
    assert_eq!(stage.offset("a").y, 50.0);
}

#[test]
fn a_finger_on_nested_scrolls() {
    let inner = scroll(Axis::Vertical, block(200.0, 130.0, RED));
    let mut stage = Stage::new(scroll(Axis::Vertical, column().with([inner, tall()])));
    swipe(&mut stage, 90.0, 60.0, 3);
    stage.wait(300.0);
    stage.finger(1, Up, 50.0, 60.0);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (20.0, 0.0));
    swipe(&mut stage, 90.0, 40.0, 5);
    // This press belongs to the inner one to its end.
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (30.0, 0.0));
    stage.wait(300.0);
    stage.finger(1, Up, 50.0, 40.0);
    for _ in 0..200 {
        stage.check();
    }
    swipe(&mut stage, 90.0, 40.0, 5);
    assert_eq!((stage.offset("c").y, stage.offset("a").y), (30.0, 40.0));
}

/// The item that the finger is on is removed, as in a lazy list, or the scroll itself.
#[test]
fn removing_what_scrolls() {
    let list = column().with([block(200.0, 300.0, RED), block(200.0, 900.0, RED)]);
    let mut stage = Stage::new(row().with([scroll(Axis::Vertical, list)]));
    swipe(&mut stage, 90.0, 50.0, 4);
    stage.remove("d");
    stage.check();
    stage.finger(1, Move, 50.0, 40.0);
    assert_eq!(stage.offset("b").y, 40.0);
    stage.remove("b");
    stage.check();
    stage.finger(1, Move, 50.0, 30.0);
    stage.finger(1, Up, 50.0, 30.0);
    stage.check();
    assert_eq!(stage.those(Interaction::Pressed), "");
}

fn after_key(stage: &mut Stage, key: Key) -> Point {
    stage.press_key(key);
    stage.check();
    stage.offset("a")
}

#[test]
fn scrolling_with_keys() {
    let mut stage = Stage::new(scroll(Axis::Vertical, tall()));
    stage.scene.set_reduced_motion(true);
    let key = |named| Key {
        named,
        ..Key::default()
    };
    let back = Key {
        named: NamedKey::Space,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        ..Key::default()
    };
    // Nothing has the focus and nothing was pressed: the first scroll there is.
    for (key, to) in [
        (key(NamedKey::Down), 40.0),
        (key(NamedKey::Down), 80.0),
        (key(NamedKey::Up), 40.0),
        (key(NamedKey::Space), 100.0),
        (key(NamedKey::PageDown), 160.0),
        (back, 100.0),
        (key(NamedKey::PageUp), 40.0),
        (key(NamedKey::End), 900.0),
        (key(NamedKey::Right), 900.0),
        (key(NamedKey::Home), 0.0),
    ] {
        let what = format!("{key:?}");
        assert_eq!(after_key(&mut stage, key).y, to, "{what}");
    }
    // At its end, the key wasn't used.
    assert!(!stage.key(NamedKey::Up));
    assert!(!stage.press_key(Key {
        named: NamedKey::Down,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        ..Key::default()
    }));
}

#[test]
fn sideways_with_keys() {
    for rtl in [false, true] {
        let mut stage = Stage::new(scroll(Axis::Horizontal, block(1000.0, 100.0, RED)));
        stage.scene.set_reduced_motion(true);
        stage.scene.set_rtl(rtl);
        stage.check();
        let (forward, sign) = match rtl {
            true => (NamedKey::Left, -1.0),
            false => (NamedKey::Right, 1.0),
        };
        for (named, to) in [
            (forward, 40.0),
            (NamedKey::Down, 40.0),
            (NamedKey::Space, 200.0),
            (NamedKey::End, 800.0),
            (NamedKey::Home, 0.0),
        ] {
            let key = Key {
                named,
                ..Key::default()
            };
            assert_eq!(after_key(&mut stage, key).x, sign * to, "{named:?}");
        }
    }
}

/// Which of several scrolls a key moves.
#[test]
fn what_keys_scroll() {
    let stop = || block(50.0, 20.0, RED).p(PropId::Focusable, yes());
    let one = |inside| scroll(Axis::Vertical, column().with([inside, tall()]));
    let mut stage = Stage::new(column().with([one(stop()), one(stop())]));
    stage.scene.set_reduced_motion(true);
    let offsets = |stage: &Stage| (stage.offset("b").y, stage.offset("f").y);
    let mut then = |act: &dyn Fn(&mut Stage), expected: (f32, f32)| {
        act(&mut stage);
        stage.key(NamedKey::Down);
        stage.check();
        assert_eq!(offsets(&stage), expected);
    };
    then(&|_| (), (40.0, 0.0));
    then(&|stage| stage.click(100.0, 150.0), (40.0, 40.0));
    let focus = |name: &'static str| {
        move |stage: &mut Stage| {
            let node = stage.node(name);
            stage.scene.focus(Some(node), false);
            stage.check();
        }
    };
    // What has the focus is scrolled into view first.
    then(&focus("d"), (40.0, 40.0));
    // Behind a dialog, nothing moves.
    let dialog = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
        .p(PropId::Modal, yes())
        .with([block(20.0, 20.0, RED)]);
    let dialog = stage.put(dialog);
    stage.check();
    assert!(!stage.key(NamedKey::Down));
    stage.scene.remove(dialog);
    stage.put(
        view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
            .p(PropId::Modal, yes())
            .with([scroll(Axis::Vertical, tall())]),
    );
    stage.check();
    assert!(stage.key(NamedKey::Down));
    stage.check();
    assert_eq!(offsets(&stage), (40.0, 40.0));
    assert_eq!(stage.offset("m").y, 40.0);
}

/// Help that closes with any other key has to be readable without a mouse.
#[test]
fn keys_scroll_what_is_inside_of_the_focus() {
    let mut stage = Stage::new(column().p(PropId::Focusable, yes()).with([
        // It can't move at all.
        scroll(Axis::Vertical, block(200.0, 50.0, RED)),
        scroll(Axis::Vertical, block(200.0, 150.0, RED)),
        scroll(Axis::Vertical, tall()),
    ]));
    stage.scene.set_reduced_motion(true);
    let node = stage.node("a");
    stage.scene.focus(Some(node), false);
    let mut press = |named| {
        let used = stage.key(named);
        stage.check();
        let all = ["b", "d", "f"].map(|name| stage.offset(name).y);
        (used, all)
    };
    assert_eq!(press(NamedKey::Down), (true, [0.0, 40.0, 0.0]));
    assert_eq!(press(NamedKey::Down), (true, [0.0, 50.0, 0.0]));
    // The first one that can still move that way.
    assert_eq!(press(NamedKey::Down), (true, [0.0, 50.0, 40.0]));
    assert_eq!(press(NamedKey::Up), (true, [0.0, 10.0, 40.0]));
    assert_eq!(press(NamedKey::Home), (true, [0.0, 0.0, 40.0]));
    assert_eq!(press(NamedKey::Home), (true, [0.0, 0.0, 0.0]));
    assert_eq!(press(NamedKey::Home), (false, [0.0, 0.0, 0.0]));
}

#[test]
fn a_scroll_around_the_focus_comes_first() {
    let inside = column().p(PropId::Focusable, yes()).with([
        block(50.0, 90.0, RED),
        scroll(Axis::Vertical, tall()).size(100.0, 60.0),
    ]);
    let mut stage = Stage::new(scroll(Axis::Vertical, inside));
    stage.scene.set_reduced_motion(true);
    let node = stage.node("b");
    stage.scene.focus(Some(node), false);
    // This shows its start.
    stage.check();
    let mut offsets = Vec::new();
    for _ in 0..3 {
        assert!(stage.key(NamedKey::Down));
        stage.check();
        offsets.push((stage.offset("a").y, stage.offset("d").y));
    }
    assert_eq!(offsets, [(40.0, 0.0), (50.0, 0.0), (50.0, 40.0)]);
}

/// A list of `count` items that are 20 px high, in a scroll of 200 px. Only those that the scene asks for exist, and the
/// program leaves the others alone. The second one inserts and removes items: where, how many go, how many come.
fn long_list(count: u32) -> (Stage, impl Fn(&mut Stage, u32, u32, u32)) {
    let list = column().wide().p(PropId::Lazy, yes());
    let mut stage = Stage::new(scroll(Axis::Vertical, list).size(100.0, 200.0));
    // The numbers of those that exist, or `u32::MAX` for one that is no item any longer.
    let numbers = Rc::new(RefCell::new(Vec::new()));
    let made = numbers.clone();
    stage.host.items = Some(Box::new(move |scene, node, ranges: &[Range<u32>]| {
        let mut made = made.borrow_mut();
        let wanted: Vec<u32> = ranges.iter().cloned().flatten().collect();
        let old = made.iter().copied().zip(scene.children(node));
        let old: Vec<(u32, NodeId)> = old.collect();
        for &(n, child) in &old {
            if !wanted.contains(&n) {
                scene.remove(child);
            }
        }
        for &n in &wanted {
            if !made.contains(&n) {
                let after = old.iter().find(|&&(o, _)| o > n && wanted.contains(&o));
                let item = hears(block(100.0, 20.0, RED), &POINTER)
                    .on(EventId::Focus)
                    .on(EventId::Blur)
                    .p(PropId::Focusable, yes())
                    .build(scene);
                scene.insert(node, item, after.map(|&(_, child)| child));
            }
        }
        *made = wanted;
    }));
    let list = stage.node("b");
    stage.scene.set_items(list, count);
    stage.check();
    stage.check();
    stage.host.take();
    let splice = move |stage: &mut Stage, at: u32, gone: u32, new: u32| {
        for number in &mut *numbers.borrow_mut() {
            if (at..at + gone).contains(number) {
                *number = u32::MAX;
            } else if *number >= at && *number != u32::MAX {
                *number = *number - gone + new;
            }
        }
        stage.scene.splice_items(list, at, gone, new);
        stage.check();
        stage.check();
    };
    (stage, splice)
}

fn item(stage: &Stage, n: u32) -> NodeId {
    let list = stage.node("b");
    let mut all = stage.scene.held(list).into_iter().flatten();
    let at = all.position(|item| item == n);
    stage.child(list, at.unwrap_or_else(|| panic!("{n} isn't there")))
}

fn scroll_list(stage: &mut Stage, to: f32) {
    let scroll = stage.node("a");
    stage.scene.scroll_to(scroll, Point::new(0.0, to));
    stage.check();
    stage.check();
}

#[test]
fn items_stay_while_they_are_needed() {
    let (mut stage, splice) = long_list(5000);
    let list = stage.node("b");
    let third = item(&stage, 3);
    stage.names.push((third, "third".into()));
    stage.down(10.0, 70.0);
    assert_eq!(stage.log(), ["third pointer_down", "third focus"]);
    // Wherever it goes, the press goes on.
    scroll_list(&mut stage, 60_000.0);
    assert!(stage.scene.is_alive(third));
    assert_eq!(item(&stage, 3), third);
    stage.up(10.0, 70.0);
    assert_eq!(stage.log(), ["third pointer_up"]);
    // It has the focus and stays, without all that is between it and the others.
    scroll_list(&mut stage, 61_000.0);
    assert_eq!(stage.scene.focused(), Some(third));
    let all = stage.scene.held(list);
    assert_eq!(all[0], 2..5);
    assert_eq!(all.len(), 2);
    assert!(stage.scene.node_count() < 60);
    assert!(all[1].contains(&3055) && Some(&all[1]) == stage.scene.items(list).as_ref());
    // It is where it would be if all of them existed, and so are the others.
    let place = |stage: &Stage, n| stage.scene.rect(item(stage, n)).expect("there").0;
    assert_eq!(place(&stage, 3).y, 60.0 - 61_000.0);
    assert_eq!(place(&stage, 3055).y, 100.0);

    // Items come and go before it and after it.
    splice(&mut stage, 0, 0, 10);
    splice(&mut stage, 1000, 7, 0);
    assert_eq!(stage.scene.held(list)[0], 12..15);
    assert_eq!(item(&stage, 13), third);
    // Nothing that is seen moved.
    assert_eq!(place(&stage, 3058).y, 100.0);
    let from_top = place(&stage, 13).y + stage.offset("a").y;
    assert_eq!(from_top, 260.0);

    // Tab goes on from there, and shows the next one.
    stage.key(NamedKey::Tab);
    settle(&mut stage, "a");
    assert_eq!(stage.scene.focused(), Some(item(&stage, 14)));
    assert!((0.0..=180.0).contains(&place(&stage, 14).y));
    stage.shift(NamedKey::Tab);
    settle(&mut stage, "a");
    assert_eq!(stage.scene.focused(), Some(third));

    // Only its own end takes it away, or that of the focus.
    scroll_list(&mut stage, 61_000.0);
    assert!(stage.scene.is_alive(third));
    splice(&mut stage, 13, 1, 0);
    assert!(!stage.scene.is_alive(third));
    assert_eq!(stage.scene.focused(), None);
    let next = item(&stage, 3055);
    stage.scene.focus(Some(next), false);
    stage.check();
    scroll_list(&mut stage, 0.0);
    assert!(stage.scene.is_alive(next));
    stage.scene.focus(None, false);
    scroll_list(&mut stage, 3000.0);
    assert!(!stage.scene.is_alive(next));
    assert_eq!(stage.scene.held(list).len(), 1);
}

/// As in a browser, Space scrolls where a link has the focus, also if it hears clicks. A link that leads nowhere is none.
#[test]
fn space_follows_no_link() {
    let link = |to: &str| {
        let link = block(40.0, 40.0, RED).p(PropId::Href, string(to));
        link.on(EventId::Click)
    };
    let mut stage = Stage::new(scroll(
        Axis::Vertical,
        column().with([link("/x"), link("javascript:alert(1)"), link(""), tall()]),
    ));
    stage.scene.set_reduced_motion(true);
    stage.key(NamedKey::Tab);
    assert!(stage.key(NamedKey::Space));
    assert_eq!(stage.log(), Vec::<String>::new());
    assert!(stage.offset("a").y > 0.0);
    assert!(stage.key(NamedKey::Enter));
    assert_eq!(stage.log(), ["c click"]);
    for name in ["d click", "e click"] {
        stage.key(NamedKey::Tab);
        assert!(stage.key(NamedKey::Space));
        assert_eq!(stage.log(), [name]);
    }
}

/// A finger that starts at the top pulls a scroll that somebody listens to, also if there is nothing to scroll.
#[test]
fn tells_how_far_it_is_pulled() {
    let told = |stage: &mut Stage| -> Vec<(f32, bool)> {
        let calls = stage.world.host.take().into_iter();
        calls
            .filter_map(|call| match call {
                Call::Event(_, EventId::Pull, EventData::Pull { distance, let_go }) => {
                    Some((distance.round(), let_go))
                }
                _ => None,
            })
            .collect()
    };
    for height in [50.0, 1000.0] {
        let list = scroll(Axis::Vertical, block(100.0, height, RED)).on(EventId::Pull);
        let mut stage = Stage::new(list);
        stage.finger(1, Down, 10.0, 10.0);
        stage.finger(1, Move, 10.0, 12.0);
        assert_eq!(told(&mut stage), []);
        stage.finger(1, Move, 10.0, 70.0);
        let far = told(&mut stage);
        assert!(matches!(far[..], [(20.0..40.0, false)]), "{far:?}");
        // Back to where it began to move.
        stage.finger(1, Move, 10.0, 20.0);
        assert_eq!(told(&mut stage), [(0.0, false)]);
        stage.finger(1, Move, 10.0, 70.0);
        stage.finger(1, Up, 10.0, 70.0);
        assert_eq!(told(&mut stage), [(far[0].0, false), (far[0].0, true)]);
        // It goes back without a word.
        (0..200).for_each(|_| _ = stage.check());
        assert_eq!(told(&mut stage), []);
        stage.finger(2, Down, 10.0, 10.0);
        stage.finger(2, Move, 10.0, 70.0);
        stage.finger(2, crate::PointerAction::Cancel, 10.0, 70.0);
        assert_eq!(told(&mut stage), [(far[0].0, false), (0.0, true)]);
    }
}
