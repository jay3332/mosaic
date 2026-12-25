//! Drags, gestures and scrolls that want the same press.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind};

use super::super::{Call, block, column, row, view};
use super::{POINTER, Stage, hears};
use crate::{Drag, DragPhase, EventData, Point, PointerAction, PointerKind, Size};

const RED: u32 = 0xff00_00ff;

fn drags(stage: &mut Stage) -> Vec<Drag> {
    let calls = stage.host.take().into_iter();
    calls
        .filter_map(|call| match call {
            Call::Event(_, _, EventData::Drag(drag)) => Some(drag),
            _ => None,
        })
        .collect()
}

#[test]
fn a_drag_from_start_to_end() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER).on(EventId::Click);
    let card = row().size(100.0, 100.0).on(EventId::Drag).with([inner]);
    let outer = hears(row().size(300.0, 100.0), &POINTER).on(EventId::Drag);
    let mut stage = Stage::new(outer.with([card]));
    stage.down(10.0, 10.0);
    assert_eq!(
        stage.log(),
        ["c pointer_down", "a pointer_down", "b drag Started"]
    );
    // Not far enough to be sure.
    stage.moved(13.0, 10.0);
    assert_eq!(
        stage.log(),
        ["c pointer_move", "a pointer_move", "b drag Moved"]
    );
    assert_eq!(stage.those(Interaction::Pressed), "abc");
    stage.moved(14.0, 10.0);
    assert_eq!(
        stage.log(),
        [
            "c pointer_move",
            "a pointer_move",
            "c pointer_cancel",
            "a pointer_cancel",
            "b drag Moved",
        ]
    );
    assert_eq!(stage.those(Interaction::Pressed), "b");
    stage.moved(250.0, 10.0);
    stage.up(250.0, 10.0);
    assert_eq!(stage.log(), ["b drag Moved", "b drag Ended"]);
    // Without moving, it can still be a click.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.up(10.0, 10.0);
    assert_eq!(
        stage.log(),
        [
            "c pointer_down",
            "a pointer_down",
            "b drag Started",
            "c pointer_up",
            "a pointer_up",
            "b drag Ended",
            "c click",
        ]
    );
}

#[test]
fn what_a_drag_says() {
    let card = block(100.0, 60.0, RED).on(EventId::Drag);
    let mut stage = Stage::new(column().pad(20.0).with([card]));
    stage.down(30.0, 25.0);
    for n in 1..=20 {
        stage.wait(10.0);
        stage.moved(30.0 + n as f32 * 5.0, 25.0 + n as f32);
    }
    stage.up(130.0, 45.0);
    let all = drags(&mut stage);
    assert_eq!(all.len(), 22);
    assert_eq!(
        all[0],
        Drag {
            phase: DragPhase::Started,
            start: Point::new(10.0, 5.0),
            position: Point::new(10.0, 5.0),
            offset: Point::default(),
            delta: Point::default(),
            velocity: Point::default(),
            size: Size::new(100.0, 60.0),
            claimed: false,
        }
    );
    let sum = all
        .iter()
        .fold((0.0, 0.0), |sum, d| (sum.0 + d.delta.x, sum.1 + d.delta.y));
    assert_eq!(sum, (100.0, 20.0));
    let last = all[21];
    assert_eq!(last.phase, DragPhase::Ended);
    // The first ones could still have been a click.
    let taken: Vec<bool> = all.iter().map(|d| d.claimed).collect();
    assert_eq!(taken[..4], [false, true, true, true]);
    assert!(taken[1..].iter().all(|claimed| *claimed));
    assert_eq!(
        (last.offset, last.delta),
        (Point::new(100.0, 20.0), Point::default())
    );
    assert_eq!(last.position, Point::new(110.0, 25.0));
    let v = last.velocity;
    assert!(
        (v.x - 500.0).abs() < 1.0 && (v.y - 100.0).abs() < 1.0,
        "{v:?}"
    );
}

/// In a window from right to left, `x` goes to the left.
#[test]
fn drags_from_right_to_left() {
    let mut stage = Stage::new(row().with([block(100.0, 60.0, RED).on(EventId::Drag)]));
    stage.scene.set_rtl(true);
    stage.check();
    stage.down(390.0, 10.0);
    stage.wait(50.0);
    stage.moved(370.0, 10.0);
    let all = drags(&mut stage);
    assert_eq!(all[0].start, Point::new(10.0, 10.0));
    assert_eq!(all[1].position, Point::new(30.0, 10.0));
    assert_eq!((all[1].offset.x, all[1].delta.x), (20.0, 20.0));
    assert!(all[1].velocity.x > 300.0);
}

#[test]
fn a_view_is_dragged_by_one_finger_at_a_time() {
    let card = || block(100.0, 100.0, RED).on(EventId::Drag);
    let mut stage = Stage::new(row().on(EventId::Drag).with([card(), card()]));
    stage.finger(1, PointerAction::Down, 10.0, 10.0);
    stage.finger(2, PointerAction::Down, 20.0, 10.0);
    stage.finger(3, PointerAction::Down, 110.0, 10.0);
    assert_eq!(stage.log(), ["b drag Started", "c drag Started"]);
    stage.finger(2, PointerAction::Move, 20.0, 50.0);
    assert!(stage.log().is_empty());
    stage.finger(1, PointerAction::Move, 10.0, 50.0);
    stage.finger(1, PointerAction::Up, 10.0, 50.0);
    stage.finger(3, PointerAction::Up, 110.0, 10.0);
    assert_eq!(
        stage.log(),
        ["b drag Moved", "b drag Ended", "c drag Ended"]
    );
    stage.finger(4, PointerAction::Down, 10.0, 10.0);
    assert_eq!(stage.log(), ["b drag Started"]);
}

/// Lets a view claim what it can when it hears one of these events, and notes what that was.
fn claims_at(stage: &mut Stage, name: &str, at: EventId) -> Rc<RefCell<Vec<(PointerKind, i32)>>> {
    let view = stage.node(name);
    let claimed = Rc::new(RefCell::new(Vec::new()));
    let out = claimed.clone();
    stage.on_event(move |scene, node, event, _| {
        if node == view && event == at {
            out.borrow_mut().extend(scene.claim(view));
        }
    });
    claimed
}

#[test]
fn claiming_when_it_begins_hides_the_press() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER);
    let middle = hears(row().size(100.0, 100.0), &POINTER).with([inner]);
    let outer = hears(row().size(200.0, 100.0), &POINTER);
    let mut stage = Stage::new(outer.on(EventId::Drag).on(EventId::Click).with([middle]));
    let claimed = claims_at(&mut stage, "b", EventId::PointerDown);
    stage.down(10.0, 10.0);
    // `b` hears of the cancellation for its other handlers. `a` never hears of anything.
    assert_eq!(
        stage.log(),
        [
            "c pointer_down",
            "b pointer_down",
            "c pointer_cancel",
            "b pointer_cancel"
        ]
    );
    assert_eq!(*claimed.borrow(), [(PointerKind::Mouse, 0)]);
    assert_eq!(stage.those(Interaction::Pressed), "b");
    stage.moved(150.0, 10.0);
    stage.up(150.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_move", "b pointer_up"]);
}

#[test]
fn claiming_later() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER).on(EventId::Drag);
    let middle = hears(row().size(100.0, 100.0), &POINTER).with([inner]);
    let mut stage = Stage::new(hears(row().size(200.0, 100.0), &POINTER).with([middle]));
    let claimed = claims_at(&mut stage, "b", EventId::PointerMove);
    stage.down(10.0, 10.0);
    stage.log();
    stage.moved(12.0, 10.0);
    assert_eq!(
        stage.log(),
        [
            "c pointer_move",
            "b pointer_move",
            "c pointer_cancel",
            "b pointer_cancel",
            "a pointer_cancel",
            "c drag Cancelled",
        ]
    );
    // Only once.
    stage.moved(90.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_move"]);
    assert_eq!(claimed.borrow().len(), 1);
    stage.up(90.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_up"]);
}

/// Everyone who has heard of the press hears that it was taken away, also those that know its end.
#[test]
fn claiming_at_the_end() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER).on(EventId::Click);
    let middle = hears(row().size(100.0, 100.0), &POINTER).with([inner]);
    let mut stage = Stage::new(hears(row().size(200.0, 100.0), &POINTER).with([middle]));
    claims_at(&mut stage, "b", EventId::PointerUp);
    stage.down(10.0, 10.0);
    stage.log();
    stage.up(10.0, 10.0);
    assert_eq!(
        stage.log(),
        [
            "c pointer_up",
            "b pointer_up",
            "c pointer_cancel",
            "b pointer_cancel",
            "a pointer_cancel"
        ]
    );
}

/// A gesture gets all fingers that began in its view, also outside of any event, and no others.
#[test]
fn claiming_several_fingers() {
    let card = || hears(block(100.0, 100.0, RED), &POINTER);
    let mut stage = Stage::new(row().with([card(), card()]));
    stage.finger(1, PointerAction::Down, 10.0, 10.0);
    stage.finger(2, PointerAction::Down, 20.0, 10.0);
    stage.finger(3, PointerAction::Down, 110.0, 10.0);
    stage.log();
    let view = stage.node("b");
    let claimed = stage.scene.claim(view);
    assert_eq!(claimed, [(PointerKind::Touch, 1), (PointerKind::Touch, 2)]);
    assert!(stage.scene.claim(view).is_empty());
    stage.check();
    assert_eq!(stage.log(), ["b pointer_cancel #1", "b pointer_cancel #2"]);
    stage.finger(2, PointerAction::Up, 300.0, 200.0);
    stage.finger(3, PointerAction::Up, 110.0, 10.0);
    assert_eq!(
        stage.log(),
        ["b pointer_move #2", "b pointer_up #2", "c pointer_up #3"]
    );
}

#[test]
fn a_scroll_takes_a_finger_that_moves_its_way() {
    let inner = hears(block(100.0, 400.0, RED), &POINTER).on(EventId::Click);
    let scroll = hears(view(NodeKind::Scroll).size(100.0, 100.0), &POINTER);
    let mut stage = Stage::new(hears(row(), &POINTER).with([scroll.with([inner])]));
    stage.finger(1, PointerAction::Down, 50.0, 50.0);
    stage.log();
    stage.finger(1, PointerAction::Move, 50.0, 40.0);
    assert_eq!(stage.log().len(), 3);
    assert_eq!(stage.offset("b").y, 0.0);
    stage.finger(1, PointerAction::Move, 50.0, 35.0);
    assert_eq!(
        stage.log(),
        [
            "c pointer_move #1",
            "b pointer_move #1",
            "a pointer_move #1",
            "c pointer_cancel #1",
            "a pointer_cancel #1",
        ]
    );
    // By what is more than the distance that it waited for.
    assert_eq!(stage.offset("b").y.round(), 5.0);
    stage.finger(1, PointerAction::Move, 50.0, 15.0);
    assert_eq!(stage.offset("b").y.round(), 25.0);
    stage.finger(1, PointerAction::Up, 50.0, 15.0);
    assert_eq!(stage.log(), ["b pointer_move #1", "b pointer_up #1"]);
    assert_eq!(stage.offset("b").y.round(), 25.0);
    // Sideways there is nothing to scroll, and a mouse doesn't scroll at all.
    stage.finger(1, PointerAction::Down, 50.0, 50.0);
    stage.finger(1, PointerAction::Move, 20.0, 45.0);
    stage.finger(1, PointerAction::Up, 20.0, 45.0);
    assert!(!stage.log().iter().any(|line| line.contains("cancel")));
    stage.down(50.0, 50.0);
    stage.moved(50.0, 10.0);
    assert!(!stage.log().iter().any(|line| line.contains("cancel")));
}

#[test]
fn the_innermost_of_a_drag_and_a_scroll_wins() {
    let card = |inside| block(100.0, 200.0, RED).on(EventId::Drag).with(inside);
    let scroll = |inside| view(NodeKind::Scroll).size(100.0, 100.0).with([inside]);
    let mut stage = Stage::new(scroll(card(None)));
    stage.finger(1, PointerAction::Down, 50.0, 50.0);
    stage.finger(1, PointerAction::Move, 50.0, 20.0);
    assert_eq!(stage.log(), ["b drag Started", "b drag Moved"]);
    assert_eq!(stage.offset("a").y, 0.0);

    let tall = block(100.0, 300.0, RED);
    let mut stage = Stage::new(row().on(EventId::Drag).with([scroll(tall)]));
    stage.finger(1, PointerAction::Down, 50.0, 50.0);
    stage.finger(1, PointerAction::Move, 50.0, 20.0);
    assert_eq!(stage.log(), ["a drag Started", "a drag Cancelled"]);
    assert_eq!(stage.offset("b").y.round(), 20.0);
    stage.finger(1, PointerAction::Up, 50.0, 20.0);
    // At its end, the scroll leaves it to the view around it.
    let node = stage.node("b");
    stage.scene.scroll_to(node, Point::new(0.0, 1000.0));
    stage.check();
    stage.log();
    stage.finger(1, PointerAction::Down, 50.0, 50.0);
    stage.finger(1, PointerAction::Move, 50.0, 20.0);
    assert_eq!(stage.log(), ["a drag Started", "a drag Moved"]);
}

#[test]
fn the_system_takes_a_press() {
    let card = hears(block(100.0, 100.0, RED), &POINTER).on(EventId::Drag);
    let mut stage = Stage::new(hears(row(), &POINTER).on(EventId::Click).with([card]));
    stage.down(10.0, 10.0);
    stage.log();
    stage.mouse(PointerAction::Cancel, 0.0, 0.0);
    assert_eq!(
        stage.log(),
        ["b pointer_cancel", "a pointer_cancel", "b drag Cancelled"]
    );
    assert_eq!(stage.those(Interaction::Pressed), "");
    stage.up(10.0, 10.0);
    assert!(stage.log().is_empty());
    // Also from something that has claimed it.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.moved(30.0, 10.0);
    stage.log();
    stage.mouse(PointerAction::Cancel, 0.0, 0.0);
    assert_eq!(stage.log(), ["b pointer_cancel", "b drag Cancelled"]);
    // It can be dragged again.
    stage.down(10.0, 10.0);
    assert_eq!(
        stage.log().last().map(String::as_str),
        Some("b drag Started")
    );
}

/// The view that has the pointer is removed, by its own handler and by something else.
#[test]
fn removing_what_is_dragged() {
    let card = || block(100.0, 100.0, RED).on(EventId::Drag);
    let outer = hears(row().size(300.0, 100.0), &POINTER).on(EventId::Click);
    let mut stage = Stage::new(outer.with([card(), card()]));
    let first = stage.node("b");
    stage.on_event(move |scene, _, event, data| {
        if let EventData::Drag(drag) = data
            && event == EventId::Drag
            && drag.offset.x > 20.0
        {
            scene.remove(first);
        }
    });
    stage.down(10.0, 10.0);
    stage.moved(15.0, 10.0);
    stage.moved(40.0, 10.0);
    stage.log();
    stage.check();
    stage.moved(50.0, 10.0);
    stage.up(50.0, 10.0);
    // The press was claimed, so nobody else hears of it, and there is no click.
    assert!(stage.log().is_empty());
    assert_eq!(stage.those(Interaction::Hovered), "ac");
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    assert_eq!(stage.log(), ["a pointer_down", "c drag Started"]);
    stage.remove("c");
    stage.check();
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["a pointer_up", "a click"]);
}

/// A list whose order changes while one of its items is dragged.
#[test]
fn moving_what_is_dragged() {
    let item = || block(100.0, 40.0, RED).on(EventId::Drag);
    let mut stage = Stage::new(column().with([item(), item(), item()]));
    let list = stage.node("a");
    stage.on_event(move |scene, node, _, data| {
        if let EventData::Drag(drag) = data
            && drag.phase == DragPhase::Moved
        {
            // As a list does that keys its items: take it out, put it elsewhere.
            scene.insert(list, node, None);
        }
    });
    stage.down(50.0, 10.0);
    stage.moved(50.0, 60.0);
    stage.check();
    assert_eq!(stage.at(stage.node("b"))[1], 80.0);
    stage.host.take();
    stage.moved(50.0, 100.0);
    stage.up(50.0, 100.0);
    let all = drags(&mut stage);
    // Where it is in the view counts from where the view is now.
    assert_eq!(all[0].position, Point::new(50.0, 20.0));
    assert_eq!(all[0].offset, Point::new(0.0, 90.0));
    assert_eq!(all[1].phase, DragPhase::Ended);
}
