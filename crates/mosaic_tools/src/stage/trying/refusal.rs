//! Why something can't be done, and what could be done instead.

use mosaic_abi::{EventId, NodeKind, Role};
use mosaic_base::Span;
use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_interp::testing::Item;
use mosaic_interp::tools::{Action, Session, Target};
use mosaic_scene::{NodeId, Place, Point, Scene};

use super::super::tree::{Tree, TreeLine};
use super::changes::called;

/// Views that a message lists, at most.
const MOST: usize = 8;

/// The view that an action is about, if it is about one.
pub(super) fn target_of(action: &Action) -> Option<&Target> {
    match action {
        Action::Click(target)
        | Action::DoubleClick(target)
        | Action::Hover(target)
        | Action::Focus(target)
        | Action::Drag(target, _)
        | Action::Scroll(target, _)
        | Action::Type(Some(target), _) => Some(target),
        _ => None,
    }
}

/// Says why an action can't be done, as far as that is known before. `tree` is what is on the screen.
pub(super) fn before(action: &Action, session: &mut Session, tree: &Tree) -> Option<String> {
    let target = target_of(action)?;
    let found = session.find(target);
    let items = session.items();
    match found[..] {
        [node] => {
            let uses = !matches!(action, Action::Hover(_) | Action::Scroll(..));
            let item = items.iter().find(|item| item.node == node)?;
            if uses && item.disabled {
                return Some(format!("{} is disabled", named(item)));
            }
            let types = matches!(action, Action::Type(..));
            (types && !takes_text(session.scene(), node)).then(|| {
                let fields = items.iter().filter(|item| is_field(item));
                let fields: Vec<_> = fields.take(MOST).map(named).collect();
                let there_is = match fields.is_empty() {
                    true => "There is none".to_owned(),
                    false => format!("There is {}", fields.join(", ")),
                };
                format!("{} is no text field. {there_is}", named(item))
            })
        }
        [] => Some(missing(target, &items, tree)),
        // A text field is found by itself among several views with the same words.
        _ if matches!(action, Action::Type(..)) && fields(&items, &found) == 1 => None,
        _ => Some(several(target, &found, &items, tree)),
    }
}

/// Says which view keeps the mouse from the one that an action is about.
pub(super) fn covered(
    action: &Action,
    session: &mut Session,
    tree: &Tree,
    place: &dyn Fn(Span) -> String,
) -> Option<String> {
    let [node] = session.find(target_of(action)?)[..] else {
        return None;
    };
    let items = session.items();
    let item = items.iter().find(|item| item.node == node)?;
    let scene = session.scene();
    let (at, size) = scene.visible_part(node)?;
    let middle = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
    let mut hit = Some(scene.view_at(middle)?);
    let line = loop {
        let node = hit?;
        if let Some(line) = tree.lines.iter().find(|line| line.view.node == node) {
            break line;
        }
        hit = scene.parent(node);
    };
    if line.view.node == node {
        return None;
    }
    let source = line.source.map(|span| format!(" at {}", place(span)));
    let source = source.unwrap_or_default();
    Some(format!(
        "{} is covered by {}{source}",
        named(item),
        called(&line.view)
    ))
}

/// How many of these views take text.
fn fields(items: &[Item], found: &[NodeId]) -> usize {
    let items = items.iter().filter(|item| found.contains(&item.node));
    items.filter(|item| is_field(item)).count()
}

fn is_field(item: &Item) -> bool {
    matches!(item.role, Role::TextField | Role::SearchField)
}

/// Whether a view is one that takes text, or has one in it.
fn takes_text(scene: &Scene, node: NodeId) -> bool {
    let mut children = scene.children(node).into_iter();
    scene.kind(node) == Some(NodeKind::TextInput) || children.any(|child| takes_text(scene, child))
}

/// How an action names an item: `button "Save"`.
fn named(item: &Item) -> String {
    match item.label.as_str() {
        "" => item.role.name().to_owned(),
        label => format!("{} {}", item.role.name(), Json::from(label)),
    }
}

/// The parts of a target: its role and its words.
fn parts(target: &Target) -> (Option<Role>, &str) {
    match target {
        Target::Role(role, label) => (Some(*role), label),
        Target::Text(text) => (None, text),
        Target::Id(id) => (None, id),
        Target::Nth(target, _) => parts(target),
    }
}

fn missing(target: &Target, items: &[Item], tree: &Tree) -> String {
    let (role, words) = parts(target);
    if let Target::Nth(inner, nth) = target {
        let count = items.iter().filter(|item| fits(inner, item)).count();
        if count > 0 {
            return format!("there is no number {nth}: only {count} views are {inner}");
        }
    }
    let what = match target {
        Target::Role(..) => format!("there is no {target}"),
        Target::Id(id) => format!("nothing has the id `{id}`"),
        _ => format!("nothing is called {target}"),
    };
    if let Some(dialog) = in_front(target, tree) {
        return format!("{target} is behind {dialog}, which has to be closed before");
    }
    let near = near(role, words, target, items, tree);
    match near.is_empty() {
        false => format!("{what}. There is {}", near.join(", ")),
        true if items.is_empty() => format!("{what}. Nothing is on the screen"),
        true => what,
    }
}

fn fits(target: &Target, item: &Item) -> bool {
    match target {
        Target::Role(role, label) => {
            item.role == *role && (label.is_empty() || item.label == *label)
        }
        Target::Text(text) => item.label == *text,
        _ => false,
    }
}

/// What keeps a view from being used, if it is there but behind it.
fn in_front(target: &Target, tree: &Tree) -> Option<String> {
    let is_modal = |line: &&TreeLine| line.view.states.contains(&"modal");
    let modal = tree.lines.iter().rfind(is_modal)?;
    let (role, words) = parts(target);
    let is_it = |line: &TreeLine| {
        let view = &line.view;
        let is_role = role.is_none_or(|role| view.role == role);
        is_role && (view.label == words || view.text == words)
    };
    let is_there = !words.is_empty() && tree.lines.iter().any(is_it);
    is_there.then(|| called(&modal.view))
}

/// What could have been meant, the most likely first.
fn near(
    role: Option<Role>,
    words: &str,
    target: &Target,
    items: &[Item],
    tree: &Tree,
) -> Vec<String> {
    if let Target::Id(id) = target {
        let ids: Vec<&str> = tree.lines.iter().map(|line| &*line.view.id).collect();
        let ids = ids.into_iter().filter(|id| !id.is_empty());
        return match closest(id, ids.clone()) {
            Some(near) => vec![format!("#{near}")],
            None => ids.take(MOST).map(|id| format!("#{id}")).collect(),
        };
    }
    let words = words.to_lowercase();
    let has_words = |item: &&Item| {
        let label = item.label.to_lowercase();
        !words.is_empty() && !label.is_empty() && (label.contains(&words) || words.contains(&label))
    };
    let labels = items.iter().map(|item| item.label.as_str());
    let alike = closest(&words, labels.filter(|label| !label.is_empty()));
    let alike = items
        .iter()
        .filter(|item| Some(item.label.as_str()) == alike);
    let mut found = Vec::new();
    add(&mut found, alike.filter(|item| is_control(item)));
    add(
        &mut found,
        items
            .iter()
            .filter(has_words)
            .filter(|item| is_control(item)),
    );
    add(&mut found, items.iter().filter(has_words));
    if found.is_empty() {
        add(
            &mut found,
            items.iter().filter(|item| Some(item.role) == role),
        );
    }
    if found.is_empty() {
        add(&mut found, items.iter().filter(|item| is_control(item)));
    }
    found
}

/// Whether a click on a view can do something: it takes the focus, or somebody listens.
fn is_used(scene: &Scene, node: NodeId) -> bool {
    let events = [
        EventId::Click,
        EventId::PointerDown,
        EventId::PointerUp,
        EventId::DoubleClick,
    ];
    let mut at = Some(node);
    while let Some(node) = at {
        let is_field = scene.kind(node) == Some(NodeKind::TextInput);
        if is_field || events.iter().any(|event| scene.listens(node, *event)) {
            return true;
        }
        at = scene.parent(node);
    }
    false
}

/// Whether somebody could use it, by its role. What only has such things inside isn't meant.
fn is_control(item: &Item) -> bool {
    use Role::{
        Button, Cell, Checkbox, ComboBox, Link, ListItem, MenuItem, Option, Radio, SearchField,
        Separator, Slider, Stepper, Switch, Tab, TextField, TreeItem,
    };
    let is_plain = matches!(
        item.role,
        Button
            | Cell
            | Checkbox
            | ComboBox
            | Link
            | ListItem
            | MenuItem
            | Option
            | Radio
            | SearchField
            | Slider
            | Stepper
            | Switch
            | Tab
            | TextField
            | TreeItem
    );
    // A separator with a name is one that can be moved.
    is_plain || item.role == Separator && !item.label.is_empty()
}

/// What there is to use, by name.
pub(super) fn usable(items: &[Item]) -> Vec<String> {
    let all = items
        .iter()
        .filter(|item| is_control(item) && !item.label.is_empty());
    let names = all.map(|item| match item.disabled {
        true => format!("{} (disabled)", named(item)),
        false => named(item),
    });
    let mut found: Vec<String> = Vec::new();
    for name in names {
        if !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// Adds the names of items that aren't there yet.
fn add<'a>(found: &mut Vec<String>, items: impl Iterator<Item = &'a Item>) {
    for name in items.map(named) {
        if found.len() < MOST && !found.contains(&name) {
            found.push(name);
        }
    }
}

/// Several views are meant: says how to name each of them.
fn several(target: &Target, found: &[NodeId], items: &[Item], tree: &Tree) -> String {
    let mut out = format!("{} views are {target}. Say which one:", found.len());
    let mut names: Vec<String> = Vec::new();
    add(
        &mut names,
        items.iter().filter(|item| found.contains(&item.node)),
    );
    let more = match found.len().saturating_sub(MOST) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    if names.len() == found.len().min(MOST) {
        // Each is called something else.
        return format!("{out} {}{more}", names.join(", "));
    }
    for (at, node) in found.iter().take(MOST).enumerate() {
        let comma = if at > 0 { "," } else { "" };
        out.push_str(&format!("{comma} {target} {}", at + 1));
        out.push_str(&where_is(*node, tree).unwrap_or_default());
    }
    out + &more
}

/// What tells a view from others with the same name: the words beside it, or its place.
fn where_is(node: NodeId, tree: &Tree) -> Option<String> {
    let lines = &tree.lines;
    let at = lines.iter().position(|line| line.view.node == node)?;
    let own = [&lines[at].view.label, &lines[at].view.text];
    let mut around = at;
    // Out to the first view with other words in it, but not to one that has all of them.
    for _ in 0..3 {
        let depth = lines[around].view.depth;
        let outer = lines[..around]
            .iter()
            .rposition(|line| line.view.depth < depth);
        let Some(outer) = outer else {
            break;
        };
        around = outer;
        let depth = lines[around].view.depth;
        let inside = lines[around + 1..].iter();
        let inside = inside.take_while(|line| line.view.depth > depth);
        let words = inside.map(|line| match line.view.text.is_empty() {
            true => &line.view.label,
            false => &line.view.text,
        });
        let mut words = words.filter(|words| !words.is_empty() && !own.contains(words));
        if let Some(words) = words.next() {
            return Some(format!(" beside {}", Json::from(words.as_str())));
        }
    }
    match lines[at].view.place {
        Place::At(at, _) => Some(format!(" at {},{}", at.x, at.y)),
        _ => None,
    }
}

/// Why something that was done had no effect, if that is plain.
pub(super) fn without_effect(
    action: &Action,
    session: &mut Session,
    tree: &Tree,
) -> Option<String> {
    if let Action::Click(target) | Action::DoubleClick(target) = action {
        let [node] = session.find(target)[..] else {
            return None;
        };
        let is_used = is_used(session.scene(), node);
        return (!is_used).then(|| "neither it nor a view around it handles a click".to_owned());
    }
    let has_focus = session.scene().focused().is_some();
    let listens = |name: &str| {
        let mut events = tree.lines.iter().flat_map(|line| &line.view.events);
        events.any(|event| event.name() == name)
    };
    match action {
        Action::Type(None, _) | Action::Press(_) | Action::Shortcut(_)
            if !has_focus && !listens("key") =>
        {
            Some("nothing has the focus, and nothing listens to keys".to_owned())
        }
        Action::Type(None, _) if !has_focus => {
            Some("nothing has the focus. Name the text field: `type \"Name\" \"Ana\"`".to_owned())
        }
        _ => None,
    }
}
