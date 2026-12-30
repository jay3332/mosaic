//! What is said about items by what is around them: names, how many there are, and what the focus is on.

use std::collections::HashSet;

use mosaic_abi::{EventId, NodeKind, Role, Tristate};

use super::walk::{Known, Made, is_shown};
use super::{AccessActions, AccessNode, AccessTree, number_at};
use crate::{NodeId, Scene};

/// Texts with more characters than this don't name what is next to them.
const LONGEST_NAME: usize = 100;

/// Whether an item with this role is one of several next to each other that people choose from or go through.
fn is_counted(role: Role) -> bool {
    matches!(
        role,
        Role::Option
            | Role::ListItem
            | Role::Radio
            | Role::Tab
            | Role::MenuItem
            | Role::TableRow
            | Role::TreeItem
    )
}

/// Says which one of how many each item is. Those with the same role in the same item belong together, except that items
/// of a tree only do with those of the same level, up to the next one of a lower level.
pub(super) fn number(made: &mut Made, places: &[u32]) {
    let Made { items, rows } = made;
    // How many each group has.
    let mut counts: Vec<u32> = Vec::new();
    let mut members: Vec<(usize, usize, u32)> = Vec::new();
    let mut open: Vec<(Role, i32, usize)> = Vec::new();
    // Lists, and the group that they have if it is the only one.
    let mut lists: Vec<(usize, usize)> = Vec::new();
    for (list, item) in items.iter().enumerate() {
        open.clear();
        let first = counts.len();
        for &child in &item.children {
            let Some(at) = number_at(places, child) else {
                continue;
            };
            let (role, level) = (items[at].role, items[at].level);
            if !is_counted(role) {
                continue;
            }
            let level = if role == Role::TreeItem {
                open.retain(|(other, of, _)| *other != role || *of <= level);
                level
            } else {
                0
            };
            let found = open.iter().find(|(r, l, _)| (*r, *l) == (role, level));
            let group = match found {
                Some((.., group)) => *group,
                None => {
                    counts.push(0);
                    open.push((role, level, counts.len() - 1));
                    counts.len() - 1
                }
            };
            counts[group] += 1;
            members.push((at, group, counts[group]));
        }
        if counts.len() == first + 1 {
            lists.push((list, first));
        }
    }
    let own_counts = counts.clone();
    for (at, group, n) in members {
        let own = (n, own_counts[group]);
        // A lazy container knows better.
        let (n, count) = rows[at].map_or(own, |(before, count)| (before + 1, count));
        items[at].position = Some((n, count.max(n)));
        counts[group] = counts[group].max(count).max(n);
    }
    for (list, group) in lists {
        items[list].count = Some(counts[group]);
    }
}

/// Whether a control with this role is lost without a name.
fn needs_name(role: Role) -> bool {
    matches!(
        role,
        Role::TextField
            | Role::SearchField
            | Role::Checkbox
            | Role::Switch
            | Role::Radio
            | Role::RadioGroup
            | Role::Slider
            | Role::Stepper
            | Role::Progress
            | Role::ComboBox
            | Role::ListBox
    )
}

/// Gives controls without a name the one that is written next to them.
pub(super) fn name(scene: &Scene, known: &mut Known, items: &mut [AccessNode], places: &[u32]) {
    for item in items {
        if !item.label.is_empty() || !needs_name(item.role) {
            continue;
        }
        let Some(ix) = scene.nodes.find(item.node) else {
            continue;
        };
        let after = matches!(item.role, Role::Checkbox | Role::Switch | Role::Radio);
        let Some(found) = written_around(scene, known, ix, after) else {
            continue;
        };
        let as_item = |ix: u32| {
            let node: NodeId = scene.nodes.id(ix);
            number_at(places, node).map(|_| node)
        };
        item.labelled_by = as_item(found.name);
        item.label = known.texts(scene, found.name);
        if let Some(more) = found.more
            && item.hint.is_empty()
        {
            item.hint = known.texts(scene, more);
            item.described_by = as_item(more);
        }
    }
}

/// Finds the lists in which several entries can be chosen: one of them says that it isn't chosen but could be, or two are.
///
/// Where only the chosen one says so, as in a list that belongs to a field, choosing another takes its place.
pub(super) fn choices(items: &mut [AccessNode], places: &[u32]) {
    // Lists with an entry that is chosen.
    let mut with_one = HashSet::new();
    for at in 0..items.len() {
        let item = &items[at];
        let is_entry = matches!(item.role, Role::Option | Role::TreeItem | Role::TableRow);
        if !is_entry || item.checked == Tristate::Unset {
            continue;
        }
        let is_chosen = item.checked == Tristate::On;
        let mut outer = item.parent;
        while let Some(place) = outer.and_then(|node| number_at(places, node)) {
            let list = &mut items[place];
            if matches!(list.role, Role::ListBox | Role::Tree | Role::Table) {
                list.several |= !is_chosen || !with_one.insert(place);
                break;
            }
            outer = list.parent;
        }
    }
}

/// Texts that belong to a control.
struct Written {
    name: u32,
    more: Option<u32>,
}

/// Looks for the name of a control next to it: a text right before it, or right after it if `after`, as for checkboxes.
/// Boxes around it that have nothing else to use in them count as the control. A text on the other side then says more
/// about it.
fn written_around(scene: &Scene, known: &mut Known, ix: u32, after: bool) -> Option<Written> {
    let mut at = ix;
    loop {
        if scene.nodes[at].is_layer() {
            return None;
        }
        let parent = scene.nodes.parent(at)?;
        let list = scene.nodes.children(parent);
        let place = list.iter().position(|&child| child == at)?;
        let (before, later) = (&list[..place], &list[place + 1..]);
        let is_alone = !before
            .iter()
            .chain(later)
            .any(|&other| has_control(scene, known, other));
        let is_there = |known: &mut Known, ix: u32| says_something(scene, known, ix);
        let before = before.iter().rev().find(|&&ix| is_there(known, ix));
        // What follows can be the name of the next control.
        let mut later = later.iter().filter(|_| is_alone || after);
        let later = later.find(|&&ix| is_there(known, ix));
        let before = before.and_then(|&ix| only_texts(scene, known, ix));
        let later = later.and_then(|&ix| only_texts(scene, known, ix));
        let (name, more) = if after && later.is_some() {
            (later, before.filter(|_| is_alone))
        } else {
            (before, later.filter(|_| is_alone))
        };
        if let Some((name, second)) = name {
            return Some(Written {
                name,
                more: second.or(more.map(|(first, _)| first)),
            });
        }
        // What is around an item is about something else.
        if !is_alone || known.fact(scene, parent).meaning.is_some() {
            return None;
        }
        at = parent;
    }
}

/// Whether there is anything about a node that can be read or used, also if it is hidden from assistive technology.
fn says_something(scene: &Scene, known: &mut Known, ix: u32) -> bool {
    has(scene, known, ix, &mut |known, ix| {
        scene.nodes[ix].kind == NodeKind::Text && !known.texts(scene, ix).is_empty()
            || known.fact(scene, ix).meaning.is_some()
    })
}

fn has_control(scene: &Scene, known: &mut Known, ix: u32) -> bool {
    has(scene, known, ix, &mut |known, ix| {
        let meaning = &known.fact(scene, ix).meaning;
        meaning
            .as_ref()
            .is_some_and(|m| m.is_control || needs_name(m.role))
    })
}

/// Whether something holds for a node or one in it. Layers are something else.
fn has(
    scene: &Scene,
    known: &mut Known,
    ix: u32,
    test: &mut dyn FnMut(&mut Known, u32) -> bool,
) -> bool {
    let mut work = vec![ix];
    while let Some(at) = work.pop() {
        let node = &scene.nodes[at];
        if node.is_layer() || !is_shown(scene, at) {
            continue;
        }
        if test(known, at) {
            return true;
        }
        if node.kind != NodeKind::Text {
            work.extend(node.children.as_slice());
        }
    }
    false
}

/// The first two texts in a node, if it has nothing else that means something.
fn only_texts(scene: &Scene, known: &mut Known, ix: u32) -> Option<(u32, Option<u32>)> {
    let mut found = (None, None);
    let mut work = vec![ix];
    while let Some(at) = work.pop() {
        let node = &scene.nodes[at];
        if node.is_layer() || !is_shown(scene, at) {
            continue;
        }
        let is_text = node.kind == NodeKind::Text;
        let meaning = known.fact(scene, at).meaning.clone();
        if meaning.is_some_and(|m| m.is_control || (m.role != Role::Text && m.role != Role::Image))
        {
            return None;
        }
        if !is_text {
            work.extend(node.children.as_slice().iter().rev());
            continue;
        }
        if known.texts(scene, at).is_empty() {
            continue;
        }
        match found {
            (None, _) => found.0 = Some(at),
            (_, None) => found.1 = Some(at),
            _ => {}
        }
    }
    // Paragraphs aren't names.
    let name = found.0?;
    (known.texts(scene, name).char_count() <= LONGEST_NAME).then_some((name, found.1))
}

/// Whether people choose something in an item with this role.
fn is_list(role: Role) -> bool {
    matches!(role, Role::ListBox | Role::Menu | Role::Tree | Role::Table)
}

/// Finds the item with the keyboard focus. If keys pressed there choose something in a list elsewhere, as in a field
/// with suggestions, says that.
pub(super) fn focus(scene: &Scene, tree: &mut AccessTree) {
    let Some(focused) = scene.focused().and_then(|id| scene.nodes.find(id)) else {
        return;
    };
    let mut at = Some(focused);
    let item = loop {
        let Some(ix) = at else { return };
        if let Some(place) = number_at(&tree.places, scene.nodes.id(ix)) {
            break place;
        }
        at = scene.nodes.parent(ix);
    };
    tree.focus = tree.items[item].node;
    if tree.items[item].node != scene.nodes.id(focused) {
        return;
    }
    // Who hears of keys pressed there.
    let mut at = Some(focused);
    let owner = loop {
        let Some(ix) = at else { break None };
        let node = &scene.nodes[ix];
        if node.listens(EventId::Key) || is_list(tree.items[item].role) {
            break Some(ix);
        }
        at = match node.is_layer() {
            true => None,
            false => scene.nodes.parent(ix),
        };
    };
    for list in 0..tree.items.len() {
        if !is_list(tree.items[list].role) || !is_for(scene, tree, focused, owner, list) {
            continue;
        }
        let Some(chosen) = chosen(tree, list) else {
            continue;
        };
        let list = tree.items[list].node;
        let item = &mut tree.items[item];
        item.controls = (list != item.node).then_some(list);
        item.active = Some(chosen);
        return;
    }
}

/// Whether keys pressed at `focused`, which `owner` hears of, are likely to choose something in a list: it is `focused`
/// itself, or in a layer at its caret or one that belongs to `owner`, or there is little else in `owner` that they could be
/// for.
fn is_for(scene: &Scene, tree: &AccessTree, focused: u32, owner: Option<u32>, list: usize) -> bool {
    let Some(ix) = scene.nodes.find(tree.items[list].node) else {
        return false;
    };
    let layer = scene.layer_of(ix);
    if layer.and_then(|layer| scene.field_of_layer(layer)) == Some(focused) {
        return true;
    }
    let Some(owner) = owner else { return false };
    if !scene.contains(owner, ix) {
        return false;
    }
    if ix == focused || layer != scene.layer_of(focused) {
        return true;
    }
    let mut others = tree.items.iter().filter(|item| {
        item.actions.has(AccessActions::FOCUS)
            && scene.nodes.find(item.node).is_some_and(|other| {
                other != focused && scene.contains(owner, other) && !scene.contains(ix, other)
            })
    });
    others.clone().count() <= 2 && others.all(|item| item.role == Role::Button)
}

/// The selected item in a list.
fn chosen(tree: &AccessTree, list: usize) -> Option<NodeId> {
    let mut work: Vec<usize> = vec![list];
    while let Some(at) = work.pop() {
        let item = &tree.items[at];
        if at != list && item.selected {
            return Some(item.node);
        }
        let places = item.children.iter().rev();
        work.extend(places.filter_map(|&child| number_at(&tree.places, child)));
    }
    None
}
