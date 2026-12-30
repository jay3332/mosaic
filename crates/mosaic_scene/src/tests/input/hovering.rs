//! `hovered`, `hover`, hints, the pointer's look, and things dragged over the window.

use mosaic_abi::{Anchor, Cursor, EventId, Interaction, NodeKind, PropId};

use super::super::{Spec, block, column, row, view};
use super::{Stage, hears, yes};
use crate::{Ask, AssistAction, DropItem, EventData, Input, NamedKey, Point, PointerAction, Value};

const RED: u32 = 0xff00_00ff;

fn hears_hover(spec: Spec) -> Spec {
    spec.on(EventId::Hover)
}

#[test]
fn in_and_out() {
    let card = |inside: Option<Spec>| hears_hover(block(50.0, 50.0, RED).with(inside));
    let inner = hears_hover(block(20.0, 20.0, RED));
    let mut stage = Stage::new(hears_hover(row()).with([card(Some(inner)), card(None)]));
    stage.moved(10.0, 10.0);
    assert_eq!(
        stage.log(),
        ["a hover true", "b hover true", "c hover true"]
    );
    stage.moved(11.0, 10.0);
    assert!(stage.log().is_empty());
    stage.moved(60.0, 10.0);
    assert_eq!(
        stage.log(),
        ["c hover false", "b hover false", "d hover true"]
    );
    assert_eq!(stage.those(Interaction::Hovered), "ad");
    stage.mouse(PointerAction::Leave, 60.0, 10.0);
    assert_eq!(stage.log(), ["d hover false", "a hover false"]);
    assert_eq!(stage.those(Interaction::Hovered), "");
    // Nothing comes back by itself.
    stage.check();
    assert_eq!(stage.those(Interaction::Hovered), "");
}

#[test]
fn a_finger_hovers_over_nothing() {
    let mut stage = Stage::new(hears_hover(block(50.0, 50.0, RED)));
    stage.tap(10.0, 10.0);
    stage.check();
    assert!(stage.log().is_empty());
    // A mouse stays where it is meanwhile.
    stage.moved(10.0, 10.0);
    stage.log();
    stage.tap(200.0, 200.0);
    assert_eq!(stage.those(Interaction::Hovered), "a");
    assert!(stage.log().is_empty());
}

/// Each of these happens under a resting pointer. The frame that shows it has the events.
#[test]
fn views_that_move_under_the_pointer() {
    let item = || hears_hover(block(100.0, 40.0, RED));
    let list = column().with([
        item().slot(PropId::Height, 0),
        item(),
        item().slot(PropId::OffsetX, 0),
        item(),
        item(),
        item(),
        item(),
        item(),
        item(),
    ]);
    let mut stage = Stage::new(view(NodeKind::Scroll).size(200.0, 100.0).with([list]));
    let first = stage.node("c");
    stage.set(first, 0, super::super::px(40.0));
    stage.check();
    stage.moved(50.0, 50.0);
    assert_eq!(stage.log(), ["d hover true"]);
    let mut then = |change: &mut dyn FnMut(&mut Stage), events: &[&str]| {
        change(&mut stage);
        assert!(stage.log().is_empty());
        stage.check();
        assert_eq!(stage.log(), events);
        stage.check();
        assert!(stage.log().is_empty());
    };
    then(
        &mut |stage| stage.set(first, 0, super::super::px(5.0)),
        &["d hover false", "e hover true"],
    );
    then(
        &mut |stage| {
            let node = stage.node("e");
            stage.set(node, 0, Value::F32(60.0));
        },
        &["e hover false"],
    );
    then(
        &mut |stage| {
            let node = stage.node("a");
            stage.scene.scroll_to(node, Point::new(0.0, 60.0));
        },
        &["f hover true"],
    );
    // One that is gone isn't told.
    then(&mut |stage| stage.remove("f"), &["g hover true"]);
    then(
        &mut |stage| {
            stage.put(hears_hover(
                view(NodeKind::Layer)
                    .p(PropId::Anchor, Value::Enum(Anchor::WindowTop as u8))
                    .with([block(400.0, 100.0, RED)]),
            ));
        },
        &["g hover false", "l hover true"],
    );
    then(&mut |stage| stage.remove("l"), &["g hover true"]);
}

/// Wheels move what is under the pointer, too.
#[test]
fn scrolling_changes_what_is_hovered() {
    let item = || hears_hover(block(100.0, 40.0, RED));
    let list = column().with([item(), item(), item(), item()]);
    let mut stage = Stage::new(view(NodeKind::Scroll).size(200.0, 100.0).with([list]));
    stage.moved(50.0, 20.0);
    stage.log();
    stage.wheel(50.0, 20.0, 0.0, 40.0);
    stage.check();
    assert_eq!(stage.log(), ["c hover false", "d hover true"]);
}

/// While something is dragged, nothing else is hovered.
#[test]
fn hovering_waits_for_a_drag() {
    let card = |event| hears_hover(block(50.0, 50.0, RED)).on(event);
    let mut stage = Stage::new(row().with([card(EventId::Drag), card(EventId::Click)]));
    stage.moved(10.0, 10.0);
    stage.down(10.0, 10.0);
    stage.moved(60.0, 10.0);
    // It wasn't claimed when the pointer left.
    assert_eq!(stage.those(Interaction::Hovered), "ac");
    stage.up(60.0, 10.0);
    stage.down(10.0, 10.0);
    stage.moved(20.0, 10.0);
    stage.log();
    stage.moved(60.0, 10.0);
    stage.check();
    assert_eq!(stage.those(Interaction::Hovered), "ab");
    assert_eq!(stage.log(), ["b drag Moved"]);
    stage.up(60.0, 10.0);
    assert_eq!(
        stage.log(),
        ["b drag Ended", "b hover false", "c hover true"]
    );
}

/// A handler that puts something in front of itself, which goes away when it is hovered, doesn't hang.
#[test]
fn a_handler_that_never_settles() {
    let mut stage = Stage::new(hears_hover(block(100.0, 100.0, RED)).slot(PropId::OffsetX, 0));
    stage.on_event(|scene, node, _, data| {
        let away = matches!(data, EventData::Hover(true));
        let by = if away { 200.0 } else { 0.0 };
        scene.set(node, 0, 0, Value::F32(by));
    });
    stage.moved(10.0, 10.0);
    for _ in 0..5 {
        stage.check();
        assert!(stage.log().len() < 10);
    }
}

/// While one never settles, a handler puts what has the focus into something disabled. It has no focus after that frame.
#[test]
fn what_is_disabled_at_the_end_has_no_focus() {
    for last in 1..5 {
        let runner = hears_hover(block(100.0, 100.0, RED)).slot(PropId::OffsetX, 0);
        let field = view(NodeKind::TextInput).size(80.0, 20.0);
        let off = column().p(PropId::Disabled, yes());
        // a [b, c, d]
        let mut stage = Stage::new(column().with([runner, field, off]));
        let [field, off] = ["c", "d"].map(|name| stage.node(name));
        stage.scene.focus(Some(field), false);
        stage.check();
        let mut count = 0;
        stage.on_event(move |scene, node, _, data| {
            count += 1;
            if count == last {
                scene.insert(off, field, None);
            }
            let away = matches!(data, EventData::Hover(true));
            scene.set(node, 0, 0, Value::F32(if away { 200.0 } else { 0.0 }));
        });
        stage.moved(10.0, 10.0);
        for _ in 0..5 {
            stage.check();
            let focused = stage.scene.focused();
            assert!(
                focused.is_none_or(|node| !stage.scene.is(node, Interaction::Disabled)),
                "{last}"
            );
        }
        assert_eq!(stage.focused(), "", "{last}");
    }
}

/// `child` is in a layer in `anchor`: what happens in it has nothing to do with the anchor.
#[test]
fn layers_are_no_part_of_what_they_are_attached_to() {
    let menu = view(NodeKind::Layer).with([hears_hover(block(50.0, 50.0, RED))]);
    let mut stage = Stage::new(hears_hover(block(50.0, 50.0, RED)).with([hears_hover(menu)]));
    let [x, y, ..] = stage.at(stage.node("b"));
    stage.moved(x + 5.0, y + 5.0);
    assert_eq!(stage.log(), ["b hover true", "c hover true"]);
    assert_eq!(stage.those(Interaction::Hovered), "bc");
}

fn hint() -> Spec {
    view(NodeKind::Layer)
        .p(PropId::HoverOnly, yes())
        .with([block(30.0, 10.0, RED)])
}

fn is_shown(stage: &Stage, name: &str) -> bool {
    let node = stage.node(name);
    let ix = stage.scene.nodes.find(node).expect("there");
    stage.scene.nodes[ix]
        .layer()
        .is_some_and(|layer| layer.open)
}

#[test]
fn hints_wait() {
    let mut stage = Stage::new(row().with([
        block(50.0, 50.0, RED).with([hint()]),
        block(50.0, 50.0, RED).with([hint()]),
    ]));
    stage.moved(10.0, 10.0);
    let since = stage.now;
    let frame = stage.check();
    assert_eq!(frame.next, Some(since + 400.0));
    stage.now = since + 380.0;
    stage.moved(12.0, 10.0);
    stage.check();
    assert!(!is_shown(&stage, "c"));
    let frame = stage.check();
    assert!(is_shown(&stage, "c"));
    assert_eq!(frame.next, None);
    // To another one: it waits again.
    stage.moved(60.0, 10.0);
    stage.check();
    assert!(!is_shown(&stage, "c") && !is_shown(&stage, "f"));
    stage.wait(400.0);
    stage.check();
    assert!(is_shown(&stage, "f"));
    // A press closes it until the pointer comes again.
    stage.click(60.0, 10.0);
    stage.wait(2000.0);
    stage.check();
    assert!(!is_shown(&stage, "f"));
    stage.moved(200.0, 200.0);
    stage.moved(60.0, 10.0);
    stage.check();
    stage.wait(400.0);
    stage.check();
    assert!(is_shown(&stage, "f"));
    // It stays while the pointer is on it, but isn't hit.
    let [x, y, ..] = stage.at(stage.node("f"));
    stage.moved(x + 1.0, y + 1.0);
    stage.check();
    assert!(is_shown(&stage, "f"));
    assert_eq!(stage.those(Interaction::Hovered), "");
    stage.moved(x + 1.0, y + 100.0);
    stage.check();
    assert!(!is_shown(&stage, "f"));
}

#[test]
fn a_hint_is_reached_through_the_gap() {
    let hint = hint()
        .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
        .f(PropId::Gap, 8.0);
    let mut stage = Stage::new(row().with([block(50.0, 50.0, RED).with([hint])]));
    let comes = |stage: &mut Stage| {
        stage.moved(200.0, 200.0);
        stage.moved(10.0, 45.0);
        stage.check();
        stage.wait(400.0);
        stage.check();
        assert!(is_shown(stage, "c"));
    };
    comes(&mut stage);
    assert_eq!(stage.at(stage.node("c")), [0.0, 58.0, 30.0, 10.0]);
    for y in 46..=68 {
        stage.moved(10.0, y as f32);
        stage.check();
        assert!(is_shown(&stage, "c"), "at {y}");
    }
    // The gap is only there towards the view, and as wide as the layer.
    for (x, y) in [(10.0, 71.0), (34.0, 63.0), (40.0, 54.0)] {
        comes(&mut stage);
        stage.moved(10.0, 63.0);
        stage.check();
        assert!(is_shown(&stage, "c"));
        stage.moved(x, y);
        stage.check();
        assert!(!is_shown(&stage, "c"), "at {x}, {y}");
    }
}

/// The rest hears of the next Escape.
#[test]
fn escape_closes_a_hint_first() {
    let button = block(50.0, 50.0, RED).on(EventId::Key).on(EventId::Click);
    let mut stage = Stage::new(row().with([button.with([hint()])]));
    let escape = |stage: &mut Stage| {
        stage.key(NamedKey::Escape);
        stage.check();
        (is_shown(stage, "c"), stage.log())
    };
    stage.key(NamedKey::Tab);
    stage.check();
    assert!(is_shown(&stage, "c"));
    stage.log();
    assert_eq!(escape(&mut stage), (false, Vec::<String>::new()));
    assert_eq!(escape(&mut stage), (false, vec!["b key".to_owned()]));
    // The same for the pointer, but not before it is shown.
    stage.moved(10.0, 10.0);
    stage.check();
    stage.wait(400.0);
    stage.check();
    assert!(is_shown(&stage, "c"));
    stage.log();
    assert_eq!(escape(&mut stage), (false, Vec::<String>::new()));
    stage.moved(200.0, 200.0);
    stage.moved(10.0, 10.0);
    stage.check();
    stage.log();
    assert_eq!(escape(&mut stage), (false, vec!["b key".to_owned()]));
}

#[test]
fn hints_of_what_has_the_focus() {
    let button = || block(50.0, 50.0, RED).on(EventId::Click).with([hint()]);
    let mut stage = Stage::new(row().with([button(), button()]));
    stage.key(NamedKey::Tab);
    stage.check();
    assert!(is_shown(&stage, "c") && !is_shown(&stage, "f"));
    stage.key(NamedKey::Tab);
    stage.check();
    assert!(!is_shown(&stage, "c") && is_shown(&stage, "f"));
    stage.click(10.0, 10.0);
    stage.check();
    assert!(!is_shown(&stage, "c") && !is_shown(&stage, "f"));
}

/// Not for a focus that a layer moves when it comes or goes, or the program. So one Escape closes a dialog that begins at its cross.
#[test]
fn hints_come_only_for_a_focus_that_somebody_moves() {
    let button = || block(50.0, 50.0, RED).on(EventId::Click);
    let mut stage = Stage::new(row().with([button().with([hint()]), button()]));
    stage.on_event(|scene, node, event, _| {
        if event == EventId::Dismiss {
            scene.remove(node);
        }
    });
    let dialog = || {
        view(NodeKind::Layer)
            .p(PropId::Modal, yes())
            .on(EventId::Dismiss)
            .with([button().with([hint()]), button()])
    };
    let escape = |stage: &mut Stage| {
        stage.log();
        assert!(stage.key(NamedKey::Escape));
        stage.check();
        stage.log()
    };
    let begins = |stage: &mut Stage| {
        stage.put(dialog());
        stage.check();
    };
    stage.key(NamedKey::Tab);
    stage.check();
    assert!(is_shown(&stage, "c"));
    stage.key(NamedKey::Enter);
    begins(&mut stage);
    assert_eq!(stage.focused(), "g");
    assert_eq!(stage.those(Interaction::FocusVisible), "g");
    assert!(!is_shown(&stage, "c") && !is_shown(&stage, "h"));
    assert_eq!(escape(&mut stage), ["f dismiss"]);
    assert_eq!(stage.focused(), "b");
    assert!(!is_shown(&stage, "c"));
    // The same dialog again, with a way back to its cross.
    begins(&mut stage);
    assert_eq!(stage.focused(), "l");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "o");
    stage.key(NamedKey::Tab);
    stage.check();
    assert_eq!(stage.focused(), "l");
    assert!(is_shown(&stage, "m"));
    assert_eq!(escape(&mut stage), Vec::<String>::new());
    assert!(!is_shown(&stage, "m"));
    assert_eq!(escape(&mut stage), ["k dismiss"]);
    assert_eq!(stage.focused(), "b");
    // The program, and assistive technology.
    let [first, second] = ["b", "e"].map(|name| stage.node(name));
    for to in [second, first] {
        stage.scene.focus(Some(to), true);
        stage.check();
        assert!(!is_shown(&stage, "c"));
    }
    stage.input(Input::Assist {
        node: second.to_u64(),
        action: AssistAction::Focus,
    });
    stage.input(Input::Assist {
        node: first.to_u64(),
        action: AssistAction::Focus,
    });
    stage.check();
    assert!(is_shown(&stage, "c"));
}

/// The innermost view with a hint shows its own.
#[test]
fn hints_in_hints() {
    let inner = block(20.0, 20.0, RED).with([hint()]);
    let mut stage = Stage::new(block(50.0, 50.0, RED).with([hint(), inner]));
    stage.moved(10.0, 10.0);
    stage.check();
    stage.wait(400.0);
    stage.check();
    assert!(is_shown(&stage, "e") && !is_shown(&stage, "b"));
    stage.moved(40.0, 40.0);
    stage.check();
    stage.wait(400.0);
    stage.check();
    assert!(!is_shown(&stage, "e") && is_shown(&stage, "b"));
}

#[test]
fn how_the_pointer_looks() {
    let cursor = |cursor: Cursor| Value::Enum(cursor as u8);
    let mut stage = Stage::new(
        row().with([
            block(20.0, 20.0, RED),
            block(20.0, 20.0, RED).on(EventId::Click),
            view(NodeKind::TextInput).size(20.0, 20.0),
            block(20.0, 20.0, RED)
                .p(PropId::Cursor, cursor(Cursor::Grab))
                .with([block(10.0, 10.0, RED).on(EventId::Click)]),
            block(20.0, 20.0, RED)
                .on(EventId::Click)
                .slot(PropId::Disabled, 0),
        ]),
    );
    stage.asks();
    let button = stage.node("g");
    for (x, expected) in [
        (5.0, vec![]),
        (25.0, vec![Cursor::Pointer]),
        (30.0, vec![]),
        (45.0, vec![Cursor::Text]),
        (75.0, vec![Cursor::Grab]),
        (65.0, vec![Cursor::Pointer]),
        (85.0, vec![]),
        (300.0, vec![Cursor::Arrow]),
    ] {
        stage.moved(x, 5.0);
        let expected: Vec<Ask> = expected.into_iter().map(Ask::Cursor).collect();
        assert_eq!(stage.asks(), expected, "at {x}");
    }
    // Styles change it under a resting pointer.
    stage.moved(85.0, 5.0);
    stage.asks();
    stage.set(button, 0, yes());
    stage.check();
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Arrow)]);
}

#[test]
fn dropping_things() {
    let zone = || block(50.0, 50.0, RED).on(EventId::Drop);
    let mut stage = Stage::new(row().with([
        hears(zone(), &[EventId::Hover]).with([block(20.0, 20.0, RED)]),
        zone().p(PropId::Disabled, yes()),
        block(50.0, 50.0, RED),
    ]));
    let mut over = |at: Option<(f32, f32)>| {
        stage.input(Input::DragOver(at.map(|(x, y)| Point::new(x, y))));
        stage.those(Interaction::Targeted)
    };
    assert_eq!(over(Some((10.0, 10.0))), "b");
    assert_eq!(over(Some((60.0, 10.0))), "");
    assert_eq!(over(Some((40.0, 40.0))), "b");
    assert_eq!(over(None), "");
    over(Some((40.0, 40.0)));
    // The pointer is something else.
    stage.moved(40.0, 40.0);
    assert_eq!(stage.log(), ["b hover true"]);
    let items = vec![DropItem::Text("hello".into())];
    let mut drop = |x: f32| {
        stage.input(Input::Drop {
            position: Point::new(x, 10.0),
            items: items.clone(),
        });
        let calls = stage.host.take();
        calls.into_iter().find_map(|call| match call {
            crate::tests::Call::Event(_, _, EventData::Drop(items)) => Some(items),
            _ => None,
        })
    };
    assert_eq!(drop(10.0), Some(items.clone()));
    assert_eq!(drop(60.0), None);
    assert_eq!(drop(110.0), None);
    assert_eq!(stage.those(Interaction::Hovered), "ab");
    stage.moved(200.0, 200.0);
    assert_eq!(stage.those(Interaction::Hovered), "");
}
