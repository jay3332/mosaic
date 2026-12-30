//! Why something can't be done, and what could be done instead.

use mosaic_abi::{EventId, NodeKind, Role};
use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_interp::tools::{Action, Held, Target};
use mosaic_live::{Item, Moment, Refused, View};
use mosaic_scene::Place;

use super::super::tree::{Tree, TreeLine};
use super::changes::called;
use super::{Found, Seen};

/// Views that a message lists, at most.
const MOST: usize = 8;

/// The view that an action is about, if it is about one.
pub(super) fn target_of(action: &Action) -> Option<&Target> {
    match action {
        Action::Click(target)
        | Action::DoubleClick(target)
        | Action::ContextMenu(target)
        | Action::Hover(target)
        | Action::Focus(target)
        | Action::Drag(target, _)
        | Action::Scroll(target, _)
        | Action::Pinch(target, _)
        | Action::Drop(target, _)
        | Action::Type(Some(target), _)
        | Action::Paste(Some(target), _)
        | Action::Select(Some(target), ..) => Some(target),
        _ => None,
    }
}

/// A view as names find it.
#[derive(Clone, Copy)]
struct Named<'a> {
    view: u64,
    item: &'a Item,
}

/// All views that names find, in the order of the window.
fn items(views: &[View]) -> Vec<Named<'_>> {
    let items = views.iter().filter_map(|view| {
        let item = view.item.as_ref()?;
        Some(Named {
            view: view.number,
            item,
        })
    });
    items.collect()
}

/// Says why an action can't be done, as far as that is known before.
pub(super) fn before(action: &Action, found: &Found, seen: &Seen) -> Option<String> {
    let target = target_of(action)?;
    let items = items(&seen.moment.views);
    if let Some(view) = found.the_one() {
        let uses = !matches!(action, Action::Hover(_) | Action::Scroll(..));
        // An id also finds what has no name for people, such as a box.
        let one = items.iter().find(|one| one.view == view);
        let name = one.map_or_else(|| target.to_string(), |one| named(one.item));
        if uses && one.is_some_and(|one| one.item.is_disabled) {
            return Some(format!("{name} is disabled"));
        }
        let types = matches!(action, Action::Type(..) | Action::Select(..));
        return (types && !takes_text(view, &seen.moment)).then(|| {
            let fields = items.iter().filter(|one| is_field(one.item));
            let fields: Vec<_> = fields.take(MOST).map(|one| named(one.item)).collect();
            let there_is = match fields.is_empty() {
                true => "There is none".to_owned(),
                false => format!("There is {}", fields.join(", ")),
            };
            format!("{name} is no text field. {there_is}")
        });
    }
    Some(match &found.all[..] {
        [] => missing(target, found.count, &items, &seen.tree),
        all => several(target, all, &items, &seen.tree),
    })
}

/// Says which view keeps the mouse from the one that an action is about.
pub(super) fn covered(refused: &Refused, view: Option<u64>, seen: &Seen) -> Option<String> {
    let view = view?;
    let items = items(&seen.moment.views);
    let one = items.iter().find(|one| one.view == view)?;
    let line = refused.hit.iter().find_map(|hit| seen.tree.line_of(*hit))?;
    if line.number == view {
        return None;
    }
    let source = line.source.as_ref().map(|place| format!(" at {place}"));
    Some(format!(
        "{} is covered by {}{}",
        named(one.item),
        called(&line.view),
        source.unwrap_or_default()
    ))
}

fn is_field(item: &Item) -> bool {
    matches!(item.role, Role::TextField | Role::SearchField)
}

/// Whether a view is one that takes text, or has one in it, as far as that is known: of a very large window, some views aren't told.
fn takes_text(view: u64, moment: &Moment) -> bool {
    let views = &moment.views;
    let Some(at) = views.iter().position(|one| one.number == view) else {
        return true;
    };
    let depth = views[at].depth;
    let inside = views[at + 1..].iter();
    let mut all = inside.take_while(|view| view.depth > depth);
    let takes = |view: &View| view.kind == NodeKind::TextInput;
    moment.left_out > 0 || takes(&views[at]) || all.any(takes)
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
        Target::View(_) => (None, ""),
    }
}

/// Nothing is meant. `count` is how many there are without the number that the action has after the name.
fn missing(target: &Target, count: usize, items: &[Named<'_>], tree: &Tree) -> String {
    let (role, words) = parts(target);
    if let Target::Nth(inner, nth) = target
        && count > 0
    {
        return format!("there is no number {nth}: only {count} views are {inner}");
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
    items: &[Named<'_>],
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
    let items = || items.iter().map(|one| one.item);
    let words = words.to_lowercase();
    let has_words = |item: &&Item| {
        let label = item.label.to_lowercase();
        !words.is_empty() && !label.is_empty() && (label.contains(&words) || words.contains(&label))
    };
    let labels = items().map(|item| item.label.as_str());
    let alike = closest(&words, labels.filter(|label| !label.is_empty()));
    let alike = items().filter(|item| Some(item.label.as_str()) == alike);
    let mut found = Vec::new();
    add(&mut found, alike.filter(|item| is_control(item)));
    let controls = items().filter(has_words).filter(|item| is_control(item));
    add(&mut found, controls);
    add(&mut found, items().filter(has_words));
    if found.is_empty() {
        add(&mut found, items().filter(|item| Some(item.role) == role));
    }
    if found.is_empty() {
        add(&mut found, items().filter(|item| is_control(item)));
    }
    found
}

/// What says something like a text, the most likely first.
pub(super) fn near_text(text: &str, seen: &Seen) -> Vec<String> {
    let wanted = text.to_lowercase();
    let items = items(&seen.moment.views);
    let labels = items.iter().map(|one| one.item.label.as_str());
    let labels = labels.filter(|label| !label.is_empty());
    let alike = closest(&wanted, labels);
    let is_alike = |item: &&Item| {
        let label = item.label.to_lowercase();
        Some(item.label.as_str()) == alike
            || !label.is_empty() && (label.contains(&wanted) || wanted.contains(&label))
    };
    let mut found = Vec::new();
    add(
        &mut found,
        items.iter().map(|one| one.item).filter(is_alike),
    );
    found
}

/// A view and all that is around it, from the inside out.
pub(super) fn around(views: &[View], at: usize) -> impl Iterator<Item = &View> {
    std::iter::successors(Some(at), |at| {
        let depth = views[*at].depth;
        views[..*at].iter().rposition(|view| view.depth < depth)
    })
    .map(|at| &views[at])
}

/// Whether a press on a view can do something: it takes the focus, or somebody listens to one of the events.
fn is_used(view: u64, events: &[EventId], views: &[View]) -> Option<bool> {
    let at = views.iter().position(|one| one.number == view)?;
    let mut around = around(views, at);
    Some(around.any(|view| {
        view.kind == NodeKind::TextInput || events.iter().any(|event| view.events.contains(event))
    }))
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
pub(super) fn usable(views: &[View]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for Named { item, .. } in items(views) {
        if !is_control(item) || item.label.is_empty() {
            continue;
        }
        let name = match item.is_disabled {
            true => format!("{} (disabled)", named(item)),
            false => named(item),
        };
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
fn several(target: &Target, found: &[u64], items: &[Named<'_>], tree: &Tree) -> String {
    let mut out = format!("{} views are {target}. Say which one:", found.len());
    let mut names: Vec<String> = Vec::new();
    let meant = items.iter().filter(|one| found.contains(&one.view));
    add(&mut names, meant.map(|one| one.item));
    let more = match found.len().saturating_sub(MOST) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    if names.len() == found.len().min(MOST) {
        // Each is called something else.
        return format!("{out} {}{more}", names.join(", "));
    }
    for (at, view) in found.iter().take(MOST).enumerate() {
        let comma = if at > 0 { "," } else { "" };
        out.push_str(&format!("{comma} {target} {}", at + 1));
        out.push_str(&where_is(*view, tree).unwrap_or_default());
    }
    out + &more
}

/// What tells a view from others with the same name: the words beside it, or its place.
fn where_is(view: u64, tree: &Tree) -> Option<String> {
    let lines = &tree.lines;
    let at = lines.iter().position(|line| line.number == view)?;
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

/// Why something that was done with a view had no effect, if that is plain.
pub(super) fn without_effect(action: &Action, view: Option<u64>, seen: &Seen) -> Option<String> {
    let pressed = match action {
        Action::Click(_) | Action::DoubleClick(_) => Some(("a click", EventId::Click)),
        Action::ContextMenu(_) => Some(("`context_menu`", EventId::ContextMenu)),
        _ => None,
    };
    if let Some((what, event)) = pressed {
        let mut events = vec![event, EventId::PointerDown, EventId::PointerUp];
        if event == EventId::Click {
            events.push(EventId::DoubleClick);
        }
        let is_used = is_used(view?, &events, &seen.moment.views)?;
        return (!is_used).then(|| format!("neither it nor a view around it handles {what}"));
    }
    if let Action::Drop(..) = action {
        // A text field takes no more than what is typed or pasted.
        let views = &seen.moment.views;
        let at = views.iter().position(|one| Some(one.number) == view)?;
        let is_used = around(views, at).any(|view| view.events.contains(&EventId::Drop));
        return (!is_used).then(|| "neither it nor a view around it handles `drop`".to_owned());
    }
    let has_focus = !seen.moment.focus.is_empty();
    let listens = |name: &str| {
        let mut events = seen.tree.lines.iter().flat_map(|line| &line.view.events);
        events.any(|event| event.name() == name)
    };
    match action {
        Action::Type(None, _)
        | Action::Press(_)
        | Action::Shortcut(..)
        | Action::Hold(Held::Key(_))
            if !has_focus && !listens("key") =>
        {
            Some("nothing has the focus, and nothing listens to keys".to_owned())
        }
        Action::Paste(..) if !has_focus && !listens("paste") => {
            Some("nothing has the focus, and nothing handles `paste`".to_owned())
        }
        Action::Select(None, ..) if !has_focus => {
            Some("nothing has the focus. Name the text field: `select \"Name\" 0,5`".to_owned())
        }
        Action::Select(..) => Some("only what is selected, for the next action".to_owned()),
        Action::Type(None, _) if !has_focus => {
            Some("nothing has the focus. Name the text field: `type \"Name\" \"Ana\"`".to_owned())
        }
        _ => None,
    }
}
