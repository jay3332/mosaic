//! What is different between two trees of the same window.

use std::collections::{HashMap, HashSet};

use mosaic_abi::Role;
use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_scene::{Line, NodeId, Place, Point, Size};

use super::super::tree::{Tree, TreeLine};

/// States that say nothing about a view by itself: where the mouse is, and what a dialog does to everything behind it. The focus is told
/// once for the window, and not at two views.
const PASSING: [&str; 4] = ["hovered", "pressed", "behind", "focused"];

/// What happened to the views of a window, in the order of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// Views that are new, gone, or have other words, values or states.
    pub views: Vec<ViewChange>,
    /// Views that only have another place or size, without those that moved together with the view around them.
    pub moved: Vec<Moved>,
}

/// What happened to one view.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewChange {
    /// It wasn't there before, with what is inside. If it is a container that says nothing, only that is here: one view or several.
    New(Tree),
    /// It isn't there any more.
    Gone {
        /// What it was: `button "Save"`.
        name: String,
        /// How many views were inside of it.
        inside: usize,
    },
    /// It says something else.
    Other {
        /// What it was before: `Text "0 items"`.
        name: String,
        /// The view as it is now.
        view: Box<TreeLine>,
        /// What is different about it.
        parts: Vec<Part>,
    },
}

/// Something about a view that is different.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// `text`, `value`, `states`, …
    pub name: &'static str,
    /// What it was.
    pub from: String,
    /// What it is.
    pub to: String,
}

/// A view that has another place or size.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    /// `button "Save"`
    pub name: String,
    /// Its place and size before.
    pub from: (Point, Size),
    /// Its place and size now.
    pub to: (Point, Size),
}

impl Changes {
    /// Compares two trees that have a line for every view.
    pub fn between(before: &Tree, after: &Tree) -> Self {
        let old: HashMap<NodeId, usize> = numbers(before);
        let new: HashMap<NodeId, usize> = numbers(after);
        let mut changes = Self::default();
        let mut at = 0;
        // Of the views around the next one: its depth, how far it moved, and whether it was scrolled.
        let mut around: Vec<(usize, Point, bool)> = Vec::new();
        let mut told = HashSet::new();
        // What is gone is told where it was: before the first view that comes after it and is still there.
        let gone = |from: usize, changes: &mut Self, told: &mut HashSet<usize>| {
            let mut first = from;
            while first > 0 && !new.contains_key(&before.lines[first - 1].view.node) {
                first -= 1;
            }
            let mut at = first;
            while at < from {
                let end = end(&before.lines, at);
                let is_hidden = before.lines[at].view.states.contains(&"hidden");
                let stays = is_said(&before.lines, at, |node| {
                    Some(&after.lines[*new.get(&node)?].view)
                });
                if told.insert(at) && !is_hidden && !stays {
                    let view = &before.lines[at].view;
                    let inside = before.lines[at + 1..end].iter();
                    let inside = inside.filter(|line| !new.contains_key(&line.view.node));
                    changes.views.push(ViewChange::Gone {
                        name: called(view),
                        inside: inside.count(),
                    });
                }
                at = end;
            }
        };
        while let Some(line) = after.lines.get(at) {
            let view = &line.view;
            while around
                .last()
                .is_some_and(|(depth, ..)| *depth >= view.depth)
            {
                around.pop();
            }
            let Some(was) = old.get(&view.node).copied() else {
                let end = end(&after.lines, at);
                let mut part = Tree::part(&after.lines[at..end]);
                for line in &mut part.lines {
                    let states = &mut line.view.states;
                    states.retain(|state| !matches!(*state, "hovered" | "pressed"));
                }
                let was_there = is_said(&after.lines, at, |node| {
                    Some(&before.lines[*old.get(&node)?].view)
                });
                if !part.lines.is_empty() && !was_there {
                    changes.views.push(ViewChange::New(part));
                }
                at = end;
                continue;
            };
            gone(was, &mut changes, &mut told);
            let was = &before.lines[was].view;
            let parts = parts(was, view);
            let is_scrolled = was.scroll.map(|s| s.at) != view.scroll.map(|s| s.at);
            if !parts.is_empty() {
                changes.views.push(ViewChange::Other {
                    name: called(was),
                    view: Box::new(line.clone()),
                    parts,
                });
            }
            let mut by = Point::new(0.0, 0.0);
            if let (Place::At(from, small), Place::At(to, large)) = (was.place, view.place) {
                by = Point::new(to.x - from.x, to.y - from.y);
                let (_, with, scrolled) = around.last().copied().unwrap_or_default();
                let off = (by.x - with.x).abs().max((by.y - with.y).abs());
                // Places are whole numbers here, so there can be a difference of one.
                if off > 1.0 && !scrolled && from != to || small != large {
                    changes.moved.push(Moved {
                        name: called(view),
                        from: (from, small),
                        to: (to, large),
                    });
                }
            }
            around.push((view.depth, by, is_scrolled));
            at += 1;
        }
        gone(before.lines.len(), &mut changes, &mut told);
        changes
    }

    /// Forgets that these views were scrolled, which happens to show the view that an action is about.
    pub(super) fn without_scrolls(&mut self, of: &[NodeId]) {
        self.views.retain_mut(|change| match change {
            ViewChange::Other { view, parts, .. } if of.contains(&view.view.node) => {
                parts.retain(|part| part.name != "scrolled");
                !parts.is_empty()
            }
            _ => true,
        });
    }

    /// Whether everything is as it was.
    pub fn is_empty(&self) -> bool {
        self.views.is_empty() && self.moved.is_empty()
    }

    /// For programs.
    pub fn json(&self, sources: &SourceMap) -> Json {
        let views = self.views.iter().map(|change| match change {
            ViewChange::New(tree) => obj! { "new" => tree.json(sources) },
            ViewChange::Gone { name, inside } => {
                obj! { "gone" => name.as_str(), "inside" => *inside as u32 }
            }
            ViewChange::Other { name, view, parts } => {
                let parts = parts.iter().map(|part| {
                    let value = obj! { "from" => part.from.as_str(), "to" => part.to.as_str() };
                    (part.name.to_owned(), value)
                });
                let mut fields = vec![
                    ("changed".to_owned(), Json::from(name.as_str())),
                    ("parts".to_owned(), Json::Obj(parts.collect())),
                ];
                let place = view.source.map(|span| sources.locate(span));
                fields.extend(place.map(|place| ("source".to_owned(), place.into())));
                Json::Obj(fields)
            }
        });
        Json::Arr(views.collect())
    }
}

/// Where each view is in a tree.
fn numbers(tree: &Tree) -> HashMap<NodeId, usize> {
    let lines = tree.lines.iter().enumerate();
    lines.map(|(at, line)| (line.view.node, at)).collect()
}

/// Where the views inside of one end.
fn end(lines: &[TreeLine], at: usize) -> usize {
    let depth = lines[at].view.depth;
    let inside = lines[at + 1..].iter();
    at + 1 + inside.take_while(|line| line.view.depth > depth).count()
}

/// Whether something is only a text that the view around it says itself at the other moment: then nobody sees a difference.
fn is_said<'a>(lines: &[TreeLine], at: usize, other: impl Fn(NodeId) -> Option<&'a Line>) -> bool {
    let view = &lines[at].view;
    let around = lines[..at]
        .iter()
        .rfind(|line| line.view.depth < view.depth);
    let Some(around) = around.and_then(|line| other(line.view.node)) else {
        return false;
    };
    let is_text = view.role == Role::None && !view.text.is_empty() && end(lines, at) == at + 1;
    is_text && (around.text.contains(&view.text) || around.label.contains(&view.text))
}

/// What to call a view: `button #save "Save"`, as in an action. What has no role has the name of its component.
pub fn called(view: &Line) -> String {
    let mut name = match view.role {
        Role::None => view.name.to_string(),
        role => role.name().to_owned(),
    };
    if !view.id.is_empty() {
        name.push_str(&format!(" #{}", view.id));
    }
    let words = match view.label.is_empty() {
        true => &view.text,
        false => &view.label,
    };
    if !words.is_empty() {
        name.push(' ');
        name.push_str(&quoted(words));
    }
    name
}

fn quoted(text: &str) -> String {
    Json::from(text).to_string()
}

/// Everything that is different between two moments of a view, but for its place.
pub fn parts(was: &Line, is: &Line) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut add = |name, from: String, to: String| {
        if from != to {
            parts.push(Part { name, from, to });
        }
    };
    let words = |view: &Line| match view.label.is_empty() {
        true => quoted(&view.text),
        false => quoted(&view.label),
    };
    add("text", words(was), words(is));
    let is_said = |view: &Line| view.label.contains(&view.text);
    if !was.label.is_empty() && was.label == is.label && !(is_said(was) && is_said(is)) {
        add("text inside", quoted(&was.text), quoted(&is.text));
    }
    add("value", quoted(&was.value), quoted(&is.value));
    add(
        "placeholder",
        quoted(&was.placeholder),
        quoted(&is.placeholder),
    );
    add("hint", quoted(&was.hint), quoted(&is.hint));
    let states = |view: &Line, other: &Line| {
        let states = view
            .states
            .iter()
            .filter(|state| !PASSING.contains(state) && !other.states.contains(state));
        states.copied().collect::<Vec<_>>().join(" ")
    };
    add("states", states(was, is), states(is, was));
    let seen = |view: &Line| format!("{}", (view.opacity * 100.0).round() / 100.0);
    add("opacity", seen(was), seen(is));
    let scrolled = |view: &Line| {
        let at = view.scroll.map(|scroll| scroll.at).unwrap_or_default();
        format!("{},{}", at.x.round(), at.y.round())
    };
    add("scrolled", scrolled(was), scrolled(is));
    let items = |view: &Line| match &view.items {
        Some((here, count)) => {
            let here: Vec<_> = here
                .iter()
                .map(|part| format!("{}..{}", part.start, part.end))
                .collect();
            format!("{} of {count}", here.join(", "))
        }
        None => "all".to_owned(),
    };
    add("items", items(was), items(is));
    parts
}
