//! The scene as text, and what is wrong with it.
//!
//! [`Scene::dump`] says where every view is, what it is and what it can do, one line for each, in as few words as
//! possible. The same scene always gives the same text. [`Scene::problems`] finds mistakes that a look at a picture
//! would show, and some that it wouldn't.
//!
//! - `problems`: what a problem is, and all checks one after the other
//! - `sight`: which views there are to see, in the order they are painted
//! - `boxes`: views and texts that don't fit, and texts on top of each other
//! - `controls`: what can't be hit, reached or named, and focus rings that can't be seen
//! - `contrast`: colors, measured on the painted pixels

mod boxes;
mod contrast;
mod controls;
mod problems;
mod sight;

use std::fmt::{self, Write};
use std::ops::Range;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Role, Tristate};

pub use problems::{Checks, Problem, ProblemKind};
pub(crate) use sight::{NEARLY, cover, covered_by};

use crate::access::{front, is_in_front, is_named_by_texts};
use crate::geometry::When;
use crate::node::{Content, Flags};
use crate::{AccessTree, NodeId, Point, Scene, Size, Str};

/// Letters and spaces of a text that a dump shows.
const LONGEST: usize = 100;

/// How a view is called in [`Scene::dump_with`], instead of by its kind.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Called {
    /// Its name, like that of the component whose outermost view it is.
    pub name: Str,
    /// Leaves out what is inside it. What is written in there is still shown.
    pub closed: bool,
}

/// Events that a dump doesn't mention, because people don't cause them directly.
const QUIET: [EventId; 7] = [
    EventId::Appear,
    EventId::Disappear,
    EventId::Resize,
    EventId::Measure,
    EventId::Scroll,
    EventId::HasShortcut,
    EventId::SelectionChange,
];

impl Scene {
    /// A view and everything inside it, one line for each, indented:
    ///
    /// ```text
    /// Row button "Invite" 286,10 88x44 pad 12 8 gap 6  on click
    /// ```
    ///
    /// These are its kind, role, `#id` and words, the position of its top left corner in the window and its size in px,
    /// space inside, states, and events that the program listens to. Nothing for a node that is gone.
    pub fn dump(&self, node: NodeId) -> String {
        self.dump_with(node, &mut |_| None)
    }

    /// The same, with better names for some views.
    pub fn dump_with(
        &self,
        node: NodeId,
        name: &mut dyn FnMut(NodeId) -> Option<Called>,
    ) -> String {
        let mut out = String::new();
        for line in self.dump_lines(node, name) {
            let _ = writeln!(out, "{line}");
        }
        out
    }

    /// The same as values, to leave out some lines or to give them another form. Texts that are only there to measure
    /// words have no line.
    pub fn dump_lines(
        &self,
        node: NodeId,
        name: &mut dyn FnMut(NodeId) -> Option<Called>,
    ) -> Vec<Line> {
        let mut lines = Vec::new();
        let Some(from) = self.nodes.find(node) else {
            return lines;
        };
        let tree = self.access_tree_of_all();
        let modal = front(self);
        let mut work = vec![(from, 0)];
        while let Some((ix, depth)) = work.pop() {
            if self.only_measures(ix) {
                continue;
            }
            let called = name(self.nodes.id(ix));
            let closed = called.as_ref().is_some_and(|called| called.closed);
            let mut line = self.dump_line(ix, depth, called, &tree);
            if modal.is_some_and(|modal| self.begins_behind(ix, modal)) {
                line.states.push("behind");
            }
            lines.push(line);
            // The picture of a scene shows the things in it.
            let is_shown = self.geometry().is_shown(ix, When::Now) || self.nodes[ix].is_thing();
            if closed || !is_shown {
                continue;
            }
            let children = self.nodes.children(ix).iter().rev();
            work.extend(children.map(|&child| (child, depth + 1)));
        }
        lines
    }

    fn dump_line(&self, ix: u32, depth: usize, called: Option<Called>, tree: &AccessTree) -> Line {
        let node = &self.nodes[ix];
        let item = tree.get(self.nodes.id(ix));
        let closed = called.as_ref().is_some_and(|called| called.closed);
        let role = item.map_or(Role::None, |item| item.role);
        let is_plain = match role {
            Role::Text => node.kind == NodeKind::Text,
            Role::TextField => node.kind == NodeKind::TextInput,
            _ => ix == self.root,
        };
        let id = match self.value(ix, PropId::Id) {
            crate::Value::Str(id) => id,
            _ => Str::default(),
        };
        let [mut value, mut placeholder, mut hint] = [const { String::new() }; 3];
        if let Some(item) = item {
            value.push_str(&item.value);
            placeholder.push_str(&item.placeholder);
            hint.push_str(&item.hint);
        } else if let Content::Input(field) = &node.content {
            value.push_str(&crate::access::shown_text(field));
        }
        // What is written inside comes in the next lines.
        let is_inside = |item: &crate::AccessNode| {
            !closed && is_named_by_texts(item.role) && !self.has_label(item.node)
        };
        let pad = &node.layout.pad;
        let is_shown = self.geometry().is_shown(ix, When::Now);
        let scroll = self
            .scroll_state(self.nodes.id(ix))
            .filter(|_| is_shown)
            .map(|(at, size, inside)| Scrolled {
                at,
                most: Point::new(
                    short(inside.width - size.width).max(0.0),
                    short(inside.height - size.height).max(0.0),
                ),
            });
        Line {
            node: self.nodes.id(ix),
            depth,
            name: called.map_or_else(|| Str::new(node.kind.name()), |called| called.name),
            role: if is_plain { Role::None } else { role },
            id,
            label: item.map_or(String::new(), |item| item.label.to_string()),
            label_is_inside: item.is_some_and(is_inside),
            text: crate::access::paragraph(self, node).to_string(),
            value,
            placeholder,
            hint,
            place: self.dump_place(ix),
            pad: [pad.top, pad.end, pad.bottom, pad.start],
            gap: node.layout.gap,
            states: self.dump_states(ix, item),
            opacity: self.geometry().pose(ix, When::Now).opacity,
            scroll: scroll.filter(|scroll| scroll.most != Point::default()),
            items: node.lazy().map(|lazy| (lazy.ranges(), lazy.count())),
            events: {
                let events = EventId::ALL.iter().copied();
                let events = events.filter(|&event| node.listens(event));
                let events = events.filter(|event| !QUIET.contains(event));
                // Every button of the library hears the keys of its command, also without one.
                let is_none =
                    |event: &EventId| *event == EventId::Shortcut && self.lacks_command(ix);
                events.filter(|event| !is_none(event)).collect()
            },
        }
    }

    /// Whether a text is only there for the width of its words, like that of `WholeWords` in the library: nobody sees or
    /// hears it, and it has no height.
    fn only_measures(&self, ix: u32) -> bool {
        self.nodes[ix].kind == NodeKind::Text
            && crate::look::yes(&self.value(ix, PropId::Hidden))
            && self.geometry().is_shown(ix, When::Now)
            && self.geometry().window_rect(ix, When::Now).height <= 0.0
            && self.geometry().pose(ix, When::Now).opacity <= 0.0
    }

    /// Whether a view is behind a modal layer, and the outermost one there. The window itself is behind and in front.
    fn begins_behind(&self, ix: u32, modal: u32) -> bool {
        let node = &self.nodes[ix];
        match node.is_layer() {
            true => node.layer().is_some_and(|layer| layer.open) && !is_in_front(self, ix, modal),
            false => node.parent == self.root,
        }
    }

    fn has_label(&self, node: NodeId) -> bool {
        matches!(self.prop(node, PropId::Label), crate::Value::Str(label) if !label.is_empty())
    }

    fn dump_place(&self, ix: u32) -> Place {
        let node = &self.nodes[ix];
        if node.kind == NodeKind::Span {
            Place::Inline
        } else if !node.has(Flags::ATTACHED) {
            Place::Away
        } else if node.is_thing() {
            Place::Space
        } else if self.geometry().is_shown(ix, When::Now) {
            let r = self.geometry().window_rect(ix, When::Now);
            Place::At(Point::new(r.x, r.y), Size::new(r.width, r.height))
        } else if node.is_layer() {
            Place::Closed
        } else {
            Place::None
        }
    }

    fn dump_states(&self, ix: u32, item: Option<&crate::AccessNode>) -> Vec<&'static str> {
        let node = &self.nodes[ix];
        let mut states = Vec::new();
        let mut say = |yes: bool, what: &'static str| states.extend(yes.then_some(what));
        if let Some(item) = item {
            say(item.checked == Tristate::On, "checked");
            say(item.checked == Tristate::Off, "unchecked");
            say(item.checked == Tristate::Mixed, "mixed");
            say(item.expanded == Tristate::On, "expanded");
            say(item.expanded == Tristate::Off, "collapsed");
        }
        say(node.is(Interaction::Selected), "selected");
        // It holds for everything inside, too.
        say(node.has(Flags::OWN_DISABLED), "disabled");
        say(self.focused() == Some(self.nodes.id(ix)), "focused");
        say(node.is(Interaction::Hovered) && node.events != 0, "hovered");
        say(node.is(Interaction::Pressed) && node.events != 0, "pressed");
        say(node.layer().is_some_and(|layer| layer.modal), "modal");
        say(node.layout.clip, "clip");
        say(crate::look::yes(&self.value(ix, PropId::Hidden)), "hidden");
        say(node.is_inert(), "inert");
        say(node.has(Flags::LEAVING), "leaving");
        states
    }
}

/// One view of a dump. As text, it is a line without an end.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// The view.
    pub node: NodeId,
    /// How many views are around it, up to the one that the dump is of.
    pub depth: usize,
    /// Its name, or that of its kind.
    pub name: Str,
    /// What it is for people who can't see it. [`Role::None`] if there is nothing to say, or its kind says the same.
    pub role: Role,
    /// Its `id`, or nothing.
    pub id: Str,
    /// What it is called for people who can't see it.
    pub label: String,
    /// The label is only what the texts inside say. They have lines of their own, so this one leaves it out.
    pub label_is_inside: bool,
    /// The text that it shows itself.
    pub text: String,
    /// What is typed or chosen.
    pub value: String,
    /// What is shown while nothing is typed.
    pub placeholder: String,
    /// More about what it does.
    pub hint: String,
    /// Where it is.
    pub place: Place,
    /// Space inside: at the top, at the end, at the bottom, at the start.
    pub pad: [f32; 4],
    /// Space between what is inside.
    pub gap: f32,
    /// Words such as `checked`, `disabled` and `clip`. `behind` is the outermost view that a modal layer keeps from being used.
    pub states: Vec<&'static str>,
    /// 1 for all that isn't see-through.
    pub opacity: f32,
    /// How far it is scrolled, if there is more than what is on the screen.
    pub scroll: Option<Scrolled>,
    /// For a list that only makes the items on the screen: which ones, in ranges that don't touch, and how many there are.
    pub items: Option<(Vec<Range<u32>>, u32)>,
    /// Events that the program listens to.
    pub events: Vec<EventId>,
}

/// Where a view of a [`Line`] is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// The place of its top left corner in the window, and its size.
    At(Point, Size),
    /// Somewhere in the text around it.
    Inline,
    /// Not in the window.
    Away,
    /// A layer that isn't open.
    Closed,
    /// Its container leaves it out.
    None,
    /// In the space of a scene. Its picture shows it.
    Space,
}

/// How far something is scrolled.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scrolled {
    /// From the start.
    pub at: Point,
    /// How far it can go.
    pub most: Point,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        let _ = write!(out, "{:1$}{2}", "", self.depth * 2, self.name);
        if self.role != Role::None {
            let _ = write!(out, " {}", self.role.name());
        }
        if !self.id.is_empty() {
            let _ = write!(out, " #{}", self.id);
        }
        if self.label.is_empty() || self.label_is_inside {
            quote(&mut out, " ", &self.text);
        } else {
            quote(&mut out, " ", &self.label);
            if self.text != self.label {
                quote(&mut out, " text ", &self.text);
            }
        }
        quote(&mut out, " value ", &self.value);
        if self.value.is_empty() {
            quote(&mut out, " placeholder ", &self.placeholder);
        }
        quote(&mut out, " hint ", &self.hint);
        self.write_box(&mut out);
        for state in &self.states {
            let _ = write!(out, " {state}");
        }
        if self.opacity != 1.0 {
            let _ = write!(
                out,
                " opacity {}",
                (self.opacity * 100.0).round() / 100.0 + 0.0
            );
        }
        if let Some(scroll) = self.scroll {
            scroll.write(&mut out);
        }
        if let Some((here, count)) = &self.items {
            let _ = write!(out, " items ");
            for (n, range) in here.iter().enumerate() {
                let comma = if n == 0 { "" } else { ", " };
                let _ = write!(out, "{comma}{}..{}", range.start, range.end);
            }
            let _ = write!(out, " of {count}");
        }
        for (n, event) in self.events.iter().enumerate() {
            out.push_str(if n == 0 { "  on " } else { ", " });
            out.push_str(event.name());
        }
        f.write_str(&out)
    }
}

impl Line {
    fn write_box(&self, out: &mut String) {
        let (at, size) = match self.place {
            Place::At(at, size) => (at, size),
            Place::Inline => return,
            Place::Space => return out.push_str(" in space"),
            Place::Away => return out.push_str(" not in the window"),
            Place::Closed => return out.push_str(" closed"),
            Place::None => return out.push_str(" not placed"),
        };
        if self.depth > 0 || short(at.x) != 0.0 || short(at.y) != 0.0 {
            let _ = write!(out, " {},{}", short(at.x), short(at.y));
        }
        let _ = write!(out, " {}x{}", short(size.width), short(size.height));
        match self.pad.map(short) {
            [0.0, 0.0, 0.0, 0.0] => {}
            [t, e, b, s] if t == b && e == s && t == e => {
                let _ = write!(out, " pad {t}");
            }
            [t, e, b, s] if t == b && e == s => {
                let _ = write!(out, " pad {t} {e}");
            }
            [t, e, b, s] => {
                let _ = write!(out, " pad {t} {e} {b} {s}");
            }
        }
        if self.gap > 0.0 {
            let _ = write!(out, " gap {}", short(self.gap));
        }
    }
}

impl Scrolled {
    fn write(self, out: &mut String) {
        let (at, most) = (self.at, self.most);
        let _ = match (most.x > 0.0, most.y > 0.0) {
            (false, false) => Ok(()),
            (false, true) => write!(out, " scrolled {} of {}", short(at.y), most.y),
            (true, false) => write!(out, " scrolled {} of {}", short(at.x), most.x),
            (true, true) => write!(
                out,
                " scrolled {},{} of {},{}",
                short(at.x),
                short(at.y),
                most.x,
                most.y
            ),
        };
    }
}

/// A number with at most one digit after the point.
fn short(v: f32) -> f32 {
    let v = (v * 10.0).round() / 10.0;
    // Not "-0".
    if v == 0.0 { 0.0 } else { v }
}

/// Writes a text in quotes, in one line and without the end of long ones. Nothing for an empty one.
fn quote(out: &mut String, before: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    out.push_str(before);
    out.push('"');
    for (n, c) in text.chars().enumerate() {
        if n == LONGEST {
            out.push('…');
            break;
        }
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {
                let _ = write!(out, "{}", c.escape_unicode());
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
