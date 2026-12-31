//! Fields that are marked as wrong while no words say why, for 3.3.1.

use mosaic_abi::{Live, NodeKind, PropId, Role};
use mosaic_base::Span;
use mosaic_interp::data::Data;
use mosaic_scene::{NodeId, Scene, Value};

use super::running::{Seen, place};
use super::views::{Area, around, inside, role, text, words};
use crate::stage::Stage;

/// The outline of a field is this many views around it at most.
const OUTLINE: usize = 3;

/// Words that are this near to a field may be about it, in px.
const NEAR: f32 = 64.0;

/// How the reason why a field is wrong is said.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// Next to it in the color for mistakes.
    Said,
    /// A person may understand some text as the reason: every one near the field, in the color for mistakes, or with its name.
    Unsure,
    Missing,
}

/// Only says what is certain. `settled` are the fields that say what is wrong with them.
pub(super) fn look(
    stage: &mut Stage,
    found: &mut Vec<Seen>,
    settled: &mut Vec<(&'static str, Span)>,
) {
    let Some(Data::Color(danger)) = stage.session().token("color.text_danger") else {
        return;
    };
    for (node, reason) in wrong(stage.session().scene(), danger) {
        if reason == Reason::Said {
            settled.extend(place(stage, Some(node)).map(|span| ("3.3.1", span)));
        }
        if reason != Reason::Missing {
            continue;
        }
        found.push(Seen::of(
            "3.3.1",
            "this field is marked as wrong, and no words say why",
            "Give it an `error`, or show a text below it that is also its `hint`.",
            place(stage, Some(node)),
        ));
    }
}

/// The fields that are marked as wrong.
fn wrong(scene: &Scene, danger: u32) -> Vec<(NodeId, Reason)> {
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
    let is_red = |node: NodeId| scene.prop(node, PropId::Color) == Value::Color(danger);
    let is_said = |node: NodeId| {
        let is_live = |node: NodeId| match scene.prop(node, PropId::Live) {
            Value::Enum(live) => live != Live::Off as u8,
            _ => false,
        };
        is_red(node)
            || around(scene, node).any(|node| {
                is_live(node) || matches!(role(scene, node), Role::Alert | Role::Status)
            })
    };
    let is_any_said = texts.iter().any(|(node, _)| is_said(*node));
    let is_beside = |node: NodeId, outline: NodeId| {
        let areas = scene.rect(node).zip(scene.rect(outline));
        areas.is_some_and(|(at, place)| is_near(&at, &place))
    };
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
        if scene.rect(outline).is_none() {
            return false;
        }
        let may_say_it = |(node, text): &(NodeId, String)| {
            let has_name = !name.is_empty() && text.to_lowercase().contains(&name.to_lowercase());
            *text != name && *node != field && (is_beside(*node, outline) || has_name)
        };
        !texts.iter().any(may_say_it)
    };
    let reason = |of: &(NodeId, NodeId)| {
        let is_reason =
            |(node, text): &&(NodeId, String)| is_red(*node) && text.contains(char::is_alphabetic);
        let mut red = texts.iter().filter(is_reason);
        if red.any(|(node, _)| is_beside(*node, of.1)) {
            Reason::Said
        } else if is_any_said || !has_none(of) {
            Reason::Unsure
        } else {
            Reason::Missing
        }
    };
    marked.iter().map(|of| (of.0, reason(of))).collect()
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
