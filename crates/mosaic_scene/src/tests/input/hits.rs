//! Which view is at a point, and where the point is in it.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};

use super::super::{Call, Spec, block, column, row, string, text, view};
use super::{Stage, hears, yes};
use crate::{EventData, Paint, Point, Pointer, Rect, Size, Value};

const RED: u32 = 0xff00_00ff;

/// What is hovered at a point, from the outside in, without the window itself.
fn hovered(stage: &mut Stage, x: f32, y: f32) -> String {
    stage.moved(x, y);
    stage.those(Interaction::Hovered)
}

/// What the last event with a pointer said.
fn pointer(stage: &mut Stage) -> Pointer {
    let calls = stage.host.take();
    let mut pointers = calls.into_iter().rev().filter_map(|call| match call {
        Call::Event(_, _, EventData::Pointer(pointer)) => Some(pointer),
        _ => None,
    });
    pointers.next().expect("no pointer event")
}

#[test]
fn boxes_that_meet_are_never_both_hit() {
    let mut stage = Stage::new(row().with([block(20.0, 20.0, RED), block(20.0, 20.0, RED)]));
    assert_eq!(hovered(&mut stage, 0.0, 0.0), "ab");
    assert_eq!(hovered(&mut stage, 19.9, 19.9), "ab");
    assert_eq!(hovered(&mut stage, 20.0, 0.0), "ac");
    assert_eq!(hovered(&mut stage, 39.9, 5.0), "ac");
    assert_eq!(hovered(&mut stage, 5.0, 20.0), "");
}

#[test]
fn corners_clips_and_what_sticks_out() {
    let inner = || block(40.0, 40.0, RED).f(PropId::OffsetX, 30.0);
    let mut stage = Stage::new(
        column().with([
            block(40.0, 40.0, RED).radius(20.0),
            block(40.0, 40.0, RED).with([inner()]),
            block(40.0, 40.0, RED)
                .p(PropId::Clip, yes())
                .with([inner()]),
            block(40.0, 0.0, RED),
            block(40.0, 40.0, RED).f(PropId::Opacity, 0.0),
        ]),
    );
    assert_eq!(hovered(&mut stage, 2.0, 2.0), "a");
    assert_eq!(hovered(&mut stage, 20.0, 20.0), "ab");
    assert_eq!(hovered(&mut stage, 60.0, 60.0), "acd", "sticks out");
    assert_eq!(hovered(&mut stage, 35.0, 100.0), "aef");
    assert_eq!(hovered(&mut stage, 60.0, 100.0), "a", "cut off");
    assert_eq!(hovered(&mut stage, 20.0, 130.0), "ah", "can't be seen");
}

/// Half of its own width, all of its own height, and a length on top. The same from the other side.
#[test]
fn parts_of_its_own_size() {
    let moved = block(40.0, 20.0, RED)
        .f(PropId::OffsetX, 10.0)
        .f(PropId::OffsetXPart, 0.5)
        .f(PropId::OffsetYPart, 1.0);
    let mut stage = Stage::new(row().with([moved]));
    assert_eq!(hovered(&mut stage, 29.0, 25.0), "");
    assert_eq!(hovered(&mut stage, 31.0, 25.0), "ab");
    assert_eq!(hovered(&mut stage, 69.0, 39.0), "ab");
    assert_eq!(hovered(&mut stage, 31.0, 19.0), "a");
    let moved = stage.node("b");
    assert_eq!(stage.at(moved), [30.0, 20.0, 40.0, 20.0]);
    stage.scene.set_rtl(true);
    stage.check();
    assert_eq!(stage.at(moved), [330.0, 20.0, 40.0, 20.0]);
}

#[test]
fn the_one_in_front_is_hit() {
    let over = |z: i32| {
        block(40.0, 40.0, RED)
            .p(PropId::Z, Value::I32(z))
            .f(PropId::OffsetX, -20.0)
    };
    let mut stage = Stage::new(row().with([block(40.0, 40.0, RED), over(0), over(-1)]));
    assert_eq!(hovered(&mut stage, 30.0, 5.0), "ac");
    assert_eq!(hovered(&mut stage, 50.0, 5.0), "ac");
    assert_eq!(hovered(&mut stage, 70.0, 5.0), "ad");
}

#[test]
fn transforms_are_undone() {
    let inner = hears(block(20.0, 20.0, RED), &[EventId::PointerDown]);
    let spec = block(100.0, 100.0, RED)
        .f(PropId::Rotate, 90.0)
        .f(PropId::Scale, 2.0)
        .with([inner]);
    let mut stage = Stage::new(column().pad(100.0).with([spec]));
    // The middle stays at 150, 150. The top left corner is now at the top right, twice as far away.
    assert_eq!(hovered(&mut stage, 240.0, 60.0), "abc");
    assert_eq!(hovered(&mut stage, 60.0, 60.0), "ab");
    stage.down(240.0, 60.0);
    let seen = pointer(&mut stage);
    let Point { x, y } = seen.position;
    assert!((x - 5.0).abs() < 0.01 && (y - 5.0).abs() < 0.01, "{seen:?}");
    assert_eq!(seen.window_position, Point::new(240.0, 60.0));
    assert_eq!(seen.view_size, Size::new(20.0, 20.0));
}

#[test]
fn positions_count_from_the_start_in_both_directions() {
    let spec = hears(block(100.0, 50.0, RED), &[EventId::PointerDown]);
    let mut stage = Stage::new(row().with([spec]));
    stage.down(10.0, 5.0);
    assert_eq!(pointer(&mut stage).position, Point::new(10.0, 5.0));
    stage.up(10.0, 5.0);
    stage.scene.set_rtl(true);
    stage.check();
    stage.down(390.0, 5.0);
    let seen = pointer(&mut stage);
    assert_eq!(seen.position, Point::new(10.0, 5.0));
    assert_eq!(seen.window_position, Point::new(390.0, 5.0));
}

/// A `Span` has no box: its letters are what can be hit.
#[test]
fn links_in_a_text() {
    let span = |text: &str| view(NodeKind::Span).p(PropId::Text, string(text));
    let words = text("").with([
        span("Read "),
        span("the terms").on(EventId::Click),
        span(" first"),
    ]);
    let mut stage = Stage::new(
        column()
            .p(PropId::Width, super::super::px(400.0))
            .with([words]),
    );
    let [_, top, _, height] = stage.at(stage.node("b"));
    let middle = top + height / 2.0;
    let widths: Vec<String> = (0..300)
        .map(|x| hovered(&mut stage, x as f32 + 0.5, middle))
        .collect();
    let count = |what: &str| widths.iter().filter(|names| *names == what).count();
    let [first, second, third] = ["abc", "abd", "abe"].map(count);
    assert!(first > 20 && second > first && third > 20, "{widths:?}");
    assert_eq!(widths[299], "ab", "beside the letters");
    // From the start to the end of its letters.
    let link = widths
        .iter()
        .position(|names| names == "abd")
        .expect("a link") as f32;
    for (x, clicked) in [
        (link - 2.0, false),
        (link + 2.0, true),
        (link + second as f32 - 2.0, true),
        (link + second as f32 + 2.0, false),
    ] {
        stage.host.take();
        stage.click(x, middle);
        assert_eq!(stage.log() == ["d click"], clicked, "at {x}");
    }
}

/// The place of a link is that of its letters, also far from the start of the text and on two lines.
#[test]
fn a_link_is_where_its_letters_are() {
    let words = |width: f32| {
        let span = |text: &str| view(NodeKind::Span).p(PropId::Text, string(text));
        let link = span("a b").on(EventId::Click);
        let words = text("").with([span(&"mmmm ".repeat(5)), link]);
        let width = super::super::px(width);
        Stage::new(column().p(PropId::Width, width).with([words]))
    };
    let mut stage = words(400.0);
    let link = stage.node("d");
    let (at, size) = stage.scene.rect_of_letters(link).expect("a link");
    assert!(at.x > 9.0 * size.width, "{at:?} {size:?}");
    let y = at.y + size.height / 2.0;
    assert_eq!(hovered(&mut stage, at.x + 1.0, y), "abd");
    assert_eq!(hovered(&mut stage, at.x + size.width - 1.0, y), "abd");
    assert!(stage.scene.is_hit(link) && !stage.scene.is_covered(link));
    // The second word doesn't fit any more. Between the two there is nothing of the link.
    let stage = words(at.x + size.width - 2.0);
    let link = stage.node("d");
    let (_, both) = stage.scene.rect_of_letters(link).expect("a link");
    assert!(both.height > 1.5 * size.height, "{both:?} {size:?}");
    assert!(stage.scene.is_hit(link) && !stage.scene.is_covered(link));
}

/// What is dragged by the `offset` stays under the pointer, however the views around it are turned and scaled.
#[test]
fn what_is_dragged_stays_under_the_pointer() {
    let inner = block(20.0, 20.0, RED).on(EventId::Drag);
    let spec = block(100.0, 100.0, RED)
        .f(PropId::Rotate, 90.0)
        .f(PropId::Scale, 2.0)
        .with([inner]);
    let mut stage = Stage::new(column().pad(100.0).with([spec]));
    stage.down(240.0, 60.0);
    stage.world.host.take();
    stage.moved(240.0, 100.0);
    let calls = stage.world.host.take();
    let drag = calls.iter().find_map(|call| match call {
        Call::Event(_, _, EventData::Drag(drag)) => Some(*drag),
        _ => None,
    });
    let drag = drag.expect("a drag");
    // Down in the window is to the right in the view around it, and 40 px there are 20 in it.
    let Point { x, y } = drag.offset;
    assert!((x - 20.0).abs() < 0.01 && y.abs() < 0.01, "{drag:?}");
}

#[test]
fn what_lies_behind_others_is_covered() {
    let moved = |x: f32| block(20.0, 20.0, RED).f(PropId::OffsetX, x);
    let mut stage = Stage::new(row().with([
        block(20.0, 20.0, RED),
        moved(-20.0),
        moved(-10.0),
        moved(5000.0),
    ]));
    stage.moved(0.0, 0.0);
    let covered = |name: &str| stage.scene.is_covered(stage.node(name));
    // The second lies on the first, the third on half of the second, and the last is outside.
    assert_eq!(
        ["b", "c", "d", "e"].map(covered),
        [true, false, false, true]
    );
}

/// Something in front of a view without a color hides nothing, but takes its presses.
#[test]
fn what_is_in_front_can_be_seen_through() {
    let both = |front: Spec| {
        let button = block(20.0, 20.0, RED).on(EventId::Click);
        let around = view(NodeKind::Box).size(20.0, 20.0);
        let stage = Stage::new(around.with([button, front]));
        let (button, front) = (stage.node("b"), stage.node("c"));
        let taken = stage.scene.unseen_in_front(button);
        assert!(taken.is_none_or(|taken| taken == front));
        let is_seen = !stage.scene.is_covered(button);
        // Whatever is covered isn't hit either.
        assert!(is_seen || !stage.scene.is_hit(button));
        assert!(taken.is_none() || !stage.scene.is_hit(button));
        (!is_seen, taken.is_some())
    };
    let front = || view(NodeKind::Box).size(20.0, 20.0);
    assert_eq!(both(front()), (false, true));
    assert_eq!(both(front().with([front()])), (false, true));
    assert_eq!(both(front().fill(0xffff_ff80)), (false, true));
    assert_eq!(both(front().fill(0xffff_ffff)), (true, false));
    let faded = front().fill(0xffff_ffff).f(PropId::Opacity, 0.5);
    assert_eq!(both(faded), (false, true));
    // It may be meant to hear of the press.
    assert_eq!(both(front().on(EventId::PointerDown)), (false, false));
    // Where a part of the button isn't behind it, a press comes to that.
    let half = view(NodeKind::Box).size(10.0, 20.0);
    assert_eq!(both(half), (false, false));
    let stage = Stage::new(block(20.0, 20.0, RED));
    assert!(stage.scene.is_hit(stage.node("a")));
}

/// A drawing hides what is behind it only where it fills it.
#[test]
fn what_is_behind_a_drawing() {
    // A rectangle of this color and width, painted larger by a factor.
    let covered = |color: u32, width: f32, by: f32| {
        let mut stage = Stage::new(row());
        stage.world.host.draw = Some(Box::new(move |_, canvas, _| {
            canvas.save();
            canvas.scale(by);
            let area = Rect::new(0.0, 0.0, width, 20.0);
            canvas.fill_rect(area, &Paint::Solid(color), 0.0);
            canvas.restore();
        }));
        let drawing = view(NodeKind::Canvas).size(20.0, 20.0);
        let around = view(NodeKind::Box).size(20.0, 20.0);
        stage.put(around.with([block(20.0, 20.0, RED), drawing]));
        stage.frame();
        stage.scene.is_covered(stage.node("c"))
    };
    assert!(covered(0xffff_ffff, 20.0, 1.0));
    assert!(covered(0xffff_ffff, 10.0, 2.0));
    assert!(!covered(0xffff_ffff, 10.0, 1.0));
    assert!(!covered(0xffff_ff40, 20.0, 1.0));
}
