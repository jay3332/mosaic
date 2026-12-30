//! What assistive technology and the keyboard get: roles, labels, focus.

use mosaic_abi::EventId;
use mosaic_abi::{InputKind, NodeKind, PropId, Role};
use mosaic_solver::Formula;

use crate::boxes::{Child, NodeId};
use crate::exec::Machine;
use crate::math::{is_false, is_true};
use crate::scene::{Foreign, Seen};
use crate::text::Text;
use crate::value::Value;

/// Roles whose label is the text inside, if there is no other.
const NAMED_BY_CONTENT: [Role; 13] = [
    Role::Text,
    Role::Heading,
    Role::Link,
    Role::Button,
    Role::Checkbox,
    Role::Switch,
    Role::Radio,
    Role::Option,
    Role::Tab,
    Role::MenuItem,
    Role::TreeItem,
    Role::Cell,
    Role::ColumnHeader,
];

impl Machine<'_> {
    pub(super) fn seen(&self, id: NodeId) -> &Seen {
        &self.scene.nodes[id.0 as usize]
    }

    /// The roles that a node can have, each with its condition. The last one has none.
    fn roles(&mut self, id: NodeId) -> Vec<(Formula, Option<Role>)> {
        let seen = self.seen(id);
        let settings = seen.settings.clone();
        let clicks = seen.handlers.iter().any(|h| h.0 == EventId::Click);
        let kind = self.g.node(id).kind;
        let mut left = Formula::TRUE;
        let mut all = Vec::new();
        let mut add = |when: Formula, role: Option<Role>| {
            let when = left.clone() & when;
            left = left.clone() & !&when;
            if !is_false(&when) {
                all.push((when, role));
            }
        };
        if let Some(own) = settings.get(PropId::Role) {
            for case in self.cases(&own.value).iter() {
                let role = u8::try_from(case.tag).ok().and_then(Role::from_u8);
                if role.is_some_and(|r| r != Role::None) {
                    add(own.set.clone() & &case.when, role);
                }
            }
        }
        if kind == NodeKind::TextInput {
            let input = self.choice_of(
                &settings,
                PropId::Input,
                InputKind::from_u8,
                InputKind::Text,
            );
            add(
                input.is(|i| *i == InputKind::Search),
                Some(Role::SearchField),
            );
            add(Formula::TRUE, Some(Role::TextField));
            return all;
        }
        add(settings.is_set(PropId::Href), Some(Role::Link));
        add(Formula::from(clicks), Some(Role::Button));
        match kind {
            NodeKind::Text => {
                add(settings.is_set(PropId::Level), Some(Role::Heading));
                let empty = self.is_empty_text(id);
                add(!empty, Some(Role::Text));
            }
            _ => {
                let label = self.string_of(&settings, PropId::Label);
                let named = !self.is_empty(&label);
                let role = match kind {
                    NodeKind::Image | NodeKind::Icon | NodeKind::SceneView => Role::Image,
                    _ => Role::Group,
                };
                add(named, Some(role));
            }
        }
        add(Formula::TRUE, None);
        all
    }

    /// `role`, as an optional.
    pub(super) fn role_of(&mut self, id: NodeId) -> Value {
        if self.seen(id).foreign != Foreign::No {
            self.outside_if(Formula::TRUE, "the role of a view from outside");
            return Value::none();
        }
        let mut result = Value::none();
        for (when, role) in self.roles(id).into_iter().rev() {
            let role = match role {
                Some(role) => Value::some(Value::case(role as u32, Vec::new())),
                None => Value::none(),
            };
            result = self.join(&when, role, result);
        }
        result
    }

    pub(super) fn is_empty(&mut self, text: &Text) -> Formula {
        self.texts.equal(&mut self.g.cx, text, &Text::constant(""))
    }

    /// Whether a `Text` shows nothing.
    fn is_empty_text(&mut self, id: NodeId) -> Formula {
        let text = self.seen(id).text.clone();
        let Some(text) = text else {
            return Formula::TRUE;
        };
        self.is_empty(&text)
    }

    /// `label`
    pub(super) fn label_of(&mut self, id: NodeId) -> Text {
        if self.seen(id).foreign != Foreign::No {
            self.outside_if(Formula::TRUE, "the label of a view from outside");
            return Text::constant("");
        }
        let settings = self.seen(id).settings.clone();
        let own = self.string_of(&settings, PropId::Label);
        let set = settings.is_set(PropId::Label);
        if is_true(&set) {
            return own;
        }
        // A row that can be pressed gets the focus, and then it is read as a whole.
        let clicks = (self.seen(id).handlers.iter()).any(|h| h.0 == EventId::Click);
        let is_pressed = clicks || !is_false(&settings.is_set(PropId::Href));
        let named = self
            .roles(id)
            .into_iter()
            .filter(|(_, role)| {
                role.is_some_and(|r| {
                    NAMED_BY_CONTENT.contains(&r) || r == Role::TableRow && is_pressed
                })
            })
            .map(|(when, _)| when);
        let named = Formula::or(named);
        let content = if is_false(&named) {
            Text::constant("")
        } else {
            self.text_inside(id)
        };
        let derived = Text::either(&named, content, Text::constant(""));
        Text::either(&set, own, derived)
    }

    /// The texts and the labels of pictures in a node, with a space in between.
    fn text_inside(&mut self, id: NodeId) -> Text {
        let mut parts = Vec::new();
        self.words(id, &Formula::TRUE, true, &mut parts);
        // Only those that aren't empty count.
        let mut kept = Vec::new();
        let mut is_exact = true;
        for (when, text) in parts {
            let some = when & !self.is_empty(&text);
            if is_false(&some) {
                continue;
            }
            is_exact &= is_true(&some);
            kept.push((some, text));
        }
        if let [(when, text)] = &kept[..] {
            return Text::either(when, text.clone(), Text::constant(""));
        }
        if is_exact {
            let space = Text::constant(" ");
            let mut all = Vec::new();
            for (i, (_, text)) in kept.into_iter().enumerate() {
                if i > 0 {
                    all.push(space.clone());
                }
                all.push(text);
            }
            return self.one_of_few(Text::joined(all));
        }
        // All that matters about it is whether there is any.
        let some = Formula::or(kept.into_iter().map(|(some, _)| some));
        let text = self
            .texts
            .unknown(&mut self.g.cx, "the text inside of a view");
        let empty = self.is_empty(&text);
        self.g.cx.fact(some.iff(!empty));
        text
    }

    fn words(
        &mut self,
        id: NodeId,
        when: &Formula,
        outermost: bool,
        out: &mut Vec<(Formula, Text)>,
    ) {
        let seen = self.seen(id);
        let settings = seen.settings.clone();
        let (foreign, text) = (seen.foreign, seen.text.clone());
        let mut when = when.clone();
        if !outermost {
            let is_out = self.flag(&settings, PropId::Hidden) | self.flag(&settings, PropId::Inert);
            when = when & !is_out;
        }
        if is_false(&when) {
            return;
        }
        if foreign != Foreign::No {
            let text = self
                .texts
                .unknown(&mut self.g.cx, "text in a view from outside");
            out.push((when, text));
            return;
        }
        match self.g.node(id).kind {
            NodeKind::Text => out.extend(text.map(|text| (when, text))),
            NodeKind::Image | NodeKind::Icon | NodeKind::SceneView => {
                let label = self.string_of(&settings, PropId::Label);
                out.push((when, label));
            }
            _ => {
                for child in self.g.node(id).children.clone() {
                    match child {
                        Child::One(child) => {
                            let there = self.g.node(child).when.clone();
                            self.words(child, &(when.clone() & there), false, out);
                        }
                        Child::Rest(rest) => {
                            let some = self.g.rest(rest).count.ge(1);
                            for (there, like) in self.g.rest(rest).like.clone() {
                                let when = when.clone() & &some & like;
                                self.words(there, &when, false, out);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Whether the keyboard can get to it.
    pub(super) fn is_reachable(&mut self, id: NodeId) -> Formula {
        let is_stop = self.is_stop(id);
        if is_false(&is_stop) {
            return is_stop;
        }
        is_stop & self.is_reachable_in_group(id)
    }

    /// The innermost `focus_group` around a view, which can be the view itself.
    fn group_of(&self, id: NodeId) -> Option<NodeId> {
        let mut at = Some(id);
        while let Some(node) = at {
            if self.seen(node).settings.get(PropId::FocusGroup).is_some() {
                return Some(node);
            }
            at = self.g.node(node).parent;
        }
        None
    }

    /// Whether keys get from the first item of a `focus_group` to a view, if it is in one: Tab only goes to the first one, and in a text field
    /// some arrow keys move the cursor instead.
    fn is_reachable_in_group(&mut self, id: NodeId) -> Formula {
        let Some(group) = self.group_of(id) else {
            return Formula::TRUE;
        };
        let nodes = (0..self.g.nodes.len() as u32).map(NodeId);
        let fields: Vec<_> = nodes
            .clone()
            .filter(|n| self.g.node(*n).kind == NodeKind::TextInput)
            .filter(|n| self.group_of(*n) == Some(group))
            .collect();
        if fields.is_empty() {
            return Formula::TRUE;
        }
        let settings = self.seen(group).settings.clone();
        let own = settings.get(PropId::FocusGroup).expect("it is a group");
        let kind = self.settle(&own.value);
        // `.horizontal` has only the keys that a field takes itself.
        let is_vertical = !self.case_of(&kind, 1).0;
        let mut stuck = Vec::new();
        for field in &fields {
            let settings = self.seen(*field).settings.clone();
            let has_lines = self.flag(&settings, PropId::Multiline);
            stuck.push((*field, self.g.there(*field) & (!&is_vertical | has_lines)));
        }
        if stuck.iter().all(|(_, when)| is_false(when)) {
            return Formula::TRUE;
        }
        // Tab goes to the one that is chosen, if there is one.
        let items: Vec<_> = nodes.filter(|n| self.group_of(*n) == Some(group)).collect();
        let mut is_chosen = false;
        for item in &items {
            let settings = self.seen(*item).settings.clone();
            let is_selected = self.flag(&settings, PropId::Selected);
            let checked = settings.get(PropId::Checked);
            is_chosen |= !is_false(&is_selected) || checked.is_some_and(|own| !is_false(&own.set));
        }
        if is_chosen {
            let why = self.g.cx.note("which item of a focus group Tab goes to");
            return !&own.set | self.g.cx.loose_truth(why);
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut first_is_stuck = Formula::FALSE;
        let mut is_first = Formula::TRUE;
        for item in items {
            let is_it = self.is_stop(item) & self.g.there(item);
            if is_false(&is_it) {
                continue;
            }
            let is_stuck = stuck.iter().find(|(field, _)| *field == item);
            let is_stuck = is_stuck.map_or(Formula::FALSE, |(_, when)| when.clone() & &is_it);
            first_is_stuck = first_is_stuck | (is_first.clone() & &is_stuck);
            if item < id {
                before.push(is_stuck);
                is_first = is_first & !&is_it;
            } else if item > id {
                after.push(is_stuck);
            }
        }
        let forward = !Formula::or(before);
        let backward = !first_is_stuck & !Formula::or(after);
        !&own.set | is_first | forward | backward
    }

    /// Whether the focus can be on it, and Tab stops there if it is in no group.
    fn is_stop(&mut self, id: NodeId) -> Formula {
        let seen = self.seen(id);
        if seen.foreign != Foreign::No {
            self.outside_if(Formula::TRUE, "the focus in a view from outside");
            return Formula::FALSE;
        }
        let (settings, is_off) = (seen.settings.clone(), seen.is_off());
        let takes = self.is_control(id) | self.flag(&settings, PropId::Focusable);
        let index = self.number_of(&settings, PropId::TabIndex, 0.into());
        let in_order = self.g.cx.le(&0.into(), &index);
        takes & !is_off & in_order & !self.is_behind_modal(id)
    }

    /// Whether a modal layer is in front of it.
    fn is_behind_modal(&mut self, id: NodeId) -> Formula {
        let mut around = vec![id];
        while let Some(parent) = self.g.node(around[around.len() - 1]).parent {
            around.push(parent);
        }
        let own_layer = around
            .iter()
            .copied()
            .find(|n| self.g.node(*n).kind == NodeKind::Layer);
        let mut any = Vec::new();
        for index in 0..self.g.nodes.len() as u32 {
            let layer = NodeId(index);
            if self.seen(layer).foreign == Foreign::NotFollowed {
                let why = self
                    .g
                    .cx
                    .note("layers in a component that is too deep inside");
                let modal = self.g.cx.loose_truth(why);
                any.push(self.g.there(layer) & modal);
                continue;
            }
            if self.g.node(layer).kind != NodeKind::Layer || around.contains(&layer) {
                continue;
            }
            let settings = self.seen(layer).settings.clone();
            let modal = self.flag(&settings, PropId::Modal);
            let modal = modal & !self.flag(&settings, PropId::HoverOnly);
            if is_false(&modal) {
                continue;
            }
            let mut blocks = self.g.there(layer) & modal;
            if let Some(own) = own_layer {
                let mut at = layer;
                while at != own
                    && let Some(parent) = self.g.node(at).parent
                {
                    at = parent;
                }
                if at != own {
                    // The one that came last is in front.
                    let why = self.g.cx.note("which of two layers is in front");
                    blocks = blocks & self.g.cx.loose_truth(why);
                }
            }
            any.push(blocks);
        }
        Formula::or(any)
    }
}
