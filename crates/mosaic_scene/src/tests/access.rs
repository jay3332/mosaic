//! The accessibility tree, made from scratch and kept up to date.

use std::collections::HashMap;
use std::fmt::Write;

use mosaic_abi::{EventId, InputKind, Interaction, Live, NodeKind, PropId, Role, Tristate};

use super::{Spec, World, block, column, px, row, string, text, view};
use crate::test_util::Random;
use crate::{
    AccessActions, AccessNode, AccessTree, AccessUpdate, Cond, NodeId, Point, Rect, Value,
};

fn role(role: Role) -> Value {
    Value::Enum(role as u8)
}

fn yes() -> Value {
    Value::Bool(true)
}

impl Spec {
    fn role(self, is: Role) -> Self {
        self.p(PropId::Role, role(is))
    }

    fn label(self, text: &str) -> Self {
        self.p(PropId::Label, string(text))
    }
}

fn button(label: &str) -> Spec {
    row().on(EventId::Click).with([text(label)])
}

fn input() -> Spec {
    view(NodeKind::TextInput).size(200.0, 20.0)
}

fn layer(modal: bool) -> Spec {
    view(NodeKind::Layer)
        .p(PropId::Modal, Value::Bool(modal))
        .fill(0xffff_ffff)
}

/// The tree as text: one line for each item, with what isn't as usual.
fn written(tree: &AccessTree) -> String {
    let mut out = String::new();
    for item in &tree.items[1..] {
        let mut depth = 0;
        let mut at = item;
        while let Some(parent) = at.parent.and_then(|id| tree.get(id)) {
            depth += 1;
            at = parent;
        }
        let _ = write!(out, "{:1$}{2}", "", depth * 2 - 2, item.role.name());
        for (name, value) in [
            ("", &item.label),
            (" value", &item.value),
            (" hint", &item.hint),
            (" placeholder", &item.placeholder),
        ] {
            if !value.is_empty() {
                let _ = write!(out, "{name} {value:?}");
            }
        }
        if let Some((n, count)) = item.position {
            let _ = write!(out, " {n} of {count}");
        }
        for (what, yes) in [
            ("checked", item.checked == Tristate::On),
            ("selected", item.selected),
            ("expanded", item.expanded == Tristate::On),
            ("disabled", item.disabled),
            ("modal", item.modal),
            ("polite", item.live == Live::Polite),
            ("assertive", item.live == Live::Assertive),
            ("focus", item.node == tree.focus),
        ] {
            if yes {
                let _ = write!(out, " {what}");
            }
        }
        out.push('\n');
    }
    out
}

#[track_caller]
fn check(world: &World, expected: &str) {
    let lines: Vec<&str> = expected.lines().filter(|l| !l.trim().is_empty()).collect();
    let indent = lines.iter().map(|l| l.len() - l.trim_start().len()).min();
    let expected: String = lines
        .iter()
        .flat_map(|l| [&l[indent.unwrap_or(0)..], "\n"])
        .collect();
    assert_eq!(written(&world.scene.access_tree()), expected);
}

#[test]
fn what_views_are() {
    let mut world = World::new(400.0, 1000.0);
    world.add_to(
        world.scene.root(),
        column().with([
            text("Settings").p(PropId::Level, Value::I32(1)),
            row().with([text("Plain"), block(10.0, 10.0, 0xff)]),
            text(""),
            // A button is called what is written in it, and that isn't there a second time.
            button("Save"),
            button("Save").label("Save all").with([text("⌘S")]),
            text("Terms").p(PropId::Href, string("/terms")),
            view(NodeKind::Icon),
            view(NodeKind::Icon).label("Warning"),
            view(NodeKind::Image).label("A cat"),
            column().label("Colors").with([text("Red")]),
            row()
                .role(Role::Checkbox)
                .on(EventId::Click)
                .p(PropId::Checked, Value::Enum(Tristate::On as u8))
                .with([view(NodeKind::Icon), text("Remember me")]),
            row()
                .role(Role::Slider)
                .label("Volume")
                .f(PropId::ValueNow, 2.5)
                .f(PropId::ValueMax, 10.0),
            row()
                .role(Role::Slider)
                .label("Speed")
                .f(PropId::ValueNow, 2.0)
                .p(PropId::ValueText, string("Twice"))
                .p(PropId::Disabled, yes()),
            input()
                .label("Name")
                .p(PropId::Value, string("Ana"))
                .p(PropId::Placeholder, string("Your name"))
                .p(PropId::Hint, string("As in your passport")),
            input()
                .label("Password")
                .p(PropId::Secure, yes())
                .p(PropId::Value, string("se\u{301}cret")),
            input()
                .label("Find")
                .p(PropId::Input, Value::Enum(InputKind::Search as u8)),
            // Two controls: one in the other.
            row().role(Role::Option).p(PropId::Selected, yes()).with([
                text("Inbox"),
                text("12"),
                button("Archive"),
            ]),
        ]),
    );
    world.frame();
    check(
        &world,
        r#"
        heading "Settings"
        text "Plain"
        button "Save"
        button "Save all"
          text "Save"
          text "⌘S"
        link "Terms"
        image "Warning"
        image "A cat"
        group "Colors"
          text "Red"
        checkbox "Remember me" checked
        slider "Volume" value "2.5"
        slider "Speed" value "Twice" disabled
        text_field "Name" value "Ana" hint "As in your passport" placeholder "Your name"
        text_field "Password" value "••••••"
        search_field "Find"
        option "Inbox 12 Archive" 1 of 1 selected
          button "Archive"
        "#,
    );
}

#[test]
fn spans() {
    let mut world = World::new(400.0, 100.0);
    let span = |s: &str| view(NodeKind::Span).p(PropId::Text, string(s));
    world.add(view(NodeKind::Text).with([
        span("I accept the "),
        span("terms").p(PropId::Href, string("/terms")),
        span("."),
    ]));
    world.frame();
    check(
        &world,
        r#"
        text "I accept the terms."
          link "terms"
        "#,
    );
    let tree = world.scene.access_tree();
    let (all, link) = (&tree.items[1].bounds, &tree.items[2].bounds);
    assert!(link.origin.x > 40.0 && link.size.width > 20.0, "{link:?}");
    assert!(link.origin.x + link.size.width < all.origin.x + all.size.width);
    assert_eq!(link.size.height, all.size.height);
}

#[test]
fn what_is_not_there() {
    let mut world = World::new(400.0, 400.0);
    let node = world.add(
        column().with([
            text("Seen"),
            column()
                .slot(PropId::Hidden, 0)
                .with([text("Hidden"), layer(false).with([text("Hint")])]),
            row().slot(PropId::Role, 0).with([
                text("Page"),
                layer(false).with([text("Popup")]),
                layer(true)
                    .slot(PropId::Modal, 0)
                    .role(Role::Dialog)
                    .label("Sure?")
                    .with([button("Yes"), layer(false).with([text("Menu")])]),
                layer(false).with([text("Toast")]),
            ]),
        ]),
    );
    let (hidden, page) = (world.child(node, 1), world.child(node, 2));
    let dialog = world.child(page, 2);
    world.set(hidden, 0, yes());
    world.set(page, 0, role(Role::Main));
    world.set(dialog, 0, yes());
    world.frame();
    // Only what is in the modal layer, or in front of it.
    check(
        &world,
        r#"
        dialog "Sure?" modal
          button "Yes" focus
          text "Menu"
        text "Toast"
        "#,
    );
    world.set(dialog, 0, Value::Bool(false));
    world.set(hidden, 0, Value::Bool(false));
    world.scene.focus(None, false);
    world.frame();
    check(
        &world,
        r#"
        text "Seen"
        text "Hidden"
        text "Hint"
        main
          text "Page"
          text "Popup"
          dialog "Sure?"
            button "Yes"
            text "Menu"
          text "Toast"
        "#,
    );
}

#[test]
fn names_from_what_is_around() {
    let mut world = World::new(400.0, 1000.0);
    world.add(
        column().with([
            // As `Field` does it: the label is hidden, and what is wrong stands below.
            column().with([
                text("Email").p(PropId::Hidden, yes()),
                row().with([view(NodeKind::Icon), input()]),
                row()
                    .p(PropId::Live, Value::Enum(Live::Polite as u8))
                    .with([view(NodeKind::Icon), text("Has no @")]),
            ]),
            column().with([text("First name"), input(), text("Last name"), input()]),
            // The text belongs to both.
            column().with([text("Range"), row().with([input(), input()])]),
            row().with([
                column().with([text("Dark mode"), text("Easy on the eyes")]),
                row().f(PropId::Fill, 1.0),
                row().role(Role::Switch).on(EventId::Click),
            ]),
            row().with([
                row().role(Role::Checkbox).on(EventId::Click),
                text("Remember me"),
                row().role(Role::Checkbox).on(EventId::Click),
                text("Tell me more"),
            ]),
            // A heading isn't a name, and neither is one of a button.
            column().with([text("Search").p(PropId::Level, Value::I32(2)), input()]),
            column().with([button("Go"), input()]),
        ]),
    );
    world.frame();
    check(
        &world,
        r#"
        text_field "Email" hint "Has no @"
        text "Has no @" polite
        text "First name"
        text_field "First name"
        text "Last name"
        text_field "Last name"
        text "Range"
        text_field
        text_field
        text "Dark mode"
        text "Easy on the eyes"
        switch "Dark mode" hint "Easy on the eyes"
        checkbox "Remember me"
        text "Remember me"
        checkbox "Tell me more"
        text "Tell me more"
        heading "Search"
        text_field
        button "Go"
        text_field
        "#,
    );
    let tree = world.scene.access_tree();
    let fields: Vec<&AccessNode> = tree
        .items
        .iter()
        .filter(|item| item.role == Role::TextField)
        .collect();
    // Only items can be pointed at.
    assert_eq!(fields[0].labelled_by, None);
    assert_eq!(fields[0].described_by, Some(tree.items[2].node));
    assert_eq!(fields[1].labelled_by, Some(tree.items[3].node));
}

#[test]
fn numbers_in_lists() {
    let mut world = World::new(400.0, 1000.0);
    let item = |name: &str| row().role(Role::ListItem).with([text(name)]);
    let leaf = |name: &str, level: i32| {
        row()
            .role(Role::TreeItem)
            .p(PropId::Level, Value::I32(level))
            .with([text(name)])
    };
    world.add(column().with([
        column().role(Role::List).with([
            column().with([item("a"), block(100.0, 1.0, 0xff).role(Role::Separator)]),
            column().with([item("b")]),
            text("between"),
            item("c").with([column().role(Role::List).with([item("d")])]),
        ]),
        column().role(Role::Tree).with([
            leaf("e", 1),
            leaf("f", 2),
            leaf("g", 2),
            leaf("h", 1),
            leaf("i", 2),
        ]),
    ]));
    world.frame();
    let tree = world.scene.access_tree();
    let numbers: Vec<(u32, u32)> = tree.items.iter().filter_map(|i| i.position).collect();
    assert_eq!(
        numbers,
        [
            (1, 3),
            (2, 3),
            (3, 3),
            (1, 1),
            (1, 2),
            (1, 2),
            (2, 2),
            (2, 2),
            (1, 1)
        ]
    );
    let counts: Vec<Option<u32>> = tree
        .items
        .iter()
        .filter(|item| matches!(item.role, Role::List | Role::Tree))
        .map(|item| item.count)
        .collect();
    assert_eq!(counts, [Some(3), Some(1), None]);
}

#[test]
fn numbers_in_lazy_lists() {
    let mut world = World::new(200.0, 100.0);
    let scroll = world.add(
        view(NodeKind::Scroll)
            .size(200.0, 100.0)
            .with([column().role(Role::List).p(PropId::Lazy, yes())]),
    );
    let list = world.child(scroll, 0);
    world.host.items = Some(Box::new(|scene, node, range| {
        for old in scene.children(node).collect::<Vec<_>>() {
            scene.remove(old);
        }
        for _ in range {
            let item = row()
                .size(200.0, 20.0)
                .role(Role::ListItem)
                .with([text("x")]);
            let item = item.build(scene);
            scene.insert(node, item, None);
        }
    }));
    world.scene.set_items(list, 1000);
    world.frame();
    world.scene.access_update();
    world.scene.scroll_to(scroll, Point::new(0.0, 10_000.0));
    world.frame();
    let tree = world.scene.access_tree();
    let first = world.scene.items(list).expect("it is lazy").start;
    assert!(first > 400);
    let items = tree.items.iter().filter(|item| item.role == Role::ListItem);
    for (n, item) in items.enumerate() {
        assert_eq!(item.position, Some((first + n as u32 + 1, 1000)));
    }
    assert_eq!(tree.items[1].count, Some(1000));
    // More items at the end change nothing about the views.
    world.scene.access_update();
    world.scene.set_items(list, 1001);
    world.frame();
    let update = world.scene.access_update().expect("there is one more");
    assert!(
        update
            .changed
            .iter()
            .any(|i| i.role == Role::List && i.count == Some(1001))
    );
}

#[test]
fn choosing_with_the_focus_elsewhere() {
    let mut world = World::new(400.0, 400.0);
    let options = |selected: usize| {
        (0..3).map(move |n| {
            row()
                .role(Role::Option)
                .on(EventId::Click)
                .p(PropId::Selected, Value::Bool(n == selected))
                .with([text(["Red", "Green", "Blue"][n])])
        })
    };
    let node = world.add(column().with([
        column().on(EventId::Key).with([
            input().label("Color"),
            layer(false).with([column().role(Role::ListBox).with(options(1))]),
        ]),
        // Another list, which has nothing to do with it.
        column().role(Role::ListBox).with(options(0)),
    ]));
    let field = world.child(world.child(node, 0), 0);
    world.scene.focus(Some(field), true);
    world.frame();
    let tree = world.scene.access_tree();
    assert_eq!(tree.focus, field);
    let item = tree.get(field).expect("it is an item");
    let list = item.controls.and_then(|id| tree.get(id)).expect("a list");
    assert_eq!(list.role, Role::ListBox);
    let active = item.active.and_then(|id| tree.get(id)).expect("an option");
    assert_eq!(&*active.label, "Green");
    assert_eq!(active.parent, Some(list.node));
}

/// Keys of the whole page don't make everything in it a choice of the field with the focus.
#[test]
fn shortcuts_choose_nothing() {
    let mut world = World::new(400.0, 400.0);
    let option = |name: &str| {
        row()
            .role(Role::Option)
            .on(EventId::Click)
            .p(PropId::Selected, yes())
            .with([text(name)])
    };
    let node = world.add(column().on(EventId::Key).with([
        input().label("Title"),
        input().label("Text"),
        column().role(Role::ListBox).with([option("Draft")]),
    ]));
    let field = world.child(node, 0);
    world.scene.focus(Some(field), true);
    world.frame();
    let tree = world.scene.access_tree();
    assert_eq!(
        tree.get(field).map(|i| (i.controls, i.active)),
        Some((None, None))
    );
}

#[test]
fn what_can_be_done() {
    let mut world = World::new(400.0, 400.0);
    world.add(
        column().with([
            button("Go"),
            button("No").p(PropId::Disabled, yes()),
            row().role(Role::Group).p(PropId::Focusable, yes()),
            row()
                .role(Role::Slider)
                .on(EventId::Increment)
                .on(EventId::Decrement),
            input(),
            input().p(PropId::ReadOnly, yes()),
            view(NodeKind::Scroll)
                .size(100.0, 100.0)
                .with([button("In")]),
        ]),
    );
    world.frame();
    let tree = world.scene.access_tree();
    let actions: Vec<AccessActions> = tree.items[1..].iter().map(|i| i.actions).collect();
    type A = AccessActions;
    assert_eq!(
        actions,
        [
            A::PRESS.and(A::FOCUS),
            A::NONE,
            A::FOCUS,
            A::INCREMENT.and(A::DECREMENT),
            A::FOCUS.and(A::SET_TEXT),
            A::FOCUS,
            A::PRESS.and(A::FOCUS).and(A::SCROLL_INTO_VIEW),
        ]
    );
}

#[test]
fn bounds_are_what_can_be_seen() {
    let mut world = World::new(400.0, 300.0);
    let line = |n: usize| {
        block(100.0, 40.0, 0xff)
            .role(Role::Group)
            .label(["a", "b", "c", "d"][n])
    };
    let node = world.add(
        view(NodeKind::Scroll)
            .size(100.0, 100.0)
            .with([column().with((0..4).map(line))]),
    );
    world.scene.scroll_to(node, Point::new(0.0, 50.0));
    world.resize(400.0, 300.0, 2.0);
    world.frame();
    world.scene.scroll_to(node, Point::new(0.0, 50.0));
    world.frame();
    let tree = world.scene.access_tree();
    let bounds: Vec<Rect> = tree.items[1..].iter().map(|i| i.bounds).collect();
    assert_eq!(
        bounds,
        [
            Rect::new(0.0, 0.0, 100.0, 0.0),
            Rect::new(0.0, 0.0, 100.0, 30.0),
            Rect::new(0.0, 30.0, 100.0, 40.0),
            Rect::new(0.0, 70.0, 100.0, 30.0),
        ]
    );
}

#[test]
fn letters_of_a_field() {
    let mut world = World::new(400.0, 300.0);
    let node = world.add(
        input()
            .size(200.0, 100.0)
            .pad(10.0)
            .p(PropId::Multiline, yes())
            .slot(PropId::Value, 0),
    );
    world.set(node, 0, string("Hi e\u{301}!\nשלום 12\n"));
    world.frame();
    let tree = world.scene.access_tree();
    let text = tree.items[1].text.as_ref().expect("it is a field");
    assert_eq!(text.at, Point::new(10.0, 10.0));
    let runs: Vec<(&str, u32, bool)> = text
        .runs
        .iter()
        .map(|run| (&*run.text, run.line, run.rtl))
        .collect();
    assert_eq!(
        runs,
        [
            ("Hi e\u{301}!\n", 0, false),
            ("שלום ", 1, true),
            // Digits go from the left also here.
            ("12\n", 1, false),
            ("", 2, false),
        ]
    );
    let first = &text.runs[0];
    assert_eq!(first.range, 0..7);
    assert_eq!(*first.letters, [1, 1, 1, 3, 1, 1]);
    assert_eq!(*first.words, [0, 3, 4]);
    let mut x = 0.0;
    for &(start, width) in first.places.iter() {
        assert!((start - x).abs() < 0.01);
        x = start + width;
    }
    assert!((x - first.rect.size.width).abs() < 0.01 && x > 20.0);
    // Hebrew starts at the right.
    let hebrew = &text.runs[1];
    assert_eq!(hebrew.places[0].0, 0.0);
    assert!(hebrew.rect.origin.x + hebrew.rect.size.width > 150.0);
    // All characters are in exactly one run.
    let mut at = 0;
    for run in text.runs.iter() {
        assert_eq!(run.range.start, at);
        at = run.range.end;
    }
    assert_eq!(at, 15);
    world.set(node, 0, string(""));
    world.frame();
    let tree = world.scene.access_tree();
    let text = tree.items[1].text.as_ref().expect("it is a field");
    assert_eq!(text.runs.len(), 1);
    assert_eq!(text.runs[0].range, 0..0);
    assert!(text.runs[0].rect.size.height > 10.0);
}

#[test]
fn the_selection() {
    let mut world = World::new(400.0, 300.0);
    let node = world.add(
        column().with([
            input().p(PropId::Value, string("Hello")),
            input()
                .p(PropId::Value, string("e\u{301}a\u{301}b"))
                .p(PropId::Secure, yes()),
            text("Copy me").p(PropId::Selectable, yes()),
            text("Not me"),
        ]),
    );
    world.frame();
    world.scene.access_update();
    let [field, secret] = [0, 1].map(|n| world.child(node, n));
    world.scene.select(field, 1, 3);
    world.scene.select(secret, 2, 5);
    world.frame();
    let update = world.scene.access_update().expect("something is selected");
    let selected: Vec<_> = update
        .changed
        .iter()
        .map(|item| item.text.as_ref().and_then(|text| text.selection))
        .collect();
    // Two characters for one dot.
    assert_eq!(selected, [Some((1, 3)), Some((1, 3))]);
    let tree = world.scene.access_tree();
    assert_eq!(tree.items[3].text.as_ref().map(|t| t.runs.len()), Some(1));
    assert_eq!(tree.items[3].text.as_ref().and_then(|t| t.selection), None);
    assert_eq!(tree.items[4].text, None);
}

/// A tree that is only kept up to date with updates, as those outside have it.
#[derive(Default)]
struct Mirror {
    items: HashMap<NodeId, AccessNode>,
    focus: Option<NodeId>,
}

impl Mirror {
    fn apply(&mut self, update: AccessUpdate) {
        for node in update.removed {
            assert!(self.items.remove(&node).is_some(), "{node:?} wasn't there");
        }
        for item in update.changed {
            let old = self.items.insert(item.node, item.clone());
            assert_ne!(old, Some(item), "nothing changed about it");
        }
        self.focus = Some(update.focus);
    }

    fn check(&self, tree: &AccessTree) {
        for item in &tree.items {
            assert_eq!(self.items.get(&item.node), Some(item));
        }
        assert_eq!(self.items.len(), tree.items.len());
        assert_eq!(self.focus, Some(tree.focus));
    }
}

#[test]
fn updates_have_only_what_changed() {
    let mut world = World::new(400.0, 400.0);
    let lines = (0..100).map(|_| row().with([text("x").slot(PropId::Text, 0)]));
    let node = world.add(
        column()
            .with(lines)
            .with([row().fill(0xff).slot(PropId::Width, 0)]),
    );
    for n in 0..100 {
        let line = world.child(world.child(node, n), 0);
        world.set(line, 0, string("x"));
    }
    world.frame();
    let all = world.scene.access_update().expect("the first one has all");
    assert_eq!(all.changed.len(), 101);
    assert_eq!(world.scene.access_update(), None);
    world.frame();
    assert_eq!(world.scene.access_update(), None);
    // Something moves that nobody has to know of.
    let last = world.child(node, 100);
    world.set(last, 0, px(20.0));
    world.frame();
    assert_eq!(world.scene.access_update(), None);
    let line = world.child(world.child(node, 7), 0);
    world.set(line, 0, string("y"));
    world.frame();
    let update = world.scene.access_update().expect("a text changed");
    assert_eq!(update.changed.len(), 1);
    assert_eq!(&*update.changed[0].label, "y");
    assert!(update.removed.is_empty());
    let line = world.child(node, 9);
    let inside = world.child(line, 0);
    world.scene.remove(line);
    // Those below keep their places.
    let new = column()
        .size(400.0, world.at(last)[1] / 100.0)
        .build(&mut world.scene);
    let next = world.child(node, 9);
    world.scene.insert(node, new, Some(next));
    world.frame();
    let update = world.scene.access_update().expect("a view is gone");
    assert_eq!(update.removed, [inside]);
    assert_eq!(update.changed[0].node, world.scene.root());
    world.scene.end_access();
    let all = world.scene.access_update().expect("it starts again");
    assert_eq!(all.changed.len(), 100);
}

const ROLES: [Role; 16] = [
    Role::None,
    Role::Button,
    Role::Checkbox,
    Role::Text,
    Role::List,
    Role::ListItem,
    Role::ListBox,
    Role::Option,
    Role::Tree,
    Role::TreeItem,
    Role::Dialog,
    Role::Slider,
    Role::Alert,
    Role::Status,
    Role::Group,
    Role::TextField,
];

/// Properties that [`Program`] changes: their numbers are those of slots.
const PROPS: [PropId; 26] = [
    PropId::Role,
    PropId::Label,
    PropId::Hint,
    PropId::Hidden,
    PropId::Level,
    PropId::Checked,
    PropId::Expanded,
    PropId::Selected,
    PropId::Disabled,
    PropId::Live,
    PropId::Href,
    PropId::Focusable,
    PropId::ValueNow,
    PropId::ValueText,
    PropId::Selectable,
    PropId::Input,
    PropId::Text,
    PropId::Value,
    PropId::Placeholder,
    PropId::Secure,
    PropId::Multiline,
    PropId::Modal,
    PropId::Width,
    PropId::OffsetX,
    PropId::Clip,
    PropId::Rotate,
];

/// Changes views at random.
struct Program {
    world: World,
    random: Random,
    nodes: Vec<NodeId>,
}

impl Program {
    fn new(seed: u64) -> Self {
        let mut world = World::new(300.0, 200.0);
        world.host.items = Some(Box::new(|scene, node, range| {
            for old in scene.children(node).collect::<Vec<_>>() {
                scene.remove(old);
            }
            for _ in range {
                let item = row().size(50.0, 20.0).role(Role::ListItem).build(scene);
                scene.insert(node, item, None);
            }
        }));
        Self {
            nodes: vec![world.scene.root()],
            world,
            random: Random::new(seed),
        }
    }

    fn any(&mut self) -> NodeId {
        self.nodes[self.random.below(self.nodes.len() as u32) as usize]
    }

    fn value(&mut self, prop: PropId) -> Value {
        let r = &mut self.random;
        let words = [
            "",
            "",
            "a",
            "Name",
            "two words",
            "ab\ncd",
            "e\u{301}",
            "שלום",
            "•",
        ];
        let mut word = || string(words[r.below(words.len() as u32) as usize]);
        match prop {
            PropId::Role => role(ROLES[r.below(ROLES.len() as u32) as usize]),
            PropId::Label
            | PropId::Hint
            | PropId::Text
            | PropId::Value
            | PropId::ValueText
            | PropId::Placeholder => word(),
            PropId::Href => string(["", "", "", "/"][r.below(4) as usize]),
            PropId::Level => Value::I32(r.below(3) as i32),
            PropId::Checked | PropId::Expanded => Value::Enum(r.below(4) as u8),
            PropId::Live => Value::Enum(r.below(3) as u8),
            PropId::Input => Value::Enum(r.below(9) as u8),
            PropId::ValueNow | PropId::Rotate => Value::F32(r.below(3) as f32),
            PropId::OffsetX => Value::F32(r.below(30) as f32),
            PropId::Width => px(r.below(120) as f32),
            // Rarely, or there would be nothing left to see.
            PropId::Hidden | PropId::Modal => Value::Bool(r.below(5) == 0),
            _ => Value::Bool(r.below(2) == 0),
        }
    }

    fn add(&mut self) {
        const KINDS: [NodeKind; 12] = [
            NodeKind::Row,
            NodeKind::Column,
            NodeKind::Column,
            NodeKind::Box,
            NodeKind::Text,
            NodeKind::Text,
            NodeKind::TextInput,
            NodeKind::Icon,
            NodeKind::Scroll,
            NodeKind::Layer,
            NodeKind::Custom,
            NodeKind::Grid,
        ];
        let parent = self.any();
        let kind = match self.world.scene.kind(parent) {
            Some(NodeKind::Text) => NodeKind::Span,
            _ => KINDS[self.random.below(KINDS.len() as u32) as usize],
        };
        let mut spec = view(kind);
        for (slot, prop) in PROPS.into_iter().enumerate() {
            spec = spec.slot(prop, slot as u8);
        }
        if kind == NodeKind::Scroll {
            spec = spec.p(PropId::Height, px(40.0));
        }
        // Styles can say something else while it has the focus.
        if self.random.below(4) == 0 {
            spec = spec.when(
                Cond::Interaction(Interaction::Focused),
                &[(PropId::Label, string("focused"))],
            );
        }
        for event in [EventId::Click, EventId::Key] {
            if self.random.below(6) == 0 {
                spec = spec.on(event);
            }
        }
        let node = spec.build(&mut self.world.scene);
        let before = self.world.scene.children(parent).next();
        let before = before.filter(|_| self.random.below(2) == 0);
        self.world.scene.insert(parent, node, before);
        self.nodes.push(node);
        for _ in 0..3 {
            self.change(node);
        }
    }

    fn change(&mut self, node: NodeId) {
        let slot = self.random.below(PROPS.len() as u32) as usize;
        let value = self.value(PROPS[slot]);
        if node != self.world.scene.root() {
            self.world.set(node, slot as u8, value);
        }
    }

    fn step(&mut self) {
        let node = self.any();
        let scene = &mut self.world.scene;
        match self.random.below(24) {
            0..=5 => self.add(),
            6 if self.nodes.len() > 20 => scene.remove(node),
            7 | 8 => {
                let to = self.any();
                let scene = &mut self.world.scene;
                // Only views that can be in each other.
                let is_span = |n| scene.kind(n) == Some(NodeKind::Span);
                let is_text = |n| scene.kind(n) == Some(NodeKind::Text);
                if !is_span(node) && !is_text(to) && !is_span(to) {
                    let before = scene.children(to).nth(1);
                    scene.insert(to, node, before);
                }
            }
            9 => scene.focus(Some(node), true),
            10 => scene.focus(None, false),
            11 => scene.scroll_to(node, Point::new(0.0, self.random.below(100) as f32)),
            12 => {
                let events = [EventId::Click, EventId::Increment, EventId::Key];
                scene.listen(node, events[self.random.below(3) as usize]);
            }
            13 => {
                let size = 100.0 + self.random.below(200) as f32;
                let scale = [1.0, 1.0, 1.5][self.random.below(3) as usize];
                self.world.resize(size, 200.0, scale);
            }
            14 if scene.kind(node) == Some(NodeKind::Column) && node != scene.root() => {
                if scene.children(node).next().is_none() {
                    scene.set_items(node, self.random.below(30));
                }
            }
            15 => {
                let (from, to) = (self.random.below(4), self.random.below(4));
                scene.select(node, from as usize, to as usize);
            }
            16 if self.random.below(4) == 0 => scene.set_rtl(!scene.is_rtl()),
            _ => self.change(node),
        }
        let scene = &self.world.scene;
        self.nodes.retain(|&node| scene.is_alive(node));
    }
}

/// After any changes, the updates say the same as a tree made from scratch.
#[test]
fn updates_lead_to_the_same_tree() {
    let times = std::env::var("MOSAIC_THOROUGH").ok();
    let times: u64 = times.and_then(|n| n.parse().ok()).unwrap_or(1);
    let mut quiet = 0;
    for seed in 0..40 * times {
        let mut program = Program::new(seed);
        let mut mirror = Mirror::default();
        for step in 0..150 {
            for _ in 0..1 + step % 3 {
                program.step();
            }
            let is_done = program.random.below(8) != 0;
            if is_done {
                program.world.frame();
            }
            let world = &mut program.world;
            match world.scene.access_update() {
                Some(update) => mirror.apply(update),
                None => quiet += 1,
            }
            if !is_done {
                // It is about the time after a frame.
                continue;
            }
            let tree = world.scene.access_tree();
            let same = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mirror.check(&tree);
            }));
            assert!(same.is_ok(), "seed {seed} step {step}");
        }
    }
    assert!(quiet > 100, "{quiet}");
}
