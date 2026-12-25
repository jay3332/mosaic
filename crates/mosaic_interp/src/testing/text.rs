//! What a window says: as text, and read aloud.

use mosaic_abi::{NodeKind, PropId, Role, Tristate};
use mosaic_scene::{NodeId, Point, Scene, Size};

use super::tree::{Front, Item, is_shown, items, paragraph, string, typed};

/// All text in a view, or in the window, line by line.
pub(crate) fn text(scene: &Scene, inside: Option<NodeId>) -> String {
    let mut all = String::new();
    let mut last: Option<(Point, Size)> = None;
    let front = Front::of(scene);
    // A view that a test has found is looked at even if something is in front of it.
    let from = (
        inside.unwrap_or(scene.root()),
        inside.is_none() && front.hides_window(),
    );
    let mut work = vec![from];
    while let Some((node, is_behind)) = work.pop() {
        if !is_shown(scene, node) {
            continue;
        }
        let is_behind = if Some(node) == inside {
            is_behind
        } else {
            front.is_behind(scene, node, is_behind)
        };
        let text = match scene.kind(node) {
            Some(NodeKind::Text) => paragraph(scene, node),
            // Only if it is what was asked for: what is inside of a text isn't looked at.
            Some(NodeKind::Span) => return paragraph(scene, node),
            Some(NodeKind::TextInput) => match typed(scene, node) {
                empty if empty.is_empty() => string(scene, node, PropId::Placeholder),
                text => text,
            },
            _ => {
                let from = work.len();
                work.extend(scene.children(node).map(|child| (child, is_behind)));
                work[from..].reverse();
                continue;
            }
        };
        let Some(place) = scene.rect(node).filter(|_| !is_behind && !text.is_empty()) else {
            continue;
        };
        if let Some(last) = last {
            all.push(if are_beside(last, place) { ' ' } else { '\n' });
        }
        all.push_str(&text);
        last = Some(place);
    }
    all
}

/// Whether two boxes are next to each other: they have more than half of the height of the less high one in common.
fn are_beside(a: (Point, Size), b: (Point, Size)) -> bool {
    let common = (a.0.y + a.1.height).min(b.0.y + b.1.height) - a.0.y.max(b.0.y);
    common > a.1.height.min(b.1.height) / 2.0
}

/// What a screen reader says, for each item.
pub(crate) fn spoken(scene: &Scene) -> Vec<String> {
    items(scene).iter().map(spoken_item).collect()
}

fn spoken_item(item: &Item) -> String {
    let role = match item.role {
        Role::Text | Role::Image | Role::Group => String::new(),
        Role::Heading if item.level != 0 => format!("heading level {}", item.level),
        role => role.name().replace('_', " "),
    };
    let when = |is: bool, word: &'static str| if is { word } else { "" };
    let parts = [
        item.label.as_str(),
        &role,
        &item.value,
        match item.checked {
            Tristate::Unset => "",
            Tristate::Off => "not checked",
            Tristate::On => "checked",
            Tristate::Mixed => "partly checked",
        },
        when(item.selected, "selected"),
        match item.expanded {
            Tristate::Unset => "",
            Tristate::Off => "collapsed",
            Tristate::On | Tristate::Mixed => "expanded",
        },
        when(item.disabled, "disabled"),
        &item.hint,
    ];
    let said: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    said.join(", ")
}
