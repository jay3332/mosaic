//! What is on the screen, for the checks that look at it themselves.

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_scene::{NodeId, Point, Scene, Size, Value};

/// A box in the window, in px.
pub(super) type Area = (Point, Size);

/// A view and all that is in it, in the order of the tree, without some.
pub(super) fn inside(scene: &Scene, from: NodeId, without: &[NodeId]) -> Vec<NodeId> {
    let mut all = Vec::new();
    let mut work = vec![from];
    while let Some(node) = work.pop() {
        if without.contains(&node) {
            continue;
        }
        all.push(node);
        let first = work.len();
        work.extend(scene.children(node));
        work[first..].reverse();
    }
    all
}

/// What is around a view, from the inside to the outside, with itself.
pub(super) fn around(scene: &Scene, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(Some(node), move |node| scene.parent(*node))
}

pub(super) fn role(scene: &Scene, node: NodeId) -> Role {
    match scene.prop(node, PropId::Role) {
        Value::Enum(role) => Role::from_u8(role).unwrap_or(Role::None),
        _ => Role::None,
    }
}

/// A property that is a text, without the space around it.
pub(super) fn words(scene: &Scene, node: NodeId, prop: PropId) -> String {
    match scene.prop(node, prop) {
        Value::Str(text) => text.trim().to_owned(),
        _ => String::new(),
    }
}

/// What a `Text` says, with its spans.
pub(super) fn text(scene: &Scene, node: NodeId) -> String {
    if scene.kind(node) != Some(NodeKind::Text) {
        return String::new();
    }
    let spans = scene.children(node);
    let spans = spans.filter(|child| scene.kind(*child) == Some(NodeKind::Span));
    let spans: String = spans
        .map(|span| words(scene, span, PropId::Text) + " ")
        .collect();
    let all = words(scene, node, PropId::Text) + &spans;
    all.trim().to_owned()
}

/// Whether two boxes have more in common than an edge.
pub(super) fn meet(a: &Area, b: &Area) -> bool {
    const EDGE: f32 = 2.0;
    let common = |a: f32, a_length: f32, b: f32, b_length: f32| {
        (a + a_length).min(b + b_length) - a.max(b) > EDGE
    };
    common(a.0.x, a.1.width, b.0.x, b.1.width) && common(a.0.y, a.1.height, b.0.y, b.1.height)
}

/// Where the texts, pictures and controls are that can be seen of a view, without some of what is in it.
pub(super) fn contents(scene: &Scene, from: NodeId, without: &[NodeId]) -> Vec<Area> {
    let says_something = |node: &NodeId| match scene.kind(*node) {
        Some(NodeKind::Text) => !text(scene, *node).is_empty(),
        Some(NodeKind::TextInput | NodeKind::Image | NodeKind::Icon | NodeKind::Canvas) => true,
        _ => scene.listens(*node, EventId::Click),
    };
    let all = inside(scene, from, without).into_iter();
    all.filter(|node| scene.is_placed(*node))
        .filter(says_something)
        .filter_map(|node| scene.visible_part(node))
        .collect()
}
