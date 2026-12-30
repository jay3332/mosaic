//! Scroll bars.

use mosaic_abi::{Axis, Cursor, EventId, Interaction, NodeKind, PropId};

use super::super::{Spec, block, column, view};
use super::Stage;
use crate::{Ask, Point, PointerAction, Scene, Value};

const WHITE: u32 = 0xffff_ffff;
const NOTHING: [&str; 0] = [];

fn scroll(axis: Axis, inside: Spec) -> Spec {
    view(NodeKind::Scroll)
        .p(PropId::Axis, Value::Enum(axis as u8))
        .size(200.0, 100.0)
        .color(0x0000_ffff)
        .with([inside])
}

/// Where pixels of a white window aren't white, as left, top, right, bottom.
fn shown(stage: &Stage) -> Option<[i32; 4]> {
    let mut found: Option<[i32; 4]> = None;
    for y in 0..stage.pixels.height() as i32 {
        for x in 0..stage.pixels.width() as i32 {
            if stage.pixels.get(x, y) != 0xffff_ffff {
                let [l, t, r, b] = found.unwrap_or([x, y, x, y]);
                found = Some([l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]);
            }
        }
    }
    found
}

fn stage(axis: Axis, width: f32, height: f32) -> Stage {
    let page = block(400.0, 300.0, WHITE);
    Stage::new(page.with([scroll(axis, block(width, height, WHITE).on(EventId::Click))]))
}

#[test]
fn they_come_and_go() {
    let mut stage = stage(Axis::Vertical, 200.0, 400.0);
    assert_eq!(shown(&stage), None);
    stage.wheel(10.0, 10.0, 0.0, 30.0);
    let frame = stage.check();
    let moved = stage.now;
    // 96 px of the way, a quarter of it is the bar. It has moved by a tenth of what is left.
    let bar = shown(&stage).expect("a bar");
    assert_eq!((bar[0], bar[2]), (194, 198));
    assert!(
        (bar[1] - 9).abs() <= 1 && (bar[3] - bar[1] - 24).abs() <= 1,
        "{bar:?}"
    );
    // 40 percent of the text's color.
    let color = stage.pixels.get(196, 20).to_le_bytes();
    assert_eq!(color[..3], [153, 153, 255]);
    assert_eq!(frame.next, Some(moved + 800.0));
    stage.now = moved + 784.0;
    assert!(stage.check().is_unchanged());
    stage.now = moved + 900.0;
    assert_ne!(stage.check().next, None, "it fades");
    let pale = stage.pixels.get(196, 20).to_le_bytes();
    assert!(pale[0] > 180 && pale[0] < 255, "{pale:?}");
    stage.now = moved + 1000.0;
    let frame = stage.check();
    assert_eq!((shown(&stage), frame.next), (None, None));
}

/// The clock of a test stands still while a frame follows the other, so they would fade forever.
#[test]
fn they_dont_fade_when_motion_takes_no_time() {
    let mut stage = stage(Axis::Vertical, 200.0, 400.0);
    stage.scene.set_still(true);
    stage.wheel(10.0, 10.0, 0.0, 30.0);
    let (frame, moved) = (stage.check(), stage.now);
    assert!(shown(&stage).is_some());
    assert_eq!(frame.next, Some(moved + 800.0));
    stage.now = moved + 800.0;
    assert_eq!((stage.check().next, shown(&stage)), (None, None));
}

#[test]
fn without_motion_they_go_with_the_frame_that_they_ask_for() {
    // The second is for tests, in which motion takes no time.
    for still in [Scene::set_reduced_motion, Scene::set_still] {
        let mut stage = stage(Axis::Vertical, 200.0, 400.0);
        still(&mut stage.scene, true);
        stage.wheel(10.0, 10.0, 0.0, 30.0);
        let frame = stage.check();
        let moved = stage.now;
        assert!(shown(&stage).is_some());
        assert_eq!(frame.next, Some(moved + 800.0));
        stage.now = moved + 784.0;
        let frame = stage.check();
        assert_eq!((shown(&stage), frame.next), (None, None));
    }
}

#[test]
fn nothing_to_scroll_has_no_bar() {
    let mut stage = stage(Axis::Both, 200.0, 100.0);
    stage.moved(195.0, 50.0);
    stage.wheel(10.0, 10.0, 0.0, 30.0);
    stage.check();
    assert_eq!(shown(&stage), None);
}

#[test]
fn wide_at_the_pointer() {
    let mut stage = stage(Axis::Both, 800.0, 400.0);
    stage.moved(195.0, 50.0);
    stage.check();
    let bar = shown(&stage).expect("a bar");
    // 86 px long without the corner, an eighth of that would be less than the least.
    assert_eq!(bar, [190, 2, 198, 26]);
    // It stays as long as the pointer is there.
    stage.wait(5000.0);
    assert_eq!(stage.check().next, None);
    assert_eq!(shown(&stage), Some(bar));
    stage.moved(50.0, 95.0);
    stage.check();
    stage.wait(2000.0);
    stage.check();
    assert_eq!(shown(&stage), Some([2, 90, 49, 98]));
    stage.mouse(PointerAction::Leave, 0.0, 0.0);
    stage.check();
    stage.wait(2000.0);
    stage.check();
    assert_eq!(shown(&stage), None);
}

#[test]
fn from_right_to_left() {
    let mut stage = stage(Axis::Both, 800.0, 400.0);
    stage.scene.set_rtl(true);
    stage.check();
    // The page is 400 px wide, so the scroll goes from 200 to 400, and the bar that goes down is at its left.
    stage.moved(205.0, 50.0);
    stage.check();
    assert_eq!(shown(&stage), Some([202, 2, 210, 26]));
    stage.moved(300.0, 95.0);
    stage.check();
    stage.wait(2000.0);
    stage.check();
    // The other one starts at the right.
    assert_eq!(shown(&stage), Some([352, 90, 399, 98]));
}

#[test]
fn dragging() {
    let mut stage = stage(Axis::Vertical, 200.0, 400.0);
    stage.moved(195.0, 50.0);
    stage.check();
    let Some([_, top, _, bottom]) = shown(&stage) else {
        panic!("no bar");
    };
    let room = 96.0 - (bottom - top) as f32;
    stage.asks();
    stage.down(195.0, 12.0);
    assert_eq!(stage.those(Interaction::Pressed), "");
    stage.moved(195.0, 12.0 + room / 2.0);
    stage.check();
    let at = stage.offset("b").y;
    assert!((at - 150.0).abs() < 5.0, "{at}");
    // Also when the pointer is somewhere else in the meantime.
    stage.moved(20.0, 12.0 + room);
    assert_eq!(stage.offset("b").y, 300.0);
    stage.moved(20.0, 290.0);
    assert_eq!(stage.offset("b").y, 300.0);
    stage.moved(20.0, 12.0);
    stage.check();
    assert_eq!(stage.offset("b").y, 0.0);
    assert_eq!(shown(&stage), Some([190, top, 198, bottom]), "still held");
    stage.up(20.0, 12.0);
    assert_eq!(stage.log(), NOTHING);
    stage.check();
    stage.moved(20.0, 80.0);
    assert_eq!(stage.offset("b").y, 0.0);
    // Beside the bar, the content is pressed.
    stage.click(195.0, 80.0);
    assert_eq!(stage.log(), ["c click"]);
    assert_eq!(stage.offset("b").y, 0.0);
}

#[test]
fn the_pointer_looks_plain_on_a_bar() {
    let mut stage = stage(Axis::Vertical, 200.0, 400.0);
    stage.moved(20.0, 20.0);
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Pointer)]);
    stage.moved(195.0, 10.0);
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Arrow)]);
    stage.moved(195.0, 90.0);
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Pointer)]);
}

/// Everything that moves, covers or cuts a bar. `check` compares with painting all of it.
#[test]
fn bars_in_scrolls_that_move() {
    let inner = scroll(Axis::Both, block(500.0, 500.0, 0x80ff_80ff));
    let turned = scroll(Axis::Vertical, block(200.0, 500.0, 0xff80_80ff))
        .slot(PropId::Rotate, 0)
        .radius(20.0);
    let list = column().with([inner, turned, block(200.0, 800.0, 0x8080_ffff)]);
    let mut stage = Stage::new(scroll(Axis::Vertical, list).size(220.0, 250.0));
    stage.allowed = 1;
    let turn = stage.node("e");
    for step in 0..60 {
        let y = [40.0, 150.0, 240.0][step % 3];
        stage.wheel(50.0, y, 0.0, if step % 7 > 4 { -30.0 } else { 22.0 });
        if step % 5 == 0 {
            stage.set(turn, 0, Value::F32(step as f32));
        }
        if step % 4 == 0 {
            stage.moved(10.0 + step as f32 * 4.0, y);
        }
        if step % 11 == 0 {
            stage.wait(900.0);
        }
        stage.check();
    }
    let first = stage.node("a");
    stage.scene.scroll_to(first, Point::default());
    stage.check();
    stage.remove("c");
    stage.check();
    stage.wait(2000.0);
    assert_eq!(stage.check().next, None);
}

/// The scroll around it goes on by a pixel, and its own by so little that only the bar gets to the next one. So the bar stays where it is on the
/// screen, while everything around it moves.
#[test]
fn a_bar_that_stays_while_all_around_it_moves() {
    let inner = scroll(Axis::Vertical, block(200.0, 130.0, 0x80ff_80ff));
    let list = column().with([inner, block(200.0, 800.0, 0x8080_ffff)]);
    let mut stage = Stage::new(scroll(Axis::Vertical, list).size(220.0, 250.0));
    let outer = stage.node("a");
    let inner = stage
        .scene
        .children(stage.scene.children(outer).next().unwrap());
    let inner = inner.into_iter().next().unwrap();
    for step in 1..100 {
        let y = step as f32;
        stage.scene.scroll_to(outer, Point::new(0.0, y));
        stage.scene.scroll_to(inner, Point::new(0.0, y * 0.3));
        stage.check();
    }
}
