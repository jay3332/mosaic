//! What roles promise to whoever doesn't see the screen: a list has entries and a table rows (1.3.1), a slider has a value (4.1.2), and a button is called what is written on
//! it (2.5.3). The checker knows the last one only for texts that are always the same.

use mosaic_abi::{PropId, Role, Tristate};
use mosaic_scene::{AccessActions, AccessNode, AccessTree, NodeId, Scene, Value};

use super::running::{Seen, place};
use super::views::{around, inside, text, words};
use crate::stage::Stage;

/// More characters than this in a control are what it shows, such as all of a card, and not what people call it.
const LONGEST: usize = 60;

pub(super) fn look(stage: &mut Stage, found: &mut Vec<Seen>) {
    let scene = stage.session().scene();
    let tree = scene.access_tree();
    let mut all = Vec::new();
    for item in &tree.items {
        if let Some(other) = no_entry(&tree, item) {
            let (message, change) = match item.role {
                Role::TabList => (
                    "this is in a `.tab_list` and isn't a tab, so a screen reader counts the tabs wrong",
                    "Put it beside the view with this role.",
                ),
                Role::Table => (
                    "this is in a `.table` and in none of its rows, so a screen reader doesn't say in which column it is",
                    "Put it into a view with `role: .table_row`, also in the line of the headers.",
                ),
                _ => (
                    "this is in a `.list` and isn't an entry, so a screen reader says nothing about how many there are",
                    "Put it into a view with `role: .list_item`, or give the list the role `.group`.",
                ),
            };
            all.push(("1.3.1", message.to_owned(), change, other));
        }
        if item.role == Role::Slider && item.value.trim().is_empty() {
            let message = "this slider doesn't say what it is set to".to_owned();
            let change = "Give it `value_now`, `value_min` and `value_max`.";
            all.push(("4.1.2", message, change, item.node));
        }
        if let Some(written) = other_words(scene, item) {
            let name = item.label.trim();
            let message = format!(
                "this is called “{name}”, and “{written}” is written on it: who says what they read to the computer can't use it"
            );
            let change = "Leave out `label`, or begin it with the words that can be read.";
            all.push(("2.5.3", message, change, item.node));
        }
    }
    for (number, message, change, node) in all {
        let span = place(stage, Some(node));
        found.push(Seen::of(number, message, change, span));
    }
}

/// The first thing in a list or a table that people can use and that is no entry of it.
fn no_entry(tree: &AccessTree, list: &AccessNode) -> Option<NodeId> {
    let entry = match list.role {
        Role::List => Role::ListItem,
        Role::TabList => Role::Tab,
        Role::Table => Role::TableRow,
        _ => return None,
    };
    list.children.iter().copied().find(|child| {
        let child = tree.get(*child);
        child.is_some_and(|child| child.role != entry && child.actions.has(AccessActions::FOCUS))
    })
}

/// What is written on a control, if its label has none of it.
fn other_words(scene: &Scene, item: &AccessNode) -> Option<String> {
    let is_called = matches!(
        item.role,
        Role::Button | Role::Link | Role::MenuItem | Role::Tab
    );
    // On what opens something is often what was chosen there.
    let is_choice = item.expanded != Tristate::Unset || !item.value.is_empty();
    let name = plain(&words(scene, item.node, PropId::Label));
    if !is_called || is_choice || name.is_empty() {
        return None;
    }
    let layers: Vec<NodeId> = scene.open_layers().collect();
    // Others in it have names of their own.
    let is_own = |node: NodeId| {
        let mut between = around(scene, node).take_while(|outer| *outer != item.node);
        !between.any(|outer| {
            !words(scene, outer, PropId::Label).is_empty()
                || scene.prop(outer, PropId::Hidden) == Value::Bool(true)
        })
    };
    let texts = inside(scene, item.node, &layers).into_iter();
    let texts = texts
        .filter(|node| scene.is_placed(*node) && is_own(*node))
        .map(|node| text(scene, node))
        .filter(|text| text.chars().filter(|c| c.is_alphabetic()).count() >= 2);
    let texts: Vec<String> = texts.collect();
    let length: usize = texts.iter().map(|text| text.chars().count()).sum();
    let is_in = |text: &String| {
        let text = plain(text);
        name.contains(&text) || text.contains(&name)
    };
    if length > LONGEST || texts.iter().any(is_in) {
        return None;
    }
    // What stands beside a field is its name, and on it is what was chosen.
    let mut all = inside(scene, scene.root(), &[]).into_iter();
    let is_beside = all.any(|node| scene.is_placed(node) && plain(&text(scene, node)) == name);
    texts.into_iter().next().filter(|_| !is_beside)
}

/// The words alone, without what is between them.
fn plain(text: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}
