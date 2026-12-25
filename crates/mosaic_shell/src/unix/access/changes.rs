//! Tells assistive programs what changed.

use accesskit::{Live, Role as Is};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef, TreeChangeHandler};

use super::role::{Role, state, states};
use super::{ROOT, filter, name, path, write_reference};
use crate::options::WindowId;
use crate::platform::bus::{Bus, Writer};

const OBJECT: &str = "org.a11y.atspi.Event.Object";
const WINDOW: &str = "org.a11y.atspi.Event.Window";

/// Something about an element that an event carries.
enum Any<'a> {
    Nothing,
    Text(&'a str),
    Number(u32),
    Real(f64),
    Area([i32; 4]),
    Element(&'a str),
}

fn event(
    bus: &mut Bus,
    path: &str,
    interface: &str,
    member: &str,
    detail: &str,
    numbers: (i32, i32),
    any: Any<'_>,
) {
    let own = bus.name.clone();
    bus.signal(path, interface, member, "siiva{sv}", |w: &mut Writer| {
        w.string(detail);
        w.i32(numbers.0);
        w.i32(numbers.1);
        match any {
            Any::Nothing => {
                w.signature("i");
                w.i32(0);
            }
            Any::Text(text) => {
                w.signature("s");
                w.string(text);
            }
            Any::Number(value) => {
                w.signature("u");
                w.u32(value);
            }
            Any::Real(value) => {
                w.signature("d");
                w.f64(value);
            }
            Any::Area(area) => {
                w.signature("(iiii)");
                w.align(8);
                area.into_iter().for_each(|v| w.i32(v));
            }
            Any::Element(path) => {
                w.signature("(so)");
                write_reference(w, &own, path);
            }
        }
        w.array(8, |_| {});
    });
}

/// A window appeared, went, or got or lost the focus.
pub(super) fn window_event(bus: &mut Bus, path: &str, member: &str, name: &str) {
    event(bus, path, WINDOW, member, "", (0, 0), Any::Text(name));
}

/// An element was added at a place, or removed.
pub(super) fn children_changed(bus: &mut Bus, parent: &str, added: Option<i32>, child: &str) {
    let detail = if added.is_some() { "add" } else { "remove" };
    let numbers = (added.unwrap_or(-1), 0);
    event(
        bus,
        parent,
        OBJECT,
        "ChildrenChanged",
        detail,
        numbers,
        Any::Element(child),
    );
}

/// Turns the changes of a tree into events.
pub(super) struct Changes<'a> {
    bus: &'a mut Bus,
    window: WindowId,
    /// As in [`Window::units`](super::Window).
    units: (f32, f32),
    /// Lists whose selection changed, for one event each at the end.
    selections: Vec<String>,
    /// Text fields that were compared already.
    compared: Vec<FullNodeId>,
}

impl<'a> Changes<'a> {
    pub(super) fn new(bus: &'a mut Bus, window: WindowId, units: (f32, f32)) -> Self {
        Self {
            bus,
            window,
            units,
            selections: Vec::new(),
            compared: Vec::new(),
        }
    }

    fn object(
        &mut self,
        node: &NodeRef<'_>,
        member: &str,
        detail: &str,
        numbers: (i32, i32),
        any: Any<'_>,
    ) {
        let path = path(self.window, node);
        event(self.bus, &path, OBJECT, member, detail, numbers, any);
    }

    fn state(&mut self, node: &NodeRef<'_>, state: u32, on: bool) {
        let numbers = (i32::from(on), 0);
        self.object(
            node,
            "StateChanged",
            state::NAMES[state as usize],
            numbers,
            Any::Nothing,
        );
    }

    /// Sends what was collected.
    pub(super) fn finish(self) {
        for path in &self.selections {
            event(
                self.bus,
                path,
                OBJECT,
                "SelectionChanged",
                "",
                (0, 0),
                Any::Nothing,
            );
        }
    }

    /// The window has the keyboard, and in it this element.
    pub(super) fn focused(&mut self, root: &NodeRef<'_>, focus: Option<&NodeRef<'_>>) {
        window_event(self.bus, &path(self.window, root), "Activate", &name(root));
        self.state(root, state::ACTIVE, true);
        if let Some(focus) = focus {
            self.state(focus, state::FOCUSED, true);
            self.caret(focus);
        }
    }

    fn caret(&mut self, node: &NodeRef<'_>) {
        if let Some(caret) = node
            .text_selection_focus()
            .filter(|_| node.supports_text_ranges())
        {
            let offset = caret.to_global_usv_index() as i32;
            self.object(node, "TextCaretMoved", "", (offset, 0), Any::Nothing);
        }
    }

    fn announce(&mut self, node: &NodeRef<'_>, text: &str) {
        let urgency = match node.live() {
            Live::Off => return,
            Live::Polite => 1,
            Live::Assertive => 2,
        };
        if !text.is_empty() {
            self.object(node, "Announcement", "", (urgency, 0), Any::Text(text));
        }
    }

    fn added(&mut self, node: &NodeRef<'_>) {
        self.announce(node, &name(node));
        if node.is_selected() == Some(true) {
            self.selection_of(node);
        }
    }

    fn removed(&mut self, node: &NodeRef<'_>) {
        self.state(node, state::DEFUNCT, true);
    }

    fn selection_of(&mut self, node: &NodeRef<'_>) {
        if node.is_item_like()
            && let Some(list) = node.selection_container(&filter)
        {
            let path = path(self.window, &list);
            if !self.selections.contains(&path) {
                self.selections.push(path);
            }
        }
    }

    fn compare(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        let (before, after) = (states(old, false), states(new, false));
        // The focus has its own event.
        let mut changed = (before ^ after) & !(1 << state::FOCUSED);
        while changed != 0 {
            let state = changed.trailing_zeros();
            changed &= changed - 1;
            self.state(new, state, after & (1 << state) != 0);
        }
        let label = name(new);
        if label != name(old) {
            self.object(
                new,
                "PropertyChange",
                "accessible-name",
                (0, 0),
                Any::Text(&label),
            );
            self.announce(new, &label);
        }
        let description = new.description().unwrap_or_default();
        if description != old.description().unwrap_or_default() {
            let any = Any::Text(&description);
            self.object(new, "PropertyChange", "accessible-description", (0, 0), any);
        }
        let role = Role::of(new);
        if role != Role::of(old) {
            self.object(
                new,
                "PropertyChange",
                "accessible-role",
                (0, 0),
                Any::Number(role as u32),
            );
        }
        if let Some(value) = new.numeric_value()
            && old.numeric_value() != Some(value)
        {
            self.object(
                new,
                "PropertyChange",
                "accessible-value",
                (0, 0),
                Any::Real(value),
            );
        }
        let place = |n: &NodeRef<'_>| n.filtered_parent(&filter).map(|p| p.id());
        if place(old) != place(new) {
            let parent = new
                .filtered_parent(&filter)
                .map_or_else(|| ROOT.into(), |p| path(self.window, &p));
            self.object(
                new,
                "PropertyChange",
                "accessible-parent",
                (0, 0),
                Any::Element(&parent),
            );
        }
        if (old.raw_bounds(), old.direct_transform()) != (new.raw_bounds(), new.direct_transform())
            && let Some(r) = new.bounding_box()
        {
            let (scale, above) = (f64::from(self.units.0), f64::from(self.units.1));
            let area = [r.x0, r.y0 + above * scale, r.width(), r.height()];
            let area = area.map(|v| (v / scale).round() as i32);
            self.object(new, "BoundsChanged", "", (0, 0), Any::Area(area));
        }
        self.compare_children(old, new);
        if old.is_selected() != new.is_selected() {
            self.selection_of(new);
        }
        self.compare_selection(old, new);
    }

    fn compare_children(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        let children = |n: &NodeRef<'_>| {
            n.filtered_children(filter)
                .map(|c| c.id())
                .collect::<Vec<_>>()
        };
        let (before, after) = (children(old), children(new));
        if before == after {
            return;
        }
        let parent = path(self.window, new);
        for child in old
            .filtered_children(filter)
            .filter(|c| !after.contains(&c.id()))
        {
            children_changed(self.bus, &parent, None, &path(self.window, &child));
        }
        for (i, child) in new.filtered_children(filter).enumerate() {
            if !before.contains(&child.id()) {
                children_changed(
                    self.bus,
                    &parent,
                    Some(i as i32),
                    &path(self.window, &child),
                );
            }
        }
    }

    fn compare_selection(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        let (before, after) = (old.raw_text_selection(), new.raw_text_selection());
        if !new.supports_text_ranges() || !new.is_focused() || before == after {
            return;
        }
        let selects = |n: &NodeRef<'_>| {
            n.supports_text_ranges() && n.text_selection().is_some_and(|s| !s.is_degenerate())
        };
        if selects(old) || selects(new) {
            self.object(new, "TextSelectionChanged", "", (0, 0), Any::Nothing);
        }
        if before.map(|s| s.focus) != after.map(|s| s.focus) {
            self.caret(new);
        }
    }

    /// Finds the text that was typed or deleted. The text of a field is in the runs inside it.
    fn compare_text(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        if let Is::TextRun | Is::GenericContainer = new.role() {
            if let (Some(old), Some(new)) =
                (old.filtered_parent(&filter), new.filtered_parent(&filter))
            {
                self.compare_field(&old, &new);
            }
        } else {
            self.compare_field(old, new);
        }
    }

    fn compare_field(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        if !new.supports_text_ranges()
            || !old.supports_text_ranges()
            || self.compared.contains(&new.id())
        {
            return;
        }
        self.compared.push(new.id());
        let (before, after) = (old.document_range().text(), new.document_range().text());
        let (start, removed, inserted) = difference(&before, &after);
        let start = before[..start].chars().count() as i32;
        for (detail, text) in [("delete", removed), ("insert", inserted)] {
            if !text.is_empty() {
                let numbers = (start, text.chars().count() as i32);
                self.object(new, "TextChanged", detail, numbers, Any::Text(text));
            }
        }
    }
}

impl TreeChangeHandler for Changes<'_> {
    fn node_added(&mut self, node: &NodeRef<'_>) {
        if filter(node) == FilterResult::Include {
            self.added(node);
        }
    }

    fn node_updated(&mut self, old: &NodeRef<'_>, new: &NodeRef<'_>) {
        self.compare_text(old, new);
        match (
            filter(old) == FilterResult::Include,
            filter(new) == FilterResult::Include,
        ) {
            (true, true) => self.compare(old, new),
            (false, true) => self.added(new),
            (true, false) => self.removed(old),
            // What is inside may still be there.
            (false, false) => {}
        }
    }

    fn focus_moved(&mut self, old: Option<&NodeRef<'_>>, new: Option<&NodeRef<'_>>) {
        match (old, new) {
            (None, Some(new)) => return self.focused(&new.tree_state.root(), Some(new)),
            (Some(old), None) => {
                let root = old.tree_state.root();
                window_event(
                    self.bus,
                    &path(self.window, &root),
                    "Deactivate",
                    &name(&root),
                );
                self.state(&root, state::ACTIVE, false);
            }
            _ => {}
        }
        if let Some(node) = old {
            self.state(node, state::FOCUSED, false);
        }
        if let Some(node) = new {
            self.state(node, state::FOCUSED, true);
            self.caret(node);
        }
    }

    fn node_removed(&mut self, node: &NodeRef<'_>) {
        if filter(node) == FilterResult::Include {
            self.removed(node);
        }
    }
}

/// Where two texts start to differ, and what is there in each until they are the same again.
fn difference<'a>(before: &'a str, after: &'a str) -> (usize, &'a str, &'a str) {
    let same = |(a, b): &(char, char)| a == b;
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(same)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let (old, new) = (&before[start..], &after[start..]);
    let end: usize = old
        .chars()
        .rev()
        .zip(new.chars().rev())
        .take_while(same)
        .map(|(c, _)| c.len_utf8())
        .sum();
    (start, &old[..old.len() - end], &new[..new.len() - end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differences_between_texts() {
        assert_eq!(difference("hallo", "hello"), (1, "a", "e"));
        assert_eq!(difference("aaa", "aaaa"), (3, "", "a"));
        assert_eq!(difference("aaaa", "aaa"), (3, "a", ""));
        assert_eq!(difference("äö", "äxö"), (2, "", "x"));
        assert_eq!(difference("a", "a"), (1, "", ""));
        assert_eq!(difference("", "ab"), (0, "", "ab"));
    }
}
