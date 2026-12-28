//! Presses that nobody claims, and what comes of them.

use mosaic_abi::{Cursor, EventId, Interaction, NodeKind, PropId};

use super::super::{Call, block, column, row, string, view};
use super::{POINTER, Stage, hears, yes};
use crate::{
    Ask, AssistAction, Button, EventData, Input, NamedKey, Point, PointerAction, PointerKind, Value,
};

const RED: u32 = 0xff00_00ff;

/// A row that can be clicked with a button in it: `a`, `b`, and beside the button `c`.
fn mail() -> Stage {
    let row = row().size(200.0, 40.0).on(EventId::Click).with([
        block(40.0, 40.0, RED).on(EventId::Click),
        block(40.0, 40.0, RED),
    ]);
    Stage::new(row)
}

#[test]
fn everything_goes_to_what_was_pressed() {
    let inner = hears(block(50.0, 50.0, RED), &POINTER);
    let other = hears(block(50.0, 50.0, RED), &POINTER);
    let mut stage = Stage::new(hears(row(), &POINTER).with([inner, other]));
    stage.moved(10.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_move", "a pointer_move"]);
    stage.down(10.0, 10.0);
    stage.moved(70.0, 10.0);
    stage.moved(300.0, 200.0);
    assert_eq!(
        stage.log(),
        [
            "b pointer_down",
            "a pointer_down",
            "b pointer_move",
            "a pointer_move",
            "b pointer_move",
            "a pointer_move",
        ]
    );
    stage.up(70.0, 10.0);
    // It has moved before it was lifted there.
    assert_eq!(
        stage.log(),
        [
            "b pointer_move",
            "a pointer_move",
            "b pointer_up",
            "a pointer_up"
        ]
    );
    stage.moved(71.0, 10.0);
    assert_eq!(stage.log(), ["c pointer_move", "a pointer_move"]);
}

#[test]
fn only_the_innermost_control_is_clicked() {
    let mut stage = mail();
    stage.click(10.0, 10.0);
    assert_eq!(stage.log(), ["b click"]);
    stage.click(60.0, 10.0);
    assert_eq!(stage.log(), ["a click"]);
    // From the button to beside it: only the row is under both.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.up(60.0, 10.0);
    assert_eq!(stage.log(), ["a click"]);
    // A press can be taken back.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.moved(10.0, 100.0);
    stage.up(10.0, 100.0);
    assert!(stage.log().is_empty());
    for button in [Button::Secondary, Button::Middle] {
        let mouse = (PointerKind::Mouse, 0);
        stage.pointer(PointerAction::Down, mouse, button, 10.0, 10.0);
        stage.pointer(PointerAction::Up, mouse, button, 10.0, 10.0);
        assert!(stage.log().is_empty());
    }
}

#[test]
fn a_text_field_lets_what_is_around_it_be_clicked() {
    let field = view(NodeKind::TextInput)
        .size(80.0, 30.0)
        .on(EventId::Click);
    let mut stage = Stage::new(row().size(200.0, 40.0).on(EventId::Click).with([field]));
    stage.click(10.0, 10.0);
    assert_eq!(stage.log(), ["a click"]);
    assert_eq!(stage.focused(), "b");
}

#[test]
fn links() {
    let link = |to: &str| block(40.0, 40.0, RED).p(PropId::Href, string(to));
    let mut stage = Stage::new(row().with([
        link("/settings").on(EventId::Click),
        link("/about").with([block(20.0, 20.0, RED).on(EventId::Click)]),
        link(""),
    ]));
    stage.click(10.0, 10.0);
    assert_eq!(stage.log(), ["b click"]);
    assert_eq!(
        stage.asks(),
        [Ask::Cursor(Cursor::Pointer), Ask::Open("/settings".into())]
    );
    // The button in the link is clicked alone.
    stage.click(50.0, 10.0);
    assert_eq!(stage.log(), ["d click"]);
    assert_eq!(stage.asks(), []);
    stage.click(75.0, 30.0);
    assert_eq!(stage.asks(), [Ask::Open("/about".into())]);
    stage.click(90.0, 10.0);
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Arrow)]);
    // A link whose handler removes it isn't followed.
    let link = stage.node("b");
    stage.on_event(move |scene, _, _, _| scene.remove(link));
    stage.click(10.0, 10.0);
    assert!(!stage.asks().iter().any(|ask| matches!(ask, Ask::Open(_))));
}

/// `mosaic_abi` tests which addresses lead somewhere.
#[test]
fn links_that_lead_nowhere() {
    let link = |to: &str| block(40.0, 40.0, RED).p(PropId::Href, string(to));
    let mut stage = Stage::new(row().with([link("javascript:alert(1)"), link(" /about ")]));
    stage.click(10.0, 10.0);
    assert_eq!(stage.asks(), [Ask::Cursor(Cursor::Pointer)]);
    stage.click(50.0, 10.0);
    assert_eq!(stage.asks(), [Ask::Open("/about".into())]);
}

#[test]
fn clicks_that_follow_each_other() {
    let events = [EventId::Click, EventId::DoubleClick, EventId::PointerDown];
    let mut stage = Stage::new(hears(block(200.0, 100.0, RED), &events));
    for x in [10.0, 12.0, 19.0, 19.0] {
        stage.wait(200.0);
        stage.down(x, 10.0);
        stage.wait(20.0);
        stage.up(x, 10.0);
    }
    assert_eq!(
        stage.log(),
        [
            "a pointer_down",
            "a click",
            "a pointer_down 2",
            "a click 2",
            "a double_click 2",
            "a pointer_down 3",
            "a click 3",
            "a pointer_down 4",
            "a click 4",
            "a double_click 4",
        ]
    );
    let mut second = |wait: f64, x: f32, button: Button| {
        stage.click(10.0, 10.0);
        stage.log();
        stage.wait(wait - 50.0);
        let mouse = (PointerKind::Mouse, 0);
        stage.pointer(PointerAction::Down, mouse, button, x, 10.0);
        stage.pointer(PointerAction::Up, mouse, button, x, 10.0);
        stage.log()[0].clone()
    };
    assert_eq!(second(500.0, 20.0, Button::Primary), "a pointer_down 2");
    assert_eq!(second(501.0, 10.0, Button::Primary), "a pointer_down");
    assert_eq!(second(100.0, 21.0, Button::Primary), "a pointer_down");
    assert_eq!(second(100.0, 10.0, Button::Secondary), "a pointer_down");
}

#[test]
fn a_double_click_needs_no_click() {
    let inner = block(50.0, 50.0, RED);
    let mut stage = Stage::new(row().on(EventId::DoubleClick).with([inner]));
    for _ in 0..2 {
        stage.wait(100.0);
        stage.down(10.0, 10.0);
        stage.up(10.0, 10.0);
    }
    assert_eq!(stage.log(), ["a double_click 2"]);
}

#[test]
fn long_presses() {
    let events = [EventId::LongPress, EventId::Click];
    let mut stage = Stage::new(hears(block(200.0, 100.0, RED), &events));
    stage.down(10.0, 10.0);
    let since = stage.now;
    assert_eq!(stage.frame().next, Some(since + 500.0));
    stage.moved(18.0, 10.0);
    stage.now = since + 480.0;
    stage.frame();
    assert!(stage.log().is_empty());
    stage.frame();
    assert_eq!(stage.log(), ["a long_press"]);
    assert_eq!(stage.frame().next, None);
    stage.up(18.0, 10.0);
    assert!(stage.log().is_empty(), "no click after it");
    // Once further than 10 px away.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.moved(21.0, 10.0);
    stage.moved(10.0, 10.0);
    stage.wait(600.0);
    stage.frame();
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["a click"]);
    // Without any frame in between, it is still in time.
    stage.wait(1000.0);
    stage.down(10.0, 10.0);
    stage.wait(500.0);
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["a long_press"]);
}

/// With a mouse, a click can take as long as it wants.
#[test]
fn slow_clicks() {
    let mut stage = Stage::new(hears(
        block(200.0, 100.0, RED),
        &[EventId::Click, EventId::ContextMenu],
    ));
    stage.down(10.0, 10.0);
    stage.wait(3000.0);
    stage.frame();
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["a click"]);
    // A finger that is held opens the menu.
    stage.finger(1, PointerAction::Down, 10.0, 10.0);
    stage.wait(500.0);
    stage.frame();
    assert_eq!(stage.log(), ["a context_menu #1"]);
    stage.finger(1, PointerAction::Up, 10.0, 10.0);
    assert!(stage.log().is_empty());
}

#[test]
fn menus_open_when_the_other_button_goes_down() {
    let events = [EventId::ContextMenu, EventId::Focus, EventId::PointerDown];
    let inner = block(50.0, 50.0, RED).p(PropId::Focusable, yes());
    let mut stage = Stage::new(hears(row(), &events).with([inner]));
    let mouse = (PointerKind::Mouse, 0);
    stage.pointer(PointerAction::Down, mouse, Button::Secondary, 10.0, 10.0);
    assert_eq!(stage.log(), ["a pointer_down", "a focus", "a context_menu"]);
    assert_eq!(stage.those(Interaction::Pressed), "");
}

#[test]
fn several_buttons_are_one_press() {
    let mut stage = Stage::new(hears(block(50.0, 50.0, RED), &POINTER).on(EventId::Click));
    let mouse = (PointerKind::Mouse, 0);
    stage.down(10.0, 10.0);
    stage.pointer(PointerAction::Down, mouse, Button::Secondary, 10.0, 10.0);
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["a pointer_down"]);
    assert_eq!(stage.those(Interaction::Pressed), "a");
    stage.pointer(PointerAction::Up, mouse, Button::Secondary, 10.0, 10.0);
    assert_eq!(stage.log(), ["a pointer_up", "a click"]);
}

/// The system has forgotten to tell that a finger was lifted.
#[test]
fn a_press_that_never_ended() {
    let mut stage = Stage::new(hears(block(50.0, 50.0, RED), &POINTER));
    stage.finger(1, PointerAction::Down, 10.0, 10.0);
    stage.finger(1, PointerAction::Down, 40.0, 10.0);
    stage.finger(1, PointerAction::Up, 40.0, 10.0);
    assert_eq!(
        stage.log(),
        [
            "a pointer_down #1",
            "a pointer_cancel #1",
            "a pointer_down #1",
            "a pointer_up #1",
        ]
    );
    stage.finger(1, PointerAction::Up, 20.0, 10.0);
    stage.finger(1, PointerAction::Move, 20.0, 10.0);
    stage.finger(1, PointerAction::Cancel, 20.0, 10.0);
    assert!(stage.log().is_empty());
}

#[test]
fn nothing_disabled_hears_anything() {
    let all = [
        EventId::Click,
        EventId::DoubleClick,
        EventId::LongPress,
        EventId::ContextMenu,
        EventId::Drag,
        EventId::Wheel,
        EventId::Drop,
        EventId::Key,
        EventId::Hover,
    ];
    let inner = hears(hears(block(50.0, 50.0, RED), &all), &POINTER);
    let middle = row().slot(PropId::Disabled, 0).with([inner]);
    let mut stage = Stage::new(hears(hears(row(), &all), &POINTER).with([middle]));
    let middle = stage.node("b");
    stage.set(middle, 0, yes());
    // Also before the next frame.
    stage.moved(10.0, 10.0);
    assert_eq!(stage.log(), ["a hover true", "c hover true"]);
    for _ in 0..2 {
        stage.down(10.0, 10.0);
        stage.moved(20.0, 10.0);
        stage.wait(600.0);
        stage.frame();
        stage.up(10.0, 10.0);
    }
    stage.wheel(10.0, 10.0, 0.0, 10.0);
    stage.input(Input::Drop {
        position: Point::new(10.0, 10.0),
        items: Vec::new(),
    });
    assert!(stage.log().is_empty());
    assert_eq!(stage.those(Interaction::Pressed), "");
    stage.set(middle, 0, Value::Bool(false));
    stage.down(10.0, 10.0);
    assert_eq!(stage.log()[0], "c pointer_down");
    assert_eq!(stage.those(Interaction::Pressed), "abc");
}

#[test]
fn pressed() {
    let mut stage = mail();
    stage.down(10.0, 10.0);
    assert_eq!(stage.those(Interaction::Pressed), "ab");
    stage.moved(300.0, 200.0);
    assert_eq!(stage.those(Interaction::Pressed), "ab");
    // Another finger keeps what it has pressed too.
    stage.finger(5, PointerAction::Down, 60.0, 10.0);
    assert_eq!(stage.those(Interaction::Pressed), "abc");
    stage.up(300.0, 200.0);
    assert_eq!(stage.those(Interaction::Pressed), "ac");
    stage.finger(5, PointerAction::Up, 60.0, 10.0);
    assert_eq!(stage.those(Interaction::Pressed), "");
}

/// What is pressed is removed by a handler, while events are on their way out.
#[test]
fn removing_what_is_pressed() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER).on(EventId::Click);
    let middle = hears(row(), &POINTER).on(EventId::Click).with([inner]);
    let outer = hears(row().size(200.0, 100.0), &POINTER).on(EventId::Click);
    let mut stage = Stage::new(outer.with([middle]));
    let middle = stage.node("b");
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::PointerDown {
            scene.remove(middle);
        }
    });
    stage.down(10.0, 10.0);
    assert_eq!(stage.log(), ["c pointer_down", "a pointer_down"]);
    stage.check();
    stage.moved(12.0, 10.0);
    stage.up(12.0, 10.0);
    // The view around it is in both chains, so it is clicked.
    assert_eq!(stage.log(), ["a pointer_move", "a pointer_up", "a click"]);
    assert_eq!(stage.those(Interaction::Pressed), "");
    assert_eq!(stage.those(Interaction::Hovered), "a");
}

/// A view that is moved to another place in the tree while it is pressed is still pressed.
#[test]
fn moving_what_is_pressed() {
    let inner = hears(block(50.0, 100.0, RED), &POINTER).on(EventId::Click);
    let list = |inside: Option<_>| hears(row().size(100.0, 100.0), &POINTER).with(inside);
    let mut stage = Stage::new(row().with([list(Some(inner)), list(None)]));
    let (inner, other) = (stage.node("c"), stage.node("d"));
    stage.down(10.0, 10.0);
    stage.log();
    stage.scene.insert(other, inner, None);
    stage.check();
    assert_eq!(stage.those(Interaction::Pressed), "abc");
    stage.moved(110.0, 10.0);
    assert_eq!(stage.log(), ["c pointer_move", "b pointer_move"]);
    stage.up(110.0, 10.0);
    assert_eq!(stage.log(), ["c pointer_up", "b pointer_up", "c click"]);
}

/// A handler of `pointer_up` puts something else under the pointer.
#[test]
fn what_is_new_isn_t_clicked() {
    let button = || block(50.0, 50.0, RED).on(EventId::Click);
    let mut stage = Stage::new(column().with([button().on(EventId::PointerUp)]));
    let (all, first) = (stage.node("a"), stage.node("b"));
    let made = std::rc::Rc::new(std::cell::Cell::new(None));
    let out = made.clone();
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::PointerUp {
            scene.remove(first);
            let new = button().build(scene);
            scene.insert(all, new, None);
            out.set(Some(new));
        }
    });
    stage.down(10.0, 10.0);
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_up"]);
    stage.host.event = None;
    stage.check();
    let new = made.get().expect("made");
    assert!(stage.scene.is(new, Interaction::Hovered));
    stage.click(10.0, 10.0);
    assert!(
        matches!(stage.host.take()[..], [.., Call::Event(node, EventId::Click, _)] if node == new)
    );
}

#[test]
fn clicks_without_a_pointer() {
    let spec = hears(block(50.0, 30.0, RED), &POINTER).on(EventId::Click);
    let mut stage = Stage::new(column().pad(20.0).with([spec]));
    let node = stage.node("b");
    stage.scene.focus(Some(node), false);
    let check = |stage: &mut Stage, kind: PointerKind| {
        let calls = stage.host.take();
        let events: Vec<_> = calls
            .iter()
            .filter(|call| matches!(call, Call::Event(..)))
            .collect();
        let [Call::Event(_, EventId::Click, EventData::Pointer(p))] = events[..] else {
            panic!("{calls:?}");
        };
        assert_eq!(p.position, Point::new(25.0, 15.0));
        assert_eq!(p.window_position, Point::new(45.0, 35.0));
        assert_eq!((p.kind, p.button, p.clicks), (kind, Button::Primary, 1));
        assert_eq!(stage.those(Interaction::Pressed), "");
    };
    assert!(stage.key(NamedKey::Enter));
    check(&mut stage, PointerKind::Keyboard);
    assert!(stage.key(NamedKey::Space));
    check(&mut stage, PointerKind::Keyboard);
    stage.input(Input::Assist {
        node: node.to_u64(),
        action: AssistAction::Press,
    });
    check(&mut stage, PointerKind::Assistive);
}

/// Who has heard the beginning of a press also hears its end, when a view in it is disabled meanwhile.
#[test]
fn a_press_ends_when_its_view_is_disabled() {
    for (prop, before_a_frame) in [
        (PropId::Disabled, true),
        (PropId::Disabled, false),
        (PropId::Inert, true),
        (PropId::Inert, false),
    ] {
        let inner = hears(block(50.0, 50.0, RED), &POINTER).on(EventId::Click);
        let middle = row().slot(prop, 0).on(EventId::Drag).with([inner]);
        let mut stage = Stage::new(hears(row(), &POINTER).with([middle]));
        let middle = stage.node("b");
        stage.down(10.0, 10.0);
        stage.log();
        stage.set(middle, 0, yes());
        if before_a_frame {
            stage.moved(20.0, 10.0);
        } else {
            stage.frame();
        }
        assert_eq!(
            stage.log(),
            ["c pointer_cancel", "a pointer_cancel", "b drag Cancelled"]
        );
        assert_eq!(stage.those(Interaction::Pressed), "");
        // It is over, also if the view can be used again before the button is up.
        stage.set(middle, 0, Value::Bool(false));
        stage.up(10.0, 10.0);
        assert!(
            !stage
                .log()
                .iter()
                .any(|event| event.contains("up") || event.contains("click"))
        );
        stage.wait(1000.0);
        stage.frame();
        stage.down(10.0, 10.0);
        assert_eq!(stage.log()[0], "c pointer_down");
    }
}
