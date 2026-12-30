//! Fields that are marked as wrong while no words say why, for 3.3.1.

use mosaic_abi::{Live, NodeKind, PropId, Role};
use mosaic_interp::data::Data;
use mosaic_scene::{NodeId, Scene, Value};

use super::running::{Seen, place};
use super::views::{Area, around, inside, role, text, words};
use crate::stage::Stage;

/// The outline of a field is this many views around it at most.
const OUTLINE: usize = 3;

/// Words that are this near to a field may be about it, in px.
const NEAR: f32 = 64.0;

/// Only says what is certain: a person may understand every text near a field, in the color for mistakes, or with the name of the field as
/// the reason.
pub(super) fn look(stage: &mut Stage, found: &mut Vec<Seen>) {
    let Some(Data::Color(danger)) = stage.session().token("color.text_danger") else {
        return;
    };
    let nodes = without_words(stage.session().scene(), danger);
    for node in nodes {
        found.push(Seen {
            of: Some("3.3.1"),
            message: "this field is marked as wrong, and no words say why. Give it an `error`, or show a text below it that is also its `hint`"
                .to_owned(),
            span: place(stage, Some(node)),
        });
    }
}

fn without_words(scene: &Scene, danger: u32) -> Vec<NodeId> {
    let all = inside(scene, scene.root(), &[]);
    let all: Vec<NodeId> = all
        .into_iter()
        .filter(|node| scene.is_placed(*node))
        .collect();
    let is_field = |node: &NodeId| {
        scene.kind(*node) == Some(NodeKind::TextInput)
            || matches!(
                role(scene, *node),
                Role::TextField | Role::SearchField | Role::ComboBox
            )
    };
    let fields: Vec<NodeId> = all.iter().copied().filter(is_field).collect();
    let has = |outer: NodeId, inner: NodeId| around(scene, inner).any(|at| at == outer);
    let marked = fields.iter().filter_map(|&field| {
        // What has another field in it isn't the outline of this one.
        let has_another = |outer: &NodeId| {
            let mut others = fields.iter().copied();
            others.any(|other| has(*outer, other) && !has(field, other) && !has(other, field))
        };
        let outline = around(scene, field)
            .take(OUTLINE + 1)
            .take_while(|outer| !has_another(outer))
            .find(|outer| has_outline(scene, *outer, danger))?;
        Some((field, outline))
    });
    let mut marked: Vec<(NodeId, NodeId)> = marked.collect();
    // A box with a role and the `TextInput` in it are one field.
    marked.dedup_by_key(|(_, outline)| *outline);
    if marked.is_empty() {
        return Vec::new();
    }
    let texts: Vec<(NodeId, String)> = all
        .iter()
        .map(|node| (*node, text(scene, *node)))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    let is_said = |node: NodeId| {
        let is_live = |node: NodeId| match scene.prop(node, PropId::Live) {
            Value::Enum(live) => live != Live::Off as u8,
            _ => false,
        };
        scene.prop(node, PropId::Color) == Value::Color(danger)
            || around(scene, node).any(|node| {
                is_live(node) || matches!(role(scene, node), Role::Alert | Role::Status)
            })
    };
    if texts.iter().any(|(node, _)| is_said(*node)) {
        return Vec::new();
    }
    let has_none = |&(field, outline): &(NodeId, NodeId)| {
        let parts = inside(scene, outline, &[]);
        if parts
            .iter()
            .any(|part| !words(scene, *part, PropId::Hint).is_empty())
        {
            return false;
        }
        let name = parts
            .iter()
            .map(|part| words(scene, *part, PropId::Label))
            .find(|label| !label.is_empty())
            .unwrap_or_default();
        let Some(place) = scene.rect(outline) else {
            return false;
        };
        let may_say_it = |(node, text): &(NodeId, String)| {
            let is_beside = || scene.rect(*node).is_some_and(|at| is_near(&at, &place));
            let has_name = !name.is_empty() && text.to_lowercase().contains(&name.to_lowercase());
            *text != name && *node != field && (is_beside() || has_name)
        };
        !texts.iter().any(may_say_it)
    };
    marked.retain(has_none);
    marked.into_iter().map(|(field, _)| field).collect()
}

/// Whether a view has a border or an edge in a color.
fn has_outline(scene: &Scene, node: NodeId, color: u32) -> bool {
    use PropId as P;
    let edges = [
        (P::BorderTop, P::BorderTopColor),
        (P::BorderEnd, P::BorderEndColor),
        (P::BorderBottom, P::BorderBottomColor),
        (P::BorderStart, P::BorderStartColor),
    ];
    edges.into_iter().any(|(width, edge)| {
        let is_there = matches!(scene.prop(node, width), Value::F32(width) if width > 0.0);
        is_there && scene.prop(node, edge) == Value::Color(color)
    })
}

fn is_near(a: &Area, b: &Area) -> bool {
    let apart = |a: f32, a_length: f32, b: f32, b_length: f32| {
        a.max(b) - (a + a_length).min(b + b_length) < NEAR
    };
    apart(a.0.x, a.1.width, b.0.x, b.1.width) && apart(a.0.y, a.1.height, b.0.y, b.1.height)
}
