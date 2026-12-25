//! Layers: how they take the focus and give it back, and what closes them.

use mosaic_abi::{Anchor, EventId, Interaction, PropId};

use super::super::{Spec, block, row, view};
use super::{POINTER, Stage, hears, yes};
use crate::{AssistAction, Button, Input, NamedKey, NodeId, PointerAction, PointerKind, Value};
use mosaic_abi::NodeKind;

const RED: u32 = 0xff00_00ff;

const NOTHING: [&str; 0] = [];

fn layer(anchor: Anchor) -> Spec {
    view(NodeKind::Layer).p(PropId::Anchor, Value::Enum(anchor as u8))
}

fn dialog() -> Spec {
    layer(Anchor::Window)
        .p(PropId::Modal, yes())
        .on(EventId::Dismiss)
}

fn stop() -> Spec {
    block(40.0, 40.0, RED).p(PropId::Focusable, yes())
}

/// Two buttons in the corner, `b` and `c`.
fn stage() -> Stage {
    let button = || block(40.0, 40.0, RED).on(EventId::Click);
    let mut stage = Stage::new(row().with([button(), button()]));
    let first = stage.node("b");
    stage.scene.focus(Some(first), false);
    stage
}

/// Removes layers when they are asked to go away.
fn closes(stage: &mut Stage) {
    stage.on_event(|scene, node, event, _| {
        if event == EventId::Dismiss {
            scene.remove(node);
        }
    });
}

#[test]
fn a_dialog_has_the_focus_while_it_is_there() {
    let mut stage = stage();
    // In what has the focus, as components do.
    stage.put_in(
        "b",
        dialog().with([block(100.0, 100.0, RED), stop(), stop()]),
    );
    stage.check();
    assert_eq!(stage.focused(), "f");
    for to in ["g", "f", "g"] {
        stage.key(NamedKey::Tab);
        assert_eq!(stage.focused(), to);
    }
    stage.shift(NamedKey::Tab);
    assert_eq!(stage.focused(), "f");
    // Nothing behind it can have it.
    let behind = stage.node("c");
    stage.scene.focus(Some(behind), false);
    assert_eq!(stage.focused(), "f");
    closes(&mut stage);
    assert!(stage.key(NamedKey::Escape));
    stage.check();
    assert_eq!(stage.focused(), "b");
    assert_eq!(stage.those(Interaction::FocusVisible), "b");
}

#[test]
fn what_gets_the_focus_in_a_dialog() {
    let first = |inside: Vec<Spec>| {
        let mut stage = stage();
        stage.put(dialog().with(inside));
        stage.check();
        stage.focused().to_owned()
    };
    let wants = stop().p(PropId::Autofocus, yes());
    assert_eq!(first(vec![stop(), stop()]), "e");
    assert_eq!(first(vec![stop(), wants]), "f");
    assert_eq!(first(vec![block(20.0, 20.0, RED)]), "d", "itself");
    let early = stop().p(PropId::TabIndex, Value::I32(1));
    assert_eq!(first(vec![stop(), early]), "f");
}

#[test]
fn a_menu_takes_the_focus_only_if_it_wants_it() {
    let mut stage = stage();
    let menu = stage.put(layer(Anchor::Below).with([stop()]));
    stage.check();
    assert_eq!(stage.focused(), "b");
    // It goes in by itself, and comes back.
    stage.key(NamedKey::Tab);
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "e");
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(stage.focused(), "c");
    let menu = stage.put(layer(Anchor::Below).with([stop().p(PropId::Autofocus, yes())]));
    stage.check();
    assert_eq!(stage.focused(), "g");
    // The program has moved it itself in the same turn.
    let first = stage.node("b");
    stage.scene.remove(menu);
    stage.scene.focus(Some(first), false);
    stage.check();
    assert_eq!(stage.focused(), "b");
}

#[test]
fn dialogs_over_dialogs() {
    let mut stage = stage();
    let first = stage.put(dialog().with([stop()]));
    stage.check();
    let second = stage.put(dialog().with([stop()]));
    stage.check();
    assert_eq!(stage.focused(), "g");
    stage.scene.remove(second);
    stage.check();
    assert_eq!(stage.focused(), "e");
    let second = stage.put(dialog().with([stop()]));
    stage.check();
    // Both at once.
    stage.scene.remove(first);
    stage.scene.remove(second);
    stage.check();
    assert_eq!(stage.focused(), "b");
    // What had it is gone in the meantime.
    let third = stage.put(dialog().with([stop()]));
    stage.check();
    stage.remove("b");
    stage.check();
    stage.scene.remove(third);
    stage.check();
    assert_eq!(stage.focused(), "");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c");
}

#[test]
fn a_menu_that_opens_a_dialog() {
    let mut stage = stage();
    let menu = stage.put(layer(Anchor::Below).with([stop().p(PropId::Autofocus, yes())]));
    stage.check();
    assert_eq!(stage.focused(), "e");
    stage.scene.remove(menu);
    let dialog = stage.put(dialog().with([stop()]));
    stage.check();
    assert_eq!(stage.focused(), "g");
    stage.scene.remove(dialog);
    stage.check();
    assert_eq!(stage.focused(), "b");
}

/// Something that begins behind a modal layer doesn't get there.
#[test]
fn nothing_gets_out_of_a_layer() {
    let anchor = hears(block(100.0, 100.0, RED), &POINTER)
        .on(EventId::Click)
        .on(EventId::Key)
        .on(EventId::Hover)
        .on(EventId::Focus);
    let mut stage = Stage::new(row().with([anchor]));
    let inside = hears(stop(), &POINTER).on(EventId::Click);
    stage.put_in("b", hears(layer(Anchor::Window), &POINTER).with([inside]));
    stage.check();
    stage.click(200.0, 150.0);
    stage.key(NamedKey::F1);
    assert_eq!(
        stage.log(),
        [
            "d pointer_down",
            "c pointer_down",
            "d pointer_up",
            "c pointer_up",
            "d click",
        ]
    );
}

/// Assistive technology may answer when a dialog has opened meanwhile.
#[test]
fn nothing_behind_a_dialog_is_pressed() {
    let mut stage = stage();
    let press = Input::Assist {
        node: stage.node("c").to_u64(),
        action: AssistAction::Press,
    };
    stage.input(press.clone());
    assert_eq!(stage.log(), ["c click"]);
    let dialog = stage.put(dialog().with([stop()]));
    stage.check();
    stage.input(press.clone());
    assert_eq!(stage.log(), NOTHING);
    stage.scene.remove(dialog);
    stage.check();
    stage.input(press);
    assert_eq!(stage.log(), ["c click"]);
}

/// The names of the layers that a press closes, and what else happens.
fn press(stage: &mut Stage, x: f32, y: f32) -> Vec<String> {
    stage.log();
    stage.click(x, y);
    let log = stage.log();
    stage.check();
    log
}

#[test]
fn a_press_beside_a_menu_closes_it_and_does_what_it_does() {
    let mut stage = stage();
    // Attached to the first button. It lies below it.
    let menu = layer(Anchor::Below).on(EventId::Dismiss).with([stop()]);
    stage.put_in("b", menu);
    stage.check();
    assert_eq!(press(&mut stage, 10.0, 50.0), NOTHING, "in the menu");
    assert_eq!(
        press(&mut stage, 10.0, 10.0),
        ["b click"],
        "on what it is attached to"
    );
    assert_eq!(press(&mut stage, 50.0, 10.0), ["d dismiss", "c click"]);
    // From inside to outside, and the other way round.
    stage.log();
    for (from, to) in [
        ((10.0, 50.0), (300.0, 200.0)),
        ((300.0, 200.0), (10.0, 50.0)),
    ] {
        stage.wait(1000.0);
        stage.down(from.0, from.1);
        stage.up(to.0, to.1);
        assert_eq!(stage.log(), NOTHING);
    }
    stage.pointer(
        crate::PointerAction::Down,
        (crate::PointerKind::Mouse, 0),
        crate::Button::Secondary,
        300.0,
        200.0,
    );
    assert_eq!(stage.log(), ["d dismiss"], "another button does too");
}

/// What a layer is attached to only counts as a part of it if it lies next to that.
#[test]
fn a_press_on_what_a_layer_is_attached_to() {
    use Anchor::*;
    for (anchor, closes) in [
        (Below, false),
        (After, false),
        (Pointer, true),
        (Window, true),
        (WindowBottomEnd, true),
    ] {
        let mut stage = stage();
        stage.moved(300.0, 200.0);
        stage.put_in("b", layer(anchor).on(EventId::Dismiss).with([stop()]));
        stage.check();
        let mut expected = vec!["b click"];
        if closes {
            expected.insert(0, "d dismiss");
        }
        assert_eq!(press(&mut stage, 10.0, 10.0), expected, "{anchor:?}");
    }
}

#[test]
fn which_layers_a_press_closes() {
    let menu = || layer(Anchor::Below).on(EventId::Dismiss);
    let mut stage = stage();
    // A dialog, in it a menu, and in that another one.
    let inner = menu().with([block(10.0, 10.0, RED)]);
    let item = block(30.0, 30.0, RED).with([inner]);
    let outer = menu().with([item]);
    let content = block(100.0, 100.0, RED).with([block(20.0, 20.0, RED).with([outer])]);
    stage.put(dialog().with([content]));
    stage.check();
    let [d, f, g, h, i] = ["d", "f", "g", "h", "i"].map(|name| stage.at(stage.node(name)));
    assert_eq!(d, [150.0, 100.0, 100.0, 100.0]);
    assert_eq!((f[1], g[1], h[1], i[1]), (100.0, 120.0, 120.0, 150.0));
    assert_eq!(
        press(&mut stage, 152.0, 152.0),
        NOTHING,
        "the menu in front"
    );
    assert_eq!(
        press(&mut stage, 175.0, 125.0),
        NOTHING,
        "what it is attached to"
    );
    assert_eq!(press(&mut stage, 240.0, 190.0), ["i dismiss", "g dismiss"]);
    // The dialog stays as long as there is something in front of it to close.
    assert_eq!(press(&mut stage, 10.0, 10.0), ["i dismiss", "g dismiss"]);
    stage.remove("g");
    stage.check();
    assert_eq!(press(&mut stage, 10.0, 10.0), ["d dismiss"]);
    assert_eq!(press(&mut stage, 240.0, 190.0), NOTHING);
}

/// A dialog without a handler stays, and nothing behind it hears of the press.
#[test]
fn a_dialog_that_stays() {
    let mut stage = stage();
    stage.put(layer(Anchor::Below).on(EventId::Dismiss).with([stop()]));
    stage.put(layer(Anchor::Window).p(PropId::Modal, yes()).with([stop()]));
    stage.check();
    assert_eq!(press(&mut stage, 10.0, 10.0), NOTHING);
    assert!(stage.key(NamedKey::Escape));
    assert_eq!(stage.log(), NOTHING);
    stage.remove("f");
    stage.check();
    stage.key(NamedKey::Escape);
    assert_eq!(stage.log(), ["d dismiss"]);
}

/// A click that opens a menu doesn't close it at once.
#[test]
fn layers_that_open_during_a_press() {
    let menu = || layer(Anchor::Window).on(EventId::Dismiss).with([stop()]);
    let button = block(40.0, 40.0, RED).on(EventId::PointerDown);
    let mut stage = Stage::new(row().with([button, block(1.0, 1.0, RED)]));
    let beside = stage.node("c");
    let mut made: Option<NodeId> = None;
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::PointerDown && made.is_none() {
            let node = menu().build(scene);
            scene.insert(beside, node, None);
            made = Some(node);
        }
    });
    stage.down(10.0, 10.0);
    stage.check();
    stage.up(10.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_down"]);
    stage.click(10.0, 10.0);
    assert_eq!(stage.log(), ["b pointer_down", "? dismiss"]);
}

/// A drag or a scroll isn't a press beside something.
#[test]
fn a_claimed_press_closes_nothing() {
    let card = block(100.0, 100.0, RED).on(EventId::Drag);
    let mut stage = Stage::new(row().with([card, block(1.0, 1.0, RED)]));
    stage.put_in(
        "c",
        layer(Anchor::Window).on(EventId::Dismiss).with([stop()]),
    );
    stage.check();
    stage.down(10.0, 10.0);
    stage.moved(50.0, 10.0);
    stage.up(50.0, 10.0);
    assert_eq!(
        stage.log(),
        ["b drag Started", "b drag Moved", "b drag Ended"]
    );
    stage.click(200.0, 290.0);
    assert_eq!(stage.log(), ["d dismiss"]);
}

/// Keys go to a layer that can be closed when nothing has the focus.
#[test]
fn keys_without_a_focus() {
    let mut stage = Stage::new(row().on(EventId::Key).with([block(40.0, 40.0, RED)]));
    stage.key(NamedKey::F1);
    assert_eq!(stage.log(), ["a key"], "the outermost view in the window");
    let menu = stage.put(
        layer(Anchor::Below)
            .on(EventId::Key)
            .on(EventId::Dismiss)
            .with([stop().on(EventId::Key)]),
    );
    stage.check();
    stage.key(NamedKey::F1);
    assert_eq!(stage.log(), ["c key"]);
    stage.scene.remove(menu);
    let window = stage.scene.root();
    stage.scene.listen(window, EventId::Key);
    stage.names.push((window, "window".into()));
    stage.key(NamedKey::F1);
    assert_eq!(stage.log(), ["a key", "window key"]);
}

/// A press that opens a menu closes the one that is there first.
#[test]
fn one_menu_at_a_time() {
    for touch in [false, true] {
        let mut stage = stage();
        for name in ["b", "c"] {
            let node = stage.node(name);
            stage.scene.listen(node, EventId::ContextMenu);
        }
        closes(&mut stage);
        let menu = || {
            layer(Anchor::Below)
                .on(EventId::Dismiss)
                .with([block(30.0, 30.0, RED)])
        };
        stage.put_in("b", menu());
        stage.check();
        stage.log();
        if touch {
            stage.finger(1, PointerAction::Down, 50.0, 10.0);
            stage.wait(600.0);
            stage.frame();
            stage.finger(1, PointerAction::Up, 50.0, 10.0);
        } else {
            for action in [PointerAction::Down, PointerAction::Up] {
                stage.pointer(
                    action,
                    (PointerKind::Mouse, 0),
                    Button::Secondary,
                    50.0,
                    10.0,
                );
            }
        }
        let menu = if touch {
            "c context_menu #1"
        } else {
            "c context_menu"
        };
        assert_eq!(stage.log(), ["d dismiss", menu]);
    }
}
