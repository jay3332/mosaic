//! What a view means by itself, and what is written in it.

use std::fmt::Write;
use std::rc::Rc;

use mosaic_abi::{EventId, InputKind, Live, NodeKind, PropId, Role, Tristate};

use super::text::shown_text;
use super::{AccessActions, AccessField, AccessRange, AccessRun, text};
use crate::input::keys_on;
use crate::look::{case, whole, yes};
use crate::node::{Content, Node};
use crate::sheet::Group;
use crate::text::string;
use crate::{Scene, Str, Value};

/// What a view that is an item, or could be one, says about itself.
#[derive(Debug)]
pub(super) struct Meaning {
    /// [`Role::None`] if it isn't an item.
    pub role: Role,
    pub label: Str,
    pub value: Str,
    pub hint: Str,
    pub keys: Str,
    pub placeholder: Str,
    pub id: Str,
    pub level: i32,
    pub checked: Tristate,
    pub expanded: Tristate,
    pub selected: bool,
    pub modal: bool,
    pub range: Option<AccessRange>,
    pub field: Option<AccessField>,
    /// What can be done to it while it isn't disabled.
    pub actions: AccessActions,
    /// People use it: a text field, a link, or something that can be pressed.
    pub is_control: bool,
    pub runs: Option<Rc<[AccessRun]>>,
}

impl Default for Meaning {
    fn default() -> Self {
        Self {
            role: Role::None,
            label: Str::default(),
            value: Str::default(),
            hint: Str::default(),
            keys: Str::default(),
            placeholder: Str::default(),
            id: Str::default(),
            level: 0,
            checked: Tristate::Unset,
            expanded: Tristate::Unset,
            selected: false,
            modal: false,
            range: None,
            field: None,
            actions: AccessActions::NONE,
            is_control: false,
            runs: None,
        }
    }
}

/// What most views say.
#[derive(Debug, Clone)]
pub(super) struct Fact {
    /// It and what is in it isn't there for assistive technology.
    pub hidden: bool,
    pub live: Live,
    /// Nothing for views without any meaning.
    pub meaning: Option<Rc<Meaning>>,
}

impl Default for Fact {
    fn default() -> Self {
        Self {
            hidden: false,
            live: Live::Off,
            meaning: None,
        }
    }
}

/// Whether views with this role are called what is written in them.
pub(crate) fn is_named_by_texts(role: Role) -> bool {
    matches!(
        role,
        Role::Text
            | Role::Heading
            | Role::Link
            | Role::Button
            | Role::Checkbox
            | Role::Switch
            | Role::Radio
            | Role::Option
            | Role::Tab
            | Role::MenuItem
            | Role::TreeItem
            | Role::Cell
            | Role::ColumnHeader
    )
}

/// The text of a `Text`, or of the spans in it.
pub(crate) fn paragraph(scene: &Scene, node: &Node) -> Str {
    let own = match &node.content {
        Content::Text(text) => &text.text,
        Content::Span(span) => return span.text.clone(),
        _ => return Str::default(),
    };
    let mut spans =
        node.children
            .for_layout()
            .iter()
            .filter_map(|&ix| match &scene.nodes[ix].content {
                Content::Span(span) => Some(&span.text),
                _ => None,
            });
    let Some(first) = spans.next() else {
        return own.clone();
    };
    let Some(second) = spans.next() else {
        return first.clone();
    };
    let mut all = String::with_capacity(first.len() + second.len());
    all.push_str(first);
    all.push_str(second);
    spans.for_each(|text| all.push_str(text));
    all.into()
}

/// Finds out what a node says about itself.
pub(super) fn fact(scene: &Scene, ix: u32) -> Fact {
    let node = &scene.nodes[ix];
    let mut fact = Fact::default();
    let mut role = Role::None;
    let mut m = Meaning::default();
    let mut value_text = Str::default();
    let mut range = AccessRange::default();
    let (mut input, mut is_link, mut focusable) = (InputKind::Text, false, false);
    let (mut read_only, mut selectable) = (false, false);
    let mut is_grip = false;
    scene.each_value(ix, Group::Meaning, |prop, value| {
        let number = || match value {
            Value::F32(v) if v.is_finite() => *v,
            _ => 0.0,
        };
        match prop {
            PropId::Hidden => fact.hidden = yes(value),
            PropId::Live => fact.live = case(value, Live::from_u8, Live::Off),
            PropId::Role => role = case(value, Role::from_u8, Role::None),
            PropId::Label => m.label = string(value),
            PropId::Hint => m.hint = string(value),
            PropId::CommandKeys => m.keys = keys_on(scene.system, &string(value)).into(),
            PropId::ValueText => value_text = string(value),
            PropId::ValueNow => range.now = number(),
            PropId::ValueMin => range.min = number(),
            PropId::ValueMax => range.max = number(),
            PropId::Level => m.level = whole(value),
            PropId::Checked => m.checked = case(value, Tristate::from_u8, Tristate::Unset),
            PropId::Expanded => m.expanded = case(value, Tristate::from_u8, Tristate::Unset),
            PropId::Selected => m.selected = yes(value),
            PropId::Href => is_link = !string(value).is_empty(),
            PropId::Focusable => focusable = yes(value),
            PropId::Id => m.id = string(value),
            PropId::Input => input = case(value, InputKind::from_u8, InputKind::Text),
            PropId::ReadOnly => read_only = yes(value),
            PropId::Selectable => selectable = yes(value),
            PropId::Grip => is_grip = yes(value),
            _ => {}
        }
    });
    if fact.hidden {
        return fact;
    }
    let is_pressed = node.listens(EventId::Click) || is_link;
    m.is_control = is_pressed || node.kind == NodeKind::TextInput;
    let is_labelled = !m.label.is_empty();
    m.role = match node.kind {
        _ if role != Role::None => role,
        NodeKind::TextInput if input == InputKind::Search => Role::SearchField,
        NodeKind::TextInput => Role::TextField,
        _ if is_link => Role::Link,
        _ if is_pressed => Role::Button,
        NodeKind::Text if m.level != 0 => Role::Heading,
        NodeKind::Text if !paragraph(scene, node).is_empty() => Role::Text,
        NodeKind::Image | NodeKind::Icon | NodeKind::SceneView if is_labelled => Role::Image,
        NodeKind::Text | NodeKind::Span | NodeKind::Image | NodeKind::Icon => Role::None,
        // With an item in it, it becomes a group.
        _ if node.is_boxless() && is_labelled => Role::Image,
        _ if is_labelled => Role::Group,
        _ => Role::None,
    };
    if m.role == Role::None {
        return fact;
    }
    match m.role {
        Role::Alert if fact.live == Live::Off => fact.live = Live::Assertive,
        Role::Status if fact.live == Live::Off => fact.live = Live::Polite,
        _ => {}
    }
    let mut can = |yes: bool, what: AccessActions| {
        if yes {
            m.actions = m.actions.and(what);
        }
    };
    let moves = is_grip || node.carried() != 0;
    can(is_pressed || is_grip, AccessActions::PRESS);
    can(m.is_control || focusable || moves, AccessActions::FOCUS);
    can(moves, AccessActions::MOVE);
    can(node.listens(EventId::Increment), AccessActions::INCREMENT);
    can(node.listens(EventId::Decrement), AccessActions::DECREMENT);
    can(
        node.kind == NodeKind::TextInput && !read_only,
        AccessActions::SET_TEXT,
    );
    // They are 0 for most views, which have no value.
    let has_range = range.now != 0.0 || range.min != range.max;
    m.range = has_range.then_some(range);
    m.value = match &node.content {
        Content::Input(field) => {
            m.placeholder = field.placeholder.clone();
            m.field = Some(AccessField {
                kind: input,
                multiline: field.multiline,
                secure: field.secure,
                read_only,
            });
            shown_text(field)
        }
        _ if value_text.is_empty() && has_range => written(range.now),
        _ => value_text,
    };
    m.modal = node.layer().is_some_and(|layer| layer.modal);
    if node.kind == NodeKind::TextInput || (node.kind == NodeKind::Text && selectable) {
        m.runs = text::runs(scene, ix);
    }
    fact.meaning = Some(Rc::new(m));
    fact
}

/// A number the way people write it, with as many digits as it needs.
fn written(number: f32) -> Str {
    let mut text = String::new();
    // Not "-0".
    let _ = write!(text, "{}", if number == 0.0 { 0.0 } else { number });
    text.into()
}
