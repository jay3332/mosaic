//! Rules for keys and presses that the specification decides and that nobody would guess: chapter 13.

use mosaic_abi::{Anchor, EventId, NodeKind, PropId};

use super::super::{Spec, block, column, row, view};
use super::{Stage, yes};
use crate::{Ask, EventData, Input, Key, Modifiers, NamedKey, Value};

const RED: u32 = 0xff00_00ff;

fn stop() -> Spec {
    block(40.0, 40.0, RED).p(PropId::Focusable, yes())
}

fn button() -> Spec {
    block(40.0, 40.0, RED).on(EventId::Click)
}

fn layer(anchor: Anchor) -> Spec {
    view(NodeKind::Layer).p(PropId::Anchor, Value::Enum(anchor as u8))
}

fn dialog() -> Spec {
    layer(Anchor::Window)
        .p(PropId::Modal, yes())
        .on(EventId::Dismiss)
}

fn hearing(spec: Spec) -> Spec {
    spec.on(EventId::Key)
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
fn keys_without_a_focus() {
    let heard = |stage: &mut Stage| {
        stage.check();
        stage.log();
        stage.key(NamedKey::F1);
        stage.log()
    };
    // To the outermost view, and not to anything in it.
    let mut stage = Stage::new(hearing(column()).with([hearing(row())]));
    assert_eq!(heard(&mut stage), ["a key"]);
    // A layer that only shows something isn't asked. It is there while people do something else.
    stage.put(hearing(layer(Anchor::WindowBottomEnd)));
    assert_eq!(heard(&mut stage), ["a key"]);
    // One that can be dismissed is.
    let menu = stage.put(hearing(layer(Anchor::Window)).on(EventId::Dismiss));
    assert_eq!(heard(&mut stage), ["d key"]);
    // One that is modal, too, although nobody can dismiss it, and what is behind it hears nothing.
    let dialog = stage.put(layer(Anchor::Window).p(PropId::Modal, yes()));
    stage.scene.focus(None, false);
    assert_eq!(heard(&mut stage), Vec::<String>::new());
    stage.scene.remove(dialog);
    assert_eq!(heard(&mut stage), ["d key"]);
    stage.scene.remove(menu);
    assert_eq!(heard(&mut stage), ["a key"]);
}

#[test]
fn a_press_outside_closes_layers() {
    let mut stage = Stage::new(button().size(400.0, 300.0));
    closes(&mut stage);
    // A menu, and a menu of that.
    let menu = stage.put(
        layer(Anchor::Pointer)
            .on(EventId::Dismiss)
            .with([button().with([layer(Anchor::Pointer).on(EventId::Dismiss).with([button()])])]),
    );
    stage.check();
    stage.log();
    // Both, the front one first, and the press also does what it does there.
    stage.click(200.0, 200.0);
    let log = stage.log();
    assert_eq!(log, ["d dismiss", "b dismiss", "a click"]);
    assert!(!stage.scene.is_alive(menu));
    stage.check();
    stage.click(200.0, 200.0);
    assert_eq!(stage.log(), ["a click"]);
    // In a menu of a dialog: only the menu, because the dialog is modal.
    let back = stage.put(
        dialog()
            .size(100.0, 100.0)
            .with([button().with([layer(Anchor::Below).on(EventId::Dismiss).with([button()])])]),
    );
    stage.check();
    stage.log();
    stage.click(5.0, 5.0);
    assert_eq!(stage.log(), ["h dismiss"]);
    stage.check();
    stage.click(5.0, 5.0);
    assert_eq!(stage.log(), ["f dismiss"]);
    assert!(!stage.scene.is_alive(back));
}

/// What lies in front of a dialog can be used, and a press on it is no press outside.
#[test]
fn in_front_of_a_dialog() {
    let mut stage = Stage::new(button().size(400.0, 300.0));
    closes(&mut stage);
    // It comes first, but `z` says where it lies.
    let toasts = layer(Anchor::WindowBottomEnd)
        .slot(PropId::Z, 0)
        .with([button()]);
    let toasts = stage.put(toasts);
    stage.set(toasts, 0, Value::I32(1));
    stage.put(dialog().size(100.0, 100.0).with([stop(), stop()]));
    stage.check();
    stage.log();
    assert_eq!(stage.focused(), "e");
    let [x, y, width, height] = stage.at(stage.node("c"));
    let toast = (x + width / 2.0, y + height / 2.0);
    stage.click(toast.0, toast.1);
    assert_eq!(stage.log(), ["c click"]);
    // Tab goes there and back.
    let around: Vec<String> = (0..4)
        .map(|_| {
            stage.key(NamedKey::Tab);
            stage.focused().to_owned()
        })
        .collect();
    assert_eq!(around, ["e", "f", "c", "e"]);
    // Behind it, nothing can be used.
    let behind = stage.node("a");
    stage.scene.focus(Some(behind), false);
    assert_ne!(stage.focused(), "a");
    // Without a `z`, the last one is in front, and nothing behind it can be used.
    stage.set(toasts, 0, Value::I32(0));
    stage.check();
    stage.log();
    stage.click(toast.0, toast.1);
    assert_eq!(stage.log(), ["d dismiss"]);
}

#[test]
fn what_is_inert() {
    let field = view(NodeKind::TextInput);
    let mut stage = Stage::new(
        column().on(EventId::Click).with([
            stop(),
            row()
                .slot(PropId::Inert, 0)
                .with([stop().on(EventId::Click), field.p(PropId::Autofocus, yes())]),
            stop(),
        ]),
    );
    // It gets neither the focus nor a press. What is behind it does.
    let row = stage.node("c");
    stage.set(row, 0, yes());
    stage.scene.focus(None, false);
    stage.check();
    stage.log();
    assert_eq!(stage.focused(), "");
    let mut around = String::new();
    for _ in 0..3 {
        stage.key(NamedKey::Tab);
        around += stage.focused();
    }
    // The column can be clicked. The field in the row had the focus, so what comes after the row is first.
    assert_eq!(around, "fab");
    let inside = stage.node("d");
    stage.scene.focus(Some(inside), false);
    assert_ne!(stage.focused(), "d");
    stage.click(10.0, 50.0);
    assert_eq!(stage.log(), ["a click"]);
    // It can be seen, and nobody reads it.
    assert!(stage.scene.rect(inside).is_some());
    let has = |stage: &mut Stage, node| {
        let tree = stage.scene.access_tree();
        tree.items.iter().any(|item| item.node == node)
    };
    assert!(!has(&mut stage, inside));
    // What has the focus loses it, and gets nothing back.
    stage.set(row, 0, Value::Bool(false));
    stage.check();
    assert!(has(&mut stage, inside));
    stage.scene.focus(Some(inside), false);
    assert_eq!(stage.focused(), "d");
    stage.set(row, 0, yes());
    stage.check();
    assert_ne!(stage.focused(), "d");
}

/// `autofocus` on a use of a component is on its outermost view, which seldom is the one that is meant.
#[test]
fn autofocus_goes_inside() {
    let field = || {
        column().p(PropId::Autofocus, yes()).with([
            stop().p(PropId::Disabled, yes()),
            view(NodeKind::TextInput),
            stop(),
        ])
    };
    let mut stage = Stage::new(column().with([stop(), field()]));
    assert_eq!(stage.focused(), "e");
    // The first one in the order of Tab wins.
    stage.put(column().with([field(), field()]));
    stage.check();
    assert_eq!(stage.focused(), "j");
    // In a dialog, too.
    stage.put(dialog().with([stop(), field()]));
    stage.check();
    let node = stage.scene.focused().expect("in the dialog");
    assert_eq!(stage.scene.kind(node), Some(NodeKind::TextInput));
    assert_ne!(stage.focused(), "j");
}

/// The other keyboard: shortcuts for editing go by the Latin letter of the key.
#[test]
fn shortcuts_on_a_greek_keyboard() {
    let mut stage = Stage::new(
        view(NodeKind::TextInput)
            .size(100.0, 20.0)
            .on(EventId::Change)
            .slot(PropId::Value, 0),
    );
    stage.on_event(|scene, node, _, data| {
        if let EventData::Text(text) = data {
            scene.set(node, 0, 0, Value::Str(text.clone()));
        }
    });
    let field = stage.node("a");
    stage.scene.focus(Some(field), false);
    stage.input(Input::Text("νερό".into()));
    let mut press = |text: &str, base: &str| {
        stage.press_key(Key {
            text: text.into(),
            base: base.into(),
            command: true,
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
            ..Key::default()
        })
    };
    assert!(press("α", "a"));
    press("ψ", "c");
    let copied = stage.asks().into_iter().find_map(|ask| match ask {
        Ask::Copy(text) => Some(text.to_string()),
        _ => None,
    });
    assert_eq!(copied.as_deref(), Some("νερό"));
}
