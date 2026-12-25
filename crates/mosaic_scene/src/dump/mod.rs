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

use std::fmt::Write;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Role, Tristate};

pub use problems::{Checks, Problem, ProblemKind};

use crate::access::is_named_by_texts;
use crate::geometry::When;
use crate::node::{Content, Flags, Node};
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
const QUIET: [EventId; 4] = [
    EventId::Appear,
    EventId::Disappear,
    EventId::Resize,
    EventId::Scroll,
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
        let Some(from) = self.nodes.find(node) else {
            return out;
        };
        let tree = self.access_tree();
        let mut work = vec![(from, 0)];
        while let Some((ix, depth)) = work.pop() {
            let called = name(self.nodes.id(ix));
            let closed = called.as_ref().is_some_and(|called| called.closed);
            let name = called.as_ref().map(|called| &*called.name);
            let _ = write!(out, "{:1$}", "", depth * 2);
            self.dump_line(&mut out, ix, name, closed, depth == 0, &tree);
            out.push('\n');
            if closed || !self.geometry().is_shown(ix, When::Now) {
                continue;
            }
            let children = self.nodes.children(ix).iter().rev();
            work.extend(children.map(|&child| (child, depth + 1)));
        }
        out
    }

    fn dump_line(
        &self,
        out: &mut String,
        ix: u32,
        name: Option<&str>,
        closed: bool,
        first: bool,
        tree: &AccessTree,
    ) {
        let node = &self.nodes[ix];
        let item = tree.get(self.nodes.id(ix));
        out.push_str(name.unwrap_or(node.kind.name()));
        let role = item.map_or(Role::None, |item| item.role);
        let is_plain = match role {
            Role::None => true,
            Role::Text => node.kind == NodeKind::Text,
            Role::TextField => node.kind == NodeKind::TextInput,
            _ => ix == self.root,
        };
        if !is_plain {
            let _ = write!(out, " {}", role.name());
        }
        let id = self.value(ix, PropId::Id);
        if let crate::Value::Str(id) = &id
            && !id.is_empty()
        {
            let _ = write!(out, " #{id}");
        }
        self.dump_words(out, node, item, closed);
        self.dump_box(out, ix, first);
        self.dump_states(out, ix, item);
        self.dump_events(out, node);
    }

    fn dump_words(
        &self,
        out: &mut String,
        node: &Node,
        item: Option<&crate::AccessNode>,
        closed: bool,
    ) {
        let own = crate::access::paragraph(self, node);
        let label = match item {
            // What is written inside comes in the next lines.
            Some(item) if !closed && is_named_by_texts(item.role) && !self.has_label(item.node) => {
                None
            }
            Some(item) => Some(&item.label),
            None => None,
        };
        match label {
            Some(label) if !label.is_empty() => {
                quote(out, " ", label);
                if !own.is_empty() && own != *label {
                    quote(out, " text ", &own);
                }
            }
            _ if !own.is_empty() => quote(out, " ", &own),
            _ => {}
        }
        if let Some(item) = item {
            if !item.value.is_empty() {
                quote(out, " value ", &item.value);
            } else if !item.placeholder.is_empty() {
                quote(out, " placeholder ", &item.placeholder);
            }
            if !item.hint.is_empty() {
                quote(out, " hint ", &item.hint);
            }
        } else if let Content::Input(field) = &node.content
            && !field.text().is_empty()
        {
            quote(out, " value ", &crate::access::shown_text(field));
        }
    }

    fn has_label(&self, node: NodeId) -> bool {
        matches!(self.prop(node, PropId::Label), crate::Value::Str(label) if !label.is_empty())
    }

    fn dump_box(&self, out: &mut String, ix: u32, first: bool) {
        let node = &self.nodes[ix];
        if node.kind == NodeKind::Span {
            return;
        }
        if !node.has(Flags::ATTACHED) {
            out.push_str(" not in the window");
            return;
        }
        if !self.geometry().is_shown(ix, When::Now) {
            out.push_str(if node.is_layer() {
                " closed"
            } else {
                " not placed"
            });
            return;
        }
        let r = self.geometry().window_rect(ix, When::Now);
        if !first || short(r.x) != 0.0 || short(r.y) != 0.0 {
            let _ = write!(out, " {},{}", short(r.x), short(r.y));
        }
        let _ = write!(out, " {}x{}", short(r.width), short(r.height));
        let pad = &node.layout.pad;
        let sides = [pad.top, pad.end, pad.bottom, pad.start].map(short);
        match sides {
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
        if node.layout.gap > 0.0 {
            let _ = write!(out, " gap {}", short(node.layout.gap));
        }
    }

    fn dump_states(&self, out: &mut String, ix: u32, item: Option<&crate::AccessNode>) {
        let node = &self.nodes[ix];
        let mut say = |yes: bool, what: &str| {
            if yes {
                out.push(' ');
                out.push_str(what);
            }
        };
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
        let opacity = self.geometry().pose(ix, When::Now).opacity;
        if opacity != 1.0 {
            let _ = write!(out, " opacity {}", (opacity * 100.0).round() / 100.0);
        }
        if let Some((at, size, inside)) = self.scroll_state(self.nodes.id(ix))
            && self.geometry().is_shown(ix, When::Now)
        {
            dump_scroll(out, at, inside, size);
        }
        if let Some(lazy) = node.lazy() {
            out.push_str(" items ");
            for (n, range) in lazy.ranges().iter().enumerate() {
                let comma = if n == 0 { "" } else { ", " };
                let _ = write!(out, "{comma}{}..{}", range.start, range.end);
            }
            let _ = write!(out, " of {}", lazy.count());
        }
    }

    fn dump_events(&self, out: &mut String, node: &Node) {
        let events = EventId::ALL.iter().copied();
        let events = events.filter(|&event| node.listens(event) && !QUIET.contains(&event));
        for (n, event) in events.enumerate() {
            out.push_str(if n == 0 { "  on " } else { ", " });
            out.push_str(event.name());
        }
    }
}

/// How far a scroll is, if there is more to see than what is on the screen.
fn dump_scroll(out: &mut String, at: Point, content: Size, size: Size) {
    let more_x = short(content.width - size.width).max(0.0);
    let more_y = short(content.height - size.height).max(0.0);
    match (more_x > 0.0, more_y > 0.0) {
        (false, false) => {}
        (false, true) => {
            let _ = write!(out, " scrolled {} of {more_y}", short(at.y));
        }
        (true, false) => {
            let _ = write!(out, " scrolled {} of {more_x}", short(at.x));
        }
        (true, true) => {
            let _ = write!(
                out,
                " scrolled {},{} of {more_x},{more_y}",
                short(at.x),
                short(at.y)
            );
        }
    }
}

/// A number with at most one digit after the point.
fn short(v: f32) -> f32 {
    let v = (v * 10.0).round() / 10.0;
    // Not "-0".
    if v == 0.0 { 0.0 } else { v }
}

/// Writes a text in quotes, in one line and without the end of long ones.
fn quote(out: &mut String, before: &str, text: &str) {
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
