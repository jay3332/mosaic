//! How steps are written: as in scenarios, `click button "Pay"`.

use mosaic_abi::{NodeKind, PropId, Role};

use crate::boxes::NodeId;
use crate::exec::Machine;
use crate::math::is_false;
use crate::value::Value;

/// A name that a person would use for a view, as far as it is always the same: `button "Pay"`, `text field`, or its path.
pub(super) fn name_of_node(m: &mut Machine<'_>, node: NodeId) -> String {
    let role = role_of(m, node);
    let role_name = role.map_or("", |role| role.name()).replace('_', " ");
    let label = label_of(m, node);
    match (role_name.is_empty(), label) {
        (false, Some(label)) => format!("{role_name} {label:?}"),
        (true, Some(label)) => format!("{label:?}"),
        (false, None) if !m.scene.nodes[node.0 as usize].path.contains('[') => role_name,
        _ => m.scene.nodes[node.0 as usize].path.to_string(),
    }
}

/// The role that a view has for assistive technology, if it has one.
pub(super) fn role_of(m: &mut Machine<'_>, node: NodeId) -> Option<Role> {
    let settings = m.scene.nodes[node.0 as usize].settings.clone();
    if let Some(own) = settings.get(PropId::Role)
        && settings.is_always_set(PropId::Role)
        && let Value::Cases(cases) = m.settle(&own.value)
        && let [case] = &cases[..]
        && let Some(role) = Role::ALL.get(case.tag as usize)
        && *role != Role::None
    {
        return Some(*role);
    }
    (m.g.node(node).kind == NodeKind::TextInput).then_some(Role::TextField)
}

/// What a view is called: its label, or the texts in it. `None` if that isn't always the same.
fn label_of(m: &mut Machine<'_>, node: NodeId) -> Option<String> {
    let settings = m.scene.nodes[node.0 as usize].settings.clone();
    if let Some(label) = settings.get(PropId::Label) {
        if !settings.is_always_set(PropId::Label) {
            return None;
        }
        let label = m.text(&label.value);
        return label
            .as_const()
            .map(str::to_owned)
            .filter(|l| !l.is_empty());
    }
    let mut words: Vec<String> = Vec::new();
    for index in node.0..m.g.nodes.len() as u32 {
        let inner = NodeId(index);
        let mut around = std::iter::successors(Some(inner), |n| m.g.node(*n).parent);
        let is_inside = around.any(|n| n == node);
        if !is_inside || is_false(&m.g.there(inner)) {
            continue;
        }
        if let Some(text) = &m.scene.nodes[index as usize].text {
            words.push(text.as_const()?.to_owned());
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}
