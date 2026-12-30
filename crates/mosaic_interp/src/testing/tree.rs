//! The accessibility tree, and finding views in it.

use std::fmt::Write;

use mosaic_abi::{EventId, InputKind, Interaction, NodeKind, PropId, Role, Tristate};
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_scene::{NodeId, Point, Scene, Size, Value};

use crate::intrinsics::clusters;
use crate::{Code, Trap};

/// A view as assistive technology sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The view.
    pub node: NodeId,
    /// How many items are around it.
    pub depth: u32,
    /// What it is. [`Role::None`] only for views that aren't items.
    pub role: Role,
    /// Its name.
    pub label: String,
    /// What a control is set to, or the text of a text field.
    pub value: String,
    /// More about it.
    pub hint: String,
    /// Of a heading or an item of a tree, or 0.
    pub level: i32,
    /// Whether a checkbox or switch is on.
    pub checked: Tristate,
    /// Whether it is the chosen one.
    pub selected: bool,
    /// Whether what it opens is open.
    pub expanded: Tristate,
    /// It, or something around it, can't be used.
    pub disabled: bool,
}

/// What holds for the views inside of a view.
#[derive(Clone, Copy, Default)]
struct Around {
    depth: u32,
    /// The label of an item around it has its texts already.
    is_labelled: bool,
    is_behind: bool,
}

/// Which layers are in front of everything that is left out.
pub(super) struct Front {
    /// The modal layer in front, and all that are in front of it. Nothing if no layer is modal.
    layers: Vec<NodeId>,
}

impl Front {
    pub fn of(scene: &Scene) -> Self {
        let mut layers: Vec<NodeId> = scene.open_layers().collect();
        let is_modal = |layer: &NodeId| yes(&scene.prop(*layer, PropId::Modal));
        let from = layers.iter().rposition(is_modal).unwrap_or(layers.len());
        Self {
            layers: layers.split_off(from),
        }
    }

    /// Whether a view is behind a modal layer, given whether the view around it is.
    pub fn is_behind(&self, scene: &Scene, node: NodeId, around: bool) -> bool {
        match scene.kind(node) {
            Some(NodeKind::Layer) if !self.layers.is_empty() => !self.layers.contains(&node),
            _ => around,
        }
    }

    /// The same for the outermost view of the window.
    pub fn hides_window(&self) -> bool {
        !self.layers.is_empty()
    }
}

/// Whether a view and what is in it are part of the tree, as far as itself is concerned.
pub(super) fn is_shown(scene: &Scene, node: NodeId) -> bool {
    let is_out = [PropId::Hidden, PropId::Inert]
        .iter()
        .any(|prop| yes(&scene.prop(node, *prop)));
    !is_out && has_place(scene, node)
}

/// Whether a view is laid out. A `Span` is, though it has no box of its own.
pub(super) fn has_place(scene: &Scene, node: NodeId) -> bool {
    scene.kind(node) == Some(NodeKind::Span) || scene.is_placed(node)
}

/// The box of a view in the window. For a `Span`, only what can be seen is known.
pub(crate) fn place(scene: &Scene, node: NodeId) -> Option<(Point, Size)> {
    match scene.kind(node) {
        Some(NodeKind::Span) => visible_part(scene, node),
        _ => scene.rect(node),
    }
}

/// The part of a view that can be seen. For a `Span` it goes around its letters.
pub(super) fn visible_part(scene: &Scene, node: NodeId) -> Option<(Point, Size)> {
    if scene.kind(node) != Some(NodeKind::Span) {
        return scene.visible_part(node);
    }
    let bounds = scene.access_tree().get(node)?.bounds;
    let is_empty = bounds.size.width <= 0.0 || bounds.size.height <= 0.0;
    (!is_empty).then_some((bounds.origin, bounds.size))
}

pub(super) fn yes(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

pub(super) fn string(scene: &Scene, node: NodeId, prop: PropId) -> String {
    match scene.prop(node, prop) {
        Value::Str(text) => text.as_str().to_owned(),
        _ => String::new(),
    }
}

fn case<T>(scene: &Scene, node: NodeId, prop: PropId, from: fn(u8) -> Option<T>) -> Option<T> {
    match scene.prop(node, prop) {
        Value::Enum(case) => from(case),
        _ => None,
    }
}

/// The text of a `Text`, with the parts in it.
pub(super) fn paragraph(scene: &Scene, node: NodeId) -> String {
    let mut all = string(scene, node, PropId::Text);
    for span in scene.children(node) {
        all.push_str(&paragraph(scene, span));
    }
    all
}

/// The text of a `TextInput` as people see it, without the placeholder.
pub(super) fn typed(scene: &Scene, node: NodeId) -> String {
    let text = string(scene, node, PropId::Value);
    if yes(&scene.prop(node, PropId::Secure)) {
        "•".repeat(clusters(&text).count())
    } else {
        text
    }
}

fn is_control(scene: &Scene, node: NodeId) -> bool {
    scene.kind(node) == Some(NodeKind::TextInput)
        || scene.listens(node, EventId::Click)
        || !string(scene, node, PropId::Href).is_empty()
}

fn wants_keys(scene: &Scene, node: NodeId) -> bool {
    is_control(scene, node)
        || yes(&scene.prop(node, PropId::Focusable))
        || scene.is_moved_by_keys(node)
}

fn role(scene: &Scene, node: NodeId) -> Role {
    let set = case(scene, node, PropId::Role, Role::from_u8);
    if let Some(role) = set.filter(|role| *role != Role::None) {
        return role;
    }
    let is_labelled = || !string(scene, node, PropId::Label).is_empty();
    match scene.kind(node) {
        Some(NodeKind::TextInput) => match case(scene, node, PropId::Input, InputKind::from_u8) {
            Some(InputKind::Search) => Role::SearchField,
            _ => Role::TextField,
        },
        _ if !string(scene, node, PropId::Href).is_empty() => Role::Link,
        _ if scene.listens(node, EventId::Click) => Role::Button,
        Some(NodeKind::Text) if level(scene, node) != 0 => Role::Heading,
        Some(NodeKind::Text) if !paragraph(scene, node).is_empty() => Role::Text,
        Some(NodeKind::Image | NodeKind::Icon) if is_labelled() => Role::Image,
        // A picture, unless something in it can be read by itself.
        Some(kind) if in_space(kind) && is_labelled() => match has_items(scene, node) {
            true => Role::Group,
            false => Role::Image,
        },
        Some(
            NodeKind::Text
            | NodeKind::Span
            | NodeKind::Image
            | NodeKind::Icon
            | NodeKind::SceneView,
        ) => Role::None,
        _ if is_labelled() => Role::Group,
        _ => Role::None,
    }
}

/// Whether it is a scene in space, or something in one without a box of its own.
fn in_space(kind: NodeKind) -> bool {
    kind == NodeKind::SceneView || kind.is_thing() && !kind.is_laid_out_alone()
}

/// Whether something in a view is there for screen readers.
fn has_items(scene: &Scene, node: NodeId) -> bool {
    let is_out =
        |node| yes(&scene.prop(node, PropId::Hidden)) || yes(&scene.prop(node, PropId::Inert));
    let children = scene.children(node);
    children.into_iter().any(|child| {
        !is_out(child) && (role(scene, child) != Role::None || has_items(scene, child))
    })
}

fn level(scene: &Scene, node: NodeId) -> i32 {
    match scene.prop(node, PropId::Level) {
        Value::I32(level) => level,
        _ => 0,
    }
}

/// Whether views with this role are called what is written in them.
fn is_named_by_texts(role: Role) -> bool {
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

/// The texts in a view and the labels of its pictures. What is in a layer that belongs to it, like a tooltip, isn't its name.
fn texts_inside(scene: &Scene, node: NodeId) -> String {
    let mut all: Vec<String> = Vec::new();
    let mut work = vec![node];
    while let Some(at) = work.pop() {
        if at != node && (scene.kind(at) == Some(NodeKind::Layer) || !is_shown(scene, at)) {
            continue;
        }
        match scene.kind(at) {
            Some(NodeKind::Text | NodeKind::Span) => all.push(paragraph(scene, at)),
            Some(NodeKind::Image | NodeKind::Icon | NodeKind::SceneView) => {
                all.push(string(scene, at, PropId::Label));
            }
            _ => {
                let from = work.len();
                work.extend(scene.children(at));
                work[from..].reverse();
            }
        }
    }
    all.retain(|text| !text.is_empty());
    all.join(" ")
}

fn value(scene: &Scene, node: NodeId) -> String {
    if scene.kind(node) == Some(NodeKind::TextInput) {
        return typed(scene, node);
    }
    let text = string(scene, node, PropId::ValueText);
    let [now, least, greatest] =
        [PropId::ValueNow, PropId::ValueMin, PropId::ValueMax].map(|prop| {
            match scene.prop(node, prop) {
                Value::F32(number) => number,
                _ => 0.0,
            }
        });
    // All of them are 0 for most views, which have no value.
    if !text.is_empty() || now == 0.0 && least == greatest {
        return text;
    }
    // The shortest number that is the same with 32 bits.
    now.to_string().parse().map_or(text, float_to_string)
}

/// A view as assistive technology would see it, also if it isn't an item.
pub(crate) fn describe(scene: &Scene, node: NodeId) -> Item {
    let role = role(scene, node);
    let mut label = string(scene, node, PropId::Label);
    // A row that can be pressed gets the focus, and then it is read as a whole. What is in it stays there, too.
    let is_pressed_row = role == Role::TableRow && is_control(scene, node);
    if label.is_empty() && (is_named_by_texts(role) || is_pressed_row) {
        label = texts_inside(scene, node);
    }
    Item {
        node,
        depth: 0,
        role,
        label,
        value: value(scene, node),
        hint: string(scene, node, PropId::Hint),
        level: level(scene, node),
        checked: tristate(scene, node, PropId::Checked),
        selected: yes(&scene.prop(node, PropId::Selected)),
        expanded: tristate(scene, node, PropId::Expanded),
        disabled: scene.is(node, Interaction::Disabled),
    }
}

fn tristate(scene: &Scene, node: NodeId, prop: PropId) -> Tristate {
    case(scene, node, prop, Tristate::from_u8).unwrap_or(Tristate::Unset)
}

/// The accessibility tree of a window: every item, each before those inside of it.
pub fn items(scene: &Scene) -> Vec<Item> {
    let front = Front::of(scene);
    let mut all = Vec::new();
    let mut work = vec![(
        scene.root(),
        Around {
            is_behind: front.hides_window(),
            ..Around::default()
        },
    )];
    while let Some((node, mut around)) = work.pop() {
        if !is_shown(scene, node) {
            continue;
        }
        around.is_behind = front.is_behind(scene, node, around.is_behind);
        // A layer only belongs to the view around it. Its content is something else.
        around.is_labelled &= scene.kind(node) != Some(NodeKind::Layer);
        if !around.is_behind && (!around.is_labelled || wants_keys(scene, node)) {
            let mut item = describe(scene, node);
            if item.role != Role::None {
                item.depth = around.depth;
                around.depth += 1;
                around.is_labelled |=
                    is_named_by_texts(item.role) && string(scene, node, PropId::Label).is_empty();
                all.push(item);
            }
        }
        let from = work.len();
        work.extend(scene.children(node).map(|child| (child, around)));
        work[from..].reverse();
    }
    all
}

/// The items that are inside of a view, without itself. The outermost have the depth 0.
fn items_in(scene: &Scene, view: NodeId) -> Vec<Item> {
    let mut all = items(scene);
    all.retain(|item| {
        let mut around = scene.parent(item.node);
        while around.is_some_and(|node| node != view) {
            around = around.and_then(|node| scene.parent(node));
        }
        around.is_some()
    });
    let least = all.iter().map(|item| item.depth).min().unwrap_or(0);
    all.iter_mut().for_each(|item| item.depth -= least);
    all
}

/// The items on the screen, or inside of a view.
fn items_of(scene: &Scene, view: Option<NodeId>) -> Vec<Item> {
    view.map_or_else(|| items(scene), |view| items_in(scene, view))
}

/// Every item with a role, on the screen or inside of a view.
pub(crate) fn find_all(scene: &Scene, view: Option<NodeId>, role: Role) -> Vec<NodeId> {
    let items = items_of(scene, view).into_iter();
    let of_role = items.filter(|item| item.role == role);
    of_role.map(|item| item.node).collect()
}

/// Every item with a role and, unless that is empty, a label, on the screen or inside of a view.
pub(crate) fn find(scene: &Scene, view: Option<NodeId>, role: Role, label: &str) -> Found {
    let items = items_of(scene, view);
    let fits = |item: &&Item| item.role == role && (label.is_empty() || item.label == label);
    let found = items.iter().filter(fits).map(|item| item.node).collect();
    let view = view.map(|view| name(&describe(scene, view)));
    Found {
        found,
        items,
        view,
        label: label.to_owned(),
    }
}

/// What a search gave.
pub(crate) struct Found {
    pub found: Vec<NodeId>,
    items: Vec<Item>,
    /// What was looked in, if it isn't the screen.
    view: Option<String>,
    /// The label that was looked for, or nothing.
    label: String,
}

impl Found {
    /// The one view that there has to be. `what` says what it should be.
    pub fn only(&self, what: &str) -> Result<NodeId, Trap> {
        if let [node] = self.found[..] {
            return Ok(node);
        }
        let view = self.view.as_deref();
        // Somebody who knows what is written on a view easily takes another role for it: a `SearchField` isn't a `.text_field`.
        let mut others = self.items.iter().filter(|item| {
            self.found.is_empty() && !self.label.is_empty() && item.label == self.label
        });
        let hint = others.next().map_or_else(String::new, |other| {
            let role = match other.role {
                Role::None => "none",
                role => role.name(),
            };
            format!(", but a view with this label and the role `{role}`")
        });
        Err(not_one(what, self.found.len(), &self.items, view, &hint))
    }
}

/// The view with an `id`.
pub(crate) fn by_id(scene: &Scene, id: &str) -> Result<NodeId, Trap> {
    let mut found = Vec::new();
    let mut work = vec![scene.root()];
    while let Some(node) = work.pop() {
        if string(scene, node, PropId::Id) == id {
            found.push(node);
        }
        work.extend(scene.children(node));
    }
    match found[..] {
        [node] => Ok(node),
        _ => Err(not_one(
            &format!("view with the id {id:?}"),
            found.len(),
            &items(scene),
            None,
            "",
        )),
    }
}

/// The one view that was found, as [`Found::only`] has it.
pub(crate) fn only(scene: &Scene, found: Vec<NodeId>, what: &str) -> Result<NodeId, Trap> {
    let items = items(scene);
    Found {
        found,
        items,
        view: None,
        label: String::new(),
    }
    .only(what)
}

/// Most views that a message lists.
const MOST_LISTED: usize = 100;

/// What a message calls a view: `button "Save"`.
pub(crate) fn name_of(scene: &Scene, view: NodeId) -> String {
    name(&describe(scene, view))
}

/// What a message calls an item.
fn name(item: &Item) -> String {
    let role = match item.role {
        Role::None => "view",
        role => role.name(),
    };
    if item.label.is_empty() {
        role.to_owned()
    } else {
        format!("{role} {:?}", item.label)
    }
}

/// `hint` is what is there instead.
fn not_one(what: &str, count: usize, items: &[Item], view: Option<&str>, hint: &str) -> Trap {
    let mut message = match count {
        0 => format!("there is no {what}"),
        _ => format!("there are {count} views where one {what} is meant"),
    };
    if let Some(view) = view {
        let _ = write!(message, " in this {view}");
    }
    message.push_str(hint);
    message.push_str(match (items.is_empty(), view) {
        (true, None) => ". Nothing is on the screen",
        (true, Some(_)) => ". Nothing is in it",
        (false, None) => ". On the screen are:",
        (false, Some(_)) => ". In it are:",
    });
    for item in items.iter().take(MOST_LISTED) {
        let indent = item.depth as usize * 2 + 2;
        let _ = write!(message, "\n{:indent$}{}", "", name(item));
    }
    if items.len() > MOST_LISTED {
        let _ = write!(message, "\n  and {} more", items.len() - MOST_LISTED);
    }
    Trap::new(Code::TestNotFound, message)
}

/// Whether a view is still in the window.
pub(crate) fn is_there(scene: &Scene, node: NodeId) -> bool {
    let mut at = node;
    while let Some(parent) = scene.parent(at) {
        at = parent;
    }
    at == scene.root()
}

/// Whether a view can have the focus.
pub(crate) fn can_focus(scene: &Scene, node: NodeId) -> bool {
    if !wants_keys(scene, node) || scene.is(node, Interaction::Disabled) || !has_place(scene, node)
    {
        return false;
    }
    let front = Front::of(scene);
    let mut at = node;
    loop {
        if scene.kind(at) == Some(NodeKind::Layer) {
            return !front.is_behind(scene, at, false);
        }
        match scene.parent(at) {
            Some(parent) => at = parent,
            None => return !front.hides_window(),
        }
    }
}
