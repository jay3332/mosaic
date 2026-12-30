//! What AccessKit makes of the accessibility tree.

use accesskit::{
    Action, ActionData, ActionRequest, HasPopup, Live, NodeId as KitId, Role as KitRole,
    TextPosition, TextSelection, Toggled, TreeId, TreeUpdate,
};
use accesskit_consumer::{FilterResult, NodeRef, Tree};
use mosaic_abi::{EventId, NodeKind, PropId, Role, Tristate};

use super::interfaces::{LIGHT, PHOTO, all, photo};
use super::{Spec, World, column, row, string, text, view};
use crate::test_util::Random;
use crate::{AssistAction, Input, NodeId, Point, Value};

struct Nothing;

impl accesskit_consumer::TreeChangeHandler for Nothing {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn shown(spec: &Spec) -> World {
    let mut world = World::new(800.0, 600.0);
    world.host.images.insert(PHOTO.0, photo());
    let node = spec.build(&mut world.scene);
    let root = world.scene.root();
    world.scene.insert(root, node, None);
    world.frame();
    world
}

fn everything(_: &NodeRef) -> FilterResult {
    FilterResult::Include
}

/// The tree as text.
fn written(tree: &Tree) -> String {
    fn write(node: &NodeRef, depth: usize, out: &mut String) {
        let selection = node.raw_text_selection();
        let line = format!(
            "{:1$}{2:?} {3:?} {4:?} {5:?} {6:?} {7:?} {8:?}\n",
            "",
            depth,
            node.role(),
            node.label(),
            node.value(),
            node.description(),
            node.bounding_box(),
            node.is_focused(),
            selection,
        );
        out.push_str(&line);
        for child in node.children() {
            write(&child, depth + 2, out);
        }
    }
    let mut out = String::new();
    write(&tree.state().root(), 0, &mut out);
    out
}

fn find<'a>(tree: &'a Tree, role: KitRole, label: &str) -> NodeRef<'a> {
    fn search<'a>(node: NodeRef<'a>, role: KitRole, label: &str) -> Option<NodeRef<'a>> {
        let name = match role {
            KitRole::Label => node.value(),
            _ => node.label(),
        };
        if node.role() == role && name.unwrap_or_default() == label {
            return Some(node);
        }
        node.children().find_map(|child| search(child, role, label))
    }
    search(tree.state().root(), role, label).unwrap_or_else(|| panic!("no {role:?} {label:?}"))
}

#[test]
fn roles_and_states() {
    let mut world = shown(&LIGHT.form());
    let tree = Tree::new(world.scene.accesskit_tree(), true);
    let checkbox = find(&tree, KitRole::CheckBox, "Remember me");
    assert_eq!(checkbox.toggled(), Some(Toggled::False));
    assert!(checkbox.is_clickable(&everything));
    let name = find(&tree, KitRole::TextInput, "Name");
    assert_eq!(name.placeholder(), Some("Ana de Vries"));
    assert!(name.supports_text_ranges());
    let secret = find(&tree, KitRole::PasswordInput, "Password");
    assert_eq!(secret.value().as_deref(), Some("••••••"));
    let about = find(&tree, KitRole::MultilineTextInput, "About you");
    assert_eq!(
        about.document_range().text(),
        "I like maps,\nand long walks."
    );
    let link = find(&tree, KitRole::Link, "the terms");
    assert_eq!(link.url(), Some("/terms"));
    let radio = find(&tree, KitRole::RadioButton, "Once a week");
    assert_eq!(radio.position_in_set(), Some(1));
    assert_eq!(radio.size_of_set_from_container(&everything), Some(2));
    let off = find(&tree, KitRole::Button, "Not yet");
    assert!(off.is_disabled());
}

/// UIKit has few words. What it has none for is a button, a text or selected there, so that people hear what they can do.
#[test]
fn iphones_hear_what_they_have_words_for() {
    let entry = |role: Role, name: &str, checked: Tristate| {
        view(NodeKind::Row)
            .role(role)
            .label(name)
            .p(PropId::Checked, Value::Enum(checked as u8))
    };
    let spec = column().with([
        entry(Role::Radio, "Daily", Tristate::On),
        entry(Role::Radio, "Weekly", Tristate::Off),
        entry(Role::Checkbox, "Sounds", Tristate::On),
        view(NodeKind::Row)
            .role(Role::ComboBox)
            .label("Language")
            .p(PropId::ValueText, string("English")),
        view(NodeKind::Row).role(Role::Status).label("25:00 left"),
    ]);
    let mut world = shown(&spec);
    world.scene.access.uikit = true;
    let tree = Tree::new(world.scene.accesskit_tree(), true);
    let daily = find(&tree, KitRole::Button, "Daily");
    assert_eq!((daily.toggled(), daily.is_selected()), (None, Some(true)));
    let weekly = find(&tree, KitRole::Button, "Weekly");
    assert_eq!(
        (weekly.toggled(), weekly.is_selected()),
        (None, Some(false))
    );
    let sounds = find(&tree, KitRole::CheckBox, "Sounds");
    assert_eq!(sounds.toggled(), Some(Toggled::True));
    let language = find(&tree, KitRole::Button, "Language");
    assert_eq!(language.value().as_deref(), Some("English"));
    let left = find(&tree, KitRole::Label, "25:00 left");
    assert_eq!(left.live(), accesskit::Live::Polite);
}

/// There, a field is as large as the box around it that takes presses for it, and what was scrolled out of sight is where it is.
#[test]
fn iphones_hear_where_things_are() {
    let field = view(NodeKind::TextInput)
        .label("Name")
        .p(PropId::Height, Value::F32(20.0));
    let mut outline = row().with([field]);
    outline = outline
        .p(PropId::Width, Value::F32(200.0))
        .p(PropId::PadTop, Value::F32(8.0))
        .p(PropId::PadBottom, Value::F32(8.0))
        .on(EventId::PointerDown);
    let far = text("Far below").p(PropId::Height, Value::F32(20.0));
    let gap = column().p(PropId::Height, Value::F32(500.0));
    let list = column().with([outline, gap, far]);
    let scroll = view(NodeKind::Scroll)
        .p(PropId::Height, Value::F32(100.0))
        .with([list]);
    let spec = column().with([scroll]);
    for (uikit, field, far) in [(false, 20.0, 0.0), (true, 36.0, 20.0)] {
        let mut world = shown(&spec);
        world.scene.access.uikit = uikit;
        let tree = Tree::new(world.scene.accesskit_tree(), true);
        let height = |role: KitRole, name: &str| {
            let place = find(&tree, role, name).bounding_box().expect("a place");
            (place.y0, place.height())
        };
        assert_eq!(height(KitRole::TextInput, "Name").1, field);
        let (top, tall) = height(KitRole::Label, "Far below");
        assert_eq!(tall, far);
        assert_eq!(top, if uikit { 536.0 } else { 100.0 });
    }
}

/// The titles of a bar say which one of how many they are, and that a menu opens.
#[test]
fn a_bar_of_menus() {
    let title = |name: &str| {
        let closed = Value::Enum(Tristate::Off as u8);
        let title = row().role(Role::MenuItem).label(name);
        title.p(PropId::Expanded, closed)
    };
    let mut world = shown(
        &row()
            .role(Role::MenuBar)
            .with([title("File"), title("Edit")]),
    );
    let tree = Tree::new(world.scene.accesskit_tree(), true);
    find(&tree, KitRole::MenuBar, "");
    let edit = find(&tree, KitRole::MenuItem, "Edit");
    assert_eq!(edit.data().has_popup(), Some(HasPopup::Menu));
    assert_eq!(edit.data().is_expanded(), Some(false));
    assert_eq!(edit.data().keyboard_shortcut(), Some("Alt+E"));
    assert_eq!(edit.position_in_set(), Some(1));
}

/// An entry of a menu has a role of its own if it can be checked, also while it isn't.
#[test]
fn checked_entries() {
    let entry = |name: &str, checked: Tristate| {
        view(NodeKind::Row)
            .role(Role::MenuItem)
            .label(name)
            .p(PropId::Checked, Value::Enum(checked as u8))
    };
    let mut world = shown(&row().role(Role::Menu).with([
        entry("Rename", Tristate::Unset),
        entry("Wrap lines", Tristate::Off),
        entry("Show hidden files", Tristate::On),
    ]));
    let tree = Tree::new(world.scene.accesskit_tree(), true);
    let state = |role: KitRole, label: &str| find(&tree, role, label).toggled();
    assert_eq!(state(KitRole::MenuItem, "Rename"), None);
    let check = KitRole::MenuItemCheckBox;
    assert_eq!(state(check, "Wrap lines"), Some(Toggled::False));
    assert_eq!(state(check, "Show hidden files"), Some(Toggled::True));
}

/// Several entries can be chosen where one says that it isn't, or two are. The one of a field says only that it is the one.
#[test]
fn lists_of_several() {
    let lists = |role: Role, entry: Role, checked: &[Tristate]| {
        let entries = checked.iter().map(|checked| {
            let entry = row().role(entry).label("Entry");
            // Not every view around an entry is an item.
            row().with([entry.p(PropId::Checked, Value::Enum(*checked as u8))])
        });
        column().role(role).label("Entries").with(entries)
    };
    let several = |role: Role, kit: KitRole, entry: Role, checked: &[Tristate]| {
        let mut world = shown(&lists(role, entry, checked));
        let tree = Tree::new(world.scene.accesskit_tree(), true);
        find(&tree, kit, "Entries").is_multiselectable()
    };
    use Tristate::{Mixed, Off, On, Unset};
    let list =
        |checked: &[Tristate]| several(Role::ListBox, KitRole::ListBox, Role::Option, checked);
    assert!(list(&[Off, Off]));
    assert!(list(&[On, Off]));
    assert!(list(&[On, Unset, On]));
    assert!(!list(&[Unset, On, Unset]));
    assert!(!list(&[Unset, Unset]));
    assert!(!list(&[]));
    assert!(several(Role::Tree, KitRole::Tree, Role::TreeItem, &[Mixed]));
    assert!(several(Role::Table, KitRole::Table, Role::TableRow, &[Off]));
    // A list in one of the entries has its own.
    let inner = lists(Role::ListBox, Role::Option, &[On]);
    let entry = |inner: Option<Spec>| {
        view(NodeKind::Row)
            .role(Role::TreeItem)
            .label("Entry")
            .p(PropId::Checked, Value::Enum(On as u8))
            .with(inner)
    };
    let tree = |entries: Vec<Spec>| {
        let mut world = shown(&column().role(Role::Tree).label("Tree").with(entries));
        let tree = Tree::new(world.scene.accesskit_tree(), true);
        [(KitRole::Tree, "Tree"), (KitRole::ListBox, "Entries")]
            .map(|(role, label)| find(&tree, role, label).is_multiselectable())
    };
    assert_eq!(tree(vec![entry(Some(inner.clone()))]), [false, false]);
    assert_eq!(tree(vec![entry(Some(inner)), entry(None)]), [true, false]);
    // Checkboxes in a list say nothing about its entries.
    assert!(!several(
        Role::ListBox,
        KitRole::ListBox,
        Role::Checkbox,
        &[Off, On]
    ));
}

/// Bounds are in pixels of the window, whatever its scale is.
#[test]
fn scales() {
    let mut world = shown(&row().with([text("Hi").size(50.0, 20.0)]));
    let mut tree = Tree::new(world.scene.accesskit_tree(), true);
    let right = |tree: &Tree| {
        let node = find(tree, KitRole::Label, "Hi");
        node.bounding_box().map(|b| (b.x1, b.y1))
    };
    assert_eq!(right(&tree), Some((50.0, 20.0)));
    world.resize(800.0, 600.0, 2.0);
    world.frame();
    let update = world.scene.accesskit_update().expect("the scale changed");
    tree.update_and_process_changes(update, &mut Nothing);
    assert_eq!(right(&tree), Some((100.0, 40.0)));
    assert!(world.scene.accesskit_update().is_none());
}

fn asked(node: KitId, action: Action, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: node,
        data,
    }
}

#[test]
fn what_is_asked_becomes_input() {
    let mut world = World::new(400.0, 300.0);
    let node = world.add(
        column().with([
            row()
                .on(EventId::Click)
                .p(PropId::Expanded, Value::Enum(Tristate::Off as u8))
                .with([text("More")]),
            view(NodeKind::TextInput)
                .size(200.0, 60.0)
                .p(PropId::Multiline, Value::Bool(true))
                .p(PropId::Value, string("One\ne\u{301}t two")),
            row().is(Role::Group).called("Old"),
        ]),
    );
    world.frame();
    let update: TreeUpdate = world.scene.accesskit_tree();
    let [button, field, old] = [0, 1, 2].map(|n| world.child(node, n));
    let assist = |node: NodeId, action| Input::Assist {
        node: node.to_u64(),
        action,
    };
    let id = |node: NodeId| KitId(node.to_u64());
    let scene = &world.scene;
    let ask = |node, action, data| scene.accesskit_input(&asked(node, action, data));
    #[track_caller]
    fn check<const N: usize>(got: Vec<Input>, right: [Input; N]) {
        assert_eq!(format!("{got:?}"), format!("{right:?}"));
    }
    check(
        ask(id(button), Action::Expand, None),
        [assist(button, AssistAction::Press)],
    );
    check(
        ask(id(button), Action::ScrollIntoView, None),
        [assist(button, AssistAction::ScrollIntoView)],
    );
    check(
        ask(
            id(field),
            Action::SetValue,
            Some(ActionData::Value("New".into())),
        ),
        [assist(field, AssistAction::SetText("New".into()))],
    );
    check(
        ask(
            id(field),
            Action::ReplaceSelectedText,
            Some(ActionData::Value("x".into())),
        ),
        [assist(field, AssistAction::Focus), Input::Text("x".into())],
    );
    // From the start of the second line to behind the letter with an accent.
    let runs: Vec<KitId> = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == KitRole::TextRun)
        .map(|(id, _)| *id)
        .collect();
    let selection = |from: (usize, usize), to: (usize, usize)| {
        let place = |(run, letter)| TextPosition {
            node: runs[run],
            character_index: letter,
        };
        Some(ActionData::SetTextSelection(TextSelection {
            anchor: place(from),
            focus: place(to),
        }))
    };
    check(
        ask(
            id(field),
            Action::SetTextSelection,
            selection((1, 0), (1, 1)),
        ),
        [assist(field, AssistAction::Focus), Input::Select(4, 6)],
    );
    // Behind a line break is the next line.
    check(
        ask(
            id(field),
            Action::SetTextSelection,
            selection((0, 4), (0, 0)),
        ),
        [assist(field, AssistAction::Focus), Input::Select(4, 0)],
    );
    // Some ask runs.
    check(
        ask(runs[0], Action::Focus, None),
        [assist(field, AssistAction::Focus)],
    );
    // Views that are gone, and what makes no sense.
    check(ask(KitId(12345), Action::Click, None), []);
    check(ask(id(field), Action::Blur, None), []);
    check(
        ask(
            id(field),
            Action::SetTextSelection,
            selection((1, 0), (1, 99)),
        ),
        [],
    );
    world.scene.remove(old);
    world.frame();
    let scene = &world.scene;
    check(
        scene.accesskit_input(&asked(id(old), Action::Click, None)),
        [],
    );
}

/// The consumer panics when an update mentions items that aren't there, so this also checks that none does.
#[test]
fn updates_lead_to_the_same_tree() {
    for (name, spec) in all(LIGHT) {
        let mut world = shown(&spec);
        let mut tree = Tree::new(world.scene.accesskit_tree(), true);
        let mut random = Random::new(3);
        let mut changes = 0;
        for step in 0..60 {
            let items = world.scene.access_tree().items;
            let node = items[random.below(items.len() as u32) as usize].node;
            match random.below(6) {
                0 if step > 20 => world.scene.remove(node),
                1 => {
                    let parent = world.scene.root();
                    let new = LIGHT.button("New").build(&mut world.scene);
                    let before = world.scene.children(parent).next();
                    world.scene.insert(parent, new, before);
                }
                2 => world.scene.focus(Some(node), true),
                3 => {
                    let (from, to) = (random.below(9), random.below(9));
                    world.scene.select(node, from as usize, to as usize);
                }
                4 => {
                    let every = items.iter().map(|item| world.scene.parent(item.node));
                    let parents: Vec<NodeId> = every.flatten().collect();
                    for parent in parents {
                        let to = Point::new(0.0, random.below(300) as f32);
                        world.scene.scroll_to(parent, to);
                    }
                }
                _ => {
                    let width = 500.0 + random.below(300) as f32;
                    let scale = [1.0, 2.0][random.below(2) as usize];
                    world.resize(width, 600.0, scale);
                }
            }
            world.frame();
            if let Some(update) = world.scene.accesskit_update() {
                changes += 1;
                tree.update_and_process_changes(update, &mut Nothing);
            }
            let state = std::mem::take(&mut world.scene.access);
            let right = Tree::new(world.scene.accesskit_tree(), true);
            world.scene.access = state;
            assert_eq!(written(&tree), written(&right), "{name} step {step}");
        }
        assert!(changes > 10, "{name} {changes}");
    }
}

/// Remembers what systems read out: elements that are new or say something else, and how urgent that is.
#[derive(Default)]
struct Listener(Vec<(Live, String)>);

impl accesskit_consumer::TreeChangeHandler for Listener {
    fn node_added(&mut self, node: &NodeRef) {
        if node.live() != Live::Off {
            self.0.push((node.live(), node.value().unwrap_or_default()));
        }
    }
    fn node_updated(&mut self, old: &NodeRef, new: &NodeRef) {
        if old.value() != new.value() {
            self.node_added(new);
        }
    }
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

#[test]
fn what_is_only_said() {
    const LATER: Live = Live::Polite;
    const NOW: Live = Live::Assertive;
    let mut world = shown(&row().with([LIGHT.button("Send")]));
    world.scene.say("Nobody is there yet".into(), false);
    let mut tree = Tree::new(world.scene.accesskit_tree(), true);
    let mut heard = |world: &mut World, is_whole: bool| {
        world.frame();
        let update = match is_whole {
            true => Some(world.scene.accesskit_tree()),
            false => world.scene.accesskit_update(),
        };
        let mut listener = Listener::default();
        if let Some(update) = update {
            tree.update_and_process_changes(update, &mut listener);
        }
        listener.0.sort_by_key(|(live, _)| *live == NOW);
        listener.0
    };
    let said = |live: Live, words: &str| (live, words.to_owned());
    assert_eq!(heard(&mut world, false), []);

    world.scene.say("3 results".into(), false);
    assert_eq!(heard(&mut world, false), [said(LATER, "3 results")]);
    assert_eq!(heard(&mut world, false), []);
    // The same again is said again, as often as it comes.
    for end in ["\u{a0}", "", "\u{a0}"] {
        world.scene.say("3 results".into(), false);
        let words = format!("3 results{end}");
        assert_eq!(heard(&mut world, false), [(LATER, words)]);
    }

    // Several at once. What is urgent takes the place of what was.
    for words in ["Saved", "2 left"] {
        world.scene.say(words.into(), false);
    }
    for words in ["Offline", "Online"] {
        world.scene.say(words.into(), true);
    }
    let both = [said(LATER, "Saved\n2 left"), said(NOW, "Online")];
    assert_eq!(heard(&mut world, false), both);

    // Together with a view that goes away, and one that comes.
    let tree = world.scene.access_tree();
    let send = tree.items.iter().find(|item| &*item.label == "Send");
    let send = send.expect("the button").node;
    world.scene.remove(send);
    world.scene.say("Sent".into(), false);
    assert_eq!(heard(&mut world, false), [said(LATER, "Sent")]);
    let new = LIGHT.button("Undo").build(&mut world.scene);
    let root = world.scene.root();
    world.scene.insert(root, new, None);
    world.scene.say("Sent".into(), true);
    assert_eq!(heard(&mut world, false), [said(NOW, "Sent")]);

    // Together with another title of the window, for which the whole tree is given again. What was said before isn't said again.
    world.scene.say("Page 2".into(), false);
    assert_eq!(heard(&mut world, true), [said(LATER, "Page 2")]);
    assert_eq!(heard(&mut world, true), []);

    let all: Vec<&str> = world
        .scene
        .announced()
        .iter()
        .map(|words| &**words)
        .collect();
    assert_eq!(all.len(), 12);
    assert_eq!((all[0], all[11]), ("Nobody is there yet", "Page 2"));
}
