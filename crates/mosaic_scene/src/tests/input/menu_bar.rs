//! Keys that lead to a bar of menus, and back to where somebody was.

use mosaic_abi::{Anchor, EventId, NodeKind, PropId, Role, Tristate};

use super::super::{Spec, block, column, row, view};
use super::{Stage, hears, yes};
use crate::{Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, System, Value};

const RED: u32 = 0xff00_00ff;

fn title(name: &str) -> Spec {
    block(60.0, 20.0, RED)
        .on(EventId::Click)
        .role(Role::MenuItem)
        .label(name)
        .slot(PropId::Expanded, 0)
}

/// `a [b, c [d, e, f]]`: a field, and a bar.
fn stage() -> Stage {
    let field = view(NodeKind::TextInput).size(80.0, 20.0);
    let titles = ["File", "Edit", "Format"].map(title);
    let bar = row().role(Role::MenuBar).with(titles);
    Stage::new(column().with([field, bar]))
}

fn focus(stage: &mut Stage, name: &str) {
    let node = stage.node(name);
    stage.scene.focus(Some(node), false);
    stage.check();
}

const ALT: Modifiers = Modifiers {
    shift: false,
    control: false,
    alt: true,
    meta: false,
};

fn hold(stage: &mut Stage, is_alt: bool, pressed: bool, modifiers: Modifiers) {
    stage.input(Input::HeldKey {
        is_alt,
        pressed,
        modifiers,
    });
}

/// Alt goes down, `meanwhile` happens, and it goes up.
fn alt(stage: &mut Stage, meanwhile: impl FnOnce(&mut Stage)) {
    hold(stage, true, true, ALT);
    meanwhile(stage);
    hold(stage, true, false, Modifiers::default());
}

fn letter(stage: &mut Stage, letter: &str) -> bool {
    stage.press_key(Key {
        named: NamedKey::Character,
        text: letter.into(),
        base: letter.into(),
        modifiers: ALT,
        ..Key::default()
    })
}

/// The menu of a title opens, and has the focus.
fn open(stage: &mut Stage, title: &str) -> NodeId {
    let on = Value::Enum(Tristate::On as u8);
    let node = stage.node(title);
    stage.scene.set(node, 0, 0, on);
    let entry = block(60.0, 20.0, RED).on(EventId::Click);
    let below = Value::Enum(Anchor::Below as u8);
    let menu = view(NodeKind::Layer)
        .p(PropId::Anchor, below)
        .on(EventId::Dismiss)
        .with([entry.p(PropId::Autofocus, yes())]);
    let menu = stage.put_in(title, menu);
    stage.check();
    menu
}

#[test]
fn f10_leads_there_and_back() {
    let mut stage = stage();
    focus(&mut stage, "b");
    for back in [NamedKey::F10, NamedKey::Escape] {
        assert!(stage.key(NamedKey::F10));
        assert_eq!(stage.focused(), "d", "the first title");
        assert!(stage.key(back));
        assert_eq!(stage.focused(), "b");
    }
    // Shift and F10 open the menu of a view.
    stage.shift(NamedKey::F10);
    assert_eq!(stage.focused(), "b");
    // There can be nothing to go back to.
    stage.scene.focus(None, false);
    for back in [NamedKey::F10, NamedKey::Escape] {
        assert!(stage.key(NamedKey::F10));
        assert_eq!(stage.focused(), "d");
        assert!(stage.key(back));
        assert_eq!(stage.focused(), "");
    }
}

#[test]
fn a_program_can_use_the_same_keys() {
    let titles = ["File", "Edit"].map(title);
    let bar = row().role(Role::MenuBar).with(titles);
    let mut stage = Stage::new(column().on(EventId::Shortcut).with([bar]));
    let all = stage.node("a");
    stage.host.uses.push(all);
    assert!(stage.key(NamedKey::F10) && letter(&mut stage, "e"));
    assert_eq!(stage.focused(), "");
    alt(&mut stage, |_| {});
    assert_eq!(stage.focused(), "c");
}

#[test]
fn alt_alone_does_the_same() {
    let mut stage = stage();
    focus(&mut stage, "b");
    alt(&mut stage, |_| {});
    assert_eq!(stage.focused(), "d");
    alt(&mut stage, |stage| {
        stage.moved(300.0, 200.0);
        stage.let_go(NamedKey::Enter);
    });
    assert_eq!(stage.focused(), "b", "neither of these is a use of Alt");
    let mut not_after = |meanwhile: fn(&mut Stage)| {
        alt(&mut stage, meanwhile);
        assert_eq!(stage.focused(), "b");
    };
    not_after(|stage| _ = letter(stage, "x"));
    not_after(|stage| stage.wheel(300.0, 200.0, 0.0, 10.0));
    not_after(|stage| stage.mouse(PointerAction::Leave, 300.0, 200.0));
    not_after(|stage| {
        stage.input(Input::WindowFocus(false));
        stage.input(Input::WindowFocus(true));
    });
    // Shift and Alt choose another keyboard on some systems, whichever comes first.
    not_after(|stage| {
        hold(stage, false, true, Modifiers { shift: true, ..ALT });
        hold(stage, false, false, ALT);
    });
    let shift = Modifiers { shift: true, ..ALT };
    hold(&mut stage, true, true, shift);
    hold(&mut stage, true, false, Modifiers::default());
    assert_eq!(stage.focused(), "b");
}

#[test]
fn a_letter_opens_the_menu_that_begins_with_it() {
    let mut stage = stage();
    focus(&mut stage, "b");
    stage.host.take();
    let clicked = |stage: &mut Stage, key: &str| {
        let used = letter(stage, key);
        let log = stage.log();
        let clicks = log.iter().filter_map(|line| line.strip_suffix(" click"));
        (used, clicks.collect::<String>())
    };
    assert_eq!(clicked(&mut stage, "x"), (false, String::new()));
    assert_eq!(clicked(&mut stage, "e"), (true, "e".into()));
    assert_eq!(stage.focused(), "e");
    // Two begin with this one.
    assert_eq!(clicked(&mut stage, "f"), (true, "d".into()));
    let menu = open(&mut stage, "d");
    assert_eq!(clicked(&mut stage, "f"), (true, "f".into()));
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(stage.focused(), "f");
    stage.key(NamedKey::Escape);
    assert_eq!(stage.focused(), "b", "where it was before all of that");
}

/// F10 in a menu closes it, and the title doesn't get the focus.
#[test]
fn from_a_menu_back() {
    for from in ["b", ""] {
        let mut stage = stage();
        if from == "b" {
            focus(&mut stage, from);
        }
        stage.key(NamedKey::F10);
        let menu = open(&mut stage, "d");
        assert_eq!(stage.focused(), "h");
        stage.on_event(move |scene, _, event, _| {
            if event == EventId::Click {
                scene.remove(menu);
            }
        });
        assert!(stage.key(NamedKey::F10));
        stage.check();
        assert_eq!(stage.focused(), from);
    }
}

/// So does `focus.back()` of a component with the bar, when something was chosen.
#[test]
fn back_to_nothing_after_a_choice() {
    let mut stage = stage();
    stage.key(NamedKey::F10);
    let menu = open(&mut stage, "d");
    let bar = stage.node("c");
    stage.scene.focus_back(Some(bar));
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(stage.focused(), "");
    // Without one of these keys, the title has it again.
    focus(&mut stage, "d");
    let menu = open(&mut stage, "d");
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(stage.focused(), "d");
}

#[test]
fn where_there_is_nothing_to_go_to() {
    let mut stage = stage();
    let bar = stage.node("c");
    assert!(stage.scene.hears_keys_at(bar));
    let dialog = view(NodeKind::Layer).p(PropId::Modal, yes());
    let dialog = stage.put(dialog.with([title("Edit")]));
    assert!(!stage.scene.hears_keys_at(bar), "before it is drawn");
    stage.check();
    assert!(!stage.key(NamedKey::F10) && !letter(&mut stage, "e"));
    assert_eq!(stage.focused(), "h");
    assert!(!stage.scene.hears_keys_at(bar) && stage.scene.hears_keys_at(dialog));
    stage.scene.remove(dialog);
    stage.check();
    assert!(stage.scene.hears_keys_at(bar));
    // Option writes signs, and nothing leads to menus with F10.
    stage.scene.set_system(System::Apple);
    assert!(!stage.key(NamedKey::F10) && !letter(&mut stage, "e"));
    alt(&mut stage, |_| {});
    assert_eq!(stage.focused(), "");
}

/// Only titles have keys, and not the entries of a menu.
#[test]
fn assistive_technology_hears_the_keys() {
    let mut stage = stage();
    open(&mut stage, "d");
    let entry = title("New");
    stage.put_in("g", entry);
    stage.check();
    let keys = |stage: &Stage| {
        let tree = stage.scene.access_tree();
        let of = |name: &str| {
            tree.get(stage.node(name))
                .expect("an item")
                .keys
                .to_string()
        };
        ["d", "e", "i"].map(of)
    };
    assert_eq!(keys(&stage), ["Alt+F", "Alt+E", ""]);
    stage.scene.set_system(System::Apple);
    assert_eq!(keys(&stage), ["", "", ""]);
}

#[test]
fn a_press_beside_the_bar_forgets_where_it_was() {
    let mut stage = stage();
    stage.key(NamedKey::F10);
    let field = Point::new(10.0, 10.0);
    stage.click(field.x, field.y);
    assert_eq!(stage.focused(), "b");
    focus(&mut stage, "e");
    stage.key(NamedKey::Escape);
    assert_eq!(stage.focused(), "b");
}

/// A bar behind a handler that uses the key, such as a field for shortcuts, hears nothing.
#[test]
fn handlers_come_first() {
    let bar = row().role(Role::MenuBar).with([title("File")]);
    let field = hears(block(40.0, 20.0, RED), &[EventId::Key]).p(PropId::Focusable, yes());
    let mut stage = Stage::new(column().with([field, bar]));
    let field = stage.node("b");
    focus(&mut stage, "b");
    stage.host.uses.push(field);
    assert!(stage.key(NamedKey::F10) && letter(&mut stage, "f"));
    assert_eq!(stage.focused(), "b");
}
