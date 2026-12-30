//! What people scroll sideways and can't tell what it is, for 4.1.2. On pages, such a view is a stop for Tab as long as there is more in it than can be seen,
//! and nothing in it has the focus. Then a screen reader says its name.

use mosaic_abi::{Axis, NodeKind, PropId, Role};
use mosaic_scene::{NodeId, Scene, Value};

use super::running::{Seen, place};
use super::views::{around, inside, role, words};
use crate::stage::Stage;

/// Less than this can be from rounding, in px.
const EDGE: f32 = 1.0;

pub(super) fn look(stage: &mut Stage, found: &mut Vec<Seen>) {
    let nodes = without_name(stage.session().scene());
    for node in nodes {
        found.push(Seen::of(
            "4.1.2",
            "Tab goes to this to scroll it sideways, and it has no name",
            "Say what it is with `label`.",
            place(stage, Some(node)),
        ));
    }
}

fn without_name(scene: &Scene) -> Vec<NodeId> {
    let is_sideways = |node: NodeId| {
        scene.kind(node) == Some(NodeKind::Scroll)
            && scene.prop(node, PropId::Axis) == Value::Enum(Axis::Horizontal as u8)
            && scene.prop(node, PropId::Focusable) != Value::Bool(false)
            && (scene.scroll_state(node))
                .is_some_and(|(_, seen, all)| all.width > seen.width + EDGE)
    };
    let all = inside(scene, scene.root(), &[]).into_iter();
    let mut nodes: Vec<NodeId> = all
        .filter(|node| scene.is_placed(*node) && is_sideways(*node))
        .filter(|node| !is_named(scene, *node) && !is_hidden(scene, *node))
        .collect();
    if !nodes.is_empty() {
        let stops = scene.tab_stops();
        let has_stop = |node: NodeId| {
            let mut stops = stops.iter();
            stops.any(|stop| around(scene, *stop).any(|outer| outer == node))
        };
        nodes.retain(|node| !has_stop(*node));
    }
    nodes
}

fn is_hidden(scene: &Scene, node: NodeId) -> bool {
    around(scene, node).any(|node| scene.prop(node, PropId::Hidden) == Value::Bool(true))
}

/// Whether it has a name of its own, that of the only thing in it, such as a table, or that of the table whose rows are in it. Between a list and its
/// entries there is no place for one.
fn is_named(scene: &Scene, node: NodeId) -> bool {
    let has_label = |node| !words(scene, node, PropId::Label).is_empty();
    let mut outer = around(scene, node).skip(1);
    let nearest = outer.find(|outer| role(scene, *outer) != Role::None);
    let is_a_part = |outer: NodeId| match role(scene, outer) {
        Role::Table => has_label(outer),
        role => has_entries(role),
    };
    if nearest.is_some_and(is_a_part) {
        return true;
    }
    let mut at = node;
    loop {
        if has_label(at) {
            return true;
        }
        let mut children = scene.children(at);
        match (children.next(), children.next()) {
            (Some(only), None) => at = only,
            _ => return false,
        }
    }
}

const fn has_entries(role: Role) -> bool {
    matches!(
        role,
        Role::TableRow
            | Role::List
            | Role::ListBox
            | Role::Tree
            | Role::Menu
            | Role::MenuBar
            | Role::TabList
    )
}
