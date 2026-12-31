//! Who hears of a key, and what it does if nobody uses it.

use mosaic_abi::{Anchor, EventId, NodeKind, PropId};

use super::super::{Call, Spec, block, column, row, view};
use super::{Stage, hears, yes};
use crate::{
    Ask, Button, DropItem, EventData, FileEntry, Input, Key, Modifiers, NamedKey, Point, Value,
};

const RED: u32 = 0xff00_00ff;

fn stop() -> Spec {
    block(40.0, 40.0, RED).p(PropId::Focusable, yes())
}

#[test]
fn from_the_inside_out_until_one_uses_it() {
    let inner = stop().on(EventId::Key);
    let middle = row().on(EventId::Key).with([inner]);
    let mut stage = Stage::new(column().on(EventId::Key).with([middle, stop()]));
    stage.key(NamedKey::Tab);
    assert_eq!(stage.log(), ["a key"], "nothing had the focus");
    assert_eq!(stage.focused(), "c");
    assert!(stage.key(NamedKey::Tab));
    assert_eq!(stage.log(), ["c key", "b key", "a key"]);
    assert_eq!(stage.focused(), "d");
    stage.key(NamedKey::Tab);
    let middle = stage.node("b");
    stage.host.uses.push(middle);
    stage.log();
    assert!(stage.key(NamedKey::Tab));
    assert_eq!(stage.log(), ["c key", "b key"]);
    assert_eq!(stage.focused(), "c");
    // Nothing to do, and nobody used it.
    stage.host.uses.clear();
    assert!(!stage.key(NamedKey::F2));
}

#[test]
fn what_a_key_says() {
    let mut stage = Stage::new(stop().on(EventId::Key));
    stage.key(NamedKey::Tab);
    let key = Key {
        named: NamedKey::Character,
        text: "s".into(),
        base: "s".into(),
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
        repeated: true,
        command: true,
    };
    stage.host.take();
    stage.press_key(key.clone());
    let calls = stage.host.take();
    assert!(matches!(&calls[..], [Call::Event(_, _, EventData::Key(got))] if *got == key));
}

const KEYS: [EventId; 2] = [EventId::Key, EventId::KeyUp];

#[test]
fn whoever_used_a_key_hears_when_it_is_let_go() {
    let inner = hears(stop(), &KEYS);
    let mut stage = Stage::new(hears(column(), &KEYS).with([inner, stop()]));
    stage.key(NamedKey::Tab);
    let (outer, inner) = (stage.node("a"), stage.node("b"));
    stage.host.uses.push(inner);
    stage.log();
    // It repeats, and is let go once.
    for repeated in [false, true, true] {
        stage.press_key(Key {
            named: NamedKey::F2,
            repeated,
            ..Key::default()
        });
    }
    assert!(stage.scene.holds_keys());
    assert_eq!(stage.log(), ["b key", "b key", "b key"]);
    assert!(!stage.let_go(NamedKey::F3));
    assert!(stage.let_go(NamedKey::F2));
    assert!(!stage.let_go(NamedKey::F2));
    assert_eq!(stage.log(), ["b key_up"]);
    assert!(!stage.scene.holds_keys());
    // The one around it uses it.
    stage.host.uses = vec![outer];
    stage.key(NamedKey::F2);
    stage.let_go(NamedKey::F2);
    assert_eq!(stage.log(), ["b key", "a key", "a key_up"]);
    // Nobody does.
    stage.host.uses.clear();
    stage.key(NamedKey::F2);
    assert!(!stage.let_go(NamedKey::F2));
    assert_eq!(stage.log(), ["b key", "a key"]);
}

#[test]
fn a_key_that_is_let_go_is_as_it_was() {
    let mut stage = Stage::new(hears(stop(), &KEYS));
    stage.key(NamedKey::Tab);
    let view = stage.node("a");
    stage.host.uses.push(view);
    let key = Key {
        named: NamedKey::Character,
        text: "S".into(),
        base: "s".into(),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        ..Key::default()
    };
    stage.press_key(key.clone());
    stage.host.take();
    // Shift was let go before.
    let up = Key {
        text: "s".into(),
        modifiers: Modifiers::default(),
        ..key.clone()
    };
    let time = stage.now;
    stage.input(Input::KeyUp { time, key: up });
    let calls = stage.host.take();
    assert!(
        matches!(&calls[..], [Call::Event(_, EventId::KeyUp, EventData::Key(got))] if *got == key)
    );
}

#[test]
fn keys_that_are_let_go_early() {
    let all = [EventId::Key, EventId::KeyUp, EventId::Focus, EventId::Blur];
    let start = || {
        let inner = hears(stop(), &all).slot(PropId::Disabled, 0);
        let mut stage = Stage::new(hears(column(), &KEYS).with([inner, stop()]));
        stage.key(NamedKey::Tab);
        let inner = stage.node("b");
        stage.host.uses.push(inner);
        stage.key(NamedKey::F2);
        stage.log();
        (stage, inner)
    };
    // The window loses the keyboard.
    let (mut stage, _) = start();
    stage.input(Input::WindowFocus(false));
    assert_eq!(stage.log(), ["b key_up"]);
    stage.input(Input::WindowFocus(true));
    assert!(!stage.let_go(NamedKey::F2));
    // Nobody can see the window. Its focus stays where it is.
    let (mut stage, inner) = start();
    stage.input(Input::WindowShown(true));
    assert_eq!(stage.log(), Vec::<String>::new());
    stage.input(Input::WindowShown(false));
    assert_eq!(stage.log(), ["b key_up"]);
    stage.input(Input::WindowShown(true));
    assert_eq!(stage.scene.focused(), Some(inner));
    // The focus leaves the view.
    let (mut stage, _) = start();
    let other = stage.node("c");
    stage.scene.focus(Some(other), false);
    stage.check();
    assert_eq!(stage.log(), ["b blur", "b key_up"]);
    // The view is disabled.
    let (mut stage, inner) = start();
    stage.scene.set(inner, 0, 0, yes());
    stage.check();
    assert_eq!(stage.log(), ["b blur", "b key_up"]);
    // It is removed.
    let (mut stage, _) = start();
    stage.remove("b");
    stage.check();
    assert_eq!(stage.log(), Vec::<String>::new());
    assert!(!stage.scene.holds_keys());
}

#[test]
fn pressing_controls() {
    let mut stage = Stage::new(row().with([
        stop().on(EventId::Click).on(EventId::Key),
        stop(),
        block(40.0, 40.0, RED).p(PropId::Href, Value::Str("/x".into())),
    ]));
    let button = stage.node("b");
    stage.key(NamedKey::Tab);
    for named in [NamedKey::Enter, NamedKey::Space] {
        assert!(stage.key(named));
        assert_eq!(stage.log(), ["b key", "b click"]);
        // Held down, it is used but clicks only once.
        assert!(stage.press_key(Key {
            named,
            repeated: true,
            ..Key::default()
        }));
        assert_eq!(stage.log(), ["b key"]);
        let modifiers = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        assert!(!stage.press_key(Key {
            named,
            modifiers,
            ..Key::default()
        }));
        assert_eq!(stage.log(), ["b key"]);
    }
    stage.host.uses.push(button);
    stage.key(NamedKey::Enter);
    assert_eq!(stage.log(), ["b key"]);
    stage.key(NamedKey::Escape);
    stage.host.uses.clear();
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c");
    assert!(!stage.key(NamedKey::Enter));
    stage.key(NamedKey::Tab);
    assert!(!stage.key(NamedKey::Space));
    assert_eq!(stage.asks(), []);
    assert!(stage.key(NamedKey::Enter));
    assert_eq!(stage.asks(), [crate::Ask::Open("/x".into())]);
}

/// A handler takes the focused view away. Those around it still hear of the key, and it does nothing else there.
#[test]
fn a_key_that_removes_what_has_the_focus() {
    let inner = stop().on(EventId::Key).on(EventId::Click);
    let mut stage = Stage::new(row().on(EventId::Key).with([inner, stop()]));
    stage.key(NamedKey::Tab);
    assert_eq!(stage.log(), ["a key"]);
    stage.on_event(|scene, node, _, _| {
        if scene.focused() == Some(node) {
            scene.remove(node);
        }
    });
    assert!(!stage.key(NamedKey::Enter));
    assert_eq!(stage.log(), ["b key", "a key"]);
    assert_eq!(stage.focused(), "");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c");
}

/// A handler moves the focus and doesn't use the key: it counts for what has the focus then.
#[test]
fn a_key_that_moves_the_focus() {
    let mut stage = Stage::new(row().with([stop().on(EventId::Key), stop().on(EventId::Click)]));
    stage.key(NamedKey::Tab);
    let other = stage.node("c");
    stage.on_event(move |scene, _, _, _| scene.focus(Some(other), true));
    stage.key(NamedKey::Enter);
    assert_eq!(stage.log(), ["b key", "c click"]);
}

#[test]
fn a_text_field_types() {
    let field = view(NodeKind::TextInput).size(100.0, 30.0).on(EventId::Key);
    let tall = block(50.0, 900.0, RED);
    let list = column().with([field, tall]);
    let mut stage = Stage::new(view(NodeKind::Scroll).size(200.0, 200.0).with([list]));
    stage.key(NamedKey::Tab);
    stage.log();
    // The platform sends what these type.
    assert!(!stage.key(NamedKey::Space));
    assert!(!stage.press_key(Key {
        text: "x".into(),
        ..Key::default()
    }));
    assert_eq!(stage.log(), ["c key", "c key"]);
    stage.check();
    assert_eq!(stage.offset("a").y, 0.0);
    assert!(stage.key(NamedKey::PageDown));
}

/// Presses the key of a character, and types it if nobody uses it, as a shell does.
fn typed(stage: &mut Stage, key: Key) -> Vec<String> {
    let text = key.text.clone();
    if !stage.press_key(key) {
        stage.input(Input::Text(text));
    }
    stage.log()
}

fn letter(text: &str) -> Key {
    Key {
        text: text.into(),
        base: text.into(),
        ..Key::default()
    }
}

#[test]
fn what_is_typed_goes_to_the_field_before_the_views_around_it() {
    let field = || {
        view(NodeKind::TextInput)
            .size(100.0, 30.0)
            .on(EventId::Change)
    };
    let read_only = field().p(PropId::ReadOnly, yes());
    let keyed = field().on(EventId::Key);
    // `d` is what a component around the field `e` has as its outermost view, with a handler that a use of it gives.
    let whole = row()
        .p(PropId::FieldKeys, yes())
        .on(EventId::Key)
        .with([field()]);
    let page = column()
        .on(EventId::Key)
        .with([field(), keyed, whole, read_only, stop()]);
    let mut stage = Stage::new(page);
    let around = stage.node("a");
    // It would take everything.
    stage.host.uses.push(around);
    let go_to = |stage: &mut Stage, name: &str| {
        let node = stage.node(name);
        stage.scene.focus(Some(node), true);
        stage.log();
    };
    let space = || Key {
        named: NamedKey::Space,
        text: " ".into(),
        ..Key::default()
    };
    go_to(&mut stage, "b");
    assert_eq!(typed(&mut stage, letter("n")), ["b change"]);
    assert_eq!(typed(&mut stage, space()), ["b change"]);
    go_to(&mut stage, "c");
    assert_eq!(typed(&mut stage, letter("n")), ["c key", "c change"]);
    go_to(&mut stage, "e");
    assert_eq!(typed(&mut stage, letter("n")), ["d key", "e change"]);
    let whole = stage.node("d");
    stage.host.uses.push(whole);
    assert_eq!(typed(&mut stage, letter("n")), ["d key"]);
    // It types nothing.
    go_to(&mut stage, "f");
    assert_eq!(typed(&mut stage, letter("n")), ["a key"]);
    go_to(&mut stage, "g");
    assert_eq!(typed(&mut stage, letter("n")), ["a key"]);
}

#[test]
fn all_other_keys_go_to_the_views_around_a_field_first() {
    let field = view(NodeKind::TextInput)
        .size(100.0, 30.0)
        .on(EventId::Change)
        .on(EventId::Submit);
    let mut stage = Stage::new(column().on(EventId::Key).with([field]));
    let around = stage.node("a");
    stage.host.uses.push(around);
    stage.key(NamedKey::Tab);
    let field = stage.node("b");
    stage.scene.focus(Some(field), true);
    stage.log();
    for named in [
        NamedKey::Enter,
        NamedKey::Escape,
        NamedKey::Tab,
        NamedKey::Backspace,
        NamedKey::Delete,
        NamedKey::Left,
        NamedKey::Down,
        NamedKey::Home,
        NamedKey::PageDown,
        NamedKey::F2,
    ] {
        assert!(stage.key(named));
        assert_eq!(stage.log(), ["a key"], "{named:?}");
    }
    // Shortcuts, also those that the field has a meaning for.
    let held = [
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
        Modifiers {
            meta: true,
            ..Modifiers::default()
        },
        Modifiers {
            alt: true,
            ..Modifiers::default()
        },
    ];
    for modifiers in held {
        let command = modifiers.control;
        let key = Key {
            modifiers,
            command,
            ..letter("a")
        };
        assert!(stage.press_key(key));
        assert_eq!(stage.log(), ["a key"], "{modifiers:?}");
    }
}

/// What the views were told that hear of `paste`, and what a field has got.
fn pasted(stage: &mut Stage, items: &[DropItem]) -> Vec<String> {
    stage.input(Input::PasteItems(items.to_vec()));
    let calls = stage.host.take().into_iter();
    let told = calls.filter_map(|call| match call {
        Call::Event(node, EventId::Paste, EventData::Drop(items)) => {
            let kinds = items.iter().map(|item| match item {
                DropItem::Text(text) => text.to_string(),
                DropItem::File(file) => file.name.to_string(),
                DropItem::Picture(data) => format!("{} bytes", data.len()),
            });
            let kinds: Vec<String> = kinds.collect();
            Some(format!("{} {}", stage.name(node), kinds.join(" ")))
        }
        Call::Event(node, EventId::Change, EventData::Text(text)) => {
            Some(format!("{} = {text}", stage.name(node)))
        }
        _ => None,
    });
    told.collect()
}

fn pasting_key() -> Key {
    Key {
        text: "v".into(),
        base: "v".into(),
        command: true,
        ..Key::default()
    }
}

#[test]
fn what_is_pasted() {
    let text = || DropItem::Text("words".into());
    let picture = || DropItem::Picture([1, 2, 3].into());
    let file = || {
        DropItem::File(FileEntry {
            path: "/a.png".into(),
            name: "a.png".into(),
            size: 3,
            changed: None,
            is_folder: false,
        })
    };
    let secret = view(NodeKind::TextInput)
        .size(100.0, 30.0)
        .p(PropId::Secure, yes())
        .on(EventId::Change);
    let inner = row().on(EventId::Paste).with([secret]);
    let mut stage = Stage::new(column().on(EventId::Paste).with([inner, stop()]));
    // Nothing has the focus, so it is for the outermost view.
    assert!(stage.press_key(pasting_key()));
    assert_eq!(stage.asks(), [Ask::Paste { items: true }]);
    assert_eq!(pasted(&mut stage, &[picture()]), ["a 3 bytes"]);
    assert_eq!(pasted(&mut stage, &[picture(), text()]), ["a words"]);
    assert_eq!(pasted(&mut stage, &[text(), file()]), ["a a.png"]);
    assert!(pasted(&mut stage, &[]).is_empty());
    // The field takes the text, and nobody around it hears what that is.
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c");
    stage.asks();
    assert!(stage.press_key(pasting_key()));
    assert_eq!(stage.asks(), [Ask::Paste { items: true }]);
    assert_eq!(pasted(&mut stage, &[picture(), text()]), ["c = words"]);
    // It does nothing with a picture and the names of files.
    assert_eq!(pasted(&mut stage, &[picture()]), ["b 3 bytes"]);
    assert_eq!(pasted(&mut stage, &[text(), file()]), ["b a.png"]);
    stage.key(NamedKey::Tab);
    assert_eq!(pasted(&mut stage, &[text()]), ["a words"]);
}

#[test]
fn pasting_where_nobody_wants_it() {
    let disabled = column().on(EventId::Paste).p(PropId::Disabled, yes());
    for spec in [column().on(EventId::Key), disabled] {
        let mut stage = Stage::new(spec);
        assert!(!stage.press_key(pasting_key()));
        assert!(stage.asks().is_empty());
        let picture = DropItem::Picture([1].into());
        assert!(pasted(&mut stage, &[picture]).is_empty());
    }
}

#[test]
fn sliders() {
    let slider = hears(stop(), &[EventId::Increment, EventId::Decrement]);
    let mut stage = Stage::new(row().with([slider]));
    stage.key(NamedKey::Tab);
    for (key, event) in [
        (NamedKey::Up, "b increment"),
        (NamedKey::Right, "b increment"),
        (NamedKey::Down, "b decrement"),
        (NamedKey::Left, "b decrement"),
    ] {
        assert!(stage.key(key));
        assert_eq!(stage.log(), [event], "{key:?}");
    }
    // From right to left, the line goes on to the left, and up is still more.
    stage.scene.set_rtl(true);
    stage.frame();
    for (key, event) in [
        (NamedKey::Up, "b increment"),
        (NamedKey::Left, "b increment"),
        (NamedKey::Down, "b decrement"),
        (NamedKey::Right, "b decrement"),
    ] {
        assert!(stage.key(key));
        assert_eq!(stage.log(), [event], "{key:?}");
    }
}

#[test]
fn the_menu_key() {
    let mut stage = Stage::new(
        column()
            .on(EventId::ContextMenu)
            .pad(10.0)
            .with([stop(), stop()]),
    );
    stage.key(NamedKey::Tab);
    stage.key(NamedKey::Tab);
    for shift in [false, true] {
        let named = if shift { NamedKey::F10 } else { NamedKey::Menu };
        let modifiers = Modifiers {
            shift,
            ..Modifiers::default()
        };
        assert!(stage.press_key(Key {
            named,
            modifiers,
            ..Key::default()
        }));
        let calls = stage.host.take();
        let [Call::Event(node, EventId::ContextMenu, EventData::Pointer(p))] = calls[..] else {
            panic!("{calls:?}");
        };
        assert_eq!(stage.name(node), "a");
        // In the middle of what has the focus.
        assert_eq!(p.position, Point::new(30.0, 70.0));
        assert_eq!(
            (p.window_position, p.button),
            (Point::new(30.0, 70.0), Button::Secondary)
        );
    }
    // A menu at the pointer goes there as well.
    let menu = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Pointer as u8))
        .with([block(10.0, 10.0, RED)]);
    let menu = stage.put(menu);
    stage.check();
    let [x, y, ..] = stage.at(menu);
    assert!(
        (30.0..40.0).contains(&x) && (70.0..80.0).contains(&y),
        "{x} {y}"
    );
}

/// What is disabled can't have the focus, so keys go to the outermost view, unless that is disabled too.
#[test]
fn keys_and_disabled_views() {
    let inner = || row().p(PropId::Disabled, yes()).with([stop()]);
    for (outer, log) in [(row(), vec!["a key"]), (inner(), vec![])] {
        let mut stage = Stage::new(outer.on(EventId::Key).with([inner()]));
        stage.click(10.0, 10.0);
        assert_eq!(stage.focused(), "");
        for named in [NamedKey::Tab, NamedKey::Enter] {
            assert!(!stage.key(named));
            assert_eq!(stage.log(), log);
        }
    }
}

/// Without a focus, a key goes to the layer in front that can be closed or is modal, but never to a hint.
#[test]
fn layers_that_get_keys_without_a_focus() {
    let layer = || {
        let layer = view(NodeKind::Layer).on(EventId::Key);
        layer.with([block(10.0, 10.0, RED)])
    };
    let mut stage = Stage::new(row().on(EventId::Key));
    let mut key = |layer: Option<Spec>| {
        if let Some(layer) = layer {
            stage.put(layer);
            stage.check();
        }
        stage.scene.focus(None, false);
        stage.key(NamedKey::Enter);
        stage.log()
    };
    assert_eq!(key(None), ["a key"]);
    assert_eq!(key(Some(layer())), ["a key"]);
    assert_eq!(key(Some(layer().on(EventId::Dismiss))), ["d key"]);
    assert_eq!(key(Some(layer())), ["d key"]);
    assert_eq!(key(Some(layer().p(PropId::Modal, yes()))), ["h key"]);
}
