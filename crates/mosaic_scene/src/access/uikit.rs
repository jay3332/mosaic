//! What is different on iPhones and iPads. UIKit has no roles, only a few traits, and AccessKit has one for few of its roles: VoiceOver says nothing
//! about the others, and tests of apps find them as `Other`.

use accesskit::{Node, Role as KitRole};
use mosaic_abi::{EventId, NodeKind, Role, Tristate};

use super::kit::rect;
use super::{AccessActions, AccessNode};
use crate::geometry::When;
use crate::{Rect, Scene};

/// Changes an item so that UIKit gets the most of what it knows words for.
pub(super) fn fit(scene: &Scene, item: &AccessNode, node: &mut Node) {
    let is_pressed = item.actions.has(AccessActions::PRESS);
    match item.role {
        // Whatever is on or off is a switch there. One of several is a button that is selected, as in the segments of the system.
        Role::Radio | Role::Option | Role::TreeItem | Role::MenuItem => {
            if item.checked != Tristate::Unset {
                node.clear_toggled();
                node.set_selected(item.checked == Tristate::On || item.selected);
            }
            // Also while it is disabled, when nothing can be done to it.
            node.set_role(KitRole::Button);
        }
        // As the buttons of the system that open a menu, with what is chosen as their value.
        Role::ComboBox if item.field.is_none() => node.set_role(KitRole::Button),
        Role::ListItem if is_pressed => node.set_role(KitRole::Button),
        // A line that says how things are is a text. That it changes is known from `live`.
        Role::Status | Role::Alert if item.children.is_empty() && !item.label.is_empty() => {
            node.set_role(KitRole::Label);
            // Texts have no name, they are what they say.
            node.clear_label();
            let more = match item.value.is_empty() {
                true => String::new(),
                false => format!(", {}", item.value),
            };
            node.set_value(format!("{}{more}", item.label));
        }
        _ => {}
    }
    if let Some(place) = whole_field(scene, item).or_else(|| out_of_sight(scene, item)) {
        node.set_bounds(rect(&place));
    }
}

/// The box around a text field that gives it the focus when it is pressed. For people that is the field, and not only the line in it.
fn whole_field(scene: &Scene, item: &AccessNode) -> Option<Rect> {
    item.field?;
    let ix = scene.nodes.find(item.node)?;
    let outer = scene.nodes.parent(ix)?;
    let is_around = scene.nodes[outer].listens(EventId::PointerDown)
        && scene
            .access
            .last
            .as_ref()?
            .get(scene.nodes.id(outer))
            .is_none();
    if !is_around || item.bounds.size.width <= 0.0 || item.bounds.size.height <= 0.0 {
        return None;
    }
    let place = scene.geometry().window_rect(outer, When::Now);
    let window = scene.window_size();
    let (left, top) = (place.x.max(0.0), place.y.max(0.0));
    let (right, bottom) = (
        (place.x + place.width).min(window.width),
        (place.y + place.height).min(window.height),
    );
    Some(Rect::new(left, top, right - left, bottom - top))
}

/// Where something is that was scrolled out of sight. UIKit has places outside of the window, too, and takes something without a size for nothing.
/// It is right until the item moves out of sight at another side, which is enough to know where to scroll to.
fn out_of_sight(scene: &Scene, item: &AccessNode) -> Option<Rect> {
    if item.bounds.size.width > 0.0 && item.bounds.size.height > 0.0 {
        return None;
    }
    let ix = scene.nodes.find(item.node)?;
    if scene.nodes[ix].kind == NodeKind::Span || scene.nodes[ix].is_boxless() {
        return None;
    }
    let place = scene.geometry().window_rect(ix, When::Now);
    Some(Rect::new(place.x, place.y, place.width, place.height))
}
