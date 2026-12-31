//! Which views are asked whether one of their commands has a key, and in which order.

use mosaic_abi::{EventId, NodeKind, PropId, Role};

use super::super::{Spec, block, column, row, view};
use super::{Stage, hears, yes};
use crate::{Cond, Input, Key, Modifiers, NamedKey, System, Value};

const RED: u32 = 0xff00_00ff;

/// A view with `commands`.
fn many() -> Spec {
    block(20.0, 20.0, RED).on(EventId::Shortcut)
}

/// A view with a `command`, as the checker makes it.
fn one(keys: &str) -> Spec {
    hears(many(), &[EventId::Click]).p(PropId::CommandKeys, Value::Str(keys.into()))
}

fn stop() -> Spec {
    block(20.0, 20.0, RED).p(PropId::Focusable, yes())
}

fn field() -> Spec {
    view(NodeKind::TextInput).size(80.0, 20.0)
}

/// A key that types `text` alone.
fn letter(text: &str, modifiers: Modifiers) -> Key {
    Key {
        named: NamedKey::Character,
        text: text.into(),
        base: text.to_lowercase().into(),
        modifiers,
        command: modifiers.control,
        ..Key::default()
    }
}

fn save() -> Key {
    let control = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    letter("s", control)
}

fn focus(stage: &mut Stage, name: &str) {
    let node = stage.node(name);
    stage.scene.focus(Some(node), false);
    // The program hears of it in the next frame.
    stage.check();
    stage.host.take();
}

/// Who is asked for a key, by name.
fn asked(stage: &mut Stage, key: Key) -> String {
    stage.host.take();
    stage.press_key(key);
    let log = stage.log();
    let asked = log.iter().filter_map(|line| line.strip_suffix(" shortcut"));
    asked.collect()
}

#[test]
fn from_the_focus_outward_then_as_in_the_tree() {
    // a [b, c [d, e, f [g]], h]
    let inner = column()
        .on(EventId::Shortcut)
        .with([stop(), many(), row().with([many()])]);
    let mut stage = Stage::new(column().on(EventId::Shortcut).with([many(), inner, many()]));
    assert_eq!(asked(&mut stage, save()), "abcegh");
    focus(&mut stage, "d");
    assert_eq!(asked(&mut stage, save()), "cegabh");
    // The first one that has it ends it.
    let first = stage.node("e");
    stage.host.uses.push(first);
    assert_eq!(asked(&mut stage, save()), "ce");
    assert!(stage.press_key(save()));
    stage.remove("e");
    stage.check();
    assert_eq!(asked(&mut stage, save()), "cgabh");
}

/// What a window without menus leaves to the first one is only for the commands of the bars there.
#[test]
fn keys_from_another_window_are_for_bars() {
    // a [b, c, d]
    let bar = || many().role(Role::MenuBar);
    let mut first = Stage::new(column().with([many(), bar(), field()]));
    assert!(!first.scene.leaves_to_menus(&save()), "it has its own");
    let offered = |stage: &mut Stage, key: &Key| {
        stage.host.take();
        let world = &mut stage.world;
        let is_used = world.scene.key_for_menus(key, &mut world.host);
        (stage.log().join(" "), is_used)
    };
    assert_eq!(offered(&mut first, &save()), ("c shortcut".into(), false));
    let owner = first.node("c");
    first.host.uses.push(owner);
    assert_eq!(offered(&mut first, &save()), ("c shortcut".into(), true));
    let dialog = first.put(view(NodeKind::Layer).p(PropId::Modal, yes()));
    first.check();
    assert_eq!(offered(&mut first, &save()), (String::new(), false));
    first.scene.remove(dialog);

    // a [b, c]
    let mut settings = Stage::new(column().with([many(), field()]));
    let plain = letter("n", Modifiers::default());
    assert!(settings.scene.leaves_to_menus(&plain));
    focus(&mut settings, "c");
    assert!(!settings.scene.leaves_to_menus(&plain), "it is typed");
    assert!(settings.scene.leaves_to_menus(&save()));
}

#[test]
fn commands_of_a_row_need_the_focus_in_it() {
    // a [b [c], d [e], f, g]
    let line = || stop().on(EventId::Click).with([many()]);
    let mut stage = Stage::new(column().with([line(), line(), stop(), many()]));
    assert_eq!(asked(&mut stage, save()), "g");
    focus(&mut stage, "d");
    assert_eq!(asked(&mut stage, save()), "eg");
    focus(&mut stage, "f");
    assert_eq!(asked(&mut stage, save()), "g");
}

#[test]
fn views_that_get_no_keys() {
    let off = |prop| row().p(prop, yes()).with([many()]);
    // a [b [c], d [e], f, g]. The last is disabled because its command is.
    let last = one("Mod+S").p(PropId::Disabled, yes());
    let last = last.p(PropId::CommandOff, yes());
    let own = many().p(PropId::Disabled, yes());
    let mut stage =
        Stage::new(column().with([off(PropId::Disabled), off(PropId::Inert), own, last]));
    assert_eq!(asked(&mut stage, save()), "g");
    // Behind something modal.
    let layer = view(NodeKind::Layer).p(PropId::Modal, yes());
    stage.put(layer.with([many()]));
    stage.check();
    assert_eq!(asked(&mut stage, save()), "i");
}

#[test]
fn after_everything_else_that_has_the_key() {
    let mut stage = Stage::new(column().on(EventId::Key).with([stop(), many()]));
    focus(&mut stage, "b");
    stage.press_key(save());
    assert_eq!(stage.log(), ["a key", "c shortcut"]);
    let outer = stage.node("a");
    stage.host.uses.push(outer);
    assert_eq!(asked(&mut stage, save()), "");
    // Tab moves the focus, and Enter presses what has it.
    stage.host.uses.clear();
    assert_eq!(
        asked(
            &mut stage,
            Key {
                named: NamedKey::Tab,
                ..Key::default()
            }
        ),
        ""
    );
    let mut stage = Stage::new(column().with([stop().on(EventId::Click), many()]));
    focus(&mut stage, "b");
    assert_eq!(
        asked(
            &mut stage,
            Key {
                named: NamedKey::Enter,
                ..Key::default()
            }
        ),
        ""
    );
    assert_eq!(
        asked(
            &mut stage,
            Key {
                named: NamedKey::F5,
                ..Key::default()
            }
        ),
        "c"
    );
}

#[test]
fn letters_belong_to_the_field_that_has_the_focus() {
    let mut stage = Stage::new(column().with([field(), many(), stop()]));
    let plain = || letter("e", Modifiers::default());
    let alt = |text: &str| Key {
        text: text.into(),
        ..letter(
            "e",
            Modifiers {
                alt: true,
                ..Modifiers::default()
            },
        )
    };
    focus(&mut stage, "b");
    assert_eq!(asked(&mut stage, plain()), "");
    assert_eq!(asked(&mut stage, save()), "c");
    // Alt types nothing, whatever is on the key.
    for text in ["€", "", "e", "у"] {
        assert_eq!(asked(&mut stage, alt(text)), "c", "{text}");
    }
    // Option does.
    stage.scene.set_system(System::Apple);
    for text in ["€", "", "e"] {
        assert_eq!(asked(&mut stage, alt(text)), "", "{text}");
    }
    focus(&mut stage, "d");
    assert_eq!(asked(&mut stage, plain()), "c");
}

#[test]
fn escape_closes_what_is_in_front() {
    let mut stage = Stage::new(column().with([many()]));
    let escape = || Key {
        named: NamedKey::Escape,
        ..Key::default()
    };
    assert_eq!(asked(&mut stage, escape()), "b");
    let layer = view(NodeKind::Layer).on(EventId::Dismiss);
    stage.put(layer.with([many()]));
    stage.check();
    assert_eq!(asked(&mut stage, escape()), "");
}

#[test]
fn a_press_leaves_the_focus_in_a_field() {
    // a [b, c, d, e, f]
    let off = one("").p(PropId::Disabled, yes());
    let button = stop().on(EventId::Click);
    let views = [field(), one("Mod+S"), off, button.clone(), one("")];
    let mut stage = Stage::new(column().with(views));
    focus(&mut stage, "b");
    stage.click(5.0, 25.0);
    assert_eq!(
        (stage.log(), stage.focused()),
        (vec!["c click".into()], "b")
    );
    stage.click(5.0, 45.0);
    assert_eq!((stage.log(), stage.focused()), (vec![], "b"));
    stage.click(5.0, 65.0);
    assert_eq!(stage.focused(), "e");
    // Without a field, it takes the focus like others.
    stage.click(5.0, 85.0);
    assert_eq!(stage.focused(), "f");
}

/// What is being composed is written before the command runs, and not taken back.
#[test]
fn a_press_ends_what_is_composed() {
    let text = field().slot(PropId::Value, 0).on(EventId::Change);
    let mut stage = Stage::new(column().with([text, one("Mod+S")]));
    focus(&mut stage, "b");
    let composed = Input::Compose {
        text: "x".into(),
        over: None,
        selection: None,
    };
    stage.input(composed);
    stage.host.take();
    stage.click(5.0, 25.0);
    assert_eq!(stage.focused(), "b");
    assert_eq!(stage.log().last().map(String::as_str), Some("c click"));
    // Typing goes on behind it.
    stage.input(Input::Text("y".into()));
    assert_eq!(stage.log(), ["b change"]);
}

/// What a style turns off isn't asked, and neither is what is written so. A command that can't be done still has its keys.
#[test]
fn disabled_by_a_style() {
    let locked = [(PropId::Disabled, yes())];
    let off = one("Mod+S").slot(PropId::CommandOff, 1);
    let views = [
        off.when(Cond::Slot(0), &locked),
        many().when(Cond::Slot(0), &locked),
        many(),
    ];
    let mut stage = Stage::new(column().with(views));
    assert_eq!(asked(&mut stage, save()), "bcd");
    let (b, c) = (stage.node("b"), stage.node("c"));
    // Also before the next frame.
    stage.set(b, 0, yes());
    assert_eq!(asked(&mut stage, save()), "cd");
    stage.set(c, 0, yes());
    assert_eq!(asked(&mut stage, save()), "d");
    stage.check();
    assert_eq!(asked(&mut stage, save()), "d");
    stage.set(b, 1, yes());
    assert_eq!(asked(&mut stage, save()), "bd");
}

/// A view with a `command`, and a field in a row that both hear when the focus comes and goes.
fn beside_a_field(command: Spec) -> Stage {
    let both = [EventId::Blur, EventId::Focus];
    let row = hears(row(), &both).with([hears(field(), &both)]);
    // a [b [c], d]
    let mut stage = Stage::new(column().with([row, command]));
    focus(&mut stage, "c");
    stage
}

#[test]
fn a_field_stores_what_was_typed_first() {
    let stored = ["c blur", "b blur", "c focus", "b focus"];
    let mut stage = beside_a_field(one("Mod+S").on(EventId::HasShortcut));
    // Nobody has the key.
    assert!(!stage.press_key(save()));
    assert_eq!(stage.log(), ["d has_shortcut"]);
    let command = stage.node("d");
    stage.host.uses.push(command);
    assert!(stage.press_key(save()));
    let mut all = vec!["d has_shortcut"];
    all.extend(stored);
    all.push("d shortcut");
    assert_eq!((stage.log(), stage.focused()), (to_strings(&all), "c"));
    // The same at a press, before it is a click.
    stage.wait(1000.0);
    stage.down(5.0, 25.0);
    assert_eq!((stage.log(), stage.focused()), (to_strings(&stored), "c"));
    stage.up(5.0, 25.0);
    assert_eq!(
        (stage.log(), stage.focused()),
        (to_strings(&["d click"]), "c")
    );
}

fn to_strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|&line| line.into()).collect()
}

/// The focus wouldn't leave what is around both.
#[test]
fn what_is_around_the_command_too_hears_nothing() {
    let both = [EventId::Blur, EventId::Focus];
    let command = one("Mod+S").on(EventId::HasShortcut);
    // a [b, c]
    let around = hears(row(), &both).with([hears(field(), &both), command]);
    let mut stage = Stage::new(around);
    focus(&mut stage, "b");
    let command = stage.node("c");
    stage.host.uses.push(command);
    assert!(stage.press_key(save()));
    let heard = ["c has_shortcut", "b blur", "b focus", "c shortcut"];
    assert_eq!(stage.log(), heard);
}

/// A view that is asked whether it has the keys moves the focus out of the field. That says it all already.
#[test]
fn a_field_that_loses_the_focus_first_hears_of_it_once() {
    let mut stage = beside_a_field(one("Mod+S").on(EventId::HasShortcut));
    let command = stage.node("d");
    stage.host.uses.push(command);
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::HasShortcut {
            scene.focus(Some(command), false);
        }
    });
    assert!(stage.press_key(save()));
    let heard = ["d has_shortcut", "c blur", "b blur", "d shortcut"];
    assert_eq!((stage.log(), stage.focused()), (to_strings(&heard), "d"));
}

/// A view that is asked whether it has the keys puts the field into something else. That hears first that it has the focus.
#[test]
fn what_is_around_a_field_that_moves_hears_of_it_in_order() {
    let both = [EventId::Blur, EventId::Focus];
    let row = row().with([hears(field(), &both)]);
    let command = one("Mod+S").on(EventId::HasShortcut);
    // a [b [c], d, e]
    let mut stage = Stage::new(column().with([row, command, hears(column(), &both)]));
    focus(&mut stage, "c");
    let [row, command, other] = ["b", "d", "e"].map(|name| stage.node(name));
    stage.host.uses.push(command);
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::HasShortcut {
            scene.insert(other, row, None);
        }
    });
    assert!(stage.press_key(save()));
    let heard = "d has_shortcut, e focus, c blur, e blur, c focus, e focus, d shortcut";
    assert_eq!(
        (stage.log().join(", ").as_str(), stage.focused()),
        (heard, "c")
    );
}

/// After that, the command can be gone. The key does nothing else then.
#[test]
fn a_key_that_nobody_has_any_more() {
    let mut stage = beside_a_field(one("Mod+S").on(EventId::HasShortcut));
    let command = stage.node("d");
    stage.host.uses.push(command);
    stage.on_event(move |scene, _, event, _| {
        if event == EventId::Blur {
            scene.remove(command);
        }
    });
    assert!(stage.press_key(save()));
    assert!(!stage.log().iter().any(|line| line == "d shortcut"));
}

/// The library hands `command` on also where it is `none`.
#[test]
fn a_tree_says_who_has_a_command() {
    let maybe = hears(many(), &[EventId::Click]).slot(PropId::CommandKeys, 0);
    let mut stage = Stage::new(column().with([maybe, many()]));
    stage.check();
    let (maybe, list) = (stage.node("b"), stage.node("c"));
    let says = |stage: &Stage, node| stage.scene.dump(node).contains("shortcut");
    assert!(!says(&stage, maybe) && says(&stage, list));
    stage.set(maybe, 0, Value::Str("Mod+S".into()));
    assert!(says(&stage, maybe));
}
